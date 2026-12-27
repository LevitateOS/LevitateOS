//! `queue`: run any command in a turn ([`turn`]), so jobs that are not xtask commands
//! wait with the others; without a command, say who has the turn.

use anyhow::{Context, Result, bail};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Command;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};

use crate::turn;

/// How long a command over its `--limit` has between SIGTERM and SIGKILL.
const GRACE: Duration = Duration::from_secs(10);
/// The exit status of a command ended by `--limit`, as `timeout` uses it.
const TIMED_OUT: i32 = 124;

/// The last signal this process got while its command ran.
static SIGNAL: AtomicI32 = AtomicI32::new(0);

extern "C" fn on_signal(signal: libc::c_int) {
    SIGNAL.store(signal, Ordering::SeqCst);
}

pub fn run(limit: Option<Duration>, command: &[String]) -> Result<()> {
    let Some((program, args)) = command.split_first() else {
        if limit.is_some() {
            bail!("--limit needs a command: --limit MINUTES -- COMMAND ARG...");
        }
        println!("{}", turn::status()?);
        return Ok(());
    };
    let _turn = turn::take(&command.join(" "))?;
    let mut child = Command::new(program);
    child.args(args);
    // `cargo xtask` is a `cargo run`, which describes this package in the environment. A
    // cargo started with that would build some crates anew (ring's build script reads it).
    for (name, _) in std::env::vars_os() {
        let name_text = name.to_string_lossy();
        if name_text.starts_with("CARGO_PKG_") || name_text.starts_with("CARGO_MANIFEST_") {
            child.env_remove(&name);
        }
    }
    // With a limit the command gets a process group of its own, so that what it started
    // ends with it.
    if limit.is_some() {
        child.process_group(0);
    }
    // From here on a signal must not end this process first: the turn lasts as long as the
    // command does.
    for signal in [libc::SIGINT, libc::SIGTERM, libc::SIGHUP] {
        // SAFETY: the handler only stores into an atomic; an ignored signal stays ignored.
        unsafe {
            let handler = on_signal as *const () as libc::sighandler_t;
            if libc::signal(signal, handler) == libc::SIG_IGN {
                libc::signal(signal, libc::SIG_IGN);
            }
        }
    }
    let started = Instant::now();
    let mut child = child
        .spawn()
        .with_context(|| format!("starting {program}"))?;
    let pid = libc::pid_t::try_from(child.id()).context("the command's process id")?;
    let target = if limit.is_some() { -pid } else { pid };
    let send = |signal| {
        // SAFETY: kill only takes numbers; the target is the child or its group.
        unsafe { libc::kill(target, signal) == 0 }
    };
    let mut ended: Option<Instant> = None;
    let status = loop {
        if let Some(status) = child.try_wait().context("waiting for the command")? {
            break status;
        }
        let signal = SIGNAL.swap(0, Ordering::SeqCst);
        // Without a group of its own the command got the terminal's Ctrl-C itself.
        if signal != 0 && (limit.is_some() || signal != libc::SIGINT) {
            send(signal);
        }
        match ended {
            None if limit.is_some_and(|limit| started.elapsed() >= limit) => {
                eprintln!("[fail] the time limit is over; ending {program}");
                send(libc::SIGTERM);
                ended = Some(Instant::now());
            }
            Some(at) if at.elapsed() >= GRACE => {
                send(libc::SIGKILL);
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if let Some(at) = ended {
        // Whatever else of the group outlives the command gets the rest of the grace time.
        while send(0) && at.elapsed() < GRACE {
            std::thread::sleep(Duration::from_millis(100));
        }
        send(libc::SIGKILL);
        std::process::exit(TIMED_OUT);
    }
    // The kernel frees the turn when the process ends.
    std::process::exit(
        status
            .code()
            .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)),
    );
}

/// A `--limit` value.
pub fn parse_minutes(text: &str) -> Result<Duration, String> {
    text.parse::<f64>()
        .ok()
        .filter(|minutes| *minutes > 0.0)
        .and_then(|minutes| Duration::try_from_secs_f64(minutes * 60.0).ok())
        .ok_or_else(|| format!("'{text}' is not a number of minutes above 0"))
}
