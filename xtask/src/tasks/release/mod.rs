//! Signing and publishing system releases, and keeping their channels fresh and trusted.
//!
//! Design: docs/release-engineering.md (sections 2 to 4 and 10), docs/release-keys.md and
//! docs/production-readiness-designs/02-release-key-and-channel-trust.md. The build writes an
//! unsigned `release.json` (with its `source` block) next to the ISO; `publish` fills the
//! download facts and the trusted `keys`, checks the source, the serial and the signature,
//! uploads the files to a GitHub release `<os>-<serial>` in `LevitateOS/releases` (resumable:
//! an asset whose SHA-256 digest matches is skipped), moves the channel pointer
//! (`channels/<os>/stable.json`, the manifest plus a `channel` object with its expiry) and
//! reads it back. xtask never reads a private key: the installed `levitate-release-key` signs
//! (`signer`). `refresh` re-signs the channels before they expire, `status` shows them,
//! `resign` adds a signature line to a published release, `revoke` publishes the root-signed
//! list of withdrawn keys. `site` records a prepared release in the website's data file.
//! `sources` mirrors a release's source into `LevitateOS/sources` (also the first upload step of
//! `publish`), `sources-check` HEAD-checks a published release's source list, `withdraw` deletes
//! an old release's ISO and boot part once the channel names a newer one.

mod keys;
mod publish;
mod remote;
mod resign;
mod revoke;
mod signer;
mod sources;
mod status;
mod time;
mod withdraw;

use anyhow::{Context, Result, bail, ensure};
use serde_json::{Value, json};
use sha2::{Digest, Sha256, Sha512};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use remote::REPO;

/// The published channel of an OS; the gate reads its `verification` block to decide a
/// release's kind.
pub(crate) use publish::current_channel;

/// GitHub release assets stop at 2 GiB: nothing larger is uploaded.
const MAX_ASSET_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// The source list next to the ISO (`distro_builder`'s `source_offer`), and the manifest field of it.
const SOURCES: &str = "SOURCES.txt";
/// The website's data file of the released ISOs (`docs/website/src/data/releases.json`).
const SITE_DATA: &str = "docs/website/src/data/releases.json";
/// The archives the build writes next to the ISO, and the manifest field of each.
const ARCHIVES: [(&str, &str); 3] = [
    ("base", "base.tar.zst"),
    ("boot", "boot.tar.zst"),
    ("recipes", "recipes.tar.zst"),
];
/// How long a signed channel counts as fresh (D4): issued + 45 days.
const CHANNEL_LIFETIME_DAYS: i64 = 45;
/// `status` fails when fewer days are left.
const STATUS_MIN_DAYS: i64 = 10;
/// `--signatures` refuses a `--prepare` folder whose `issued` is older than this.
const PREPARED_MAX_AGE_DAYS: i64 = 7;
const OSES: [&str; 2] = ["levitateos", "acornos"];

pub const USAGE: &str = "usage:
  cargo xtask release publish DISTRO [--dir DIR] [--allow-unverified REASON] [SIGNING] [--token FILE] [--dry-run]
        [--allow-dirty] [--allow-unpushed] [--allow-serial-gap] [--skip-mirror-check] [--break-trust-of N]...
        [--allow-test-hooks] [--prepare DIR | --signatures DIR]
  cargo xtask release refresh OS|all [SIGNING] [--token FILE] [--prepare DIR | --signatures DIR]
  cargo xtask release status [OS|all]
  cargo xtask release resign TAG [SIGNING] [--token FILE] [--replace NAME [--bridge]]
        [--prepare DIR | --signatures DIR]
  cargo xtask release revoke --add NAME [--reason TEXT] [--public KEY] [--leave-unsigned TAG]...
  cargo xtask release revoke --publish FILE [--token FILE] [--allow-unreached TAG]...
  cargo xtask release site DISTRO [--iso-url URL] [--dir DIR]
  cargo xtask release sources DISTRO [--dir DIR] [--token FILE] [--signer PATH]
  cargo xtask release sources DISTRO --plan
  cargo xtask release sources --add FILE
  cargo xtask release sources DISTRO --backfill SERIAL [--commit COMMIT] [--token FILE] [--signer PATH]
  cargo xtask release sources-check OS SERIAL
  cargo xtask release withdraw OS SERIAL --assets iso,boot [--keep-assets REASON] [--token FILE] [--dry-run]

