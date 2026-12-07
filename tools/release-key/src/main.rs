//! levitate-release-key: the one program that ever holds a release signing key in memory.
//!
//! Design: docs/production-readiness-designs/02-release-key-and-channel-trust.md (section 2) and
//! docs/release-keys.md. A key file is an Ed25519 seed encrypted with the `age` passphrase
//! format (scrypt), so the standard `age -d` restores it on any machine. The passphrase is read
//! from `/dev/tty` only, never from an argument or the environment; the seed lives in memory only
//! and is zeroized after use; the process is made non-dumpable at start, so another process of
//! the same user cannot ptrace it or read its memory. There is no network code.
//!
//! xtask never reads a private key: it writes the exact bytes to sign into files and runs
//! `levitate-release-key sign KEY FILE...`, which writes `FILE.sig` (one line) for each and
//! prints the SHA-256 of every file it signed.

use anyhow::{bail, ensure, Context, Result};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use ed25519_dalek::{Signer, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{BufRead, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use zeroize::{Zeroize, Zeroizing};

const COMMIT: &str = env!("RELEASE_KEY_COMMIT");
const AGE_MAGIC: &[u8] = b"age-encryption.org/v1";
/// The first line of a decrypted key file.
const KEY_FORMAT: &str = "levitate-release-key 1";
/// The first line of a decrypted token file.
const TOKEN_FORMAT: &str = "levitate-release-token 1";
const MIN_PASSPHRASE: usize = 12;
/// The scrypt work factor of every file this program writes (N = 2^18, about a second).
const SCRYPT_LOG_N: u8 = 18;
/// The highest work factor accepted when opening a file (bounds time and memory).
const SCRYPT_MAX_LOG_N: u8 = 22;

const USAGE: &str = "usage:
  levitate-release-key keygen --name NAME --role release|root --out FILE.age
  levitate-release-key public [--allow-plain-key] FILE
  levitate-release-key paper [--allow-plain-key] FILE
  levitate-release-key restore --out FILE.age [--name NAME]
  levitate-release-key encrypt PLAIN --out FILE.age [--name NAME]
  levitate-release-key sign [--allow-plain-key] FILE DATA...
  levitate-release-key verify DATA PUBFILE...
  levitate-release-key token-encrypt --out FILE.age
  levitate-release-key token FILE.age
  levitate-release-key --version

A key's name says its role: NAME.root is a root key, any other name a release key. The public
key goes into distro/keys/release/NAME.pub. Every command that opens an encrypted file asks for
its passphrase on the terminal. `sign` writes DATA.sig (one base64 signature line) for each DATA
under one passphrase and prints `key <public key> <name>` and `sha256 <hex>  <file>` lines.
`verify` exits 0 when one line of DATA.sig verifies with one of the public keys. `token` prints
the decrypted GitHub token for a program to read, never on a terminal. See docs/release-keys.md.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Release,
    Root,
}

impl Role {
    fn of(name: &str) -> Self {
        if name.ends_with(".root") {
            Role::Root
        } else {
            Role::Release
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Role::Release => "release",
            Role::Root => "root",
        }
    }
}

/// A decrypted key: its name and its seed (zeroized on drop, as is the signing key).
struct Key {
    name: String,
    seed: Zeroizing<[u8; 32]>,
}

impl Key {
    fn signing(&self) -> SigningKey {
        SigningKey::from_bytes(&self.seed)
    }

    fn public_b64(&self) -> String {
        STANDARD.encode(self.signing().verifying_key().to_bytes())
    }

    fn seed_b64(&self) -> Zeroizing<String> {
        Zeroizing::new(STANDARD.encode(*self.seed))
    }

    /// The decrypted form of the key file: what `age -d FILE.age` prints.
    fn plaintext(&self) -> Zeroizing<String> {
        Zeroizing::new(format!(
            "{KEY_FORMAT}\nname: {}\nrole: {}\nseed: {}\n",
            self.name,
            Role::of(&self.name).as_str(),
            self.seed_b64().as_str()
        ))
    }
}

fn main() {
    if let Err(error) = run() {
        eprintln!("levitate-release-key: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    // SAFETY: prctl with PR_SET_DUMPABLE takes plain integers and has no memory effects.
    let rc = unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) };
    ensure!(
        rc == 0,
        "cannot make this process non-dumpable (prctl PR_SET_DUMPABLE): {}",
        std::io::Error::last_os_error()
    );
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first() else {
        bail!("{USAGE}");
    };
    let rest = &args[1..];
    match command.as_str() {
        "--version" | "version" => {
            println!("levitate-release-key {} (commit {COMMIT})", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "--help" | "-h" | "help" => {
            println!("{USAGE}");
            Ok(())
        }
        "keygen" => keygen(rest),
        "public" => public(rest),
        "paper" => paper(rest),
        "restore" => restore(rest),
        "encrypt" => encrypt(rest),
        "sign" => sign(rest),
        "verify" => verify(rest),
        "token-encrypt" => token_encrypt(rest),
        "token" => token(rest),
        other => bail!("unknown command {other}\n\n{USAGE}"),
    }
}

// ------------------------------------------------------------------ arguments

struct Args {
    positional: Vec<String>,
    values: Vec<(String, String)>,
    flags: Vec<String>,
}

impl Args {
    fn parse(args: &[String], valued: &[&str], flags: &[&str]) -> Result<Self> {
        let mut parsed = Args {
            positional: Vec::new(),
            values: Vec::new(),
            flags: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(arg) = it.next() {
            if valued.contains(&arg.as_str()) {
                let value = it
                    .next()
                    .with_context(|| format!("{arg} needs a value\n\n{USAGE}"))?;
                parsed.values.push((arg.clone(), value.clone()));
            } else if flags.contains(&arg.as_str()) {
                parsed.flags.push(arg.clone());
            } else if arg.starts_with("--") {
                bail!("unknown option {arg}\n\n{USAGE}");
            } else {
                parsed.positional.push(arg.clone());
            }
        }
        Ok(parsed)
    }

    fn value(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    fn flag(&self, name: &str) -> bool {
        self.flags.iter().any(|f| f == name)
    }
}

fn check_name(name: &str) -> Result<()> {
    ensure!(
        !name.is_empty()
            && !name.starts_with('.')
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)),
        "the key name {name:?} must be letters, digits, '.', '_' and '-' (for example 2026-12 or 2026-12.root)"
    );
    Ok(())
}

/// The name a key file at `out` gets when none is given: its file name without `.age`.
fn name_from_path(out: &Path) -> Result<String> {
    let file = out
        .file_name()
        .and_then(|n| n.to_str())
        .with_context(|| format!("{} has no file name", out.display()))?;
    Ok(file.strip_suffix(".age").unwrap_or(file).to_string())
}

// ------------------------------------------------------------------ terminal

fn open_tty() -> Result<fs::File> {
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .context("this command reads from the terminal (/dev/tty) and there is none; run it in a terminal")
}

/// One line typed on the terminal, shown as it is typed.
fn ask_line(prompt: &str) -> Result<Zeroizing<String>> {
    let mut tty = open_tty()?;
    tty.write_all(prompt.as_bytes())?;
    tty.flush()?;
    let mut line = Zeroizing::new(String::new());
    std::io::BufReader::new(tty).read_line(&mut line)?;
    let trimmed = Zeroizing::new(line.trim().to_string());
    Ok(trimmed)
}

/// A secret typed on the terminal without echo.
fn ask_secret(prompt: &str) -> Result<Zeroizing<String>> {
    // Fails early with the clear message when there is no terminal.
    drop(open_tty()?);
    let text = rpassword::prompt_password(prompt).context("reading from the terminal")?;
    Ok(Zeroizing::new(text))
}

/// A new passphrase, typed twice, at least [`MIN_PASSPHRASE`] characters.
fn new_passphrase(what: &str) -> Result<Zeroizing<String>> {
    loop {
        let first = ask_secret(&format!("New passphrase for {what} (at least {MIN_PASSPHRASE} characters): "))?;
        if first.chars().count() < MIN_PASSPHRASE {
            eprintln!("The passphrase is shorter than {MIN_PASSPHRASE} characters; type a longer one.");
            continue;
        }
        let second = ask_secret("The same passphrase again: ")?;
        if *first != *second {
            eprintln!("The two passphrases differ; type them again.");
            continue;
        }
        return Ok(first);
    }
}

// ------------------------------------------------------------------ age files

fn age_encrypt(plaintext: &[u8], passphrase: &Zeroizing<String>) -> Result<Vec<u8>> {
    let secret = age::secrecy::SecretString::from(passphrase.as_str().to_owned());
    let mut recipient = age::scrypt::Recipient::new(secret);
    // At least the work factor the age CLI uses on a fast machine, whatever this machine's
    // speed (a debug build or a slow offline machine would otherwise pick a weak one).
    recipient.set_work_factor(SCRYPT_LOG_N);
    let encryptor = age::Encryptor::with_recipients(std::iter::once(&recipient as &dyn age::Recipient))
        .context("starting the age encryption")?;
    let mut out = Vec::new();
    let mut writer = encryptor.wrap_output(&mut out).context("starting the age encryption")?;
    writer.write_all(plaintext)?;
    writer.finish().context("finishing the age encryption")?;
    Ok(out)
}

fn age_decrypt(path: &Path, bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let decryptor = age::Decryptor::new_buffered(bytes)
        .with_context(|| format!("{} is not an age file", path.display()))?;
    ensure!(
        decryptor.is_scrypt(),
        "{} is encrypted to a recipient, not with a passphrase; levitate-release-key opens only passphrase files",
        path.display()
    );
    let passphrase = ask_secret(&format!("Passphrase for {}: ", path.display()))?;
    let mut identity = age::scrypt::Identity::new(age::secrecy::SecretString::from(passphrase.as_str().to_owned()));
    // Files written by this program use SCRYPT_LOG_N; a slow offline machine still opens them.
    identity.set_max_work_factor(SCRYPT_MAX_LOG_N);
    let mut reader = decryptor
        .decrypt(std::iter::once(&identity as &dyn age::Identity))
        .map_err(|e| anyhow::anyhow!("cannot decrypt {}: {e} (a wrong passphrase gives this too)", path.display()))?;
    let mut plain = Zeroizing::new(Vec::new());
    reader
        .read_to_end(&mut plain)
        .with_context(|| format!("decrypting {}", path.display()))?;
    Ok(plain)
}

/// Write `bytes` to `out`, which must not exist, mode 0600.
fn write_new(out: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = out.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(out)
        .with_context(|| format!("creating {} (it must not exist yet)", out.display()))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Ok(())
}

/// Replace `path` with `bytes` through a temporary file and a rename.
fn write_replace(path: &Path, bytes: &[u8]) -> Result<()> {
    let name = path
        .file_name()
        .with_context(|| format!("{} has no file name", path.display()))?
        .to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.tmp-{}", std::process::id()));
    fs::write(&tmp, bytes).with_context(|| format!("writing {}", tmp.display()))?;
    fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
    Ok(())
}

fn decode_seed(text: &str, what: &str) -> Result<Zeroizing<[u8; 32]>> {
    let raw = Zeroizing::new(
        STANDARD
            .decode(text.trim())
            .with_context(|| format!("{what} is not base64"))?,
    );
    ensure!(raw.len() == 32, "{what} is {} bytes, an Ed25519 seed has 32", raw.len());
    let mut seed = Zeroizing::new([0u8; 32]);
    seed.copy_from_slice(&raw);
    Ok(seed)
}

/// A key file: an age file (passphrase asked on the terminal) or, with `allow_plain`, a
/// seed in clear text (the 44 base64 characters `cargo xtask release keygen` used to write).
fn open_key(path: &Path, allow_plain: bool) -> Result<Key> {
    let bytes = Zeroizing::new(fs::read(path).with_context(|| format!("reading {}", path.display()))?);
    if bytes.starts_with(AGE_MAGIC) {
        let plain = age_decrypt(path, &bytes)?;
        let text = std::str::from_utf8(&plain)
            .with_context(|| format!("{} does not decrypt to text", path.display()))?;
        return parse_key_text(text, path);
    }
    let text = std::str::from_utf8(&bytes).ok().map(str::trim);
    if let Some(text) = text.filter(|t| t.len() == 44 && !t.contains(char::is_whitespace)) {
        ensure!(
            allow_plain,
            "{} holds a key in clear text; encrypt it with `levitate-release-key encrypt {} --out \
             ~/.config/levitate/release-keys/<name>.age` (then shred the plain file), or pass \
             --allow-plain-key to use it as it is",
            path.display(),
            path.display()
        );
        eprintln!(
            "levitate-release-key: warning: {} holds the key in clear text; encrypt it with \
             `levitate-release-key encrypt` once this run is done",
            path.display()
        );
        let name = name_from_path(path)?;
        return Ok(Key {
            name: name.strip_suffix(".key").unwrap_or(&name).to_string(),
            seed: decode_seed(text, &path.display().to_string())?,
        });
    }
    bail!(
        "{} is neither an age file nor a plain seed (44 base64 characters)",
        path.display()
    )
}

/// The decrypted text of a key file: the `levitate-release-key 1` form, or a bare seed line
/// (a plain seed encrypted with `age -p` by hand).
fn parse_key_text(text: &str, path: &Path) -> Result<Key> {
    let mut lines = text.lines();
    let first = lines.next().unwrap_or("").trim();
    if first != KEY_FORMAT {
        return Ok(Key {
            name: name_from_path(path)?,
            seed: decode_seed(first, &format!("the decrypted {}", path.display()))?,
        });
    }
    let mut name = None;
    let mut seed = None;
    for line in lines {
        if let Some(value) = line.strip_prefix("name: ") {
            name = Some(value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("seed: ") {
            seed = Some(decode_seed(value, &format!("the seed in {}", path.display()))?);
        }
    }
    let name = name.with_context(|| format!("{} has no name line", path.display()))?;
    check_name(&name)?;
    Ok(Key {
        name,
        seed: seed.with_context(|| format!("{} has no seed line", path.display()))?,
    })
}

fn write_key(out: &Path, key: &Key, passphrase: &Zeroizing<String>) -> Result<()> {
    let encrypted = age_encrypt(key.plaintext().as_bytes(), passphrase)?;
    write_new(out, &encrypted)
}

fn random_seed() -> Result<Zeroizing<[u8; 32]>> {
    let mut seed = Zeroizing::new([0u8; 32]);
    let mut filled = 0;
    while filled < 32 {
        // SAFETY: the pointer and length name the unfilled tail of `seed`.
        let n = unsafe {
            libc::getrandom(
                seed[filled..].as_mut_ptr().cast(),
                32 - filled,
                0,
            )
        };
        if n < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(error).context("getrandom");
        }
        filled += n as usize;
    }
    Ok(seed)
}

/// The 8 hex characters of the paper sheet's `check` line: the start of the SHA-256 of the
/// 44 seed characters (`printf %s SEED | sha256sum`).
fn check_value(seed_b64: &str) -> String {
    hex(&Sha256::digest(seed_b64.as_bytes()))[..8].to_string()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn print_public(key: &Key) {
    eprintln!(
        "public key of {} (role {}), the line of distro/keys/release/{}.pub:",
        key.name,
        Role::of(&key.name).as_str(),
        key.name
    );
    println!("{}", key.public_b64());
}

// ------------------------------------------------------------------ commands

fn keygen(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["--name", "--role", "--out"], &[])?;
    ensure!(a.positional.is_empty(), "{USAGE}");
    let out = PathBuf::from(a.value("--out").with_context(|| format!("keygen needs --out FILE.age\n\n{USAGE}"))?);
    let mut name = a
        .value("--name")
        .with_context(|| format!("keygen needs --name NAME\n\n{USAGE}"))?
        .to_string();
    let role = match a.value("--role") {
        Some("release") => Role::Release,
        Some("root") => Role::Root,
        Some(other) => bail!("--role is release or root, not {other}"),
        None => bail!("keygen needs --role release|root\n\n{USAGE}"),
    };
    match role {
        Role::Root if !name.ends_with(".root") => name.push_str(".root"),
        Role::Release => ensure!(
            !name.ends_with(".root"),
            "a release key's name must not end in .root (that suffix marks a root key)"
        ),
        Role::Root => {}
    }
    check_name(&name)?;
    ensure!(!out.exists(), "{} exists; keygen never overwrites a key file", out.display());
    let passphrase = new_passphrase(&name)?;
    let key = Key {
        name,
        seed: random_seed()?,
    };
    write_key(&out, &key, &passphrase)?;
    eprintln!("wrote {} (age passphrase encryption, mode 0600)", out.display());
    print_public(&key);
    Ok(())
}

fn public(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &[], &["--allow-plain-key"])?;
    ensure!(a.positional.len() == 1, "{USAGE}");
    let key = open_key(Path::new(&a.positional[0]), a.flag("--allow-plain-key"))?;
    print_public(&key);
    Ok(())
}

fn paper(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &[], &["--allow-plain-key"])?;
    ensure!(a.positional.len() == 1, "{USAGE}");
    let key = open_key(Path::new(&a.positional[0]), a.flag("--allow-plain-key"))?;
    let seed = key.seed_b64();
    println!(
        "LevitateOS release key {} (role: {})\nseed:   {}\ncheck:  {}\npublic: {}",
        key.name,
        Role::of(&key.name).as_str(),
        seed.as_str(),
        check_value(&seed),
        key.public_b64()
    );
    Ok(())
}

fn restore(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["--out", "--name"], &[])?;
    ensure!(a.positional.is_empty(), "{USAGE}");
    let out = PathBuf::from(a.value("--out").with_context(|| format!("restore needs --out FILE.age\n\n{USAGE}"))?);
    let name = match a.value("--name") {
        Some(name) => name.to_string(),
        None => name_from_path(&out)?,
    };
    check_name(&name)?;
    ensure!(!out.exists(), "{} exists; restore never overwrites a key file", out.display());
    let key = loop {
        let typed = ask_secret("Seed from the paper sheet (44 characters, not shown): ")?;
        let compact: Zeroizing<String> = Zeroizing::new(typed.chars().filter(|c| !c.is_whitespace()).collect());
        let seed = match decode_seed(&compact, "the typed seed") {
            Ok(seed) => seed,
            Err(error) => {
                eprintln!("{error:#}; type it again.");
                continue;
            }
        };
        let check = ask_line("Check value from the sheet (8 hex characters): ")?;
        let mut with_newline = compact.to_string();
        with_newline.push('\n');
        let other = hex(&Sha256::digest(with_newline.as_bytes()))[..8].to_string();
        with_newline.zeroize();
        let check = check.to_ascii_lowercase();
        if check != check_value(&compact) && check != other {
            eprintln!("The check value does not match the typed seed; a character is wrong. Type both again.");
            continue;
        }
        break Key { name: name.clone(), seed };
    };
    let passphrase = new_passphrase(&key.name)?;
    write_key(&out, &key, &passphrase)?;
    eprintln!("wrote {}; compare the public key below with distro/keys/release/{}.pub", out.display(), key.name);
    print_public(&key);
    Ok(())
}

fn encrypt(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["--out", "--name"], &[])?;
    ensure!(a.positional.len() == 1, "{USAGE}");
    let plain = PathBuf::from(&a.positional[0]);
    let out = PathBuf::from(a.value("--out").with_context(|| format!("encrypt needs --out FILE.age\n\n{USAGE}"))?);
    let name = match a.value("--name") {
        Some(name) => name.to_string(),
        None => name_from_path(&out)?,
    };
    check_name(&name)?;
    ensure!(!out.exists(), "{} exists; encrypt never overwrites a key file", out.display());
    let text = Zeroizing::new(fs::read_to_string(&plain).with_context(|| format!("reading {}", plain.display()))?);
    ensure!(
        !text.as_bytes().starts_with(AGE_MAGIC),
        "{} is already an age file",
        plain.display()
    );
    let key = Key {
        name,
        seed: decode_seed(&text, &plain.display().to_string())?,
    };
    let passphrase = new_passphrase(&key.name)?;
    write_key(&out, &key, &passphrase)?;
    eprintln!(
        "wrote {}. Check that the public key below equals distro/keys/release/{}.pub, then remove \
         the plain file: shred -u {}",
        out.display(),
        key.name,
        plain.display()
    );
    print_public(&key);
    Ok(())
}

