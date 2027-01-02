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
//! (`signer`). `programs` is the signed list of program updates beside the channel, which
//! `app-update` adds to and every other command knows. `refresh` re-signs the channels before they expire, `status` shows them,
//! `resign` adds a signature line to a published release, `revoke` publishes the root-signed
//! list of withdrawn keys. `site` records a prepared release in the website's data file and the
//! runs that proved it in its notes file.
//! `sources` mirrors a release's source into `LevitateOS/sources` (also the first upload step of
//! `publish`), `sources-check` HEAD-checks a published release's source list, `withdraw` deletes
//! an old release's ISO and boot part once the channel names a newer one.

pub mod app_update;
mod keys;
mod own_update;
mod programs;
mod publish;
mod remote;
mod resign;
mod revoke;
mod signer;
mod sources;
mod status;
mod time;
mod version;
mod withdraw;

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256, Sha512};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use remote::REPO;

/// The published channel of an OS; the gate reads its `verification` block to decide a
/// release's kind.
pub(crate) use publish::current_channel;
pub(crate) use version::check as check_version;

/// GitHub release assets stop at 2 GiB: nothing larger is uploaded.
const MAX_ASSET_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// The source list next to the ISO (`distro_builder`'s `source_offer`), and the manifest field of it.
const SOURCES: &str = "SOURCES.txt";
/// The website's data file of the released ISOs (`docs/website/src/data/releases.json`).
const SITE_DATA: &str = "docs/website/src/data/releases.json";
/// The website's release notes, one `<os>-<version>.json` per release.
const SITE_NOTES: &str = "docs/website/src/releases";
/// The archives the build writes next to the ISO, and the manifest field of each.
const ARCHIVES: [(&str, &str); 3] = [
    ("base", "base.tar.zst"),
    ("boot", "boot.tar.zst"),
    ("recipes", "recipes.tar.zst"),
];
/// The AcornOCI image archive, when an AcornOS release carries one, and its manifest digest file.
const CONTAINER_TAR: &str = "acornoci.oci.tar";
const CONTAINER_DIGEST: &str = "acornoci.oci.tar.digest";
/// How long a signed channel counts as fresh (D4): issued + 45 days.
const CHANNEL_LIFETIME_DAYS: i64 = 45;
/// `status` fails when fewer days are left.
const STATUS_MIN_DAYS: i64 = 10;
/// `--signatures` refuses a `--prepare` folder whose `issued` is older than this.
const PREPARED_MAX_AGE_DAYS: i64 = 7;
const OSES: [&str; 4] = ["levitateos", "acornos", "emberos", "bloodloss"];