SIGNING is [--key FILE] [--signer PATH] [--allow-plain-key]. Signing runs the installed signer
/usr/local/bin/levitate-release-key (root-owned, built from a reviewed commit; --signer PATH
names another), which asks for the passphrase on the terminal. The key file is --key, else
LEVITATE_RELEASE_KEY, else the one *.age in ~/.config/levitate/release-keys/, else the plain
~/.config/levitate/release.key, which the signer opens only with --allow-plain-key. GitHub
writes use the publish token --token FILE (else LEVITATE_RELEASE_TOKEN, else
~/.config/levitate/release-keys/gh-token.age), decrypted by the signer, as GH_TOKEN.

publish reads the unsigned release.json and base.tar.zst, boot.tar.zst, recipes.tar.zst, every
parts-<category>.tar.zst the manifest's `parts` names, SOURCES.txt and the .iso next to it (--dir,
default: the release folder of the newest clean release-level gate report that passed it). Steps,
each printed [ok] or [fail]: gate (cargo xtask gate check: a release-level report of `cargo xtask
gate run` built this ISO (same sha256), from a clean tree, with every cell of the distro passed,
and the hardware records its kind needs are in testing/verification/hardware/; it writes
`verification` {gate, kind, report, commit} into the signed manifest; --allow-unverified REASON
publishes without them and writes {gate: overridden, reason, report: null}; with --prepare and
--signatures give the same --allow-unverified REASON and the same --dir to both runs, since the
signed bytes include the block and, without --dir, the override publishes the newest folder of
this checkout), manifest (url, sha256, size, and `keys`: the public keys the base
trusts), test hooks (the live initramfs, the live overlay and the ISO's live UKIs carry no test
hook and no video=; --allow-test-hooks publishes anyway and records `test_hooks: true` in the
signed manifest), provenance (`source` committed, pushed and clean; --allow-dirty, --allow-unpushed), mirror
(every file the tree pins is in the LevitateOS mirror; --skip-mirror-check), serial
(exactly the channel's serial + 1; --allow-serial-gap allows more), sign (release.json and the
channel copy stable.json with `channel` {issued, expires = issued + 45 days}, one signer run),
verify (both signatures with a key of this release's `keys` and with a key systems on the current
release trust, none withdrawn), trust path (both signatures verify with the keys the bases of
serial 1 and of the current channel serial carry, one signature line for serial 1; --break-trust-of
N, repeatable, accepts that serial N's systems lose the update path), token, sources upload (as
`release sources`: upload what the buckets lack, push index.tsv, HEAD-check every mirror URL), upload
(an asset is skipped only when GitHub's SHA-256 digest matches; a release the channel already shows
is never changed), check assets, sources check (every mirror URL of SOURCES.txt answers 200 with its
size, again), channel (commit and push channels/<os>/stable.json + .sig), read back (from the raw URL, as recupdate reads it), tag
(the superproject commit `source` names, as <os>-<serial>, pushed).
--dry-run runs the steps up to trust path and sends nothing. --prepare DIR runs the steps up to serial
and writes the bytes to sign into DIR (with SHA256SUMS) for an offline signer; --signatures DIR
takes the .sig files made there, checks the bytes, and goes on at verify. On --dry-run and --prepare
the sources step only reads (bucket listings and the store); nothing is uploaded.
The sources gate refuses while sources.json is missing or incomplete, licences_complete is false,
or a mirror URL fails: `SOURCES.txt names 3 sources that are not mirrored: ... Run cargo xtask
release sources acorn, or pass --promote-without-sources \"<reason>\"`. With --promote-without-sources
REASON every refusal becomes a warning, and the reason goes into the signed manifest as
\"source_gap\": REASON and into the GitHub release notes. Give the same flag to --prepare and to
--signatures: the signed bytes include it.
refresh re-signs the channel of an OS (or both, one passphrase) with new issued and expires dates,
everything else unchanged, then pushes and reads it back. status prints each channel's serial,
signer, issued, expires and days left (exit 1 below 10 days), and the bridge URL for 1.0 systems
once a cut-off is set in distro/keys/release/README.md.
resign adds one signature line to a published release's release.json.sig (the bytes of release.json
never change); --replace NAME drops the lines of key NAME instead of keeping them, and --bridge
then also uploads bridge.json + bridge.json.sig signed by NAME alone, for systems that trust only
that key.
revoke --add writes the next unsigned revoked.json into the current folder and prints the offline
signing command; it refuses while a release on offer has no signature by another key
(--leave-unsigned TAG for a release whose base trusts only NAME). revoke --publish verifies FILE.sig
with a committed root key, refuses while a release on offer names no root key in its `keys` that
verifies the list (--allow-unreached TAG), pushes channels/revoked.json (+ .sig), copies both
into distro/keys/release/ for the next base, and reads them back.
site merges this release into the website's docs/website/src/data/releases.json (created when
absent): version, serial, date and notes from release.json, the ISO's SHA-512 and size, and each
part's name and size, from the same folder as publish. The ISO's download address is --iso-url,
default the asset of the GitHub release <os>-<serial> in LevitateOS/releases.
sources mirrors a built release's source (sources.json of the run folder, --dir as publish): every
mirror URL SOURCES.txt names must be an asset of LevitateOS/sources. An asset its bucket lacks is
uploaded there from .artifacts/store/sha256 (even when the same bytes sit in another bucket; the
bucket release is created when absent; a file over 2 GiB goes up as <asset>.part-NN of 2000000000
bytes; an asset of the same name, size and GitHub SHA-256 digest counts as uploaded, so a second
run resumes; an asset index.tsv lists is never replaced: a different or digest-less one there stops
the run with the way forward; an unlisted leftover is replaced), one index.tsv line per
new copy is committed and pushed to LevitateOS/sources, then every mirror URL is HEAD-checked for
200 and its size. It refuses a sources.json that says complete: false. --plan runs the builder's
`sources plan`: every entry, what the store has, and the bytes a collection would fetch. --add FILE
copies FILE into the store under its SHA-256 and prints it (the by-hand route of a build that could
not fetch a source). --backfill SERIAL mirrors an old release whose SOURCES.txt has no mirror
column: it downloads that release's SOURCES.txt and base.tar.zst (checked against its signed
release.json, into .artifacts/releases-cache), makes a detached git worktree of the release's source
commit (source.commit of its release.json; a release.json without one, as 1.0's, needs --commit
COMMIT) under .artifacts/sources/<distro>/backfill-SERIAL-tree with its submodules at that commit's
pins, runs the builder's `sources backfill` on it, uploads to
bucket-<os>-SERIAL, adds SOURCES-MIRROR.txt as an unsigned asset of the GitHub release <os>-SERIAL
and one line to its notes. It also writes the third-party notice of that release's tools and Ginux
(THIRD-PARTY-LICENSES.txt, from the same worktree, which is removed at the end; crate graphs by cargo metadata --offline, so that tree's crates must be in cargo's
cache, and its pinned Rust's rust-src must be installed) and adds it as a second unsigned asset with
one more line in the notes. release.json, its .sig and SOURCES.txt are not touched. sources and
--backfill write to GitHub with the publish token (--token as above; it must be allowed to write
LevitateOS/sources as well as LevitateOS/releases).
sources-check HEAD-checks every mirror URL of a published release's SOURCES.txt (and its
SOURCES-MIRROR.txt; an old 6-column SOURCES.txt counts only through SOURCES-MIRROR.txt) for 200 and
the size index.tsv gives. Reads only; no token.
withdraw deletes the ISO and boot.tar.zst (as its release.json, verified with the committed keys,
names them) from the GitHub release <os>-SERIAL once channels/<os>/stable.json (its signature
verified) names a newer serial, and puts a pointer to the newest
release at the top of its notes; release.json, its .sig, the source lists, base, recipes and the
parts stay. --keep-assets REASON deletes nothing and writes the reason at the top of the notes
instead; either way an earlier withdrawn or kept line is replaced. --dry-run prints the assets it
would delete (checking they exist) and the line. Writes use the publish token.";

