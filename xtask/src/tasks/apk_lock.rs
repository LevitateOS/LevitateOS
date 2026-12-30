//! `base lock` for an Alpine variant: the closure of `base.packages` over the
//! release's main and community repositories, as apk resolves it
//! (dependencies, provides, install_if), written as the lock the APK producer
//! imports. Every downloaded file is then checked by apk itself against the
//! variant's release key, which also checks the repository indexes.

use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::base::{Layer, cache_dir, curl, partial_in, read_locked, rel, sha256_file};
use super::package_scripts::{self, Package};
use crate::cli::Distro;
use crate::util::parallel;
use distro_contract::profile::PackageBackend;

pub(super) const MIRROR: &str = "https://dl-cdn.alpinelinux.org/alpine";
const REPOS: [&str; 2] = ["main", "community"];

/// One package as an APKINDEX stanza lists it.
#[derive(Debug, Default)]
pub(super) struct Pkg {
    pub(super) name: String,
    pub(super) version: String,
    pub(super) repo: &'static str,
    pub(super) provides: Vec<String>,
    pub(super) depends: Vec<String>,
    pub(super) install_if: Vec<String>,
    pub(super) priority: u32,
}

/// `name` out of `name`, `name=1`, `name>=1`, `so:libc.musl-x86_64.so.1`.
fn name_of(token: &str) -> &str {
    token.split(['=', '<', '>', '~']).next().unwrap_or(token)
}

/// apk's version order, close enough to pick a repository's newest build:
/// digit runs compare as numbers, letter runs as text.
pub(super) fn version_key(v: &str) -> Vec<(u8, u64, String)> {
    let mut out = Vec::new();
    let mut rest = v.replacen("-r", ".", 1);
    rest.push('.');
    let bytes: Vec<char> = rest.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i];
        let run = |pred: fn(&char) -> bool| bytes[i..].iter().take_while(|c| pred(c)).count();
        if c.is_ascii_digit() {
            let n = run(char::is_ascii_digit);
            out.push((1, bytes[i..i + n].iter().collect::<String>().parse().unwrap_or(0), String::new()));
            i += n;
        } else if c.is_ascii_alphabetic() {
            let n = run(char::is_ascii_alphabetic);
            out.push((0, 0, bytes[i..i + n].iter().collect()));
            i += n;
        } else {
            i += 1;
        }
    }
    out
}

fn parse_index(text: &str, repo: &'static str, out: &mut Vec<Pkg>) {
    let words = |v: &str| v.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    for stanza in text.split("\n\n").filter(|s| !s.trim().is_empty()) {
        let mut p = Pkg { repo, ..Pkg::default() };
        for line in stanza.lines() {
            let Some((k, v)) = line.split_once(':') else { continue };
            match k {
                "P" => p.name = v.to_string(),
                "V" => p.version = v.to_string(),
                "p" => p.provides = words(v),
                "D" => p.depends = words(v),
                "i" => p.install_if = words(v),
                "k" => p.priority = v.parse().unwrap_or(0),
                _ => {}
            }
        }
        out.push(p);
    }
}

pub(super) struct Index {
    pkgs: Vec<Pkg>,
    pub(super) by_name: HashMap<String, Vec<usize>>,
    provided: HashMap<String, Vec<usize>>,
    /// Names a requirement may have without a package: what the image supplies
    /// itself (base::assumed_capabilities).
    assumed: HashSet<String>,
}

impl Index {
    pub(super) fn new(pkgs: Vec<Pkg>, assumed: Vec<String>) -> Self {
        let (mut by_name, mut provided): (HashMap<_, Vec<usize>>, HashMap<_, Vec<usize>>) = Default::default();
        for (i, p) in pkgs.iter().enumerate() {
            by_name.entry(p.name.clone()).or_default().push(i);
            for prov in &p.provides {
                provided.entry(name_of(prov).to_string()).or_default().push(i);
            }
        }
        Index { pkgs, by_name, provided, assumed: assumed.into_iter().collect() }
    }

    fn latest(&self, cands: &[usize]) -> usize {
        *cands
            .iter()
            .max_by_key(|&&i| (self.pkgs[i].priority, version_key(&self.pkgs[i].version)))
            .expect("candidates are never empty")
    }

