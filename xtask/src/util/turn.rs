//! The turn: heavy jobs (compiling a product, booting VMs) run one at a time on the whole
//! computer, whoever starts them, because the SSD stalls when several run at once. A turn is
//! an flock on one file per user; the kernel frees it when its process dies, however it dies,
//! so nothing stale remains. Rust opens files close-on-exec, so no child or daemon keeps it.
//! A command started by the job that has the turn (`gate run`, `queue`) is part of that job
//! and takes none.

use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Non-empty: start without waiting for a turn.
const SKIP: &str = "XTASK_NO_QUEUE";
const REMINDER: Duration = Duration::from_secs(60);

/// A turn, held until it is dropped or the process ends.
#[must_use = "the turn ends when this is dropped"]
pub struct Turn {
    _lock: Option<File>,
}

/// Who the lock file says has the turn.
struct Holder {
    pid: u32,
    start: u64,
    what: String,
    since: u64,
}

/// This command as somebody typed it, to say what has the turn.
pub fn command_line() -> String {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    format!("cargo xtask {}", args.join(" "))
}

/// Wait until no other heavy job runs, and keep others waiting while the result lives.
pub fn take(what: &str) -> Result<Turn> {
    if std::env::var_os(SKIP).is_some_and(|value| !value.is_empty()) {
        eprintln!("[warn] {SKIP} is set: starting without waiting for a turn");
        return Ok(Turn { _lock: None });
    }
    let (path, mut file) = open()?;
    if !flock(&file, libc::LOCK_EX | libc::LOCK_NB)? {
        let holder = holder(&path);
        if holder.as_ref().is_some_and(part_of) {
            return Ok(Turn { _lock: None });
        }
        wait(&path, &file, holder)?;
    }
    let pid = std::process::id();
    let line = json!({
        "pid": pid,
        "start": stat(pid).context("reading /proc/self/stat")?.start,
        "what": what,
        "since": now(),
    });
    file.set_len(0)
        .and_then(|()| file.write_all(format!("{line}\n").as_bytes()))
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(Turn { _lock: Some(file) })
}

/// Who has the turn, or that nobody has, in one line.
pub fn status() -> Result<String> {
    let (path, file) = open()?;
    // A shared lock is refused only while somebody has the turn; it is dropped with `file`.
    if flock(&file, libc::LOCK_SH | libc::LOCK_NB)? {
        return Ok("nobody has the turn".into());
    }
    Ok(format!("the turn is taken: {}", describe(holder(&path))))
}

/// Block until the lock is ours (the kernel serves waiters in order), saying meanwhile what
/// is waited for. Ctrl-C ends the process as usual.
fn wait(path: &std::path::Path, file: &File, holder_now: Option<Holder>) -> Result<()> {
    let started = Instant::now();
    let message = |holder| {
        eprintln!(
            "waiting for a turn: {}. To start anyway: {SKIP}=1",
            describe(holder)
        );
    };
    message(holder_now);
    let (done, waiting) = channel::<()>();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            while waiting.recv_timeout(REMINDER) == Err(RecvTimeoutError::Timeout) {
                message(holder(path));
            }
        });
        let locked = flock(file, libc::LOCK_EX);
        drop(done);
        ensure!(
            locked?,
            "flock {} returned without the lock",
            path.display()
        );
        Ok(())
    })?;
    let seconds = started.elapsed().as_secs();
    let waited = if seconds < 60 {
        format!("{seconds} s")
    } else {
        format!("{} min", seconds / 60)
    };
    eprintln!("[info] got a turn after waiting {waited}");
    Ok(())
}

fn describe(holder: Option<Holder>) -> String {
    // A holder that has just got the lock may not have written its line yet.
    match holder.filter(alive) {
        Some(h) => format!(
            "{} has been running for {} min (process {})",
            h.what,
            now().saturating_sub(h.since) / 60,
            h.pid
        ),
        None => "another heavy job is running".into(),
    }
}

/// Not `$XDG_RUNTIME_DIR`: some shells lack it, and they must find the same file.
fn open() -> Result<(PathBuf, File)> {
    // SAFETY: getuid only reads the process's credentials.
    let mut dir = PathBuf::from(format!("/run/user/{}", unsafe { libc::getuid() }));
    if !dir.is_dir() {
        dir = std::env::temp_dir();
    }
    let path = dir.join("heavy-job.lock");
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .append(true)
        .open(&path)
        .with_context(|| format!("opening {}", path.display()))?;
    Ok((path, file))
}

/// Whether the lock was taken; false only with `LOCK_NB`, when somebody else holds it.
fn flock(file: &File, operation: libc::c_int) -> Result<bool> {
    loop {
        // SAFETY: flock on a descriptor `file` owns.
        if unsafe { libc::flock(file.as_raw_fd(), operation) } == 0 {
            return Ok(true);
        }
        let error = std::io::Error::last_os_error();
        match error.kind() {
            std::io::ErrorKind::Interrupted => {}
            std::io::ErrorKind::WouldBlock => return Ok(false),
            _ => return Err(error).context("locking the heavy-job lock file"),
        }
    }
}

fn holder(path: &std::path::Path) -> Option<Holder> {
    let file = File::open(path).ok()?;
    let mut bytes = vec![0; usize::try_from(file.metadata().ok()?.len()).ok()?];
    file.read_exact_at(&mut bytes, 0).ok()?;
    let line: Value = serde_json::from_slice(bytes.split(|b| *b == b'\n').next()?).ok()?;
    Some(Holder {
        pid: u32::try_from(line["pid"].as_u64()?).ok()?,
        start: line["start"].as_u64()?,
        what: line["what"].as_str()?.to_owned(),
        since: line["since"].as_u64()?,
    })
}

/// The recorded process still runs (the start time tells it from a later one with its pid).
fn alive(holder: &Holder) -> bool {
    stat(holder.pid).is_some_and(|stat| stat.start == holder.start)
}

/// The holder is this process or one of its ancestors.
fn part_of(holder: &Holder) -> bool {
    let mut pid = std::process::id();
    while pid > 0 {
        let Some(stat) = stat(pid) else {
            return false;
        };
        if pid == holder.pid {
            return stat.start == holder.start;
        }
        pid = stat.parent;
    }
    false
}

struct Stat {
    parent: u32,
    start: u64,
}

/// Fields 4 and 22 of `/proc/PID/stat`, counted from behind the process name, which may
/// itself hold spaces and parentheses.
fn stat(pid: u32) -> Option<Stat> {
    let text = fs::read(format!("/proc/{pid}/stat")).ok()?;
    let text = String::from_utf8_lossy(&text);
    let mut fields = text.rsplit_once(')')?.1.split_whitespace();
    let parent = fields.nth(1)?.parse().ok()?;
    let start = fields.nth(17)?.parse().ok()?;
    Some(Stat { parent, start })
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |age| age.as_secs())
}