pub fn run(args: &[String]) -> Result<()> {
    match args.first().map(String::as_str) {
        Some("publish") => publish::run(&args[1..]),
        Some("refresh") => status::refresh(&args[1..]),
        Some("status") => status::status(&args[1..]),
        Some("resign") => resign::run(&args[1..]),
        Some("revoke") => revoke::run(&args[1..]),
        Some("site") => site(&args[1..]),
        Some("sources") => sources::run(&args[1..]),
        Some("sources-check") => sources::check(&args[1..]),
        Some("withdraw") => withdraw::run(&args[1..]),
        _ => bail!("{USAGE}"),
    }
}

/// Positionals and `--name value` options; a flag is an option with an empty value.
type Options = Vec<(String, String)>;

fn parse(args: &[String], valued: &[&str], flags: &[&str]) -> Result<(Vec<String>, Options)> {
    let mut positional = Vec::new();
    let mut options = Vec::new();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        if valued.contains(&arg.as_str()) {
            let value = it
                .next()
                .with_context(|| format!("{arg} needs a value\n\n{USAGE}"))?;
            options.push((arg.clone(), value.clone()));
        } else if flags.contains(&arg.as_str()) {
            options.push((arg.clone(), String::new()));
        } else if arg.starts_with("--") {
            bail!("unknown option {arg}\n\n{USAGE}");
        } else {
            positional.push(arg.clone());
        }
    }
    Ok((positional, options))
}