pub const USAGE: &str = "usage:
  cargo xtask release publish DISTRO [--dir DIR] [--allow-missing-hardware REASON] [SIGNING] [--token FILE] [--dry-run]
        [--allow-dirty] [--allow-unpushed] [--allow-serial-gap] [--skip-mirror-check] [--break-trust-of N]... [--resume]
        [--allow-older-apps] [--allow-test-hooks] [--notes-file FILE] [--no-security-contact-check REASON]
        [--prepare DIR | --signatures DIR]
  cargo xtask release publish DISTRO --notes-only [--serial N] [--dir DIR] [--notes-file FILE] [--token FILE]
        [--dry-run] [--no-security-contact-check REASON]
  cargo xtask release refresh OS|all [SIGNING] [--token FILE] [--prepare DIR | --signatures DIR]
  cargo xtask release app-update DISTRO firefox [--package URL] [--notes URL] [--recipe-from-tree]
        [SIGNING] [--token FILE] [--dry-run] [--prepare DIR | --signatures DIR]
  cargo xtask release app-update DISTRO recab|recagent|recboot|recguest|recipe|recmcp|recupdate|recab-gui|updater-gui|
        firewall|login-screen|rec-apps|recsecret|web-console [--from-serial N] [--ginux-tried-on N] [--notes URL]
        [SIGNING] [--token FILE] [--dry-run] [--prepare DIR | --signatures DIR]
  cargo xtask release status [OS|all]
  cargo xtask release check-version DISTRO
  cargo xtask release resign TAG|OS-programs [SIGNING] [--token FILE] [--replace NAME [--bridge]]
        [--prepare DIR | --signatures DIR]
  cargo xtask release revoke --add NAME [--reason TEXT] [--public KEY] [--leave-unsigned TAG]...
  cargo xtask release revoke --publish FILE [--token FILE] [--allow-unreached TAG]...
  cargo xtask release site DISTRO [--iso-url URL] [--dir DIR] [--tested-from FILE]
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
default: the release folder of the newest clean release-level gate report that passed it). The ISO
is uploaded as <os>-<version>-x86_64.iso (levitateos-1.2-x86_64.iso), through a hard link in the
folder's published/ subfolder; the signed manifest's iso.url names that asset. Steps,
each printed [ok] or [fail]: gate (cargo xtask gate check: a release-level report of `cargo xtask
gate run` built this ISO, or reused it because only test code changed since (same sha256), from a
clean tree, with every cell of the distro passed, and the hardware records its kind needs are in
testing/verification/hardware/; it writes `verification` {gate, kind, report, commit}, and
tested_commit when that differs, into the signed manifest; --allow-missing-hardware REASON
waives only absent hardware records (the gate report must still pass, and an invalid hardware
record still refuses) and writes a hardware block with records missing, reason and machines beside the
gate block; with --prepare and --signatures give the same --allow-missing-hardware REASON and
the same --dir to both runs, since the signed bytes include the block), manifest (url, sha256,
size, and `keys`: the public keys the base
trusts), test hooks (the live initramfs, the live overlay and the ISO's live UKIs carry no test
hook and no video=; --allow-test-hooks publishes anyway and records `test_hooks: true` in the
signed manifest), provenance (`source` committed, pushed and clean; --allow-dirty, --allow-unpushed), mirror
(every file the tree pins is in the LevitateOS mirror; --skip-mirror-check), tag free, serial
(exactly the channel's serial + 1; --allow-serial-gap allows more), programs (no program is older
than its signed update, for Firefox --allow-older-apps publishes anyway, and the archives its own
recipes name are in programs/ of the release folder), sign (release.json, the
channel copy stable.json with `channel` {issued, expires = issued + 45 days}, and programs.json, the
next list of program updates with everything it had, the first one empty; one signer run),
verify (the signatures with a key of this release's `keys` and with a key systems on the current
release trust, none withdrawn), trust path (both signatures verify with the keys the bases of
serial 1 and of the current channel serial carry, one signature line for serial 1; --break-trust-of
N, repeatable, accepts that serial N's systems lose the update path), program archives (uploaded to
LevitateOS/prebuilt and the mirror when they lack them, with the everyday gh login), token, sources upload (as
`release sources`: upload what the buckets lack, push index.tsv, HEAD-check every mirror URL), upload
(into a draft release; an asset is skipped only when GitHub's SHA-256 digest matches; a release the
channel already shows is never changed, and one already public needs --resume), check assets,
sources check (every mirror URL of SOURCES.txt answers 200 with its size, again), publish release
(the draft becomes public), channel (commit and push channels/<os>/stable.json and
channels/<os>/programs/index.json, each with its .sig, in one push), read back (from the raw URL, as recupdate reads it), tag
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
The GitHub release body is rendered from the notes file docs/website/src/releases/<os>-<version>.json
(--notes-file FILE names another, and its os and version must be this release's): `what`, `contents`
and `install`, the text of every limit id from docs/website/src/releases/limits.json, the tested
runs, the ISO's SHA-512 and the notes page. Uploading creates the draft release with that body and
replaces the body of one that exists, so a rerun refreshes it. The security gate refuses while
private vulnerability reporting is off on LevitateOS/LevitateOS (gh api -X PUT
repos/LevitateOS/LevitateOS/private-vulnerability-reporting turns it on) or
docs/website/public/.well-known/security.txt is missing, has no Contact line, or expires within 30
days; --no-security-contact-check REASON publishes anyway and writes the reason into the body.
--notes-only replaces only the body of an existing release (gh release edit): no build, no
signature, no upload. It takes the release from --serial (default: the channel's serial), always
reads that tag's release.json, and defaults the notes file to its version (--notes-file names
another, whose version must be the tag's), so one release's notes never replace another's. The
ISO's SHA-512 comes from the release folder --dir names, which must hold that tag's version, else
from the website's data file when that holds this version.
refresh re-signs the channel of an OS (or all, one passphrase) and its list of program updates with
new issued and expires dates, everything else unchanged but the list's number, which goes up, then
pushes both in one go and reads them back.
app-update puts a newer version of one program into the signed list of program updates,
channels/<os>/programs/index.json, with its recipe beside it: systems of the releases it is for then
offer it. The first list comes with a release. Steps for one of our own programs: current (as
refresh), list, program (this tree's version is above what systems have; its archive, made here or
the one LevitateOS/prebuilt has for this tree's source; its recipe, filled in; Recipe makes the
package of each release from --from-serial N on, default the newest, that of the update before and
the new one, and compares them), list to sign, sign, verify, archive (uploaded to LevitateOS/prebuilt
when it is one of ours that is not there yet, and to LevitateOS/mirror, with the everyday gh login),
token, publish (the recipe in one commit, the list that names that commit in the next, one push) and
read back. It is refused, with the case named, when it needs a system release: a file beside the
release keys, a new or removed service, a change under /etc, in what starts with the computer or in
the accounts, other distribution packages or libraries. So is a recipe that starts a program.
--ginux-tried-on N: Recipe brings another Ginux than the release has, and a recipe was run with it
on an installed system of release N, the one of --from-serial, with the compiler image of that
release. firewall (recfirewall), login-screen (reclogin), rec-apps (Recipe and Recdirstat),
recsecret and web-console (recweb) are groups: this tree's recipe of the group with that archive and the release's
distribution packages, for systems that have the group.
Firefox takes the recipe and the pins of the update before or else of the release
(--recipe-from-tree: this tree's firefox.rhai), and the newest build in the distribution's stable
repository or the one at --package URL (a signed build at Koji, or a file of the Alpine release).
Its own steps: release tree (the source the release names), package (newer than what systems have;
the distribution's signature), scripts (the ledger distro/package-scripts/), requirements (rpm or apk
itself, over the packages the release has for certain).
--notes URL is the advisory. --dry-run stops before the list and prints the entry and the recipe. A
bad update is replaced by a newer one; there is no way to take one back.
status prints each channel's serial, signer, issued, expires and days left, and the same of its list
of program updates with what is in it (exit 1 below 10 days for either, or when the two are not of
the same release), and the bridge URL for 1.0 systems once a cut-off is set in
distro/keys/release/README.md.
check-version checks one variant's os_version and release_serial against its published releases,
the same check build release and release publish run before building or uploading: os_version must
be MAJOR.MINOR.PATCH (three plain numbers), a version the system never published, and higher than
its last published version, comparing numbers (1.10.0 is higher than 1.9.0) and reading an old
two-part 1.4 as 1.4.0. Re-running or resuming the same serial is accepted when its tag already
carries the same version. The full rule is in docs/release-runbook.md, section 1.
RELEASE_TRY_DIR=DIR tries any of these on a local folder in place of GitHub: DIR/releases.git is the
releases repository, DIR/OWNER/REPO/TAG/ holds the assets of a release, DIR/keys the public keys, and
--key must name a key made for it.
resign adds one signature line to a published release's release.json.sig (the bytes of release.json
never change); --replace NAME drops the lines of key NAME instead of keeping them, and --bridge
then also uploads bridge.json + bridge.json.sig signed by NAME alone, for systems that trust only
that key. OS-programs in place of a tag adds the line to that OS's list of program updates.
revoke --add writes the next unsigned revoked.json into the current folder and prints the offline
signing command; it refuses while a release on offer or a list of program updates has no signature by another key
(--leave-unsigned TAG for a release whose base trusts only NAME). revoke --publish verifies FILE.sig
with a committed root key, refuses while a release on offer names no root key in its `keys` that
verifies the list (--allow-unreached TAG), pushes channels/revoked.json (+ .sig), copies both
into distro/keys/release/ for the next base, and reads them back.
site merges this release into the website's docs/website/src/data/releases.json (created when
absent): version, serial, date and notes from release.json, the ISO's SHA-512 and size, and each
part's name and size, from the same folder as publish. The ISO's download address is --iso-url,
default the asset of the GitHub release <os>-<serial> in LevitateOS/releases. It also writes the
release's `tested` and `tested_source` into docs/website/src/releases/<os>-<version>.json and
leaves the rest of that file alone: every successful scenario run of the distro whose `inputs`
lead back to this release's build run id, directly or through another successful run (never by
release_input), sorted by scenario, with tested_source \"runs\". The runs are read from this checkout's
.artifacts/out/<distro>, or, with --dir, from that release folder's own tree
(<checkout>/.artifacts/out/<distro>/scenarios), and a --dir outside such a tree is refused: run site
where the gate ran. --tested-from FILE copies a
hand-checked list of the same shape instead and sets tested_source \"hand-checked\". It refuses a
list with no runs: run the scenarios against this build (cargo xtask test all <distro>) or pass a
checked list.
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
        Some("app-update") => app_update::run(&args[1..]),
        Some(own_update::MAKE_ARCHIVE) => own_update::make_archive(&args[1..]),
        Some("status") => status::status(&args[1..]),
        Some("check-version") => version::run(&args[1..]),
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