    /// The closure of `wanted` over `chosen`, as package indexes by name.
    pub(super) fn resolve(&self, wanted: &[String], mut chosen: BTreeMap<String, usize>) -> Result<BTreeMap<String, usize>> {
        // Every name the chosen packages provide, kept beside `chosen`.
        let mut provided: HashSet<String> = HashSet::new();
        for &i in chosen.values() {
            provided.extend(self.pkgs[i].provides.iter().map(|p| name_of(p).to_string()));
        }
        let satisfied =
            |chosen: &BTreeMap<String, usize>, provided: &HashSet<String>, n: &str| chosen.contains_key(n) || provided.contains(n);
        let choose = |chosen: &mut BTreeMap<String, usize>, provided: &mut HashSet<String>, pick: usize| -> bool {
            let p = &self.pkgs[pick];
            if chosen.insert(p.name.clone(), pick).is_none() {
                provided.extend(p.provides.iter().map(|q| name_of(q).to_string()));
                true
            } else {
                false
            }
        };
        // Plain package names first, so a name a later wanted package depends
        // on directly (polkit-elogind-libs) is chosen before a virtual name
        // (so:libpolkit-gobject-1.so.0) gets a provider picked for it. Virtual
        // names wait until the by-name closure so far is complete.
        let add = |chosen: &mut BTreeMap<String, usize>, provided: &mut HashSet<String>, starts: &[String]| -> Result<()> {
            let mut stack: Vec<String> = Vec::new();
            let mut deferred: std::collections::VecDeque<String> = Default::default();
            let queue = |n: String, stack: &mut Vec<String>, deferred: &mut std::collections::VecDeque<String>| {
                if self.by_name.contains_key(&n) {
                    stack.push(n);
                } else {
                    deferred.push_back(n);
                }
            };
            for s in starts.iter().rev() {
                queue(s.clone(), &mut stack, &mut deferred);
            }
            loop {
                while let Some(n) = stack.pop() {
                    if n.starts_with('!') || self.assumed.contains(&n) || satisfied(chosen, provided, &n) {
                        continue;
                    }
                    let pick = self.latest(&self.by_name[&n]);
                    if choose(chosen, provided, pick) {
                        for d in self.pkgs[pick].depends.iter().filter(|d| !d.starts_with('!')) {
                            queue(name_of(d).to_string(), &mut stack, &mut deferred);
                        }
                    }
                }
                let Some(n) = deferred.pop_front() else { return Ok(()) };
                if n.starts_with('!') || self.assumed.contains(&n) || satisfied(chosen, provided, &n) {
                    continue;
                }
                let c = self.provided.get(&n).with_context(|| format!("nothing provides {n}"))?;
                let pick = c.iter().copied().find(|&i| chosen.contains_key(&self.pkgs[i].name)).unwrap_or_else(|| self.latest(c));
                if choose(chosen, provided, pick) {
                    for d in self.pkgs[pick].depends.iter().filter(|d| !d.starts_with('!')) {
                        queue(name_of(d).to_string(), &mut stack, &mut deferred);
                    }
                }
            }
        };
        add(&mut chosen, &mut provided, wanted)?;
        // install_if packages join once all their conditions are installed.
        // Growth is counted by the chosen set, not by attempts: a package whose
        // name another chosen package already provides adds nothing, and
        // counting it would loop forever.
        loop {
            let mut grew = false;
            for (i, p) in self.pkgs.iter().enumerate() {
                if !p.install_if.is_empty()
                    && !chosen.contains_key(&p.name)
                    && p.install_if.iter().all(|t| satisfied(&chosen, &provided, name_of(t)))
                    && self.latest(&self.by_name[&p.name]) == i
                {
                    let before = chosen.len();
                    add(&mut chosen, &mut provided, std::slice::from_ref(&p.name))?;
                    grew |= chosen.len() > before;
                }
            }
            if !grew {
                return Ok(chosen);
            }
        }
    }
}

impl Index {
    /// apk refuses two different packages providing the same versioned name
    /// (`so:libfoo.so.1=1.0`); unversioned provides may coexist.
    pub(super) fn check_conflicts(&self, what: &str, set: &BTreeMap<String, usize>) -> Result<()> {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for &i in set.values() {
            for prov in self.pkgs[i].provides.iter().filter(|p| p.contains('=')) {
                let n = name_of(prov);
                if let Some(&j) = seen.get(n) {
                    if j != i && self.pkgs[j].name != self.pkgs[i].name {
                        bail!(
                            "{what}: {} and {} both provide {prov}; apk would refuse to install them together",
                            self.pkgs[j].name,
                            self.pkgs[i].name
                        );
                    }
                } else {
                    seen.insert(n, i);
                }
            }
        }
        Ok(())
    }
}