fn option<'a>(options: &'a [(String, String)], name: &str) -> Option<&'a str> {
    options
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, v)| v.as_str())
}

fn options_all<'a>(options: &'a [(String, String)], name: &str) -> Vec<&'a str> {
    options.iter().filter(|(n, _)| n == name).map(|(_, v)| v.as_str()).collect()
}

fn flag(options: &[(String, String)], name: &str) -> bool {
    options.iter().any(|(n, _)| n == name)
}

/// The options every signing command takes.
const SIGNING_VALUED: [&str; 3] = ["--key", "--signer", "--token"];
const SIGNING_FLAGS: [&str; 1] = ["--allow-plain-key"];

/// Run the named steps of a command, printing `[ok] name` or `[fail] name: reason` (and
/// exiting 1 at the first failure).
fn step<T>(name: &str, result: Result<T>) -> T {
    match result {
        Ok(value) => {
            eprintln!("[ok] {name}");
            value
        }
        Err(error) => {
            let text = format!("{error:#}");
            let first = text.lines().next().unwrap_or("failed").to_owned();
            for line in text.lines().skip(1) {
                eprintln!("{line}");
            }
            eprintln!("[fail] {name}: {first}");
            std::process::exit(1);
        }
    }
}

/// The manifest bytes as published: pretty JSON and a newline.
fn manifest_bytes(manifest: &Value) -> Result<Vec<u8>> {
    let mut text = serde_json::to_string_pretty(manifest)?;
    text.push('\n');
    Ok(text.into_bytes())
}

/// The channel copy of a manifest: the manifest plus its `channel` object.
fn channel_copy(manifest: &Value, channel: &Value) -> Result<Value> {
    let mut copy = manifest.clone();
    copy.as_object_mut()
        .context("the manifest is not a JSON object")?
        .insert("channel".into(), channel.clone());
    Ok(copy)
}

/// A new `channel` object: issued now, expiring after the channel lifetime.
fn new_channel_object() -> Value {
    let now = time::now();
    json!({
        "name": "stable",
        "issued": time::format(now),
        "expires": time::format(now + CHANNEL_LIFETIME_DAYS * time::DAY),
    })
}

/// `SHA256SUMS` of files in `dir` (the offline-signing folder).
fn write_sums(dir: &Path, names: &[&str]) -> Result<()> {
    let mut text = String::new();
    for name in names {
        text.push_str(&format!("{}  {name}\n", sha256_file(&dir.join(name))?));
    }
    fs::write(dir.join("SHA256SUMS"), text)?;
    Ok(())
}

/// Check `dir/SHA256SUMS` against the files it names.
fn check_sums(dir: &Path) -> Result<()> {
    let path = dir.join("SHA256SUMS");
    let text = fs::read_to_string(&path).with_context(|| format!("reading {} (made by --prepare)", path.display()))?;
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (sha, name) = line.split_once("  ").with_context(|| format!("{}: bad line {line:?}", path.display()))?;
        let got = sha256_file(&dir.join(name))?;
        ensure!(
            got == sha,
            "{} changed since --prepare (SHA-256 {got}, SHA256SUMS says {sha}); prepare again",
            dir.join(name).display()
        );
    }
    Ok(())
}

/// Write `bytes` to `dir/name` and return the path.
fn write_file(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let path = dir.join(name);
    fs::write(&path, bytes).with_context(|| format!("writing {}", path.display()))?;
    Ok(path)
}

fn sig_path(file: &Path) -> PathBuf {
    PathBuf::from(format!("{}.sig", file.display()))
}

/// A release being published: its folder, OS and tag (`<os>-<serial>`).
struct Ctx {
    dir: PathBuf,
    os: String,
    tag: String,
}

// ---------------------------------------------------------------- site