/// The channel copy of a manifest: the manifest plus its `channel` object. The `app_updates` that
/// the channel of 1.3 has stay.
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
/// each null until released), and record the runs that proved it in its notes file, keeping
/// everything else in both files.
fn site(args: &[String]) -> Result<()> {
    let (positional, options) = parse(args, &["--iso-url", "--dir", "--tested-from"], &[])?;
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
        matches!(os, "levitateos" | "acornos" | "emberos" | "bloodloss"),
        "release.json names the system {os:?}; the systems are levitateos, acornos, emberos and bloodloss"
    );
    let variant = distro_contract::load(&root, distro)?;
    ensure!(
        os == variant.contract.identity.os_id.as_str(),
        "{}'s release.json is for {os}, but {distro} is {}; run site with the distro that built this release folder, \
         or pass --dir with that distro's release folder",
        path.display(),
        variant.contract.identity.os_id
    );
    // A `--dir` build may have been made in another worktree (the runbook builds in a clean
    // one), and the runs that tested it are recorded beside it, in that worktree's tree.
    let runs_out = match option(&options, "--dir") {
        Some(_) => runs_tree(&dir, distro)?,
        None => distro_contract::runs::distro_output_dir(&root, distro),
    };
    let serial = manifest["serial"].as_u64().context("release.json has no serial")?;
    let field = |name: &str| -> Result<String> {
        manifest[name]
            .as_str()
            .filter(|v| !v.is_empty())
            .map(str::to_owned)
            .with_context(|| format!("release.json has no {name}"))
    };
    let version = field("version")?;
    let iso = release_iso(&dir)?;
    let iso_name = published_iso_name(os, &version);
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
    let mut entry = json!({
        "version": version,
        "serial": serial,
        "date": field("date")?,
        "iso": { "url": iso_url, "sha512": sha512_file(&iso)?, "size": fs::metadata(&iso)?.len() },
        "notes": field("notes")?,
        "parts": parts,
    });
    // When the release folder also carries the AcornOCI image archive, its verified manifest
    // entry becomes the website's container release (the AcornOS release it is built with).
    if let Some(archive) = verify_container_archive(&dir)? {
        if let Some(existing) = manifest.get("container")
            && let Some(digest) = existing["digest"].as_str()
        {
            ensure!(
                digest == archive.digest,
                "{} names container digest {digest}, but the archive has {}",
                path.display(),
                archive.digest
            );
        }
        entry
            .as_object_mut()
            .context("release entry is not an object")?
            .insert(
                "container".into(),
                json!({
                    "url": format!("https://github.com/{REPO}/releases/download/{os}-{serial}/{CONTAINER_TAR}"),
                    "sha256": archive.sha256,
                    "size": archive.size,
                    "digest": archive.digest,
                }),
            );
    } else if manifest.get("container").is_some() {
        bail!(
            "{} names a container image, but {} is missing",
            path.display(),
            dir.join(CONTAINER_TAR).display()
        );
    }

    // The evidence: every successful scenario run whose inputs lead back to this build.
    let notes_path = root.join(SITE_NOTES).join(format!("{os}-{version}.json"));
    ensure!(
        notes_path.is_file(),
        "no release notes at {}; write them first (docs/release-runbook.md step 1), then run site again",
        notes_path.display()
    );
    let notes: Value = serde_json::from_str(
        &fs::read_to_string(&notes_path).with_context(|| format!("reading {}", notes_path.display()))?,
    )
    .with_context(|| format!("{} is not JSON", notes_path.display()))?;
    ensure!(notes.is_object(), "{} is not a JSON object", notes_path.display());
    ensure!(
        notes["os"] == json!(os),
        "{} is for {}, not {os}; the release notes must be this release's",
        notes_path.display(),
        notes["os"]
    );
    ensure!(
        notes["version"] == json!(version),
        "{} is for version {}, not {version}; the release notes must be this release's",
        notes_path.display(),
        notes["version"]
    );
    let (tested, tested_source) = match option(&options, "--tested-from") {
        Some(file) => (checked_testing(Path::new(file), distro)?, "hand-checked"),
        None => {
            let run = release_run_id(&dir);
            let tested = tested_from_runs(&runs_out, &run)?;
            ensure!(
                !tested.is_empty(),
                "no successful scenario run of {distro} leads back to the release build {run} ({}); the notes would \
                 claim no tests. Run the scenarios against this build (cargo xtask test all {distro}), or pass \
                 --tested-from FILE with a list you checked by hand",
                dir.display()
            );
            (tested, "runs")
        }
    };
    let tested_count = tested.len();

    let data = root.join(SITE_DATA);
    let mut all: Value = match fs::read_to_string(&data) {
        Ok(text) => serde_json::from_str(&text).with_context(|| format!("{} is not JSON", data.display()))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error).with_context(|| format!("reading {}", data.display())),
    };
    let object = all.as_object_mut().with_context(|| format!("{} is not a JSON object", data.display()))?;
    for key in ["levitateos", "acornos", "emberos", "bloodloss"] {
        object.entry(key).or_insert(Value::Null);
    }
    object.insert(os.to_owned(), entry);
    if let Some(folder) = data.parent() {
        fs::create_dir_all(folder).with_context(|| format!("creating {}", folder.display()))?;
    }
    let mut text = serde_json::to_string_pretty(&all)?;
    text.push('\n');
    fs::write(&data, text).with_context(|| format!("writing {}", data.display()))?;
    write_notes(&notes_path, &tested, tested_source)?;
    println!("recorded {os} {version} (serial {serial}) in {}", data.display());
    println!("recorded {tested_count} tested run(s) as \"{tested_source}\" in {}", notes_path.display());
    Ok(())
}

