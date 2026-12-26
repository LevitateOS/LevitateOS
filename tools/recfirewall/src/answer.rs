//! What every answer is made of: the next step, and the error.

use serde::Serialize;
use serde_json::{json, Value};

/// The call or command to go on with.
#[derive(Debug, Clone, Serialize)]
pub struct Step {
    /// One sentence.
    pub say: String,
    /// The same as a call of recmcp's tool.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub call: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl Step {
    pub fn say(say: impl Into<String>) -> Self {
        Step {
            say: say.into(),
            call: None,
            command: None,
        }
    }

    pub fn command(say: impl Into<String>, command: impl Into<String>) -> Self {
        Step {
            say: say.into(),
            call: None,
            command: Some(command.into()),
        }
    }

    pub fn state(say: impl Into<String>) -> Self {
        Step {
            say: say.into(),
            call: Some(json!({"tool": "firewall_state", "arguments": {}})),
            command: Some("recfirewall state".into()),
        }
    }

    /// A `change` with the arguments that are known.
    pub fn change(
        say: impl Into<String>,
        action: &str,
        port: &str,
        from: Option<&Value>,
        why: Option<&str>,
    ) -> Self {
        let mut arguments = json!({"action": action, "port": port});
        let mut command = format!("sudo recfirewall change {action} {port}");
        if let Some(from) = from {
            arguments["from"] = from.clone();
            let text = match from {
                Value::Array(list) => list
                    .iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join(","),
                other => other.as_str().unwrap_or_default().to_owned(),
            };
            command += &format!(" --from {text}");
        }
        if let Some(why) = why {
            arguments["why"] = why.into();
            command += &format!(" --why='{}'", why.replace('\'', "'\\''"));
        }
        Step {
            say: say.into(),
            call: Some(json!({"tool": "firewall_change", "arguments": arguments})),
            command: Some(command),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    MissingArgument,
    WrongArgument,
    /// The port to close is one part of an opening.
    PartOfOpening,
    /// The file is missing, unreadable or has a mistake.
    File,
    NeedsRoot,
    /// `nft` is missing or failed.
    Nft,
    /// The service that holds the rules does not start or answer.
    Service,
    /// The new rules did not come into force.
    NotLoaded,
    /// Another change is under way.
    Busy,
}

#[derive(Debug, Clone, Serialize)]
pub struct Error {
    pub kind: Kind,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub argument: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<usize>,
    pub next: Vec<Step>,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>, next: Vec<Step>) -> Self {
        Error {
            kind,
            message: message.into(),
            argument: None,
            line: None,
            next,
        }
    }

    pub fn argument(
        kind: Kind,
        argument: &'static str,
        message: impl Into<String>,
        next: Vec<Step>,
    ) -> Self {
        Error {
            argument: Some(argument),
            ..Error::new(kind, message, next)
        }
    }

    pub fn nft(message: impl Into<String>) -> Self {
        Error::new(
            Kind::Nft,
            message,
            vec![Step::command(
                "See whether the program nft is there and works. It comes with nftables.",
                "sudo nft list tables",
            )],
        )
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Text of somebody else, without characters that steer a terminal.
pub fn clean(text: &str) -> String {
    text.chars().filter(|c| !steers(*c)).collect()
}

/// Control characters, line breaks, and the characters that turn the direction
/// of the text after them, which can make a line read as another one.
pub fn steers(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
