use std::path::Path;

use anyhow::{bail, Context, Result};
use regex::Regex;

pub struct PathPattern {
    absolute: bool,
    segments: Vec<Regex>,
}

impl PathPattern {
    pub fn new(pattern: &str) -> Result<Self> {
        let segments = path_segments(pattern);
        if segments.is_empty() {
            bail!("empty path pattern {pattern:?}");
        }
        Ok(Self {
            absolute: pattern.starts_with('/'),
            segments: segments
                .into_iter()
                .map(|segment| {
                    Regex::new(&translate(segment))
                        .with_context(|| format!("invalid path pattern {pattern:?}"))
                })
                .collect::<Result<_>>()?,
        })
    }

    pub fn matches(&self, path: &Path) -> bool {
        let path = path.to_string_lossy();
        let parts = path_segments(&path);
        if self.absolute {
            return path.starts_with('/')
                && parts.len() == self.segments.len()
                && self.matches_tail(&parts);
        }
        self.segments.len() <= parts.len() && self.matches_tail(&parts)
    }

    fn matches_tail(&self, parts: &[&str]) -> bool {
        self.segments
            .iter()
            .rev()
            .zip(parts.iter().rev())
            .all(|(segment, part)| segment.is_match(part))
    }
}

pub fn path_parts(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy();
    let root = text.starts_with('/').then(|| "/".to_string());
    root.into_iter()
        .chain(path_segments(&text).into_iter().map(ToString::to_string))
        .collect()
}

fn path_segments(path: &str) -> Vec<&str> {
    path.split('/')
        .filter(|segment| !segment.is_empty() && *segment != ".")
        .collect()
}

fn translate(segment: &str) -> String {
    let chars: Vec<char> = segment.chars().collect();
    let mut translated = String::from("(?s)^");
    let mut index = 0;
    while index < chars.len() {
        let current = chars[index];
        index += 1;
        match current {
            '*' => translated.push_str(".*"),
            '?' => translated.push('.'),
            '[' => match character_class(&chars, index) {
                Some((class, next)) => {
                    translated.push_str(&class);
                    index = next;
                }
                None => translated.push_str("\\["),
            },
            other => translated.push_str(&regex::escape(&other.to_string())),
        }
    }
    translated.push('$');
    translated
}

fn character_class(chars: &[char], start: usize) -> Option<(String, usize)> {
    let mut end = start;
    if chars.get(end) == Some(&'!') {
        end += 1;
    }
    if chars.get(end) == Some(&']') {
        end += 1;
    }
    while end < chars.len() && chars[end] != ']' {
        end += 1;
    }
    if end >= chars.len() {
        return None;
    }
    let body: String = chars[start..end].iter().collect();
    let body = body.replace('\\', "\\\\");
    let class = match body.strip_prefix('!') {
        Some(negated) => format!("[^{negated}]"),
        None if body.starts_with('^') || body.starts_with('[') => {
            format!("[\\{body}]")
        }
        None => format!("[{body}]"),
    };
    Some((class, end + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matches(pattern: &str, path: &str) -> bool {
        PathPattern::new(pattern).unwrap().matches(Path::new(path))
    }

    #[test]
    fn relative_patterns_match_from_the_right() {
        assert!(matches("*.py", "a/b/test.py"));
        assert!(matches("tests/*", "tests/a.py"));
        assert!(matches("tests/*", "pkg/tests/a.py"));
        assert!(matches("*/migrations/*", "app/migrations/0001.py"));
    }

    #[test]
    fn star_does_not_cross_directories() {
        assert!(!matches("src/*", "src/a/b.py"));
        assert!(!matches("tests/*", "tests/a/b.py"));
    }

    #[test]
    fn pattern_longer_than_path_does_not_match() {
        assert!(!matches("a/b/c.py", "b/c.py"));
    }

    #[test]
    fn absolute_patterns_require_the_whole_path() {
        assert!(matches("/tmp/x/test.py", "/tmp/x/test.py"));
        assert!(!matches("/x/test.py", "/tmp/x/test.py"));
        assert!(!matches("/tmp/x/test.py", "tmp/x/test.py"));
    }

    #[test]
    fn character_classes_are_supported() {
        assert!(matches("test_[ab].py", "test_a.py"));
        assert!(!matches("test_[!ab].py", "test_a.py"));
        assert!(matches("test_?.py", "test_c.py"));
    }

    #[test]
    fn literal_characters_are_escaped() {
        assert!(!matches("a+b.py", "aab.py"));
        assert!(matches("a+b.py", "a+b.py"));
    }

    #[test]
    fn path_parts_follow_pathlib() {
        assert_eq!(path_parts(Path::new("a/./b//c.py")), ["a", "b", "c.py"]);
        assert_eq!(path_parts(Path::new("/a/b")), ["/", "a", "b"]);
        assert!(path_parts(Path::new(".")).is_empty());
    }

    #[test]
    fn empty_pattern_is_rejected() {
        assert!(PathPattern::new("").is_err());
    }

    #[test]
    fn current_directory_segments_are_ignored() {
        assert!(matches("src/*", "./src/a.py"));
    }
}
