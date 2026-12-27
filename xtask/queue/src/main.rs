//! `cargo queue`: the same as `cargo xtask queue`, from a program that compiles in seconds.
//! xtask links the builder and every tool, so after an edit to any of them its `queue` first
//! compiles for up to minutes, only to print one line or to start waiting.

use levitate_queue::queue;
use std::time::Duration;

const USAGE: &str = "\
Run a command when no other heavy job runs, or say who has the turn.

Usage: cargo queue [--limit MINUTES] [-- COMMAND ARG...]

  cargo queue
  cargo queue -- cargo build --release
  cargo queue --limit 30 -- ./long-check.sh

--limit ends the command (SIGTERM to its process group, SIGKILL 10 s later, exit 124) this
many minutes after its turn came. The exit status is the command's. XTASK_NO_QUEUE=1 starts
without waiting.";

fn main() {
    // Refused, as `cargo xtask queue` does, never run with a changed argument.
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| {
            arg.into_string()
                .unwrap_or_else(|arg| usage(&format!("{} is not valid UTF-8", arg.display())))
        })
        .collect();
    let (limit, command) = match parse(&args) {
        Ok(Some(parsed)) => parsed,
        Ok(None) => {
            println!("{USAGE}");
            return;
        }
        Err(message) => usage(&message),
    };
    if let Err(error) = queue::run(limit, command) {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

fn usage(message: &str) -> ! {
    eprintln!("error: {message}\n\n{USAGE}");
    std::process::exit(2);
}

type Parsed<'a> = (Option<Duration>, &'a [String]);

/// The limit and the command; `None` when help was asked for.
fn parse(args: &[String]) -> Result<Option<Parsed<'_>>, String> {
    let mut limit = None;
    let mut rest = args;
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        match first.as_str() {
            "-h" | "--help" => return Ok(None),
            "--" => {
                if rest.is_empty() {
                    return Err("no command after --".into());
                }
                return Ok(Some((limit, rest)));
            }
            "--limit" => {
                let (minutes, after) = rest.split_first().ok_or("--limit takes a number of minutes")?;
                limit = Some(queue::parse_minutes(minutes)?);
                rest = after;
            }
            other => match other.strip_prefix("--limit=") {
                Some(minutes) => limit = Some(queue::parse_minutes(minutes)?),
                None => return Err(format!("unexpected '{other}'; the command goes after --")),
            },
        }
    }
    if limit.is_some() {
        return Err("--limit needs a command after --".into());
    }
    Ok(Some((None, &[])))
}
