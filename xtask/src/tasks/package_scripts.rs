//! The packages' install scripts, which never run here: the system takes the
//! packages' files, and our effect recipes do what a script would have done. So
//! `base lock` lists every script of the base and desktop packages and stops at
//! one nobody has answered.
//!
//! The ledger `distro/package-scripts/<distro>.toml` is kept by hand, one table
//! per package that carries a script:
//!
//! ```toml
//! [audit-rules]
//! scripts = "<SHA-256 of the script text>"
//! done = "rpm-effects.rhai audit_rules()"  # or not_needed = "why", or missing = "what"
//! ```
//!
//! The apps-build lock is not checked: what is compiled in that root is kept,
//! the root itself is never shipped.
//!
//! The script text is what runs at install: an RPM's pretrans, prein, postin,
//! posttrans and triggers; an APK's pre-install, post-install, trigger script
//! and trigger paths. Uninstall and upgrade scripts are left out. The package's
//! own version is replaced in it, so a version bump alone is no change.

use anyhow::{Context, Result, bail};
use flate2::read::MultiGzDecoder;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::base::{self, Layer, rel};
use crate::cli::Distro;
use distro_contract::profile::PackageBackend;

/// The layers that are shipped.
const LAYERS: [Layer; 2] = [Layer::Base, Layer::Desktop];

/// A locked package and its downloaded, checked file.
pub struct Package {
    pub name: String,
    pub layer: Layer,
    pub file: PathBuf,
}

/// One table of the ledger.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    scripts: String,
    done: Option<String>,
    not_needed: Option<String>,
    missing: Option<String>,
}

impl Entry {
    /// The answers given, as (which, text).
    fn answers(&self) -> Vec<(&'static str, &str)> {
        [("done", &self.done), ("not_needed", &self.not_needed), ("missing", &self.missing)]
            .into_iter()
            .filter_map(|(k, v)| v.as_deref().map(|v| (k, v)))
            .collect()
    }
}

type Ledger = BTreeMap<String, Entry>;

fn ledger_path(root: &Path, distro: &Distro) -> PathBuf {
    root.join("distro/package-scripts").join(format!("{}.toml", distro.id()))
}

fn out_dir(root: &Path, distro: &Distro) -> PathBuf {
    root.join(".artifacts/package-scripts").join(distro.id())
}

/// The ledger, or `None` when there is no file.
fn load(root: &Path, distro: &Distro) -> Result<Option<Ledger>> {
    let path = ledger_path(root, distro);
    let shown = rel(root, &path);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("reading {shown}")),
    };
    let ledger: Ledger = toml::from_str(&text).with_context(|| format!("parsing {shown}"))?;
    let mut bad = Vec::new();
    for (name, entry) in &ledger {
        let answers = entry.answers();
        if answers.len() != 1 || answers[0].1.trim().is_empty() {
            bad.push(format!("{name}: needs exactly one of done, not_needed or missing, not empty"));
        }
        let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
        if entry.scripts.len() != 64 || !entry.scripts.bytes().all(hex) {
            bad.push(format!("{name}: scripts is not a SHA-256 in hex"));
        }
    }
    if !bad.is_empty() {
        bail!("{shown}:\n  {}", bad.join("\n  "));
    }
    Ok(Some(ledger))
}

/// `text` without the package's own version: `VERSION-RELEASE`, and `VERSION`
/// when it is specific enough (has a dot) not to hit other numbers.
fn unversioned(text: String, full: &str, version: &str) -> String {
    let mut text = if full.is_empty() { text } else { text.replace(full, "VERSION-RELEASE") };
    if version.contains('.') {
        text = text.replace(version, "VERSION");
    }
    text
}

/// `RPMSENSE_*` bits of a trigger condition, as `in name >= 2`.
fn condition(flags: u64, name: &str, version: &str) -> String {
    let when: Vec<&str> = [(1 << 16, "in"), (1 << 17, "un"), (1 << 18, "postun"), (1 << 25, "prein")]
        .iter()
        .filter(|(bit, _)| flags & bit != 0)
        .map(|(_, w)| *w)
        .collect();
    let op: String = [(2, '<'), (4, '>'), (8, '=')].iter().filter(|(bit, _)| flags & bit != 0).map(|(_, c)| *c).collect();
    format!("on {} {name} {op} {version}", when.join(",")).trim_end().to_string()
}