fn sign(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &[], &["--allow-plain-key"])?;
    ensure!(a.positional.len() >= 2, "sign needs a key file and at least one file to sign\n\n{USAGE}");
    let key_path = Path::new(&a.positional[0]);
    let files: Vec<PathBuf> = a.positional[1..].iter().map(PathBuf::from).collect();
    // Every file is read before the passphrase is asked: a missing file costs no prompt.
    let mut contents = Vec::new();
    for file in &files {
        ensure!(
            !file.to_string_lossy().ends_with(".sig"),
            "{} is a signature file; sign the data file it belongs to",
            file.display()
        );
        contents.push(fs::read(file).with_context(|| format!("reading {}", file.display()))?);
    }
    let key = open_key(key_path, a.flag("--allow-plain-key"))?;
    let signing = key.signing();
    println!("key {} {}", key.public_b64(), key.name);
    for (file, bytes) in files.iter().zip(&contents) {
        let line = format!("{}\n", STANDARD.encode(signing.sign(bytes).to_bytes()));
        let sig = PathBuf::from(format!("{}.sig", file.display()));
        write_replace(&sig, line.as_bytes())?;
        println!("sha256 {}  {}", hex(&Sha256::digest(bytes)), file.display());
    }
    Ok(())
}

fn verify(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &[], &[])?;
    ensure!(a.positional.len() >= 2, "verify needs a data file and at least one public key file\n\n{USAGE}");
    let data = PathBuf::from(&a.positional[0]);
    let bytes = fs::read(&data).with_context(|| format!("reading {}", data.display()))?;
    let sig_path = PathBuf::from(format!("{}.sig", data.display()));
    let sig_text = fs::read_to_string(&sig_path).with_context(|| format!("reading {}", sig_path.display()))?;
    let mut keys = Vec::new();
    for pub_file in &a.positional[1..] {
        let text = fs::read_to_string(pub_file).with_context(|| format!("reading {pub_file}"))?;
        let raw = STANDARD
            .decode(text.trim())
            .with_context(|| format!("{pub_file} is not base64"))?;
        let raw: [u8; 32] = raw
            .try_into()
            .map_err(|_| anyhow::anyhow!("{pub_file} is not a 32-byte public key"))?;
        let key = VerifyingKey::from_bytes(&raw).with_context(|| format!("{pub_file} is not an Ed25519 public key"))?;
        keys.push((pub_file.clone(), key));
    }
    for line in sig_text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        let Ok(raw) = STANDARD.decode(line) else { continue };
        let Ok(raw) = <[u8; 64]>::try_from(raw) else { continue };
        let signature = ed25519_dalek::Signature::from_bytes(&raw);
        if let Some((file, _)) = keys.iter().find(|(_, key)| key.verify_strict(&bytes, &signature).is_ok()) {
            println!("{} verifies with {file}", data.display());
            println!("sha256 {}  {}", hex(&Sha256::digest(&bytes)), data.display());
            return Ok(());
        }
    }
    bail!(
        "no line of {} verifies {} with the given public keys",
        sig_path.display(),
        data.display()
    )
}

