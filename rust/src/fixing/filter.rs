use std::path::Path;

use anyhow::{Result, bail};
use fancy_regex::Regex;

use crate::fixing::source::parts;

struct Glob {
    anchored: bool,
    parts: Vec<Regex>,
}

struct LineSpan {
    glob: Glob,
    start: usize,
    end: usize,
}

pub struct Filter {
    included: Vec<Glob>,
    excluded: Vec<Glob>,
    lines: Vec<LineSpan>,
}

fn translate(pattern: &str) -> Result<Regex> {
    let characters: Vec<char> = pattern.chars().collect();
    let mut translated = String::from(r"(?s)\A");
    let mut position = 0;
    while position < characters.len() {
        let character = characters[position];
        position += 1;
        match character {
            '*' => translated.push_str(".*"),
            '?' => translated.push('.'),
            '[' => match closing_bracket(&characters, position) {
                Some(end) => {
                    translated.push_str(&class(&characters[position..end]));
                    position = end + 1;
                }
                None => translated.push_str(r"\["),
            },
            other => translated.push_str(&fancy_regex::escape(&other.to_string())),
        }
    }
    translated.push_str(r"\z");
    Ok(Regex::new(&translated)?)
}

fn closing_bracket(characters: &[char], start: usize) -> Option<usize> {
    let mut position = start;
    if characters.get(position) == Some(&'!') {
        position += 1;
    }
    if characters.get(position) == Some(&']') {
        position += 1;
    }
    (position..characters.len()).find(|&index| characters[index] == ']')
}

fn class(body: &[char]) -> String {
    let negated = body.first() == Some(&'!');
    let members: String = body
        .iter()
        .skip(usize::from(negated))
        .map(|&member| match member {
            '\\' | '[' | '^' => format!("\\{member}"),
            other => other.to_string(),
        })
        .collect();
    let prefix = if negated { "^" } else { "" };
    format!("[{prefix}{members}]")
}

impl Glob {
    fn new(pattern: &str) -> Result<Self> {
        let raw = parts(Path::new(pattern));
        if raw.is_empty() {
            bail!("empty path pattern");
        }
        Ok(Self {
            anchored: pattern.starts_with('/'),
            parts: raw
                .iter()
                .map(|part| translate(part))
                .collect::<Result<_>>()?,
        })
    }

    fn matches(&self, path: &Path) -> Result<bool> {
        let candidate = parts(path);
        if candidate.len() < self.parts.len()
            || (self.anchored && candidate.len() != self.parts.len())
        {
            return Ok(false);
        }
        for (pattern, part) in self.parts.iter().rev().zip(candidate.iter().rev()) {
            if !pattern.is_match(part)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

impl LineSpan {
    fn new(entry: &str) -> Result<Self> {
        let invalid = || anyhow::anyhow!("excluded_lines entry {entry:?} is not path:line[-line]");
        let (pattern, spec) = entry.rsplit_once(':').ok_or_else(invalid)?;
        let (start, end) = spec.split_once('-').unwrap_or((spec, spec));
        Ok(Self {
            glob: Glob::new(pattern)?,
            start: start.parse().map_err(|_| invalid())?,
            end: end.parse().map_err(|_| invalid())?,
        })
    }
}

impl Filter {
    pub fn new(included: &[String], excluded: &[String], lines: &[String]) -> Result<Self> {
        if !included.is_empty() && !excluded.is_empty() {
            bail!("Cannot specify both excluded_paths and included_paths");
        }
        Ok(Self {
            included: included
                .iter()
                .map(|p| Glob::new(p))
                .collect::<Result<_>>()?,
            excluded: excluded
                .iter()
                .map(|p| Glob::new(p))
                .collect::<Result<_>>()?,
            lines: lines
                .iter()
                .map(|l| LineSpan::new(l))
                .collect::<Result<_>>()?,
        })
    }

    pub fn allows_path(&self, path: &Path) -> Result<bool> {
        if !self.included.is_empty() {
            return any_matches(&self.included, path);
        }
        Ok(!any_matches(&self.excluded, path)?)
    }

    pub fn allows_line(&self, path: &Path, line: usize) -> Result<bool> {
        Ok(!self
            .excluded_spans(path)?
            .iter()
            .any(|(start, end)| (*start..=*end).contains(&line)))
    }

    pub fn excluded_spans(&self, path: &Path) -> Result<Vec<(usize, usize)>> {
        let mut spans = Vec::new();
        for span in &self.lines {
            if span.glob.matches(path)? {
                spans.push((span.start, span.end));
            }
        }
        Ok(spans)
    }
}

fn any_matches(globs: &[Glob], path: &Path) -> Result<bool> {
    for glob in globs {
        if glob.matches(path)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, path: &str) -> bool {
        Glob::new(pattern)
            .unwrap()
            .matches(Path::new(path))
            .unwrap()
    }

    #[test]
    fn matches_from_the_right_like_pure_path() {
        assert!(matches("tests/*", "tests/a.py"));
        assert!(matches("tests/*", "/repo/tests/a.py"));
        assert!(!matches("tests/*", "tests/unit/a.py"));
        assert!(matches("test_*.py", "tests/unit/test_a.py"));
        assert!(matches("*.py", "a.py"));
        assert!(!matches("src/*", "a.py"));
    }

    #[test]
    fn absolute_patterns_cover_the_whole_path() {
        assert!(matches("/repo/a.py", "/repo/a.py"));
        assert!(!matches("/repo/a.py", "/other/repo/a.py"));
    }

    #[test]
    fn supports_character_classes() {
        assert!(matches("a[0-9].py", "a1.py"));
        assert!(!matches("a[!0-9].py", "a1.py"));
        assert!(matches("a[.py", "a[.py"));
    }
}