/// The script text of each RPM, in the files' order, from one `rpm` run. The
/// header tags are read one by one: the layout of `rpm --scripts` depends on
/// the host's rpm. `\x1d` starts a package, `\x1e` a record, `\x1f` a field.
fn rpm_texts(files: &[&Path]) -> Result<Vec<String>> {
    let mut format = String::from("\x1d%{VERSION}\x1f%{RELEASE}");
    for (label, tag) in [("pretrans", "PRETRANS"), ("prein", "PREIN"), ("postin", "POSTIN"), ("posttrans", "POSTTRANS")] {
        format.push_str(&format!(
            "\x1eS\x1f{label}\x1f%|{tag}PROG?{{[%{{{tag}PROG}} ]}}:{{}}|\x1f%|{tag}?{{%{{{tag}}}}}:{{}}|"
        ));
    }
    for (kind, tag) in [("trigger", "TRIGGER"), ("filetrigger", "FILETRIGGER"), ("transfiletrigger", "TRANSFILETRIGGER")] {
        // The scripts, and the conditions that point at them by index.
        format.push_str(&format!(
            "%|{tag}SCRIPTS?{{[\x1eT\x1f{kind}\x1f%{{{tag}SCRIPTPROG}}\x1f%{{{tag}SCRIPTS}}]}}:{{}}|\
             %|{tag}NAME?{{[\x1eC\x1f{kind}\x1f%{{{tag}INDEX}}\x1f%{{{tag}FLAGS}}\x1f%{{{tag}NAME}}\x1f%{{{tag}VERSION}}]}}:{{}}|"
        ));
    }
    let out = Command::new("rpm")
        .args(["-qp", "--nosignature", "--nodigest", "--qf"])
        .arg(&format)
        .args(files)
        .output()
        .context("running rpm -qp")?;
    if !out.status.success() {
        bail!("rpm -qp failed: {}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let out = String::from_utf8_lossy(&out.stdout);
    let texts: Vec<String> = out.split('\x1d').skip(1).map(rpm_text).collect::<Result<_>>()?;
    if texts.len() != files.len() {
        bail!("rpm -qp answered for {} of {} packages", texts.len(), files.len());
    }
    Ok(texts)
}

/// One kind of an RPM's triggers: the scripts as (interpreter, body), and each
/// script's conditions by its index.
#[derive(Default)]
struct Triggers<'a> {
    scripts: Vec<(&'a str, &'a str)>,
    conditions: BTreeMap<usize, Vec<String>>,
}

fn rpm_text(package: &str) -> Result<String> {
    let mut records = package.split('\x1e').map(|r| r.split('\x1f').collect::<Vec<_>>());
    let (version, release) = match records.next().as_deref() {
        Some([version, release]) => (version.to_string(), release.to_string()),
        _ => bail!("unexpected rpm output"),
    };
    let mut sections: Vec<String> = Vec::new();
    let mut triggers: BTreeMap<&str, Triggers> = BTreeMap::new();
    for record in records {
        match record.as_slice() {
            ["S", label, prog, body] => {
                // An interpreter without a body (/sbin/ldconfig) is a script too.
                if !prog.trim().is_empty() || !body.trim().is_empty() {
                    sections.push(format!("@{label} {}\n{}", prog.trim(), body.trim_end()));
                }
            }
            ["T", kind, prog, body] => {
                triggers.entry(kind).or_default().scripts.push((prog.trim(), body.trim_end()));
            }
            ["C", kind, index, flags, name, version] => {
                let index: usize = index.parse().context("trigger index")?;
                let flags: u64 = flags.parse().context("trigger flags")?;
                triggers.entry(kind).or_default().conditions.entry(index).or_default().push(condition(flags, name, version));
            }
            _ => bail!("unexpected rpm output: {record:?}"),
        }
    }
    for (kind, Triggers { scripts, conditions }) in triggers {
        for (i, (prog, body)) in scripts.iter().enumerate() {
            let on = conditions.get(&i).map(|c| c.join("\n")).unwrap_or_default();
            sections.push(format!("@{kind} {prog}\n{on}\n{body}"));
        }
    }
    Ok(unversioned(sections.join("\n\n"), &format!("{version}-{release}"), &version))
}

/// The script text of one APK: a chain of gzip members holding tar segments,
/// where the entries before the first one not starting with `.` are the
/// signature and the control files.
fn apk_text(file: &Path) -> Result<String> {
    let reading = || format!("reading {}", file.display());
    let mut archive = tar::Archive::new(MultiGzDecoder::new(fs::File::open(file).with_context(reading)?));
    archive.set_ignore_zeros(true);
    let mut control: BTreeMap<String, String> = BTreeMap::new();
    for entry in archive.entries().with_context(reading)? {
        let mut entry = entry.with_context(reading)?;
        let name = entry.path().with_context(reading)?.to_string_lossy().into_owned();
        if !name.starts_with('.') {
            break;
        }
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).with_context(reading)?;
        control.insert(name, String::from_utf8_lossy(&bytes).into_owned());
    }
    let info = control.get(".PKGINFO").with_context(|| format!("{} holds no .PKGINFO", file.display()))?;
    let fields: Vec<(&str, &str)> = info.lines().filter_map(|l| l.split_once(" = ")).collect();
    let mut sections: Vec<String> = [".pre-install", ".post-install", ".trigger"]
        .iter()
        .filter_map(|name| control.get(*name).map(|body| format!("@{}\n{}", &name[1..], body.trim_end())))
        .collect();
    let paths: Vec<&str> = fields.iter().filter(|f| f.0 == "triggers").map(|f| f.1).collect();
    if !paths.is_empty() {
        sections.push(format!("@triggers {}", paths.join(" ")));
    }
    let full = fields.iter().find(|f| f.0 == "pkgver").map_or("", |f| f.1);
    let version = full.rsplit_once("-r").map_or(full, |(v, _)| v);
    Ok(unversioned(sections.join("\n\n"), full, version))
}

