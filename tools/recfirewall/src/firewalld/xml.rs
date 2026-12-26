//! As much XML as firewalld's settings need.

use std::collections::BTreeMap;

use anyhow::anyhow;

#[derive(Clone)]
pub struct Element {
    pub name: String,
    /// 0 for the outermost.
    pub depth: usize,
    pub attributes: BTreeMap<String, String>,
    /// The text right after its start.
    pub text: String,
    /// What is inside a rule, for a person to read.
    inside: String,
}

impl Element {
    pub fn get(&self, name: &str) -> &str {
        self.attributes.get(name).map_or("", |value| value.trim())
    }

    pub fn shown(&self) -> String {
        let attributes: Vec<String> = self
            .attributes
            .iter()
            .map(|(name, value)| format!(" {name}=\"{value}\""))
            .collect();
        let inside = if self.inside.is_empty() {
            String::new()
        } else {
            format!(" with {}", self.inside.trim())
        };
        format!("{}{}{inside}", self.name, attributes.concat())
    }
}

/// The elements of a settings file in the order they start.
pub fn elements(text: &str) -> anyhow::Result<Vec<Element>> {
    let mut found: Vec<Element> = Vec::new();
    // Where each open element is in `found`.
    let mut open: Vec<usize> = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        for (begin, end) in [("<!--", "-->"), ("<?", "?>"), ("<!", ">")] {
            if rest.starts_with(begin) {
                let at = rest
                    .find(end)
                    .ok_or_else(|| anyhow!("a comment has no end"))?;
                rest = &rest[at + end.len()..];
                break;
            }
        }
        if !rest.starts_with('<') || rest.starts_with("<!") || rest.starts_with("<?") {
            continue;
        }
        rest = &rest[1..];
        if let Some(after) = rest.strip_prefix('/') {
            let end = after.find('>').ok_or_else(|| anyhow!("a tag has no end"))?;
            let ended = open
                .pop()
                .ok_or_else(|| anyhow!("a tag ends that never started"))?;
            if found[ended].name != after[..end].trim() {
                return Err(anyhow!("<{}> has no end", found[ended].name));
            }
            rest = &after[end + 1..];
            continue;
        }
        let end = rest
            .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
            .ok_or_else(|| anyhow!("a tag has no end"))?;
        let mut element = Element {
            name: rest[..end].to_owned(),
            depth: open.len(),
            attributes: BTreeMap::new(),
            text: String::new(),
            inside: String::new(),
        };
        rest = rest[end..].trim_start();
        let closed = loop {
            if let Some(after) = rest.strip_prefix("/>") {
                rest = after;
                break true;
            }
            if let Some(after) = rest.strip_prefix('>') {
                rest = after;
                break false;
            }
            let (name, after) = rest
                .split_once('=')
                .ok_or_else(|| anyhow!("<{}> cannot be read", element.name))?;
            let after = after.trim_start();
            let quote = after
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\''))
                .ok_or_else(|| anyhow!("<{}> cannot be read", element.name))?;
            let (value, after) = after[1..]
                .split_once(quote)
                .ok_or_else(|| anyhow!("<{}> cannot be read", element.name))?;
            element
                .attributes
                .insert(name.trim().to_owned(), plain(value));
            rest = after.trim_start();
        };
        if open.len() > 1 {
            let shown = element.shown();
            found[open[1]].inside += &format!(" {shown}");
        }
        if !closed {
            element.text = plain(rest.split('<').next().unwrap_or_default().trim());
        }
        found.push(element);
        if !closed {
            open.push(found.len() - 1);
        }
    }
    if let Some(last) = open.last() {
        return Err(anyhow!("<{}> has no end", found[*last].name));
    }
    if found.is_empty() {
        return Err(anyhow!("it is empty"));
    }
    Ok(found)
}

fn plain(value: &str) -> String {
    value
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}
