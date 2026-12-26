//! `/etc/recfirewall.toml`: read with the line of every mistake, and changed
//! without touching the entries and comments that stay.

use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{fchown, MetadataExt, OpenOptionsExt};
use std::path::Path;

use toml_edit::{
    Array, ArrayOfTables, DocumentMut, ImDocument, InlineTable, Item, Table, TableLike, Value,
};

use crate::answer::{Error, Kind, Step};
use crate::hold::last_path;
use crate::opening::{check_from, check_why, quoted, From, Opening, Port, FROM_VALUES};
use crate::paths::paths;

/// The file as we ship it.
pub const SHIPPED: &str = include_str!("../data/recfirewall.toml");

/// What is wrong, and on which line. No line: with the file as a whole.
#[derive(Debug, Clone)]
pub struct Mistake {
    pub line: Option<usize>,
    pub what: String,
}

impl Mistake {
    pub fn sentence(&self) -> String {
        let file = paths().config.display();
        match self.line {
            Some(line) => format!("{file} has a mistake on line {line}: {}", self.what),
            None => format!("{file}: {}", self.what),
        }
    }

    pub fn error(&self) -> Error {
        Error {
            line: self.line,
            ..Error::new(Kind::File, self.sentence(), self.next())
        }
    }

    pub fn next(&self) -> Vec<Step> {
        let file = paths().config.display();
        let say = match self.line {
            Some(line) => format!(
                "Correct line {line} of {file}, then load it. The rules in force stay until then."
            ),
            None if !fs::exists(&paths().config).unwrap_or(true) && fs::exists(last_path()).unwrap_or(false) => {
                return vec![Step::command(
                    format!("Put {file} back as it was when it last worked, and load it. The rules in force stay until then."),
                    format!("sudo cp {} {file} && sudo recfirewall load", last_path().display()),
                )]
            }
            None => format!("Put {file} back, then load it. The rules in force stay until then."),
        };
        vec![Step::command(say, "sudo recfirewall load")]
    }
}

pub type Read<T> = Result<T, Mistake>;

pub fn read_text(path: &Path) -> Read<String> {
    let bytes = fs::read(path).map_err(|error| Mistake {
        line: None,
        what: match error.kind() {
            io::ErrorKind::NotFound => {
                "The file is not there. An empty file means that nothing is open.".into()
            }
            _ => format!("The file cannot be read: {error}."),
        },
    })?;
    String::from_utf8(bytes).map_err(|error| {
        let good = error.utf8_error().valid_up_to();
        Mistake {
            line: Some(line_at_bytes(error.as_bytes(), good)),
            what: "The text is not UTF-8.".into(),
        }
    })
}