fn texts(backend: PackageBackend, files: &[&Path]) -> Result<Vec<String>> {
    match backend {
        PackageBackend::Rpm => rpm_texts(files),
        PackageBackend::Apk => files.iter().map(|f| apk_text(f)).collect(),
    }
}

/// A package that carries a script.
struct Script<'a> {
    package: &'a Package,
    text: String,
    digest: String,
}

fn scripts_of<'a>(backend: PackageBackend, packages: &'a [Package]) -> Result<Vec<Script<'a>>> {
    let files: Vec<&Path> = packages.iter().map(|p| p.file.as_path()).collect();
    Ok(packages
        .iter()
        .zip(texts(backend, &files)?)
        .filter(|(_, text)| !text.is_empty())
        .map(|(package, text)| {
            let digest = format!("{:x}", Sha256::digest(text.as_bytes()));
            Script { package, text, digest }
        })
        .collect())
}

/// How one package stands against the ledger: `new`, `changed`, `gone` (an
/// entry nothing needs), or the answer its entry gives.
struct Finding {
    name: String,
    layer: &'static str,
    digest: String,
    status: &'static str,
    note: String,
}

impl Finding {
    fn is_problem(&self) -> bool {
        matches!(self.status, "new" | "changed" | "gone")
    }
}

fn compare(ledger: &Ledger, scripts: &[Script]) -> Vec<Finding> {
    let mut findings: Vec<Finding> = scripts
        .iter()
        .map(|s| {
            let (status, note) = match ledger.get(&s.package.name) {
                None => ("new", String::new()),
                Some(e) if e.scripts != s.digest => ("changed", String::new()),
                Some(e) => e.answers().first().map_or(("new", String::new()), |(k, v)| (*k, v.to_string())),
            };
            Finding { name: s.package.name.clone(), layer: s.package.layer.name(), digest: s.digest.clone(), status, note }
        })
        .collect();
    let carried: BTreeSet<&str> = scripts.iter().map(|s| s.package.name.as_str()).collect();
    findings.extend(ledger.keys().filter(|n| !carried.contains(n.as_str())).map(|name| Finding {
        name: name.clone(),
        layer: "",
        digest: String::new(),
        status: "gone",
        note: String::new(),
    }));
    findings.sort_by(|a, b| a.name.cmp(&b.name));
    findings
}