/// One recorded run of the notes file's `tested` list (`docs/website/src/releases/types.ts`).
#[derive(Serialize)]
struct TestedRow {
    scenario: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    flavour: Option<String>,
    run: String,
    finished: String,
}

impl TestedRow {
    /// The order `tested` is kept in.
    fn key(&self) -> (&str, Option<&str>, Option<&str>, &str) {
        (&self.scenario, self.mode.as_deref(), self.flavour.as_deref(), &self.run)
    }
}

/// The run id of the release build in a release folder: its own manifest's, or its folder name.
fn release_run_id(dir: &Path) -> String {
    match distro_contract::runs::read(dir) {
        Ok(manifest) => manifest.run_id,
        Err(_) => dir.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default(),
    }
}

/// The `.artifacts/out/<distro>` tree a `--dir` release folder was built in. A release folder is
/// `<checkout>/.artifacts/out/<distro>/releases/<product>/<run>`, and its scenario runs are the
/// sibling `scenarios/` runs of that tree; a build made in another worktree must be read from
/// that worktree's tree, not from this checkout's.
fn runs_tree(dir: &Path, distro: &str) -> Result<PathBuf> {
    let folder = dir.canonicalize().with_context(|| format!("reading {}", dir.display()))?;
    for ancestor in folder.ancestors() {
        if !ancestor.ends_with(".artifacts/out") {
            continue;
        }
        let tree = ancestor.join(distro);
        ensure!(
            folder.starts_with(&tree),
            "{} is under {} but not under .artifacts/out/{distro}; expected a release folder at \
             <checkout>/.artifacts/out/<distro>/releases/<product>/<run>",
            folder.display(),
            ancestor.display()
        );
        return Ok(tree);
    }
    bail!(
        "{} is not under a .artifacts/out/<distro> tree (expected \
         <checkout>/.artifacts/out/<distro>/releases/<product>/<run>), so no scenario runs can be read beside it. Run \
         site where the gate ran, in the checkout whose .artifacts holds the release build and its scenario runs, or \
         pass --dir with a release folder under that tree",
        folder.display()
    );
}

