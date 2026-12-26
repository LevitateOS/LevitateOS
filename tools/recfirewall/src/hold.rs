//! The service: it loads the file when it starts and when it is told to, holds
//! the lock on the table, and sleeps in between. And what the other commands
//! ask about it and tell it.

use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::answer::{Error, Kind, Result, Step};
use crate::file::{self, Mistake};
use crate::lock::{self, Lock};
use crate::nft;
use crate::opening::Opening;
use crate::paths::paths;

/// How long the service gets to load the rules.
const LIMIT: Duration = Duration::from_secs(90);

/// What the service says about its last load, in `service.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    /// The service that wrote this.
    pid: libc::pid_t,
    /// Counts up with every load it was told to do.
    pub loads: u64,
    /// The file it read.
    pub read: Option<FileId>,
    /// Why the file is not what is in force, if it is not.
    pub problem: Option<String>,
    pub line: Option<usize>,
}

/// One version of the file: every change writes a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileId(u64, i64, i64, u64);

pub fn file_id() -> Option<FileId> {
    fs::metadata(&paths().config)
        .ok()
        .map(|m| FileId(m.ino(), m.mtime(), m.mtime_nsec(), m.len()))
}

fn report_path() -> PathBuf {
    paths().run_dir.join("service.json")
}

/// The last file that worked.
pub fn last_path() -> PathBuf {
    paths().state_dir.join("last.toml")
}

/// The openings of the last file that worked.
pub fn last() -> Option<Vec<Opening>> {
    file::parse(&file::read_text(&last_path()).ok()?).ok()
}

pub fn report() -> Option<Report> {
    serde_json::from_slice(&fs::read(report_path()).ok()?).ok()
}

/// A lock on a whole file. The running service has one, and it goes with it.
fn whole_file(kind: libc::c_int) -> libc::flock {
    // SAFETY: a struct of numbers, for which zero is a value.
    let mut lock: libc::flock = unsafe { std::mem::zeroed() };
    lock.l_type = kind as libc::c_short;
    lock.l_whence = libc::SEEK_SET as libc::c_short;
    lock
}

/// The process of the running service.
pub fn running() -> Option<libc::pid_t> {
    let file = File::open(paths().run_dir.join("service.lock")).ok()?;
    let mut lock = whole_file(libc::F_RDLCK);
    // SAFETY: `lock` is a valid struct flock that the call fills in.
    let asked = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &raw mut lock) };
    (asked == 0 && lock.l_type != libc::F_UNLCK as libc::c_short && lock.l_pid > 0)
        .then_some(lock.l_pid)
}

/// The service itself. Returns when it is told to stop.
pub fn hold() -> anyhow::Result<()> {
    // From here on the three signals wait until they are asked for.
    let signals = wait_for_signals();
    fs::create_dir_all(&paths().run_dir)?;
    fs::create_dir_all(&paths().state_dir)?;
    // Everybody may read this file, and only root may lock it.
    let alone = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o644)
        .open(paths().run_dir.join("service.lock"))?;
    let whole = whole_file(libc::F_WRLCK);
    // SAFETY: a valid descriptor and a valid struct flock.
    if unsafe { libc::fcntl(alone.as_raw_fd(), libc::F_SETLK, &raw const whole) } != 0 {
        anyhow::bail!("recfirewall already runs");
    }
    let _ = fs::remove_file(report_path());

    if let Err(error) = crate::firewalld::take_over() {
        eprintln!("The settings of firewalld were not taken over: {error:#}. The next start tries it again.");
    }

    let mut report = Report::default();
    let (mut lock, worked) = start(&mut report)?;
    say(&report)?;
    tell_systemd("READY=1");
    // After the answer: nobody waits for a slow disk.
    keep(worked);
    loop {
        // SAFETY: a valid set of signals; no details are asked for.
        match unsafe { libc::sigwaitinfo(&raw const signals, std::ptr::null_mut()) } {
            libc::SIGHUP => {
                let worked = load_again(&mut report, &mut lock);
                say(&report)?;
                keep(worked);
                if lock.is_none() {
                    // The init system starts it again, and that takes the
                    // rules over.
                    anyhow::bail!("the lock on the rules is lost");
                }
            }
            libc::SIGTERM | libc::SIGINT => return Ok(()),
            _ => {}
        }
    }
}