/// Print the counts, or every problem and the way forward and fail.
fn verdict(root: &Path, distro: &Distro, findings: &[Finding]) -> Result<()> {
    let ledger = rel(root, &ledger_path(root, distro));
    let dir = rel(root, &out_dir(root, distro));
    let problems: Vec<&Finding> = findings.iter().filter(|f| f.is_problem()).collect();
    if problems.is_empty() {
        let count = |status: &str| findings.iter().filter(|f| f.status == status).count();
        let missing: Vec<&str> = findings.iter().filter(|f| f.status == "missing").map(|f| f.name.as_str()).collect();
        let named = if missing.is_empty() { String::new() } else { format!(" ({})", missing.join(", ")) };
        println!(
            "[ok] package scripts: {} packages carry one: {} done, {} not_needed, {} missing{named}",
            findings.len(),
            count("done"),
            count("not_needed"),
            missing.len()
        );
        return Ok(());
    }
    for f in &problems {
        let name = &f.name;
        if f.status == "gone" {
            println!("  {name}: gone (no such locked package with a script): remove its entry from {ledger}");
            continue;
        }
        println!("  {name}: {}", f.status);
        let old = format!("{dir}/{name}.old.txt");
        let old = if f.status == "changed" && root.join(&old).is_file() { format!(", before: {old}") } else { String::new() };
        println!("    read {dir}/{name}.txt{old}");
        println!("    scripts = \"{}\"", f.digest);
    }
    bail!(
        "{} package script(s) are not answered in {ledger}. Read each, do in the effect recipes what it needs, \
         then write done, not_needed or missing in the ledger and run the command again.",
        problems.len()
    )
}

/// The cached file of the build `nv`, in this release's cache or a sibling's.
fn cached_build(cache: &Path, file_name: &str) -> Option<PathBuf> {
    let here = cache.join(file_name);
    if here.is_file() {
        return Some(here);
    }
    fs::read_dir(cache.parent()?).ok()?.flatten().map(|e| e.path().join(file_name)).find(|f| f.is_file())
}

/// `base lock`'s stop, before any lock is written: the downloaded packages of
/// the new base and desktop locks against the ledger. For a new or changed
/// script the text is written out to read, and for a changed one also the text
/// of the build the current lock names, if its file is still cached.
pub fn gate(root: &Path, distro: &Distro, backend: PackageBackend, packages: &[Package]) -> Result<()> {
    let ledger = load(root, distro)?.unwrap_or_default();
    let scripts = scripts_of(backend, packages)?;
    let findings = compare(&ledger, &scripts);
    let locked: BTreeMap<String, String> =
        LAYERS.iter().flat_map(|&l| base::read_locked(&base::lock_path(root, distro, backend, l))).collect();
    let extension = match backend {
        PackageBackend::Rpm => "rpm",
        PackageBackend::Apk => "apk",
    };
    let dir = out_dir(root, distro);
    fs::create_dir_all(&dir)?;
    for f in findings.iter().filter(|f| matches!(f.status, "new" | "changed")) {
        let Some(script) = scripts.iter().find(|s| s.package.name == f.name) else { continue };
        fs::write(dir.join(format!("{}.txt", f.name)), &script.text)?;
        let old = dir.join(format!("{}.old.txt", f.name));
        let _ = fs::remove_file(&old);
        let file = &script.package.file;
        let previous = locked
            .get(&f.name)
            .filter(|_| f.status == "changed")
            .and_then(|nv| cached_build(file.parent()?, &format!("{nv}.{extension}")))
            .filter(|previous| previous != file);
        if let Some(previous) = previous {
            let text = texts(backend, &[&previous])?.concat();
            fs::write(&old, text)?;
        }
    }
    verdict(root, distro, &findings)
}