/// The successful scenario runs of a variant whose `inputs` lead back to the release build
/// `release_run`: directly, or through another successful run. Never by `release_input`, which a
/// hand-made run also sets. `out` is the variant's `.artifacts/out/<distro>` tree.
fn tested_from_runs(out: &Path, release_run: &str) -> Result<Vec<TestedRow>> {
    use distro_contract::runs::{RunKind, RunManifest, RunStatus};
    use std::collections::HashMap;

    // Every run of the variant, by id: the scenarios and the release products.
    let mut runs: HashMap<String, RunManifest> = HashMap::new();
    for group in ["scenarios", "releases"] {
        let Ok(targets) = fs::read_dir(out.join(group)) else {
            continue;
        };
        for target in targets.flatten() {
            let Ok(entries) = fs::read_dir(target.path()) else {
                continue;
            };
            for entry in entries.flatten() {
                if let Ok(manifest) = distro_contract::runs::read(&entry.path()) {
                    runs.insert(manifest.run_id.clone(), manifest);
                }
            }
        }
    }

    /// Whether `id` reaches the release build through the runs it names as inputs.
    fn reaches(id: &str, release_run: &str, runs: &HashMap<String, RunManifest>, memo: &mut HashMap<String, bool>) -> bool {
        if let Some(known) = memo.get(id) {
            return *known;
        }
        if id == release_run {
            memo.insert(id.to_owned(), true);
            return true;
        }
        let Some(manifest) = runs.get(id) else {
            memo.insert(id.to_owned(), false);
            return false;
        };
        // A cycle cannot reach the release; the provisional false ends it.
        memo.insert(id.to_owned(), false);
        let reached = manifest.status == RunStatus::Success
            && manifest
                .inputs
                .iter()
                .any(|input| reaches(&input.run_id, release_run, runs, memo));
        memo.insert(id.to_owned(), reached);
        reached
    }

    let mut memo = HashMap::new();
    let mut tested = Vec::new();
    for manifest in runs.values() {
        if manifest.target_kind != RunKind::Scenario
            || !reaches(&manifest.run_id, release_run, &runs, &mut memo)
        {
            continue;
        }
        tested.push(TestedRow {
            scenario: manifest.target_name.clone(),
            mode: manifest.install_mode.clone(),
            flavour: manifest.flavour.map(|flavour| flavour.to_string()),
            run: manifest.run_id.clone(),
            finished: manifest
                .finished_at_utc
                .clone()
                .unwrap_or_else(|| manifest.created_at_utc.clone()),
        });
    }
    tested.sort_by(|a, b| a.key().cmp(&b.key()));
    Ok(tested)
}