fn sha512_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha512::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Merge this release's entry into the website's `releases.json` (`levitateos` and `acornos`,
/// each null until released), keeping everything else in the file.
fn site(args: &[String]) -> Result<()> {
    let (positional, options) = parse(args, &["--iso-url", "--dir"], &[])?;
    ensure!(positional.len() == 1, "{USAGE}");
    let distro = &positional[0];
    let root = crate::util::repo::repo_root()?;
    let dir = match option(&options, "--dir") {
        Some(d) => PathBuf::from(d),
        None => newest_release_dir(&root, distro)?,
    };
    let path = dir.join("release.json");
    let manifest: Value = serde_json::from_str(
        &fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("{} is not JSON", path.display()))?;
    let os = manifest["os"].as_str().context("release.json has no os")?;
    ensure!(
        matches!(os, "levitateos" | "acornos"),
        "release.json names the system {os:?}; the website lists levitateos and acornos"
    );
    let serial = manifest["serial"].as_u64().context("release.json has no serial")?;
    let field = |name: &str| -> Result<String> {
        manifest[name]
            .as_str()
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .with_context(|| format!("release.json has no {name}"))
    };
    let mut iso = None;
    for entry in fs::read_dir(&dir)?.flatten() {
        if entry.path().extension().is_some_and(|e| e == "iso") {
            ensure!(iso.is_none(), "more than one .iso in {}", dir.display());
            iso = Some(entry.path());
        }
    }
    let iso = iso.with_context(|| format!("no .iso in {}", dir.display()))?;
    let iso_name = iso.file_name().unwrap().to_string_lossy().into_owned();
    let iso_url = match option(&options, "--iso-url") {
        Some(url) => url.to_owned(),
        None => format!("https://github.com/{REPO}/releases/download/{os}-{serial}/{iso_name}"),
    };
    ensure!(iso_url.starts_with("https://"), "--iso-url must be an https:// address, got {iso_url}");
    eprintln!("[info] hashing {iso_name}");
    let mut parts = Vec::new();
    for part in manifest["parts"].as_array().context("release.json has no `parts` list; build the release again")? {
        let name = part["name"].as_str().context("a part has no name")?;
        let file = dir.join(format!("{name}.tar.zst"));
        let size = fs::metadata(&file).with_context(|| format!("reading {}", file.display()))?.len();
        parts.push(json!({ "name": name, "size": size }));
    }
    let entry = json!({
        "version": field("version")?,
        "serial": serial,
        "date": field("date")?,
        "iso": { "url": iso_url, "sha512": sha512_file(&iso)?, "size": fs::metadata(&iso)?.len() },
        "notes": field("notes")?,
        "parts": parts,
    });

    let data = root.join(SITE_DATA);
    let mut all: Value = match fs::read_to_string(&data) {
        Ok(text) => serde_json::from_str(&text).with_context(|| format!("{} is not JSON", data.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error).with_context(|| format!("reading {}", data.display())),
    };
    let object = all.as_object_mut().with_context(|| format!("{} is not a JSON object", data.display()))?;
    for key in ["levitateos", "acornos"] {
        object.entry(key).or_insert(Value::Null);
    }
    object.insert(os.to_owned(), entry);
    if let Some(folder) = data.parent() {
        fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    }
    let mut text = serde_json::to_string_pretty(&all)?;
    text.push('\n');
    fs::write(&data, text).with_context(|| format!("writing {}", data.display()))?;
    println!("recorded {os} {} (serial {serial}) in {}", field("version")?, data.display());
    Ok(())
}

/// The newest folder under `.artifacts/out/<distro>/releases/release/` holding a release.json.
pub(crate) fn newest_release_dir(root: &Path, distro: &str) -> Result<PathBuf> {
    let base = root
        .join(".artifacts/out")
        .join(distro)
        .join("releases/release");
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in fs::read_dir(&base)
        .with_context(|| format!("reading {}", base.display()))?
        .flatten()
    {
        let manifest = entry.path().join("release.json");
        if let Ok(modified) = fs::metadata(&manifest).and_then(|m| m.modified())
            && best.as_ref().is_none_or(|(t, _)| modified > *t)
        {
            best = Some((modified, entry.path()));
        }
    }
    best.map(|(_, p)| p).with_context(|| {
        format!(
            "no release.json under {}; the release build writes it next to the ISO (or pass --dir)",
            base.display()
        )
    })
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Read the unsigned manifest and fill url, sha256 and size for base, boot, recipes, iso, sources and every part.
/// Returns the context, the filled manifest and the data files to upload.
fn fill_manifest(dir: &Path) -> Result<(Ctx, Value, Vec<PathBuf>)> {
    let path = dir.join("release.json");
    let mut manifest: Value = serde_json::from_str(
        &fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?,
    )
    .with_context(|| format!("{} is not JSON", path.display()))?;
    ensure!(
        manifest["schema"] == 1,
        "{} must have \"schema\": 1",
        path.display()
    );
    let os = manifest["os"]
        .as_str()
        .context("release.json has no os")?
        .to_owned();
    ensure!(
        manifest["version"].as_str().is_some_and(|v| !v.is_empty()),
        "release.json has no version"
    );
    let serial = manifest["serial"]
        .as_u64()
        .context("release.json has no serial")?;
    let tag = format!("{os}-{serial}");

    let mut iso = None;
    for entry in fs::read_dir(dir)?.flatten() {
        if entry.path().extension().is_some_and(|e| e == "iso") {
            ensure!(iso.is_none(), "more than one .iso in {}", dir.display());
            iso = Some(entry.path());
        }
    }
    let iso = iso.with_context(|| format!("no .iso in {}", dir.display()))?;
    let mut members: Vec<(String, Option<usize>, PathBuf)> = ARCHIVES
        .iter()
        .map(|(field, name)| (field.to_string(), None, dir.join(name)))
        .collect();
    members.push(("iso".into(), None, iso));
    // The source list (the written offer and every source package, written by the release build)
    // is an asset of the release when the build wrote it; a manifest of a build without one has no
    // `sources` entry.
    let sources = dir.join(SOURCES);
    if sources.is_file() {
        members.push(("sources".into(), None, sources));
    } else if let Some(object) = manifest.as_object_mut() {
        object.remove("sources");
    }
    // The category parts: exactly the files the manifest names.
    let parts = manifest["parts"].as_array().with_context(|| {
        format!(
            "{} has no `parts` list: it was written before category parts; build the release again",
            path.display()
        )
    })?;
    let mut part_files = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let name = part["name"]
            .as_str()
            .filter(|n| n.starts_with("parts-") && !n.contains(['/', '.']))
            .with_context(|| format!("release.json: parts[{index}] has no name of the form parts-<category>"))?;
        ensure!(
            part["category"].as_str().is_some_and(|c| !c.is_empty() && name == format!("parts-{c}")),
            "release.json: parts[{index}] {name} does not match its category"
        );
        let file = dir.join(format!("{name}.tar.zst"));
        ensure!(
            file.is_file(),
            "{} is missing; the release build writes one parts-<category>.tar.zst per category next to release.json",
            file.display()
        );
        part_files.push(file.clone());
        members.push(("parts".into(), Some(index), file));
    }
    for entry in fs::read_dir(dir)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("parts-") && name.ends_with(".tar.zst") && !part_files.contains(&entry.path()) {
            bail!(
                "{} is in {} but release.json lists no such part; remove it, or build the release again",
                name,
                dir.display()
            );
        }
    }
    // Nothing over the asset limit goes anywhere: checked before hashing or uploading a byte.
    for (_, _, file) in &members {
        let size = fs::metadata(file).with_context(|| format!("reading {}", file.display()))?.len();
        ensure!(
            size <= MAX_ASSET_BYTES,
            "{} is {:.2} GiB; a GitHub release asset may have at most 2 GiB. Split its category in \
             [[desktop.categories]] of the variant's distro.toml (parts) or remove what grew the file, \
             and build the release again",
            file.display(),
            size as f64 / 1073741824.0
        );
    }

    let mut files = Vec::new();
    for (field, index, file) in members {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        ensure!(
            file.is_file(),
            "{} is missing; the release build must write it next to release.json",
            file.display()
        );
        eprintln!("[info] hashing {name}");
        let entry = match index {
            Some(index) => &mut manifest["parts"][index],
            None => manifest
                .as_object_mut()
                .unwrap()
                .entry(field.clone())
                .or_insert_with(|| json!({})),
        };
        ensure!(
            entry.is_object() || entry.is_null(),
            "release.json: {field} is not an object"
        );
        let object = entry
            .as_object_mut()
            .context("release.json field is not an object")?;
        object.insert(
            "url".into(),
            json!(format!(
                "https://github.com/{REPO}/releases/download/{tag}/{name}"
            )),
        );
        object.insert("sha256".into(), json!(sha256_file(&file)?));
        object.insert("size".into(), json!(fs::metadata(&file)?.len()));
        files.push(file);
    }
    ensure!(
        manifest["recipes"]["revision"]
            .as_str()
            .is_some_and(|r| !r.is_empty()),
        "release.json: recipes.revision is empty"
    );
    Ok((
        Ctx {
            dir: dir.to_owned(),
            os,
            tag,
        },
        manifest,
        files,
    ))
}