fn line_at_bytes(text: &[u8], offset: usize) -> usize {
    1 + text[..offset.min(text.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
}

pub fn parse(text: &str) -> Read<Vec<Opening>> {
    let line = |offset: usize| Some(line_at_bytes(text.as_bytes(), offset));
    let document = ImDocument::parse(text).map_err(|error| Mistake {
        line: line(error.span().map_or(0, |span| span.start)),
        what: format!(
            "{}.",
            error
                .message()
                .trim()
                .replace('\n', ", ")
                .trim_end_matches('.')
        ),
    })?;
    let root = document.as_table();
    for (name, _) in root.iter() {
        if name != "open" {
            let at = root
                .key(name)
                .and_then(|key| key.span())
                .map_or(0, |span| span.start);
            return Err(Mistake {
                line: line(at),
                what: format!(
                    "{} is not known here. The file has [[open]] entries only.",
                    quoted(name)
                ),
            });
        }
    }
    let Some(open) = root.get("open") else {
        return Ok(Vec::new());
    };
    let start = |span: Option<std::ops::Range<usize>>| span.map_or(0, |span| span.start);
    match open {
        Item::ArrayOfTables(tables) => tables
            .iter()
            .map(|table| entry(table, start(table.span()), &line))
            .collect(),
        Item::Value(Value::Array(array)) => array
            .iter()
            .map(|value| match value {
                Value::InlineTable(table) => entry(table, start(value.span()), &line),
                other => Err(Mistake {
                    line: line(start(other.span())),
                    what: "An entry of `open` has `port`, `from` and `why`.".into(),
                }),
            })
            .collect(),
        other => Err(Mistake {
            line: line(start(other.span())),
            what: "`open` is written as [[open]].".into(),
        }),
    }
}

fn entry(table: &dyn TableLike, at: usize, line: &dyn Fn(usize) -> Option<usize>) -> Read<Opening> {
    let start = |item: &Item| item.span().map_or(at, |span| span.start);
    for (name, item) in table.iter() {
        if !["port", "from", "why", "by", "since"].contains(&name) {
            let at = table
                .key(name)
                .and_then(|key| key.span())
                .map_or_else(|| start(item), |span| span.start);
            return Err(Mistake {
                line: line(at),
                what: format!(
                    "{} is not a field. An opening has port, from, why, by and since.",
                    quoted(name)
                ),
            });
        }
    }
    let field = |name: &str| {
        table.get(name).ok_or_else(|| Mistake {
            line: line(at),
            what: format!("`{name}` is missing in this opening."),
        })
    };
    let text = |name: &str| -> Read<(String, usize)> {
        let item = field(name)?;
        let text = item.as_str().ok_or_else(|| Mistake {
            line: line(start(item)),
            what: format!("`{name}` is text between quotes."),
        })?;
        Ok((text.to_owned(), start(item)))
    };
    let wrong = |at: usize| {
        move |what: String| Mistake {
            line: line(at),
            what,
        }
    };

    let (port, at_port) = text("port")?;
    let port = Port::parse(&port).map_err(wrong(at_port))?;
    let item = field("from")?;
    let from = match item {
        Item::Value(Value::String(word)) => From::word(word.value()).ok_or_else(|| {
            wrong(start(item))(format!(
                "{} is not a value of `from`. It takes {FROM_VALUES}",
                quoted(word.value())
            ))
        })?,
        Item::Value(Value::Array(array)) => {
            for value in array {
                let at = value.span().map_or(at, |span| span.start);
                let address = value
                    .as_str()
                    .ok_or_else(|| wrong(at)("An address is text between quotes.".into()))?;
                crate::opening::Block::parse(address).map_err(wrong(at))?;
            }
            From::list(array.iter().filter_map(Value::as_str)).map_err(wrong(start(item)))?
        }
        _ => {
            return Err(wrong(start(item))(format!(
                "`from` is a word or a list. It takes {FROM_VALUES}"
            )))
        }
    };
    check_from(&port, &from).map_err(wrong(start(item)))?;
    let (why, at_why) = text("why")?;
    check_why(&why).map_err(wrong(at_why))?;
    let mut by = None;
    if table.get("by").is_some() {
        let (word, at) = text("by")?;
        if word != "person" && word != "agent" {
            return Err(wrong(at)("`by` is \"person\" or \"agent\".".into()));
        }
        by = Some(word);
    }
    let mut since = None;
    if table.get("since").is_some() {
        let (date, at) = text("since")?;
        if !is_date(&date) {
            return Err(wrong(at)(
                "`since` is a date, written as \"2026-12-26\".".into(),
            ));
        }
        since = Some(date);
    }
    Ok(Opening {
        port,
        from,
        why,
        by,
        since,
    })
}

fn is_date(text: &str) -> bool {
    text.len() == 10
        && text.bytes().enumerate().all(|(i, b)| {
            if i == 4 || i == 7 {
                b == b'-'
            } else {
                b.is_ascii_digit()
            }
        })
}

/// `text` with one more entry at the end. `text` has no mistake.
pub fn with(text: &str, opening: &Opening) -> Read<String> {
    let mut document = document(text)?;
    let from = match opening.from.json() {
        serde_json::Value::Array(list) => {
            Value::Array(list.iter().filter_map(|v| v.as_str()).collect::<Array>())
        }
        word => Value::from(word.as_str().unwrap_or_default()),
    };
    let mut fields = vec![
        ("port", Value::from(opening.port.to_string())),
        ("from", from),
        ("why", Value::from(opening.why.as_str())),
    ];
    if let Some(by) = &opening.by {
        fields.push(("by", Value::from(by.as_str())));
    }
    if let Some(since) = &opening.since {
        fields.push(("since", Value::from(since.as_str())));
    }
    if document
        .get("open")
        .is_some_and(|open| open.as_array().is_some_and(|array| array.is_empty()))
    {
        document.remove("open");
    }
    if let Some(array) = document.get_mut("open").and_then(Item::as_array_mut) {
        array.push(fields.into_iter().collect::<InlineTable>());
    } else {
        let mut table = Table::new();
        for (name, value) in fields {
            table.insert(name, Item::Value(value));
        }
        let mut above = if text.trim().is_empty() { "" } else { "\n" }.to_owned();
        if document.get("open").is_none() {
            // A file without entries is all comment, which stays above.
            let comment = document
                .trailing()
                .as_str()
                .unwrap_or_default()
                .trim_end()
                .to_owned();
            if !comment.is_empty() {
                above = format!("{comment}\n\n");
            }
            document.set_trailing("");
        }
        table.decor_mut().set_prefix(above);
        let open = document
            .entry("open")
            .or_insert(Item::ArrayOfTables(ArrayOfTables::new()));
        if let Some(tables) = open.as_array_of_tables_mut() {
            tables.push(table);
        }
    }
    Ok(document.to_string())
}

/// `text` without the entries `gone` picks, counted from 0. The comment right
/// above an entry goes with it; a comment with an empty line below it stays.
pub fn without(text: &str, gone: &dyn Fn(usize) -> bool) -> Read<String> {
    let mut document = document(text)?;
    let mut kept_comment = String::new();
    if let Some(array) = document.get_mut("open").and_then(Item::as_array_mut) {
        for index in (0..array.len()).rev().filter(|index| gone(*index)) {
            array.remove(index);
        }
    } else if let Some(tables) = document
        .get_mut("open")
        .and_then(Item::as_array_of_tables_mut)
    {
        let mut stay = ArrayOfTables::new();
        for (index, table) in tables.iter().enumerate() {
            let above = table
                .decor()
                .prefix()
                .and_then(|raw| raw.as_str())
                .unwrap_or_default()
                .to_owned();
            if gone(index) {
                // The last empty line parts what belongs to the file from
                // what belongs to this entry.
                let own = above
                    .rfind("\n\n")
                    .map_or(if above.starts_with('\n') { 1 } else { 0 }, |at| at + 2);
                kept_comment += above[..own].trim_end_matches('\n');
                if !kept_comment.is_empty() {
                    kept_comment.push('\n');
                }
                continue;
            }
            let mut table = table.clone();
            table
                .decor_mut()
                .set_prefix(join(&std::mem::take(&mut kept_comment), &above));
            stay.push(table);
        }
        if stay.is_empty() {
            document.remove("open");
        } else {
            *tables = stay;
        }
    }
    if !kept_comment.is_empty() {
        let after = document.trailing().as_str().unwrap_or_default().to_owned();
        document.set_trailing(join(&kept_comment, &after));
    }
    Ok(document.to_string())
}

/// Two pieces of comment with one empty line between them.
fn join(first: &str, second: &str) -> String {
    if first.is_empty() || second.trim().is_empty() && second.starts_with('\n') {
        return format!("{first}{second}");
    }
    format!("{first}\n{}", second.trim_start_matches('\n'))
}

fn document(text: &str) -> Read<DocumentMut> {
    text.parse().map_err(|error: toml_edit::TomlError| Mistake {
        line: None,
        what: error.message().into(),
    })
}

/// Writes `text` in one step, with the owner and the mode the file has.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let folder = path.parent().unwrap_or(Path::new("/"));
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let new = folder.join(format!(".{name}.new"));
    match fs::remove_file(&new) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let written = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&new)?;
        file.write_all(text.as_bytes())?;
        let mode = match fs::metadata(path) {
            Ok(old) => {
                if (old.uid(), old.gid()) != file.metadata().map(|new| (new.uid(), new.gid()))? {
                    fchown(&file, Some(old.uid()), Some(old.gid()))?;
                }
                old.permissions()
            }
            Err(_) => std::os::unix::fs::PermissionsExt::from_mode(0o644),
        };
        file.set_permissions(mode)?;
        file.sync_all()?;
        fs::rename(&new, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&new);
        return written;
    }
    // The rename itself reaches the disk with its folder.
    let _ = fs::File::open(folder).and_then(|folder| folder.sync_all());
    Ok(())
}