/// The rows of `--tested-from FILE`: a JSON list of the notes file's `tested` objects.
fn checked_testing(file: &Path, distro: &str) -> Result<Vec<TestedRow>> {
    let text = fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
    let list: Vec<Value> = serde_json::from_str(&text).with_context(|| {
        format!(
            "{} is not a JSON list of tested runs; use the \"tested\" list's shape (docs/website/src/releases/types.ts)",
            file.display()
        )
    })?;
    let mut tested = Vec::new();
    for (index, entry) in list.iter().enumerate() {
        ensure!(entry.is_object(), "{}: tested[{index}] is not an object", file.display());
        let required = |name: &str| -> Result<String> {
            entry[name]
                .as_str()
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .with_context(|| format!("{}: tested[{index}] has no {name}", file.display()))
        };
        let optional = |name: &str| -> Result<Option<String>> {
            match entry.get(name) {
                None | Some(Value::Null) => Ok(None),
                Some(value) => value
                    .as_str()
                    .filter(|text| !text.is_empty())
                    .map(|text| Some(text.to_owned()))
                    .with_context(|| format!("{}: tested[{index}].{name} is not a string", file.display())),
            }
        };
        tested.push(TestedRow {
            scenario: required("scenario")?,
            mode: optional("mode")?,
            flavour: optional("flavour")?,
            run: required("run")?,
            finished: required("finished")?,
        });
    }
    tested.sort_by(|a, b| a.key().cmp(&b.key()));
    ensure!(
        !tested.is_empty(),
        "{} lists no runs, so the notes would claim no tests. Copy the runs you checked by hand, or run the \
         scenarios against the build (cargo xtask test all {distro}) and record them with cargo xtask release site \
         {distro}",
        file.display()
    );
    Ok(tested)
}

/// Write a notes file: `tested` and `tested_source` replaced in place, every other byte kept.
fn write_notes(path: &Path, tested: &[TestedRow], tested_source: &str) -> Result<()> {
    let text = fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    let (members, object_start) = top_member_values(&text)?;
    let tested_text = notes_value_at_object_level(tested)?;
    let tested_source_text = serde_json::to_string(tested_source)?;
    let mut edits: Vec<(std::ops::Range<usize>, String)> = Vec::new();
    let mut have_tested = false;
    let mut have_source = false;
    for (key, range) in &members {
        match key.as_str() {
            "tested" => {
                have_tested = true;
                edits.push((range.clone(), tested_text.clone()));
            }
            "tested_source" => {
                have_source = true;
                edits.push((range.clone(), tested_source_text.clone()));
            }
            _ => {}
        }
    }
    // A notes file that has not recorded tests yet gets the missing keys after the last member.
    let mut additions = String::new();
    let mut first = true;
    if !have_tested {
        additions.push_str(&format!("\n\t\"tested\": {tested_text}"));
        first = false;
    }
    if !have_source {
        if !first {
            additions.push(',');
        }
        additions.push_str(&format!("\n\t\"tested_source\": {tested_source_text}"));
    }
    if !additions.is_empty() {
        // The comma belongs to what was added, never to a file that already had both keys.
        if !members.is_empty() {
            additions.insert(0, ',');
        }
        let insertion = members.last().map(|(_, range)| range.end).unwrap_or(object_start + 1);
        edits.push((insertion..insertion, additions));
    }
    let mut out = text;
    // Apply from the end so earlier byte ranges keep their positions.
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    for (range, replacement) in edits {
        out.replace_range(range, &replacement);
    }
    fs::write(path, out).with_context(|| format!("writing {}", path.display()))
}

/// A member of a notes file's root object: its key and the byte range of its value.
type Member = (String, std::ops::Range<usize>);

/// The keys and value ranges of a notes file's root object, and the position of its `{`.
fn top_member_values(text: &str) -> Result<(Vec<Member>, usize)> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    ensure!(bytes.get(i) == Some(&b'{'), "the notes file is not a JSON object");
    let object_start = i;
    i += 1;
    let mut members = Vec::new();
    loop {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        match bytes.get(i) {
            Some(b'}') => return Ok((members, object_start)),
            Some(b'"') => {}
            _ => bail!("the notes file is not a JSON object"),
        }
        let key_start = i;
        i += 1;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' => i += 2,
                b'"' => {
                    i += 1;
                    break;
                }
                _ => i += 1,
            }
        }
        let key: String = serde_json::from_str(&text[key_start..i.min(text.len())])
            .context("a notes key is not a JSON string")?;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        ensure!(bytes.get(i) == Some(&b':'), "the notes file is not a JSON object");
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let start = i;
        let end = scan_json_value(bytes, start)?;
        members.push((key, start..end));
        i = end;
    }
}

