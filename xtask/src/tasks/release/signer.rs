//! Signing through the installed signer, `levitate-release-key` (tools/release-key): xtask
//! writes the exact bytes into files and runs the signer as an outside program, which asks
//! for the passphrase on the terminal, writes one `.sig` line per file and prints the SHA-256
//! of each. xtask never sees a seed. Design: docs/release-keys.md.

use anyhow::{Context, Result, bail, ensure};
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::Options;

/// Where the owner installs the signer, root-owned, from a reviewed commit.
pub const DEFAULT_SIGNER: &str = "/usr/local/bin/levitate-release-key";
pub const KEY_ENV: &str = "LEVITATE_RELEASE_KEY";
pub const TOKEN_ENV: &str = "LEVITATE_RELEASE_TOKEN";
/// The encrypted publish token's default file name, beside the release key.
const TOKEN_FILE: &str = "gh-token.age";

fn config_dir() -> Result<PathBuf> {
    let home = std::env::var_os("HOME").context("HOME is not set")?;
    Ok(PathBuf::from(home).join(".config/levitate"))
}

/// The signer and the key it signs with, from `--signer`, `--key`, `--allow-plain-key`.
pub struct Signing {
    signer: PathBuf,
    key: PathBuf,
    allow_plain: bool,
}

impl Signing {
    /// Find and check the signer and the key file. The signer must be owned by root and
    /// writable by no one else, unless `--signer` names another (a recovery from a USB stick).
    pub fn from_options(options: &Options) -> Result<Self> {
        let given = super::option(options, "--signer");
        let signer = PathBuf::from(given.unwrap_or(DEFAULT_SIGNER));
        let meta = fs::metadata(&signer).with_context(|| {
            format!(
                "{} is not installed; build it from a reviewed commit and install it as in docs/release-keys.md \
                 (or name another signer with --signer PATH)",
                signer.display()
            )
        })?;
        let trusted = meta.is_file() && meta.uid() == 0 && meta.mode() & 0o022 == 0;
        if !trusted {
            ensure!(
                given.is_some(),
                "{} is not a root-owned signer (owner uid {}, mode {:o}); build it from a reviewed commit and \
                 install it as in docs/release-keys.md, or pass --signer PATH to use another one",
                signer.display(),
                meta.uid(),
                meta.mode() & 0o7777
            );
            eprintln!(
                "[warn] {} is not owned by root or is writable by others; it is used because of --signer",
                signer.display()
            );
        }
        let version = Command::new(&signer)
            .arg("--version")
            .output()
            .with_context(|| format!("running {} --version", signer.display()))?;
        ensure!(version.status.success(), "{} --version failed", signer.display());
        eprintln!("[info] signer {}: {}", signer.display(), String::from_utf8_lossy(&version.stdout).trim());
        Ok(Self {
            signer,
            key: key_path(options)?,
            allow_plain: super::flag(options, "--allow-plain-key"),
        })
    }

    pub fn key(&self) -> &Path {
        &self.key
    }

    /// Sign every file in one signer run (one passphrase): each gets `<file>.sig`, one line.
    /// Returns the signer's public key (base64). The SHA-256 the signer prints for each file
    /// must equal the bytes xtask wrote.
    pub fn sign(&self, files: &[PathBuf]) -> Result<String> {
        eprintln!("[info] signing with {} ({} file(s)); the signer asks for the passphrase", self.key.display(), files.len());
        let mut command = Command::new(&self.signer);
        command.arg("sign");
        if self.allow_plain {
            command.arg("--allow-plain-key");
        }
        command.arg(&self.key).args(files);
        let output = command
            .stdin(Stdio::inherit())
            .stderr(Stdio::inherit())
            .stdout(Stdio::piped())
            .output()
            .with_context(|| format!("running {}", self.signer.display()))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() {
            bail!(
                "the signer failed ({}); nothing was signed{}",
                output.status,
                if self.allow_plain || !plain_key(&self.key) {
                    String::new()
                } else {
                    format!(
                        ". {} holds the key in clear text: pass --allow-plain-key to sign with it as it is, or encrypt it \
                         first with `levitate-release-key encrypt` (docs/release-keys.md)",
                        self.key.display()
                    )
                }
            );
        }
        let mut public = None;
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("key ") {
                public = rest.split_whitespace().next().map(str::to_owned);
            } else if let Some(rest) = line.strip_prefix("sha256 ") {
                let (sha, file) = rest.split_once("  ").context("the signer printed a sha256 line without a file")?;
                let file = PathBuf::from(file);
                let ours = super::sha256_file(&file)?;
                ensure!(
                    ours == sha,
                    "the signer signed {} with SHA-256 {sha}, but the file holds {ours}; it changed while it was signed",
                    file.display()
                );
                eprintln!("[info] signed {} sha256 {sha}", file.display());
            }
        }
        for file in files {
            let sig = PathBuf::from(format!("{}.sig", file.display()));
            ensure!(sig.is_file(), "the signer wrote no {}", sig.display());
        }
        public.context("the signer printed no `key` line")
    }

    /// The decrypted publish token, read from the signer's stdout (never shown).
    pub fn token(&self, file: &Path) -> Result<String> {
        decrypt_token(&self.signer, file)
    }
}

