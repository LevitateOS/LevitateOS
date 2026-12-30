//! GitHub: the release assets and the channel files of `LevitateOS/releases` (and the source
//! buckets and `index.tsv` of `LevitateOS/sources`, through the `_in` forms), through `gh`,
//! `git` and `curl`. Every call has a timeout. With a publish token (`set_token`), every `gh`
//! and `git` call uses it as `GH_TOKEN`, and git pushes over https through `gh`'s credential
//! helper.
//!
//! With `RELEASE_TRY_DIR=DIR` every command works on that folder in place of GitHub ([`trial`]).

use anyhow::{Context, Result, bail, ensure};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

pub const REPO: &str = "LevitateOS/releases";
const RAW: &str = "https://raw.githubusercontent.com/LevitateOS/releases";

static TOKEN: OnceLock<String> = OnceLock::new();

/// The folder that stands in for GitHub, from `RELEASE_TRY_DIR`: `releases.git` (a bare
/// repository with a branch `main`), the assets of a release at `OWNER/REPO/TAG/NAME`, and `keys/`
/// with the public keys that count. No command then reads the committed keys or a token, sends
/// anything, or signs with a key that is not named with `--key`.
pub fn trial() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| std::env::var_os("RELEASE_TRY_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from)).as_deref()
}

/// The folder of release `tag` of `repo` in the trial folder `dir`.
fn trial_release(dir: &Path, repo: &str, tag: &str) -> PathBuf {
    dir.join(repo).join(tag)
}

/// What a release of the trial folder keeps beside its assets.
const BODY: &str = ".body";
const DRAFT: &str = ".draft";

pub fn set_token(token: String) {
    let _ = TOKEN.set(token);
}

fn token() -> Option<&'static str> {
    TOKEN.get().map(String::as_str)
}

