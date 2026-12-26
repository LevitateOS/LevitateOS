//! recfirewall: what may reach this computer, from where and why. One file, one
//! table of nftables rules, and one service that holds them.

mod answer;
mod change;
mod check;
mod file;
mod firewalld;
mod hold;
mod lock;
mod nft;
mod opening;
mod other;
mod paths;
mod rules;
mod sockets;
mod state;

use std::io::Write;
use std::process::ExitCode;

use clap::{error::ErrorKind, Args, Parser, Subcommand};
use serde::Serialize;

use answer::{Error, Kind, Step};

#[derive(Parser)]
#[command(
    name = "recfirewall",
    version,
    about = "What may reach this computer, from where and why",
    after_help = "Without a command: state."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Args)]
struct Out {
    /// Answer in JSON
    #[arg(long)]
    json: bool,
}

#[derive(Subcommand)]
enum Command {
    /// What can reach this computer now, and why
    State {
        #[command(flatten)]
        out: Out,
    },
    /// Let a port in, or stop letting it in
    Change {
        /// open or close
        action: Option<String>,
        /// 8096/tcp, 53/udp, or a range, 6000-6010/tcp
        port: Option<String>,
        /// Who may reach it: private, anywhere, multicast, or addresses with commas between them. Required for open
        #[arg(long, value_name = "WHO", allow_hyphen_values = true)]
        from: Vec<String>,
        /// What it is for, in one line. Required for open
        #[arg(long, value_name = "TEXT", allow_hyphen_values = true)]
        why: Option<String>,
        /// Say what would change, and change nothing
        #[arg(long)]
        preview: bool,
        /// Who asks: person or agent. Found out by itself for an AI in a mark
        #[arg(long, value_name = "WHO")]
        by: Option<String>,
        #[command(flatten)]
        out: Out,
    },
    /// Can a device connect to this port, and if not, what stops it?
    Check {
        /// 8096/tcp or 53/udp
        port: Option<String>,
        /// The address of the device that cannot connect
        #[arg(long, value_name = "ADDRESS", allow_hyphen_values = true)]
        from: Option<String>,
        #[command(flatten)]
        out: Out,
    },
    /// Load the file after an edit by hand
    Load {
        #[command(flatten)]
        out: Out,
    },
    /// The service: load the file and hold the rules
    Hold,
}

fn main() -> ExitCode {
    // Everybody may read what this writes, whatever the caller's shell says.
    // SAFETY: changes a number of this process.
    unsafe { libc::umask(0o022) };
    let json = std::env::args_os().any(|argument| argument == "--json");
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            print(&error.to_string());
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            let text = error.to_string();
            let first = text
                .lines()
                .next()
                .unwrap_or_default()
                .trim_start_matches("error: ");
            let next = vec![Step::command(
                "See the commands and what each takes.",
                "recfirewall --help",
            )];
            return fail(
                &Error::new(
                    Kind::WrongArgument,
                    format!("The command is not understood: {first}."),
                    next,
                ),
                json,
            );
        }
    };
    match cli.command.unwrap_or(Command::State {
        out: Out { json: false },
    }) {
        Command::State { out } => {
            let answer = state::state();
            say(&answer, out.json, || state_text(&answer))
        }
        Command::Change {
            action,
            port,
            from,
            why,
            preview,
            by,
            out,
        } => match change::change(&change::Ask {
            action,
            port,
            from,
            why,
            by,
            preview,
        }) {
            Ok(answer) => say(&answer, out.json, || answer.message.clone()),
            Err(error) => fail(&error, out.json),
        },
        Command::Check { port, from, out } => {
            match check::check(port.as_deref(), from.as_deref()) {
                Ok(answer) => say(&answer, out.json, || {
                    answer.message.clone() + &steps(&answer.next)
                }),
                Err(error) => fail(&error, out.json),
            }
        }
        Command::Load { out } => match change::load() {
            Ok(answer) => say(&answer, out.json, || answer.message.clone()),
            Err(error) => fail(&error, out.json),
        },
        Command::Hold => {
            if !paths::is_root() {
                return fail(
                    &change::needs_root("Holding the rules needs administrator rights."),
                    false,
                );
            }
            match hold::hold() {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("recfirewall: {error:#}");
                    ExitCode::FAILURE
                }
            }
        }
    }
}

fn say(answer: &impl Serialize, json: bool, text: impl Fn() -> String) -> ExitCode {
    if json {
        print(&(serde_json::to_string_pretty(answer).unwrap_or_default() + "\n"));
    } else {
        print(&(text() + "\n"));
    }
    ExitCode::SUCCESS
}

fn fail(error: &Error, json: bool) -> ExitCode {
    if json {
        print(
            &(serde_json::to_string_pretty(&serde_json::json!({ "error": error }))
                .unwrap_or_default()
                + "\n"),
        );
    } else {
        eprintln!("recfirewall: {}{}", error.message, steps(&error.next));
    }
    ExitCode::FAILURE
}

/// A reader that stops reading is no fault.
fn print(text: &str) {
    let _ = std::io::stdout().lock().write_all(text.as_bytes());
}

fn steps(next: &[Step]) -> String {
    next.iter()
        .map(|step| {
            format!(
                "\n  {}{}",
                step.say,
                step.command
                    .as_ref()
                    .map(|command| format!("\n    {command}"))
                    .unwrap_or_default()
            )
        })
        .collect()
}

fn state_text(answer: &state::Answer) -> String {
    let mut text = answer.message.clone() + &steps(&answer.next);
    let mut part = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            text += &format!("\n\n{title}\n  {}", lines.join("\n  "));
        }
    };
    let used = |program: &Option<String>| {
        program
            .clone()
            .unwrap_or_else(|| "nothing uses this now".into())
    };
    part(
        "Open",
        answer
            .open
            .iter()
            .map(|o| {
                format!(
                    "{:<16} {}, for {} ({})",
                    o.opening.port.to_string(),
                    o.opening.why,
                    o.opening.from.words(),
                    used(&o.listening)
                )
            })
            .collect(),
    );
    part(
        "Listening, but closed",
        answer
            .listening_but_closed
            .iter()
            .map(|c| format!("{:<16} {}", c.port.to_string(), c.program))
            .collect(),
    );
    part(
        "Refused in the last hour",
        answer
            .refused_lately
            .iter()
            .flatten()
            .map(|r| {
                format!(
                    "{:<16} {}, {}",
                    r.port.to_string(),
                    r.address,
                    if r.times == 1 {
                        "once".to_owned()
                    } else {
                        format!("{} times", r.times)
                    }
                )
            })
            .collect(),
    );
    part(
        "Rules of other programs",
        answer
            .other_rules
            .iter()
            .flatten()
            .map(|t| {
                let ports: Vec<String> = t.ports.iter().map(ToString::to_string).collect();
                format!(
                    "{}{}",
                    t.table,
                    if ports.is_empty() {
                        String::new()
                    } else {
                        format!(" publishes {}", ports.join(", "))
                    }
                )
            })
            .collect(),
    );
    part(
        "Not taken over from firewalld",
        answer.left_from_firewalld.clone(),
    );
    text
}