/// The end (exclusive) of the JSON value that starts at `start`.
fn scan_json_value(bytes: &[u8], start: usize) -> Result<usize> {
    let mut i = start;
    match bytes.get(i) {
        Some(b'"') => {
            i += 1;
            while i < bytes.len() {
                match bytes[i] {
                    b'\\' => i += 2,
                    b'"' => return Ok(i + 1),
                    _ => i += 1,
                }
            }
            bail!("a notes string does not end")
        }
        Some(b'{') | Some(b'[') => {
            let mut depth = 0usize;
            let mut in_string = false;
            let mut escaped = false;
            while i < bytes.len() {
                let byte = bytes[i];
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if byte == b'\\' {
                        escaped = true;
                    } else if byte == b'"' {
                        in_string = false;
                    }
                } else {
                    match byte {
                        b'"' => in_string = true,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                return Ok(i + 1);
                            }
                        }
                        _ => {}
                    }
                }
                i += 1;
            }
            bail!("a notes value does not end")
        }
        Some(_) => {
            while i < bytes.len() && bytes[i] != b',' && bytes[i] != b'}' {
                i += 1;
            }
            while i > start && bytes[i - 1].is_ascii_whitespace() {
                i -= 1;
            }
            Ok(i)
        }
        None => bail!("a notes value is missing"),
    }
}

/// Serialize a value as a top-level notes key's value: tabs, with the object level's extra indent.
fn notes_value_at_object_level<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    let mut bytes = Vec::new();
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"\t");
    let mut serializer = serde_json::Serializer::with_formatter(&mut bytes, formatter);
    value.serialize(&mut serializer)?;
    let text = String::from_utf8(bytes).context("a notes value is not UTF-8")?;
    Ok(text
        .lines()
        .enumerate()
        .map(|(index, line)| if index == 0 { line.to_owned() } else { format!("\t{line}") })
        .collect::<Vec<_>>()
        .join("\n"))
}

/// The file name a release's ISO is published and downloaded under: `<os_id>-<version>-x86_64.iso`
/// (`levitateos-1.2-x86_64.iso`). The builder's own name, `<os_id>-x86_64.iso`, stays what the
/// build and the test runs use. Publishing, the signed manifest, `release site` and the docs'
/// generated data all take the name from here.
pub fn published_iso_name(os_id: &str, version: &str) -> String {
    format!("{os_id}-{version}-x86_64.iso")
}

/// Subfolder of a release folder that holds the hard link of the ISO under its published name.
const PUBLISHED_DIR: &str = "published";

/// Hard-link the release folder's ISO as `published/<os>-<version>-x86_64.iso` (no copy of the 2 GB
/// file) and return that path; its file name is the asset name. `release_iso` scans only the top
/// level of the folder, so the link is never taken for a second ISO.
fn stage_published_iso(dir: &Path, iso: &Path, os: &str, version: &str) -> Result<PathBuf> {
    let folder = dir.join(PUBLISHED_DIR);
    fs::create_dir_all(&folder).with_context(|| format!("creating {}", folder.display()))?;
    let staged = folder.join(published_iso_name(os, version));
    if staged.exists() {
        fs::remove_file(&staged).with_context(|| format!("removing {}", staged.display()))?;
    }
    fs::hard_link(iso, &staged)
        .with_context(|| format!("linking {} as {}", iso.display(), staged.display()))?;
    Ok(staged)
}