fn wait_for_signals() -> libc::sigset_t {
    // SAFETY: the set is filled in by sigemptyset before it is used.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&raw mut set);
        for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT] {
            libc::sigaddset(&raw mut set, signal);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, std::ptr::null_mut());
        set
    }
}

/// Loads and locks. The rules in force are the old or the new ones, never none.
fn put(openings: &[Opening]) -> std::result::Result<Lock, String> {
    nft::load(openings, &nft::remembered()).map_err(|error| error.message)?;
    lock::take().map_err(|error| {
        format!("The rules are loaded, but the kernel does not lock them: {error}.")
    })
}

/// The file; with a mistake in it, the last one that worked; without that,
/// the fixed rules, which let nothing in.
fn start(report: &mut Report) -> anyhow::Result<(Option<Lock>, Option<String>)> {
    report.pid = std::process::id().cast_signed();
    report.loads = 1;
    report.read = file_id();
    let read = file::read_text(&paths().config).and_then(|text| Ok((file::parse(&text)?, text)));
    match read {
        Ok((openings, text)) => match put(&openings) {
            Ok(lock) => return Ok((Some(lock), Some(text))),
            Err(problem) => report.problem = Some(problem),
        },
        Err(mistake) => tell(report, &mistake),
    }
    eprintln!("{}", report.problem.as_deref().unwrap_or_default());
    if let Some(Ok(lock)) = last().map(|openings| put(&openings)) {
        eprintln!("The last rules that worked are loaded.");
        return Ok((Some(lock), None));
    }
    let lock = put(&[]).map_err(anyhow::Error::msg)?;
    eprintln!("The fixed rules are loaded: nothing is open.");
    Ok((Some(lock), None))
}

/// When told to. Returns the text of the file when it is in force. With a mistake in the file, or when the kernel refuses the
/// rules, those in force stay.
fn load_again(report: &mut Report, lock: &mut Option<Lock>) -> Option<String> {
    report.loads += 1;
    report.read = file_id();
    report.problem = None;
    report.line = None;
    let read = file::read_text(&paths().config).and_then(|text| Ok((file::parse(&text)?, text)));
    let (openings, text) = match read {
        Ok(read) => read,
        Err(mistake) => {
            tell(report, &mistake);
            return None;
        }
    };
    // Only nft can replace the table, and only when nobody owns it.
    *lock = None;
    match put(&openings) {
        Ok(new) => {
            *lock = Some(new);
            Some(text)
        }
        Err(problem) => {
            eprintln!("{problem}");
            report.problem = Some(problem);
            *lock = lock::take()
                .map_err(|error| eprintln!("The kernel does not lock the rules: {error}."))
                .ok();
            None
        }
    }
}

fn tell(report: &mut Report, mistake: &Mistake) {
    let sentence = mistake.sentence();
    eprintln!("{sentence}");
    report.problem = Some(sentence);
    report.line = mistake.line;
}

fn keep(worked: Option<String>) {
    let Some(text) = worked else { return };
    // The settings of this start only are not what the next one goes back to.
    if !crate::firewalld::own_settings() {
        return;
    }
    if fs::read(last_path()).is_ok_and(|old| old == text.as_bytes()) {
        return;
    }
    if let Err(error) = file::write(&last_path(), &text) {
        eprintln!(
            "{} cannot be written: {error}. The rules are in force.",
            last_path().display()
        );
    }
}

fn say(report: &Report) -> io::Result<()> {
    // In one step, but not to the disk: it is of this start only.
    let new = report_path().with_extension("new");
    fs::write(&new, serde_json::to_string(report)?)?;
    fs::rename(&new, report_path())
}