fn decrypt_token(signer: &Path, file: &Path) -> Result<String> {
    eprintln!("[info] opening the publish token {}; the signer asks for its passphrase", file.display());
    let output = Command::new(signer)
        .arg("token")
        .arg(file)
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit())
        .stdout(Stdio::piped())
        .output()
        .with_context(|| format!("running {}", signer.display()))?;
    ensure!(output.status.success(), "the signer could not open {} ({})", file.display(), output.status);
    let token = String::from_utf8(output.stdout).context("the token is not text")?.trim().to_owned();
    ensure!(!token.is_empty(), "{} holds no token", file.display());
    Ok(token)
}

/// The publish token's file: `--token`, `LEVITATE_RELEASE_TOKEN`, else
/// `~/.config/levitate/release-keys/gh-token.age` when it exists.
pub fn token_file(options: &Options) -> Result<Option<PathBuf>> {
    if let Some(file) = super::option(options, "--token") {
        return Ok(Some(PathBuf::from(file)));
    }
    if let Some(file) = std::env::var_os(TOKEN_ENV).filter(|v| !v.is_empty()) {
        return Ok(Some(PathBuf::from(file)));
    }
    let default = config_dir()?.join("release-keys").join(TOKEN_FILE);
    Ok(default.is_file().then_some(default))
}

/// Make the publish token the GitHub credential of every `gh` and `git` call of this run
/// (`GH_TOKEN`, D11). Without a token file the everyday `gh` login is used, and the run says so.
pub fn use_publish_token(options: &Options, signer: Option<&Signing>) -> Result<()> {
    if let Some(dir) = super::remote::trial() {
        eprintln!("[info] everything goes to {}, nothing to GitHub", dir.display());
        return Ok(());
    }
    match token_file(options)? {
        Some(file) => {
            let token = match signer {
                Some(signing) => signing.token(&file)?,
                None => {
                    let path = PathBuf::from(super::option(options, "--signer").unwrap_or(DEFAULT_SIGNER));
                    decrypt_token(&path, &file)?
                }
            };
            super::remote::set_token(token);
            eprintln!("[info] GitHub writes use the publish token {}", file.display());
        }
        None => eprintln!(
            "[info] no publish token (--token, {TOKEN_ENV} or ~/.config/levitate/release-keys/{TOKEN_FILE}); \
             GitHub writes use the everyday gh login. docs/release-keys.md says how to make a token for \
             LevitateOS/releases alone"
        ),
    }
    Ok(())
}

/// A key file not named `*.age` may hold the seed in clear text (xtask never opens a key
/// file to look).
fn plain_key(path: &Path) -> bool {
    path.extension().is_none_or(|x| x != "age")
}

/// The key file: `--key`, `LEVITATE_RELEASE_KEY`, else the one `*.age` in
/// `~/.config/levitate/release-keys/`, else today's plain `~/.config/levitate/release.key`
/// (which the signer opens only with `--allow-plain-key`).
pub fn key_path(options: &Options) -> Result<PathBuf> {
    if let Some(key) = super::option(options, "--key") {
        return Ok(PathBuf::from(key));
    }
    ensure!(super::remote::trial().is_none(), "with RELEASE_TRY_DIR, --key names the key: one made for the trial");
    if let Some(key) = std::env::var_os(KEY_ENV).filter(|v| !v.is_empty()) {
        return Ok(PathBuf::from(key));
    }
    let config = config_dir()?;
    let dir = config.join("release-keys");
    let mut found: Vec<PathBuf> = fs::read_dir(&dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.extension().is_some_and(|x| x == "age")
                        && p.file_name().is_some_and(|n| n != TOKEN_FILE)
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    match found.len() {
        1 => return Ok(found.remove(0)),
        0 => {}
        _ => bail!(
            "{} holds several keys ({}); name one with --key FILE or {KEY_ENV}",
            dir.display(),
            found.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
        ),
    }
    let plain = config.join("release.key");
    if plain.is_file() {
        eprintln!(
            "[info] using {} (no encrypted key in {}); the signer opens a plain key only with --allow-plain-key",
            plain.display(),
            dir.display()
        );
        return Ok(plain);
    }
    bail!(
        "no signing key: pass --key FILE, set {KEY_ENV}, or put one encrypted key into {} (docs/release-keys.md)",
        dir.display()
    )
}