/// The single `.iso` in a release folder.
fn release_iso(dir: &Path) -> Result<PathBuf> {
    let mut iso = None;
    for entry in fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?.flatten() {
        if entry.path().extension().is_some_and(|extension| extension == "iso") {
            ensure!(iso.is_none(), "more than one .iso in {}", dir.display());
            iso = Some(entry.path());
        }
    }
    iso.with_context(|| format!("no .iso in {}", dir.display()))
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

/// Whether everything goes to a local folder ([`remote::trial`]).
pub(crate) fn is_trial() -> bool {
    remote::trial().is_some()
}

/// The variant whose systems call themselves `os`.
fn variant_of(root: &Path, os: &str) -> Result<distro_contract::Variant> {
    for item in fs::read_dir(root.join("distro/variants"))? {
        let id = item?.file_name().to_string_lossy().into_owned();
        if let Ok(variant) = distro_contract::load(root, &id)
            && variant.contract.identity.os_id == os
        {
            return Ok(variant);
        }
    }
    bail!("no variant in distro/variants is {os}")
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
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

/// The verified AcornOCI archive in a release folder: the tar's own SHA-256
/// and size, plus the OCI manifest digest computed from the tar itself.
pub(crate) struct ContainerArchive {
    pub tar: PathBuf,
    /// `sha256:<hex>`, the OCI manifest digest the registry names.
    pub digest: String,
    /// SHA-256 of the archive file.
    pub sha256: String,
    pub size: u64,
}

/// Verify `acornoci.oci.tar` and its `.digest` in `dir`: read the OCI layout
/// out of the tar, hash its image manifest, require that byte-for-byte with
/// the sidecar, and report the archive's own SHA-256 and size. `None` when
/// the release folder has no container archive.
pub(crate) fn verify_container_archive(dir: &Path) -> Result<Option<ContainerArchive>> {
    let tar = dir.join(CONTAINER_TAR);
    if !tar.is_file() {
        if dir.join(CONTAINER_DIGEST).exists() {
            bail!(
                "{} is present without {}; a release folder carries both or neither",
                dir.join(CONTAINER_DIGEST).display(),
                tar.display()
            );
        }
        return Ok(None);
    }
    let sidecar = dir.join(CONTAINER_DIGEST);
    let declared = fs::read_to_string(&sidecar)
        .with_context(|| format!("reading {}", sidecar.display()))?
        .trim()
        .trim_start_matches("sha256:")
        .to_ascii_lowercase();
    ensure!(
        declared.len() == 64 && declared.chars().all(|c| c.is_ascii_hexdigit()),
        "{} does not hold a 64-hex OCI manifest digest",
        sidecar.display()
    );
    let digest = distro_builder::container::oci_manifest_digest(&tar)?;
    let computed = digest.strip_prefix("sha256:").context("the OCI manifest digest has no sha256: prefix")?;
    ensure!(
        computed == declared,
        "{} says sha256:{declared}, but the archive's OCI manifest hashes to {digest}",
        sidecar.display()
    );
    Ok(Some(ContainerArchive {
        sha256: sha256_file(&tar)?,
        size: fs::metadata(&tar)?.len(),
        digest,
        tar,
    }))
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

    let iso = release_iso(dir)?;
    let mut members: Vec<(String, Option<usize>, PathBuf)> = ARCHIVES
        .iter()
        .map(|(field, name)| (field.to_string(), None, dir.join(name)))
        .collect();
    let version = manifest["version"].as_str().unwrap_or_default();
    members.push(("iso".into(), None, stage_published_iso(dir, &iso, &os, version)?));
    // The source list (the written offer and every source package, written by the release build)
    // is an asset of the release when the build wrote it; a manifest of a build without one has no
    // `sources` entry.
    let sources = dir.join(SOURCES);
    if sources.is_file() {
        members.push(("sources".into(), None, sources));
    } else if let Some(object) = manifest.as_object_mut() {
        object.remove("sources");
    }
    // The AcornOCI image, when it is in the release folder: its verified manifest digest goes
    // into the signed manifest beside url, sha256 and size. Releases without one carry no
    // `container` field.
    if let Some(container) = verify_container_archive(dir)? {
        let entry = manifest
            .as_object_mut()
            .unwrap()
            .entry("container")
            .or_insert_with(|| json!({}));
        entry
            .as_object_mut()
            .context("release.json: container is not an object")?
            .insert("digest".into(), json!(container.digest));
        members.push(("container".into(), None, container.tar));
    } else if let Some(object) = manifest.as_object_mut() {
        object.remove("container");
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
        let total_sha = sha256_file(&file)?;
        let total_size = fs::metadata(&file)?.len();
        object.insert("sha256".into(), json!(total_sha));
        object.insert("size".into(), json!(total_size));
        if field == "base"
            && let Some(prefix) = object.get("prefix").and_then(Value::as_object)
        {
            let prefix_size = prefix
                .get("size")
                .and_then(Value::as_u64)
                .context("release.json: base.prefix.size must be an integer")?;
            let prefix_sha = prefix
                .get("sha256")
                .and_then(Value::as_str)
                .context("release.json: base.prefix.sha256 must be a string")?;
            ensure!(
                prefix_size > 0 && prefix_size < total_size,
                "release.json: base.prefix.size ({prefix_size}) must be within (0, {total_size})"
            );
            let mut f = fs::File::open(&file)?;
            let mut hasher = Sha256::new();
            let mut buf = [0u8; 64 * 1024];
            let mut left = prefix_size;
            while left > 0 {
                let want = (left as usize).min(buf.len());
                let n = f.read(&mut buf[..want])?;
                ensure!(n > 0, "release.json: unexpected EOF hashing base prefix");
                hasher.update(&buf[..n]);
                left -= n as u64;
            }
            let got_prefix = format!("{:x}", hasher.finalize());
            ensure!(
                got_prefix.eq_ignore_ascii_case(prefix_sha),
                "release.json: base.prefix.sha256 mismatch ({got_prefix} != {prefix_sha})"
            );
        }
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