/// systemd waits for this before the network comes up.
fn tell_systemd(state: &str) {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::net::{SocketAddr, UnixDatagram};
    let Some(name) = std::env::var_os("NOTIFY_SOCKET") else {
        return;
    };
    let address = match name.as_bytes().strip_prefix(b"@") {
        Some(name) => SocketAddr::from_abstract_name(name),
        None => SocketAddr::from_pathname(&name),
    };
    let sent = address
        .and_then(|address| UnixDatagram::unbound()?.send_to_addr(state.as_bytes(), &address));
    if let Err(error) = sent {
        eprintln!("systemd cannot be told that the rules are loaded: {error}.");
    }
}

// ------------------------------------------------------- the other commands

/// One change at a time. It goes with the returned file.
pub fn one_at_a_time() -> Result<File> {
    let failed = |error: io::Error| {
        Error::new(
            Kind::Service,
            format!("{} cannot be used: {error}.", paths().run_dir.display()),
            vec![],
        )
    };
    fs::create_dir_all(&paths().run_dir).map_err(failed)?;
    // For root alone: whoever can open it can hold the lock.
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(paths().run_dir.join("change.lock"))
        .map_err(failed)?;
    let end = Instant::now() + LIMIT;
    // SAFETY: a valid descriptor.
    while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        if Instant::now() >= end {
            return Err(Error::new(
                Kind::Busy,
                "Another change of the firewall is under way and does not finish.",
                vec![Step::state("Look at the firewall, then ask again.")],
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(file)
}

pub fn start_command() -> &'static str {
    if fs::exists("/run/systemd/system").unwrap_or(false) {
        "sudo systemctl start recfirewall"
    } else {
        "sudo rc-service recfirewall start"
    }
}

fn no_service(why: impl Into<String>) -> Error {
    let log = if fs::exists("/run/systemd/system").unwrap_or(false) {
        "sudo journalctl -b -u recfirewall"
    } else {
        "sudo rc-service recfirewall status"
    };
    Error::new(
        Kind::Service,
        why,
        vec![Step::command(
            "See why the service recfirewall does not run.",
            log,
        )],
    )
}

/// Starts the service if it does not run. Returns whether it did.
pub fn ensure_running() -> Result<bool> {
    if running().is_some() {
        return Ok(false);
    }
    let mut command = if let Some(program) = &paths().start_service {
        Command::new(program)
    } else {
        let systemd = fs::exists("/run/systemd/system").unwrap_or(false);
        let (name, arguments) = if systemd {
            ("systemctl", ["start", "recfirewall.service"])
        } else {
            ("rc-service", ["recfirewall", "start"])
        };
        let program = nft::program(name).ok_or_else(|| {
            no_service(format!(
                "The service recfirewall does not run, and {name} is not there to start it."
            ))
        })?;
        let mut command = Command::new(program);
        command.args(arguments);
        command
    };
    let ran = nft::run(&mut command, "", LIMIT)
        .map_err(|error| no_service(format!("The service recfirewall does not start: {error}.")))?;
    let end = Instant::now() + LIMIT;
    while ran.ok && Instant::now() < end {
        if running().is_some_and(|pid| report().is_some_and(|report| report.pid == pid)) {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    Err(no_service(format!(
        "The service recfirewall does not start. {}",
        crate::answer::clean(&ran.err.replace('\n', " "))
    )))
}

/// Tells the running service to load the file, and waits until it has. The
/// answer is its report; whether the rules are really in force is for the
/// caller to look at.
pub fn tell_to_load() -> Result<Report> {
    let gone = || no_service("The service recfirewall stopped while it loaded the rules.");
    let pid = running().ok_or_else(gone)?;
    let before = report().map_or(0, |report| report.loads);
    let wanted = file_id();
    // SAFETY: a signal to a process that holds the service's lock.
    if unsafe { libc::kill(pid, libc::SIGHUP) } != 0 {
        return Err(no_service(format!(
            "The service recfirewall cannot be told to load: {}.",
            io::Error::last_os_error()
        )));
    }
    let end = Instant::now() + LIMIT;
    loop {
        // A load that was already under way read the file before this change.
        if let Some(report) = report()
            .filter(|report| report.pid == pid && report.loads > before && report.read == wanted)
        {
            return Ok(report);
        }
        if running() != Some(pid) {
            return Err(gone());
        }
        if Instant::now() >= end {
            return Err(no_service("The service recfirewall does not answer."));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