/// The repositories' packages without the excluded ones (`desktop.exclude`):
/// nothing can pull those in.
fn fetch_index(tmp: &Path, mirror: &str, excluded: &[String], assumed: Vec<String>) -> Result<Index> {
    let mut pkgs = Vec::new();
    for repo in REPOS {
        let url = format!("{mirror}/{repo}/x86_64/APKINDEX.tar.gz");
        eprintln!("[step] Read {url}");
        let file = tmp.join(format!("APKINDEX-{repo}.tar.gz"));
        curl(&url, &file)?;
        let out = Command::new("tar").arg("-xzOf").arg(&file).arg("APKINDEX").output().context("running tar")?;
        if !out.status.success() {
            bail!("{url} holds no APKINDEX");
        }
        parse_index(&String::from_utf8_lossy(&out.stdout), repo, &mut pkgs);
    }
    if let Some(unknown) = excluded.iter().find(|n| !pkgs.iter().any(|p| p.name == **n)) {
        bail!("desktop.exclude names {unknown}, which {mirror} has no build of; remove it from distro.toml");
    }
    pkgs.retain(|p| !excluded.contains(&p.name));
    Ok(Index::new(pkgs, assumed))
}

/// `name-version` and URL of the newest build of `name` in `release`'s repositories.
pub(super) fn newest(release: &str, name: &str) -> Result<(String, String)> {
    let mirror = format!("{MIRROR}/{release}");
    let index = fetch_index(tempfile::tempdir()?.path(), &mirror, &[], Vec::new())?;
    let builds = index.by_name.get(name).with_context(|| format!("{release} has no {name}"))?;
    row(&index.pkgs[index.latest(builds)], &mirror)
}