/// The same stop for one package that is taken on its own (`release app-update`).
pub fn gate_one(root: &Path, distro: &Distro, backend: PackageBackend, package: Package) -> Result<()> {
    let mut ledger = load(root, distro)?.unwrap_or_default();
    ledger.retain(|name, _| *name == package.name);
    let packages = [package];
    let scripts = scripts_of(backend, &packages)?;
    if let Some(script) = scripts.first() {
        let dir = out_dir(root, distro);
        fs::create_dir_all(&dir)?;
        fs::write(dir.join(format!("{}.txt", script.package.name)), &script.text)?;
    }
    verdict(root, distro, &compare(&ledger, &scripts))
}

/// `base scripts`: the same check on the packages the committed locks name,
/// with every script text and `index.tsv` written out. Moves no lock.
pub fn scripts(distro: &Distro) -> Result<()> {
    let root = crate::util::repo::repo_root()?;
    let bundle = distro_contract::load(&root, distro.id())?;
    let backend = bundle.contract.profile.packages;
    let rootfs = &bundle.contract.sources.rootfs_source.base;
    let cache = base::cache_dir(&root, rootfs.upstream(backend), &rootfs.release);
    let mut packages = Vec::new();
    for layer in LAYERS {
        for row in super::groups::read_rows(&base::lock_path(&root, distro, backend, layer))? {
            let file = base::fetch_verified(&cache, &row.url, &row.sha256)?;
            packages.push(Package { name: row.name, layer, file });
        }
    }
    let scripts = scripts_of(backend, &packages)?;

    let dir = out_dir(&root, distro);
    fs::create_dir_all(&dir)?;
    for entry in fs::read_dir(&dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "txt") {
            fs::remove_file(path)?;
        }
    }
    for s in &scripts {
        fs::write(dir.join(format!("{}.txt", s.package.name)), &s.text)?;
    }
    // The index comes out whatever the ledger's state; its error comes after.
    let (ledger, broken) = match load(&root, distro) {
        Ok(ledger) => (ledger.unwrap_or_default(), None),
        Err(e) => (Ledger::new(), Some(e)),
    };
    let findings = compare(&ledger, &scripts);
    let mut index = String::from("name\tlayer\tdigest\tstatus\tnote\n");
    for f in &findings {
        let note = f.note.split_whitespace().collect::<Vec<_>>().join(" ");
        index.push_str(&format!("{}\t{}\t{}\t{}\t{note}\n", f.name, f.layer, f.digest, f.status));
    }
    fs::write(dir.join("index.tsv"), index)?;
    println!("{} of {} packages carry a script; texts and index.tsv in {}", scripts.len(), packages.len(), rel(&root, &dir));
    match broken {
        Some(e) => Err(e),
        None => verdict(&root, distro, &findings),
    }
}

/// `check`'s offline step: every distro with a base lock has a ledger that
/// parses, answers each entry once, and names only locked packages.
pub fn check_ledgers(root: &Path) -> Result<()> {
    let mut problems = Vec::new();
    for id in distro_contract::distro_ids(root) {
        let distro = Distro::load(&id)?;
        let backend = distro_contract::load(root, &id)?.contract.profile.packages;
        if !base::lock_path(root, &distro, backend, Layer::Base).is_file() {
            continue;
        }
        let shown = rel(root, &ledger_path(root, &distro));
        match load(root, &distro) {
            Err(e) => problems.push(format!("{e:#}")),
            Ok(None) => problems.push(format!("{shown} is missing")),
            Ok(Some(ledger)) => {
                let locked: BTreeSet<String> = LAYERS
                    .iter()
                    .flat_map(|&l| base::read_locked(&base::lock_path(root, &distro, backend, l)).into_keys())
                    .collect();
                problems.extend(
                    ledger
                        .keys()
                        .filter(|n| !locked.contains(*n))
                        .map(|n| format!("{shown}: {n} is in neither the base nor the desktop lock; remove it")),
                );
            }
        }
    }
    if !problems.is_empty() {
        bail!("{}", problems.join("\n"));
    }
    Ok(())
}