fn token_encrypt(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["--out"], &[])?;
    ensure!(a.positional.is_empty(), "{USAGE}");
    let out = PathBuf::from(a.value("--out").with_context(|| format!("token-encrypt needs --out FILE.age\n\n{USAGE}"))?);
    ensure!(!out.exists(), "{} exists; token-encrypt never overwrites a file", out.display());
    let token = ask_secret("GitHub token for LevitateOS/releases (not shown): ")?;
    ensure!(
        !token.trim().is_empty() && !token.trim().contains(char::is_whitespace),
        "the token is empty or contains spaces"
    );
    let passphrase = new_passphrase("the publish token")?;
    let plain = Zeroizing::new(format!("{TOKEN_FORMAT}\ntoken: {}\n", token.trim()));
    let encrypted = age_encrypt(plain.as_bytes(), &passphrase)?;
    write_new(&out, &encrypted)?;
    eprintln!("wrote {} (age passphrase encryption, mode 0600)", out.display());
    Ok(())
}

fn token(args: &[String]) -> Result<()> {
    let a = Args::parse(args, &[], &[])?;
    ensure!(a.positional.len() == 1, "{USAGE}");
    // SAFETY: isatty on a constant descriptor.
    ensure!(
        unsafe { libc::isatty(1) } == 0,
        "token prints the decrypted token for a program to read (cargo xtask release publish runs it); \
         it never prints it on a terminal"
    );
    let path = PathBuf::from(&a.positional[0]);
    let bytes = fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
    ensure!(bytes.starts_with(AGE_MAGIC), "{} is not an age file", path.display());
    let plain = age_decrypt(&path, &bytes)?;
    let text = std::str::from_utf8(&plain).with_context(|| format!("{} does not decrypt to text", path.display()))?;
    let token = text
        .lines()
        .find_map(|l| l.strip_prefix("token: "))
        .or_else(|| text.lines().next().filter(|l| *l != TOKEN_FORMAT))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .with_context(|| format!("{} holds no token", path.display()))?;
    let mut out = std::io::stdout().lock();
    out.write_all(token.as_bytes())?;
    out.write_all(b"\n")?;
    out.flush()?;
    Ok(())
}