/// The GitHub token to use for a registry login: the publish token when one was set,
/// else the user's `gh` login. Never printed.
pub fn api_token() -> Result<String> {
    if let Some(token) = token() {
        return Ok(token.to_owned());
    }
    let output = Command::new("gh")
        .args(["auth", "token"])
        .output()
        .context("running gh auth token")?;
    ensure!(
        output.status.success(),
        "gh auth token failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    let token = String::from_utf8(output.stdout).context("gh auth token printed non-UTF-8")?;
    let token = token.trim().to_owned();
    ensure!(!token.is_empty(), "gh auth token printed no token");
    Ok(token)
}

/// The logged-in GitHub account name, for registry authentication.
pub fn github_login() -> Result<String> {
    let login = exec("gh", &["api", "user", "--jq", ".login"], None, 60)?;
    let login = login.trim().to_owned();
    ensure!(!login.is_empty(), "gh api user printed no login");
    Ok(login)
}

/// Copy a local OCI image layout archive to each of `destinations` with Skopeo, preserving the
/// archive's manifest digest (Podman recompresses the uncompressed layer and changes it), and
/// return the registry digest of each copy. Uses a temporary authentication file.
pub fn push_oci_archive(
    archive: &Path,
    destinations: &[String],
    authfile: Option<&Path>,
    seconds: u64,
) -> Result<Vec<String>> {
    let archive_text = archive.to_string_lossy().into_owned();
    let source = format!("oci-archive:{archive_text}");
    let scratch = tempfile::tempdir().context("creating a temporary folder for the image copy")?;
    let mut digests = Vec::new();
    for (index, destination) in destinations.iter().enumerate() {
        let digestfile = scratch.path().join(format!("digest-{index}"));
        let mut copy = vec![
            "copy".to_owned(),
            "--preserve-digests".to_owned(),
            "--digestfile".to_owned(),
            digestfile.to_string_lossy().into_owned(),
        ];
        if let Some(authfile) = authfile {
            copy.push("--authfile".to_owned());
            copy.push(authfile.to_string_lossy().into_owned());
        }
        copy.push(source.clone());
        copy.push(format!("docker://{destination}"));
        let args: Vec<&str> = copy.iter().map(String::as_str).collect();
        exec("skopeo", &args, None, seconds).with_context(|| format!("copying the image to {destination}"))?;
        let digest = fs::read_to_string(&digestfile)
            .with_context(|| format!("reading the pushed digest of {destination}"))?;
        let digest = digest.trim().to_owned();
        ensure!(digest.starts_with("sha256:") && digest.len() == 71, "skopeo copy wrote an invalid digest {digest:?}");
        digests.push(digest);
    }
    Ok(digests)
}

/// Run `program` under `timeout`, failing with its output on a nonzero exit.
pub fn exec(program: &str, args: &[&str], cwd: Option<&Path>, seconds: u64) -> Result<String> {
    ensure!(
        trial().is_none() || !matches!(program, "gh" | "skopeo"),
        "RELEASE_TRY_DIR is set, and this step needs {program} {}",
        args.first().copied().unwrap_or("")
    );
    let mut cmd = Command::new("timeout");
    cmd.arg(seconds.to_string()).arg(program);
    if program == "git" && token().is_some() {
        cmd.args(["-c", "credential.helper=", "-c", "credential.helper=!gh auth git-credential"]);
    }
    cmd.args(args);
    if let Some(token) = token() {
        cmd.env("GH_TOKEN", token);
    }
    if let Some(cwd) = cwd {
        cmd.current_dir(cwd);
    }
    let output = cmd.output().with_context(|| format!("running {program}"))?;
    if !output.status.success() {
        bail!(
            "{program} {} failed ({}){}\n{}",
            args.first().copied().unwrap_or(""),
            output.status,
            if output.status.code() == Some(124) { ": timed out" } else { "" },
            String::from_utf8_lossy(&output.stderr).trim_end()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn is_404(error: &anyhow::Error) -> bool {
    let text = format!("{error:#}");
    text.contains("HTTP 404") || text.contains("Not Found")
}

/// A file of the releases repository's `main` branch through the API (no CDN cache), or
/// `None` when it does not exist.
pub fn repo_file(path: &str) -> Result<Option<Vec<u8>>> {
    repo_file_in(REPO, path)
}

/// [`repo_file`] of another repository's `main`.
pub fn repo_file_in(repo: &str, path: &str) -> Result<Option<Vec<u8>>> {
    if let Some(dir) = trial().filter(|_| repo == REPO) {
        return trial_file(dir, "main", path);
    }
    let endpoint = format!("repos/{repo}/contents/{path}?ref=main");
    match exec("gh", &["api", "-H", "Accept: application/vnd.github.raw", &endpoint], None, 60) {
        Ok(text) => Ok(Some(text.into_bytes())),
        Err(error) if is_404(&error) => Ok(None),
        Err(error) => Err(error),
    }
}

/// The file `path` of the trial folder's repository at `commit`.
fn trial_file(dir: &Path, commit: &str, path: &str) -> Result<Option<Vec<u8>>> {
    let repo = dir.join("releases.git");
    ensure!(repo.is_dir(), "{} is not there", repo.display());
    let out = Command::new("git")
        .arg("--git-dir")
        .arg(repo)
        .args(["show", &format!("{commit}:{path}")])
        .output()
        .context("running git show")?;
    Ok(out.status.success().then_some(out.stdout))
}

/// The raw URL installed systems read for a file of the releases repository.
pub fn raw_url(path: &str) -> String {
    raw_url_at("main", path)
}

/// The raw URL of a file as `commit` has it.
pub fn raw_url_at(commit: &str, path: &str) -> String {
    format!("{RAW}/{commit}/{path}")
}

/// What the trial folder `dir` has for `url`; None when that is not one of its addresses.
fn trial_url(dir: &Path, url: &str) -> Result<Option<Vec<u8>>> {
    if let Some((commit, path)) = url.strip_prefix(RAW).and_then(|rest| rest.strip_prefix('/')?.split_once('/')) {
        return trial_file(dir, commit, path);
    }
    let asset = url.strip_prefix("https://github.com/").and_then(|rest| rest.split_once("/releases/download/"));
    match asset.map(|(repo, asset)| dir.join(repo).join(asset)).filter(|file| file.is_file()) {
        Some(file) => Ok(Some(fs::read(file)?)),
        None => Ok(None),
    }
}

/// The files the trial folder has for the addresses a recipe names.
pub fn trial_assets(recipe: &str) -> Vec<PathBuf> {
    let Some(dir) = trial() else {
        return Vec::new();
    };
    recipe
        .split('"')
        .filter_map(|word| word.strip_prefix("https://github.com/")?.split_once("/releases/download/"))
        .map(|(repo, asset)| dir.join(repo).join(asset))
        .filter(|file| file.is_file())
        .collect()
}

/// A URL's bytes as an installed system sees them (`curl`), or `None` on HTTP 404.
pub fn fetch_url(url: &str) -> Result<Option<Vec<u8>>> {
    if let Some(dir) = trial() {
        let found = trial_url(dir, url)?;
        // The archives of other repositories that are really there are read from there.
        if found.is_some() || url.starts_with(RAW) || url.contains(&format!("/{REPO}/")) {
            return Ok(found);
        }
    }
    let output = Command::new("timeout")
        .args(["60", "curl", "-sS", "-L", "-w", "\n%{http_code}", url])
        .output()
        .context("running curl")?;
    if !output.status.success() {
        bail!("curl {url} failed ({}): {}", output.status, String::from_utf8_lossy(&output.stderr).trim());
    }
    let mut body = output.stdout;
    let split = body.iter().rposition(|b| *b == b'\n').context("curl printed no status")?;
    let code = String::from_utf8_lossy(&body[split + 1..]).trim().to_owned();
    body.truncate(split);
    match code.as_str() {
        "200" => Ok(Some(body)),
        "404" => Ok(None),
        other => bail!("{url} answered HTTP status {other}"),
    }
}

/// One asset of a GitHub release.
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// `sha256:<hex>` as GitHub reports it, when it does.
    pub digest: Option<String>,
}

impl Asset {
    pub fn sha256(&self) -> Option<&str> {
        self.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"))
    }
}

/// The assets of release `tag`, or `None` when the release does not exist.
pub fn assets(tag: &str) -> Result<Option<Vec<Asset>>> {
    assets_in(REPO, tag)
}

/// The assets of release `tag` of `repo` (every page), or `None` when the release does not exist.
pub fn assets_in(repo: &str, tag: &str) -> Result<Option<Vec<Asset>>> {
    if let Some(dir) = trial() {
        let folder = trial_release(dir, repo, tag);
        if !folder.is_dir() {
            return Ok(None);
        }
        let mut assets = Vec::new();
        for item in fs::read_dir(&folder)? {
            let item = item?;
            let name = item.file_name().to_string_lossy().into_owned();
            if !name.starts_with('.') {
                let digest = Some(format!("sha256:{}", super::sha256_file(&item.path())?));
                assets.push(Asset { name, size: item.metadata()?.len(), digest });
            }
        }
        return Ok(Some(assets));
    }
    let Some((id, _)) = release_of(repo, tag)? else {
        return Ok(None);
    };
    let listing = format!("repos/{repo}/releases/{id}/assets?per_page=100");
    let text = exec(
        "gh",
        &["api", "--paginate", &listing, "--jq", r#".[] | [.name, (.size | tostring), (.digest // "")] | @tsv"#],
        None,
        300,
    )?;
    let mut assets = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut fields = line.split('\t');
        let (Some(name), Some(size)) = (fields.next(), fields.next()) else {
            bail!("gh api printed an asset line without a size: {line}");
        };
        let digest = fields.next().filter(|d| !d.is_empty()).map(str::to_owned);
        assets.push(Asset {
            name: name.to_owned(),
            size: size.parse().with_context(|| format!("asset {name}: size {size:?} is not a number"))?,
            digest,
        });
    }
    Ok(Some(assets))
}

/// The id of release `tag` of `repo` and whether it is a draft, or `None` when there is none.
/// The listing is read: GitHub's by-tag endpoint does not show drafts.
fn release_of(repo: &str, tag: &str) -> Result<Option<(String, bool)>> {
    let endpoint = format!("repos/{repo}/releases?per_page=100");
    let filter = format!(r#".[] | select(.tag_name == "{tag}") | "\(.id) \(.draft)""#);
    let text = exec("gh", &["api", "--paginate", &endpoint, "--jq", &filter], None, 120)?;
    let mut found = text.lines().filter(|line| !line.trim().is_empty());
    let Some(line) = found.next() else {
        return Ok(None);
    };
    ensure!(found.next().is_none(), "{repo} has more than one release {tag}; delete the extra draft on GitHub");
    let (id, draft) = line.trim().split_once(' ').with_context(|| format!("gh api printed {line:?} for {tag}"))?;
    Ok(Some((id.to_owned(), draft == "true")))
}

/// Whether release `tag` is a draft, or `None` when it does not exist.
pub fn draft(tag: &str) -> Result<Option<bool>> {
    if let Some(dir) = trial() {
        let folder = trial_release(dir, REPO, tag);
        return Ok(folder.is_dir().then(|| folder.join(DRAFT).exists()));
    }
    Ok(release_of(REPO, tag)?.map(|(_, draft)| draft))
}

/// Make the draft release `tag` public.
pub fn publish_release(tag: &str) -> Result<()> {
    eprintln!("[info] publishing the release {tag} of {REPO}");
    if let Some(dir) = trial() {
        return Ok(fs::remove_file(trial_release(dir, REPO, tag).join(DRAFT))?);
    }
    exec("gh", &["release", "edit", tag, "-R", REPO, "--draft=false"], None, 60)?;
    Ok(())
}

/// Every release tag of the repository.
pub fn tags() -> Result<Vec<String>> {
    if let Some(dir) = trial() {
        let mut tags = Vec::new();
        for item in fs::read_dir(dir.join(REPO))? {
            tags.push(item?.file_name().to_string_lossy().into_owned());
        }
        tags.sort();
        return Ok(tags);
    }
    let endpoint = format!("repos/{REPO}/releases?per_page=100");
    if let Ok(text) = exec("gh", &["api", "--paginate", "--jq", ".[].tag_name", &endpoint], None, 120) {
        return Ok(text.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect());
    }
    // A machine with no GitHub login (the build machine) still reads the public releases.
    let mut tags = Vec::new();
    for page in 1.. {
        let url = format!("https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}");
        let Some(bytes) = fetch_url(&url)? else {
            break;
        };
        let list: serde_json::Value = serde_json::from_slice(&bytes)
            .with_context(|| format!("{url} is not JSON"))?;
        let releases = list.as_array().with_context(|| format!("{url} is not a list"))?;
        if releases.is_empty() {
            break;
        }
        for release in releases {
            if let Some(tag) = release["tag_name"].as_str() {
                tags.push(tag.to_owned());
            }
        }
        if releases.len() < 100 {
            break;
        }
    }
    Ok(tags)
}

/// A repository's default branch, as GitHub reports it (not the local remote's idea).
pub fn default_branch(repo: &str) -> Result<String> {
    let endpoint = format!("repos/{repo}");
    match exec("gh", &["api", &endpoint, "--jq", ".default_branch"], None, 60) {
        Ok(text) => {
            let name = text.trim();
            ensure!(!name.is_empty(), "GitHub names no default branch for {repo}; check the repository");
            Ok(name.to_owned())
        }
        Err(error) => {
            let url = format!("https://github.com/{repo}.git");
            let text = exec("git", &["ls-remote", "--symref", &url, "HEAD"], None, 60).with_context(|| {
                format!(
                    "`gh api {endpoint} --jq .default_branch` failed ({}), and `git ls-remote --symref {url} HEAD` \
                     failed too; check that {repo} exists and that gh is logged in",
                    format!("{error:#}").lines().next().unwrap_or("")
                )
            })?;
            let name = text.lines().find_map(|line| {
                line.strip_prefix("ref: refs/heads/")
                    .and_then(|rest| rest.split_whitespace().next())
            });
            name.map(str::to_owned)
                .with_context(|| format!("`git ls-remote --symref {url} HEAD` names no default branch for {repo}"))
        }
    }
}

/// A new draft release of the releases repository: nobody sees it before [`publish_release`].
pub fn create_draft(tag: &str, body: &str) -> Result<()> {
    create(REPO, tag, body, &["--draft"])
}

pub fn create_release_in(repo: &str, tag: &str, notes: &str) -> Result<()> {
    create(repo, tag, notes, &[])
}

fn create(repo: &str, tag: &str, notes: &str, extra: &[&str]) -> Result<()> {
    eprintln!("[info] creating release {tag} in {repo}");
    if let Some(dir) = trial() {
        let folder = trial_release(dir, repo, tag);
        fs::create_dir_all(&folder)?;
        fs::write(folder.join(BODY), notes)?;
        if extra.contains(&"--draft") {
            fs::write(folder.join(DRAFT), "")?;
        }
        return Ok(());
    }
    let scratch = tempfile::tempdir()?;
    let file = scratch.path().join("notes.md");
    fs::write(&file, notes)?;
    let file = file.to_string_lossy();
    let mut args = vec!["release", "create", tag, "-R", repo, "--title", tag, "--notes-file", &file];
    args.extend_from_slice(extra);
    exec("gh", &args, None, 60)?;
    Ok(())
}

pub fn upload(tag: &str, file: &Path) -> Result<()> {
    upload_in(REPO, tag, file)
}

/// Upload `file` as the asset of its own file name, replacing one of that name.
pub fn upload_in(repo: &str, tag: &str, file: &Path) -> Result<()> {
    if let Some(dir) = trial() {
        fs::copy(file, trial_release(dir, repo, tag).join(file.file_name().context("no file name")?))?;
        return Ok(());
    }
    let size = fs::metadata(file)?.len();
    // 10 minutes plus a floor speed of 500 kB/s.
    let seconds = 600 + size / 500_000;
    exec("gh", &["release", "upload", tag, "--clobber", "-R", repo, &file.to_string_lossy()], None, seconds)?;
    Ok(())
}

/// Upload `file` as a new asset of its own file name; fails when the release already has one
/// of that name (never replaces).
pub fn upload_new_in(repo: &str, tag: &str, file: &Path) -> Result<()> {
    let size = fs::metadata(file)?.len();
    let seconds = 600 + size / 500_000;
    exec("gh", &["release", "upload", tag, "-R", repo, &file.to_string_lossy()], None, seconds)?;
    Ok(())
}

/// Delete the asset `name` of release `tag` of `repo`.
pub fn delete_asset(repo: &str, tag: &str, name: &str) -> Result<()> {
    if let Some(dir) = trial() {
        return Ok(fs::remove_file(trial_release(dir, repo, tag).join(name))?);
    }
    exec("gh", &["release", "delete-asset", tag, name, "-R", repo, "--yes"], None, 60)?;
    Ok(())
}

/// The body (notes) of release `tag` of `repo`.
pub fn release_body(repo: &str, tag: &str) -> Result<String> {
    if let Some(dir) = trial() {
        return Ok(fs::read_to_string(trial_release(dir, repo, tag).join(BODY)).unwrap_or_default());
    }
    let text = exec("gh", &["release", "view", tag, "-R", repo, "--json", "body", "--jq", ".body"], None, 60)?;
    Ok(text.trim_end_matches('\n').to_owned())
}

/// Replace the body (notes) of release `tag` of `repo`.
pub fn set_release_body(repo: &str, tag: &str, body: &str) -> Result<()> {
    if let Some(dir) = trial() {
        return Ok(fs::write(trial_release(dir, repo, tag).join(BODY), body)?);
    }
    let scratch = tempfile::tempdir()?;
    let file = scratch.path().join("notes.md");
    fs::write(&file, body)?;
    exec("gh", &["release", "edit", tag, "-R", repo, "--notes-file", &file.to_string_lossy()], None, 60)?;
    Ok(())
}

/// Download assets `names` of release `tag` into `dir`.
pub fn download(tag: &str, names: &[&str], dir: &Path, seconds: u64) -> Result<()> {
    let mut args = vec!["release", "download", tag, "-R", REPO, "--clobber", "-D"];
    let dir_text = dir.to_string_lossy().into_owned();
    args.push(&dir_text);
    for name in names {
        args.push("-p");
        args.push(name);
    }
    exec("gh", &args, None, seconds)?;
    Ok(())
}

/// A shallow clone of a repository's `main` in a new temporary folder.
pub struct Clone {
    repo: String,
    _scratch: Option<tempfile::TempDir>,
    pub dir: PathBuf,
}

/// A shallow clone of the releases repository.
pub fn clone() -> Result<Clone> {
    clone_repo(REPO)
}

pub fn clone_repo(repo: &str) -> Result<Clone> {
    let scratch = tempfile::tempdir()?;
    let dir = scratch.path().join(repo.rsplit('/').next().unwrap_or("repo"));
    clone_into(repo, &dir)?;
    Ok(Clone { repo: repo.to_owned(), _scratch: Some(scratch), dir })
}

/// A shallow clone of `repo` in the new folder `dir`.
fn clone_into(repo: &str, dir: &Path) -> Result<()> {
    if let Some(from) = trial().filter(|_| repo == REPO) {
        exec("git", &["clone", &from.join("releases.git").to_string_lossy(), &dir.to_string_lossy()], None, 120)?;
    } else if token().is_some() {
        exec(
            "git",
            &["clone", "--depth", "1", &format!("https://github.com/{repo}.git"), &dir.to_string_lossy()],
            None,
            120,
        )?;
    } else {
        exec("gh", &["repo", "clone", repo, &dir.to_string_lossy(), "--", "--depth", "1"], None, 120)?;
    }
    Ok(())
}

impl Clone {
    /// A clone of the releases repository in the new folder `dir`, which stays there.
    pub fn keep(dir: PathBuf) -> Result<Self> {
        clone_into(REPO, &dir)?;
        Self::at(dir)
    }

    /// The one [`Clone::keep`] made at `dir`.
    pub fn at(dir: PathBuf) -> Result<Self> {
        ensure!(dir.join(".git").is_dir(), "{} is not a clone of {REPO}", dir.display());
        Ok(Self { repo: REPO.to_owned(), _scratch: None, dir })
    }

    /// The commit it is at.
    pub fn head(&self) -> Result<String> {
        Ok(exec("git", &["rev-parse", "HEAD"], Some(&self.dir), 30)?.trim().to_owned())
    }

    /// Commit everything under `paths` and push it to `main`, with the commits made before;
    /// false when nothing changed.
    pub fn commit_and_push(&self, paths: &[&str], message: &str) -> Result<bool> {
        if !self.commit(paths, message)? {
            return Ok(false);
        }
        // The clone may be older than the token.
        let to = if token().is_some() { format!("https://github.com/{}.git", self.repo) } else { "origin".to_owned() };
        exec("git", &["push", &to, "HEAD:main"], Some(&self.dir), 120)
            .context("nothing of this was published; when `main` moved meanwhile, run the command again")?;
        Ok(true)
    }

    /// Commit everything under `paths`; false when nothing changed.
    pub fn commit(&self, paths: &[&str], message: &str) -> Result<bool> {
        let status = exec("git", &["status", "--porcelain", "--"].iter().chain(paths).copied().collect::<Vec<_>>(), Some(&self.dir), 30)?;
        if status.trim().is_empty() {
            return Ok(false);
        }
        exec("git", &["add", "--"].iter().chain(paths).copied().collect::<Vec<_>>(), Some(&self.dir), 30)?;
        exec("git", &["commit", "-s", "-m", message], Some(&self.dir), 30)?;
        Ok(true)
    }
}
