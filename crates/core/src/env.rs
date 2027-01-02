//! A small `.env` reader that follows the dotenv rules closely enough to say
//! which keys changed. `packages/viewer/src/env.ts` is its twin and decides what
//! to mask. Both are tested against `fixtures/env.json`; change them together.

use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Debug, PartialEq, Eq)]
pub struct Entry {
    /// `None` for a line that is neither an assignment nor a comment. It may be
    /// part of a secret, so its text must never be reported.
    pub key: Option<String>,
    pub value: String,
    pub commented: bool,
}

pub fn is_env_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name == ".env" || name.starts_with(".env."))
}

pub fn is_key(key: &str) -> bool {
    key.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && key.chars().all(is_key_char)
}

fn is_key_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')
}

/// Splits `KEY=value`, `export KEY=value` or `KEY: value`.
fn assignment(line: &str) -> Option<(&str, &str)> {
    let mut line = line.trim_start_matches([' ', '\t']);
    if let Some(rest) = line.strip_prefix("export")
        && rest.starts_with([' ', '\t'])
    {
        line = rest.trim_start_matches([' ', '\t']);
    }
    let end = line.find(|c| !is_key_char(c)).unwrap_or(line.len());
    let (key, rest) = line.split_at(end);
    if !is_key(key) {
        return None;
    }
    if let Some(value) = rest.trim_start_matches([' ', '\t']).strip_prefix('=') {
        return Some((key, value));
    }
    rest.strip_prefix(':')
        .filter(|value| value.starts_with([' ', '\t']))
        .map(|value| (key, value))
}

fn closes(text: &str, quote: char) -> bool {
    let mut escaped = false;
    for c in text.chars() {
        if c == quote && !escaped {
            return true;
        }
        escaped = c == '\\' && !escaped;
    }
    false
}

/// Expects `\n` line endings.
pub fn parse(text: &str) -> Vec<Entry> {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut entries = Vec::new();
    let mut after_stray = false;
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        i += 1;
        let trimmed = line.trim_matches([' ', '\t']);
        if trimmed.is_empty() {
            after_stray = false;
            continue;
        }
        if trimmed.starts_with('#') {
            after_stray = false;
            if let Some((key, value)) = assignment(trimmed.trim_start_matches('#')) {
                entries.push(Entry {
                    key: Some(key.into()),
                    value: value.trim_matches([' ', '\t']).into(),
                    commented: true,
                });
            }
            continue;
        }
        // Padding at the end of an unquoted base64 block looks like an
        // assignment. Treating it as one would report secret text as a key.
        let found = assignment(line).filter(|(_, value)| {
            let value = value.trim_matches([' ', '\t']);
            if value.is_empty() { !after_stray } else { value.chars().any(|c| c != '=') }
        });
        let Some((key, value)) = found else {
            after_stray = true;
            entries.push(Entry { key: None, value: trimmed.into(), commented: false });
            continue;
        };
        after_stray = false;
        let mut value = value.trim_matches([' ', '\t']).to_string();
        if let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'' | '`'))
            && !closes(&value[1..], quote)
            && let Some(offset) = lines[i..].iter().position(|line| closes(line, quote))
        {
            for line in &lines[i..=i + offset] {
                value.push('\n');
                value.push_str(line);
            }
            value.truncate(value.trim_end_matches([' ', '\t']).len());
            i += offset + 1;
        }
        entries.push(Entry { key: Some(key.into()), value, commented: false });
    }
    entries
}

/// Names of keys that were added, removed or given another value.
pub fn changed_keys(before: &str, after: &str) -> Vec<String> {
    fn values(entries: &[Entry]) -> HashMap<&str, Vec<&str>> {
        let mut values: HashMap<&str, Vec<&str>> = HashMap::new();
        for entry in entries.iter().filter(|e| !e.commented) {
            if let Some(key) = &entry.key {
                values.entry(key).or_default().push(&entry.value);
            }
        }
        values
    }
    let (before, after) = (parse(before), parse(after));
    let (old, new) = (values(&before), values(&after));
    let mut seen = HashSet::new();
    let mut changed = Vec::new();
    for entry in after.iter().chain(&before).filter(|e| !e.commented) {
        if let Some(key) = entry.key.as_deref()
            && seen.insert(key)
            && old.get(key) != new.get(key)
        {
            changed.push(key.to_string());
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_shared_fixtures() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/env.json")).unwrap();
        for case in cases.as_array().unwrap() {
            let actual: Vec<_> = parse(case["text"].as_str().unwrap())
                .into_iter()
                .map(|e| serde_json::json!([e.key, e.value, e.commented]))
                .collect();
            assert_eq!(&serde_json::Value::from(actual), &case["entries"], "{}", case["name"]);
        }
    }

    #[test]
    fn reports_added_changed_and_removed_keys_only() {
        let before = "A=1\nB=2\nC=3\n# D=4\n";
        let after = "A=1\nB=changed\n# D=5\nE=\n";
        assert_eq!(changed_keys(before, after), ["B", "E", "C"]);
    }

    #[test]
    fn a_repeated_key_is_reported_once() {
        assert_eq!(changed_keys("A=1\nA=2\n", "A=2\nA=1\n"), ["A"]);
        assert!(changed_keys("A=1\nB=1\nA=2\n", "A=1\nA=2\nB=1\n").is_empty());
    }

    #[test]
    fn stray_lines_are_never_reported() {
        assert!(changed_keys("K=x\n", "K=x\nstray secret\nc2VjcmV0=\nc2Vj==\n").is_empty());
    }

    #[test]
    fn recognises_env_files() {
        for name in [".env", ".env.local", "a/.env.production"] {
            assert!(is_env_file(Path::new(name)), "{name}");
        }
        for name in ["env", ".envrc", "main.rs"] {
            assert!(!is_env_file(Path::new(name)), "{name}");
        }
    }
}