pub fn lock(root: &Path, distro: &Distro, bundle: &distro_contract::Variant, check: bool) -> Result<()> {
    let base = &bundle.contract.sources.rootfs_source.base;
    let release = &base.release;
    let mirror = format!("{MIRROR}/{release}");
    let tmp = tempfile::tempdir()?;
    let index = fetch_index(
        tmp.path(),
        &mirror,
        &bundle.contract.desktop.exclude,
        super::base::assumed_capabilities(&bundle.contract),
    )?;
    let base_set = index.resolve(&base.packages, BTreeMap::new())?;
    let seeds = super::base::group_seeds(root, PackageBackend::Apk)?;
    let mut desktop_set = index.resolve(&seeds, base_set.clone())?;
    index.check_conflicts("base", &base_set)?;
    index.check_conflicts("base + desktop", &desktop_set)?;
    desktop_set.retain(|n, _| !base_set.contains_key(n));
    // Resolved over the base alone, from the same index as the desktop: a
    // package both need (Qt) is the same build in both locks.
    let mut apps_build_set = index.resolve(&bundle.contract.desktop.apps_build_packages, base_set.clone())?;
    index.check_conflicts("base + apps-build", &apps_build_set)?;
    apps_build_set.retain(|n, _| !base_set.contains_key(n));
    let apk_tools = index
        .by_name
        .get("apk-tools-static")
        .map(|c| index.latest(c))
        .with_context(|| format!("{release} has no apk-tools-static"))?;
    let (tools_nv, tools_url) = row(&index.pkgs[apk_tools], &mirror)?;

    // Nothing is written until every layer is downloaded and checked and the
    // packages' scripts are answered (package_scripts).
    let mut stale = 0;
    let mut locks = Vec::new();
    let mut shipped = Vec::new();
    for (layer, set) in
        [(Layer::Base, &base_set), (Layer::Desktop, &desktop_set), (Layer::AppsBuild, &apps_build_set)]
    {
        // The commands the layer's packages ship, by their `cmd:` provides:
        // the base tree makes no BusyBox applet link for a command the
        // desktop lock (the group recipes) ships.
        let mut commands: Vec<String> = set
            .values()
            .flat_map(|&i| index.pkgs[i].provides.iter())
            .filter_map(|p| p.strip_prefix("cmd:"))
            .map(|p| name_of(p).to_string())
            .collect();
        commands.sort();
        commands.dedup();
        let rows: Vec<(&str, String, String)> = set
            .iter()
            .map(|(name, &i)| row(&index.pkgs[i], &mirror).map(|(nv, url)| (name.as_str(), nv, url)))
            .collect::<Result<_>>()?;
        let path = super::base::lock_path(root, distro, PackageBackend::Apk, layer);
        let locked = read_locked(&path);
        let changes = report_changes(&locked, &rows);

        if check {
            if changes == 0 {
                println!("{} is current with Alpine {release}", rel(root, &path));
            }
            stale += changes;
            continue;
        }

        let cache = cache_dir(root, distro_contract::PackageUpstream::Alpine, release);
        fs::create_dir_all(&cache)?;
        let urls: Vec<&String> = std::iter::once(&tools_url).chain(rows.iter().map(|r| &r.2)).collect();
        let downloads = parallel::map(&urls, |url| -> Result<(String, String, PathBuf)> {
            let file = cache.join(url.rsplit('/').next().unwrap_or(url));
            if !file.is_file() {
                let partial = partial_in(&cache)?;
                curl(url, partial.path())?;
                partial.persist(&file)?;
            }
            Ok((url.to_string(), sha256_file(&file)?, file))
        })
        .into_iter()
        .collect::<Result<Vec<_>>>()?;

        let key = bundle.path(&base.signing_key);
        let keys_dir = key.parent().context("signing key has no directory")?.canonicalize()?;
        verify(&keys_dir, tmp.path(), &mirror, &downloads)?;
        // The apps-build layer is compiled in and never shipped. The first
        // download is apk itself, not a package of the lock.
        if layer != Layer::AppsBuild {
            shipped.extend(rows.iter().zip(&downloads[1..]).map(|(row, download)| Package {
                name: row.0.to_string(),
                layer,
                file: download.2.clone(),
            }));
        }

        let pem = fs::read_to_string(&key).with_context(|| format!("reading {}", key.display()))?;
        let key_name = key.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let sha_of = |url: &str| downloads.iter().find(|d| d.0 == url).map(|d| d.1.clone()).unwrap_or_default();
        let rows = rows.into_iter().map(|(name, version, url)| {
            let digest = sha_of(&url);
            (name, version, url, digest)
        }).collect::<Vec<_>>();
        let text = render_lock(distro, layer, release, &mirror, (&key_name, &pem), (&tools_nv, &tools_url, &sha_of(&tools_url)), &rows)?
            + render_commands(&commands).as_str();
        locks.push((path, text, rows.len(), changes));
    }
    if check {
        if stale > 0 {
            bail!("{stale} package(s) differ from the locks; run cargo xtask base lock {}", distro.id());
        }
        return Ok(());
    }
    package_scripts::gate(root, distro, PackageBackend::Apk, &shipped)?;
    for (path, text, packages, changes) in locks {
        fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        println!("wrote {} ({packages} packages, {changes} changed)", rel(root, &path));
    }
    Ok(())
}

fn row(p: &Pkg, mirror: &str) -> Result<(String, String)> {
    let nv = format!("{}-{}", p.name, p.version);
    let url = format!("{mirror}/{}/x86_64/{nv}.apk", p.repo);
    Ok((nv, url))
}

fn report_changes(locked: &BTreeMap<String, String>, rows: &[(&str, String, String)]) -> usize {
    let mut changes = 0;
    for (name, nv, _) in rows {
        match locked.get(*name) {
            Some(old) if old == nv => {}
            Some(old) => {
                changes += 1;
                println!("  {name}: {old} -> {nv}");
            }
            None => {
                changes += 1;
                println!("  {name}: (new) {nv}");
            }
        }
    }
    for name in locked.keys().filter(|n| !rows.iter().any(|r| r.0 == n.as_str())) {
        changes += 1;
        println!("  {name}: removed");
    }
    changes
}

/// apk checks every package's signature, and the repository indexes, against
/// only the variant's key. The first download is apk-tools-static, whose
/// binary does the checking (and checks itself too).
pub(super) fn verify(keys_dir: &Path, tmp: &Path, mirror: &str, downloads: &[(String, String, PathBuf)]) -> Result<()> {
    let tools = &downloads[0].2;
    let status = Command::new("tar")
        .arg("-xzf")
        .arg(tools)
        .arg("-C")
        .arg(tmp)
        .arg("sbin/apk.static")
        .stderr(std::process::Stdio::null())
        .status()
        .context("running tar")?;
    if !status.success() {
        bail!("{} holds no sbin/apk.static", tools.display());
    }
    let apk = tmp.join("sbin/apk.static");
    let parts: Vec<_> = downloads.chunks(32).collect();
    let checks = parallel::map(&parts, |downloads| {
        let mut verify = Command::new(&apk);
        verify.arg("--keys-dir").arg(keys_dir).arg("verify");
        verify.args(downloads.iter().map(|d| &d.2));
        verify.output().context("running apk.static")
    });
    for check in checks {
        let out = check?;
        if !out.status.success() {
            bail!("APK signature check failed:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        }
    }
    let root = tmp.join("root");
    fs::create_dir_all(root.join("lib/apk/db"))?;
    fs::create_dir_all(root.join("etc/apk"))?;
    fs::write(root.join("lib/apk/db/installed"), "")?;
    fs::write(root.join("etc/apk/world"), "")?;
    let mut update = Command::new(&apk);
    update
        .args(["--no-cache", "--root"])
        .arg(&root)
        .arg("--keys-dir")
        .arg(keys_dir);
    for repo in REPOS {
        update.arg("-X").arg(format!("{mirror}/{repo}"));
    }
    let out = update.arg("update").output().context("running apk.static update")?;
    if !out.status.success() {
        bail!("APK index signature check failed:\n{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    }
    eprintln!("[ok] {} APKs and both indexes signed by the release key", downloads.len());
    Ok(())
}

fn render_lock(
    distro: &Distro,
    layer: Layer,
    release: &str,
    mirror: &str,
    key: (&str, &str),
    tools: (&str, &str, &str),
    rows: &[(&str, String, String, String)],
) -> Result<String> {
    let today = String::from_utf8(Command::new("date").arg("+%F").output()?.stdout)?;
    let mut text = format!(
        "// Generated by `cargo xtask base lock {id}` from the Alpine {release} main and\n\
         // community repositories: {what},\n\
         // as apk resolves them (dependencies, provides, install_if). Every APK\n\
         // verified against the release signing key below. Do not edit: rerun the\n\
         // command.\n\
         \n\
         fn release() {{ \"{release}\" }}\n\
         fn locked_on() {{ \"{date}\" }}\n\
         fn mirror() {{ \"{mirror}\" }}\n\
         \n\
         // The key Alpine signs the release's packages with: [file name, PEM].\n\
         fn signing_key() {{\n    [\"{key_name}\", \"{pem}\"]\n}}\n\
         \n\
         // apk itself, which installs the packages: [name, name-version, URL, SHA256].\n\
         fn apk_tools() {{\n    [\"apk-tools-static\", \"{tools_nv}\", \"{tools_url}\", \"{tools_sha}\"]\n}}\n\
         \n\
         // [name, name-version, URL, SHA256]\n\
         fn packages() {{\n    [\n",
        id = distro.id(),
        what = layer.holds(),
        date = today.trim(),
        key_name = key.0,
        pem = key.1.replace('\n', "\\n"),
        tools_nv = tools.0,
        tools_url = tools.1,
        tools_sha = tools.2,
    );
    for (name, nv, url, sha) in rows {
        text.push_str(&format!("        [\"{name}\", \"{nv}\", \"{url}\", \"{}\"],\n", sha));
    }
    text.push_str("    ]\n}\n");
    Ok(text)
}

/// The lock's `commands()`: what its packages ship as commands (their `cmd:`
/// provides). The base tree makes no BusyBox applet link for a command the
/// desktop lock ships.
fn render_commands(commands: &[String]) -> String {
    let mut text = String::from(
        "\n// The commands these packages ship (their `cmd:` provides); the base tree\n\
         // makes no BusyBox applet link for a command the desktop lock ships.\n\
         fn commands() {\n    [\n",
    );
    for command in commands {
        text.push_str(&format!("        \"{command}\",\n"));
    }
    text.push_str("    ]\n}\n");
    text
}
