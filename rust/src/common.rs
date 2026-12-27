use anyhow::{Context, Result, bail};
use regex::{Regex, RegexBuilder};
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::glob::PathPattern;
use crate::source::SourceFile;

const DEFAULT_IGNORE_PATTERN: &str = r"#\s*ignore";
const EXCLUDED_LINES_FORMAT: &str = r"^.+:\d+(-\d+)?$";

struct LineRange {
    pattern: PathPattern,
    start: usize,
    end: usize,
}

pub struct Common {
    ignore: Regex,
    excluded_paths: Vec<PathPattern>,
    included_paths: Vec<PathPattern>,
    excluded_lines: Vec<LineRange>,
}

impl Common {
    pub fn extract(
        config: &mut Map<String, Value>,
        default_included_paths: &[&str],
    ) -> Result<Self> {
        let ignore_pattern: String =
            take(config, "ignore_pattern")?.unwrap_or_else(|| DEFAULT_IGNORE_PATTERN.to_string());
        let excluded: Vec<String> = take(config, "excluded_paths")?.unwrap_or_default();
        let included: Vec<String> = take(config, "included_paths")?.unwrap_or_else(|| {
            default_included_paths
                .iter()
                .map(ToString::to_string)
                .collect()
        });
        let excluded_lines: Vec<String> = take(config, "excluded_lines")?.unwrap_or_default();
        if !excluded.is_empty() && !included.is_empty() {
            bail!("Cannot specify both excluded_paths and included_paths");
        }
        Ok(Self {
            ignore: RegexBuilder::new(&ignore_pattern)
                .case_insensitive(true)
                .build()
                .with_context(|| format!("invalid ignore_pattern {ignore_pattern:?}"))?,
            excluded_paths: compile_patterns(&excluded)?,
            included_paths: compile_patterns(&included)?,
            excluded_lines: excluded_lines
                .iter()
                .map(|entry| parse_line_range(entry))
                .collect::<Result<_>>()?,
        })
    }

    pub fn accepts_file(&self, file: &SourceFile) -> bool {
        if !self.included_paths.is_empty() {
            return self
                .included_paths
                .iter()
                .any(|pattern| pattern.matches(&file.path));
        }
        !self
            .excluded_paths
            .iter()
            .any(|pattern| pattern.matches(&file.path))
    }

    pub fn accepts_line(&self, file: &SourceFile, line: usize) -> bool {
        !self.excluded_lines.iter().any(|range| {
            range.pattern.matches(&file.path) && (range.start..=range.end).contains(&line)
        })
    }

    pub fn is_suppressed(&self, file: &SourceFile, first_line: usize, last_line: usize) -> bool {
        (first_line..=last_line).any(|line| self.ignore.is_match(file.line(line)))
    }
}

pub fn take<T: DeserializeOwned>(config: &mut Map<String, Value>, key: &str) -> Result<Option<T>> {
    config
        .remove(key)
        .map(|value| {
            serde_json::from_value(value).with_context(|| format!("invalid value of {key}"))
        })
        .transpose()
}

fn compile_patterns(patterns: &[String]) -> Result<Vec<PathPattern>> {
    patterns
        .iter()
        .map(|pattern| PathPattern::new(pattern))
        .collect()
}

fn parse_line_range(entry: &str) -> Result<LineRange> {
    let format = Regex::new(EXCLUDED_LINES_FORMAT)?;
    if !format.is_match(entry) {
        bail!(
            "invalid excluded_lines entry {entry:?}, expected \"path_glob:line\" or \"path_glob:start-end\""
        );
    }
    let (glob, specification) = entry
        .rsplit_once(':')
        .with_context(|| format!("invalid excluded_lines entry {entry:?}"))?;
    let (start, end) = match specification.split_once('-') {
        Some((start, end)) => (start.parse()?, end.parse()?),
        None => {
            let line = specification.parse()?;
            (line, line)
        }
    };
    Ok(LineRange {
        pattern: PathPattern::new(glob)?,
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::json;

    use super::*;

    fn extract(config: Value) -> Result<Common> {
        let Value::Object(mut map) = config else {
            unreachable!()
        };
        Common::extract(&mut map, &[])
    }

    fn file(path: &str) -> SourceFile {
        SourceFile::parse(PathBuf::from(path), "x = 1  # IGNORE\ny = 2\n".into()).unwrap()
    }

    #[test]
    fn excluded_and_included_paths_conflict() {
        let error = extract(json!({
            "excluded_paths": ["a/*"],
            "included_paths": ["b/*"]
        }))
        .err()
        .unwrap();
        assert!(error.to_string().contains("Cannot specify both"));
    }

    #[test]
    fn excluded_paths_filter_files() {
        let common = extract(json!({"excluded_paths": ["tests/*"]})).unwrap();
        assert!(!common.accepts_file(&file("tests/a.py")));
        assert!(common.accepts_file(&file("src/a.py")));
    }

    #[test]
    fn included_paths_restrict_files() {
        let common = extract(json!({"included_paths": ["src/*"]})).unwrap();
        assert!(common.accepts_file(&file("src/a.py")));
        assert!(!common.accepts_file(&file("tests/a.py")));
    }

    #[test]
    fn default_included_paths_apply_when_unset() {
        let mut map = Map::new();
        let common = Common::extract(&mut map, &["tests/*"]).unwrap();
        assert!(common.accepts_file(&file("tests/a.py")));
        assert!(!common.accepts_file(&file("src/a.py")));
    }

    #[test]
    fn excluded_lines_support_single_lines_and_ranges() {
        let common = extract(json!({"excluded_lines": ["a.py:1", "b.py:2-3"]})).unwrap();
        assert!(!common.accepts_line(&file("a.py"), 1));
        assert!(common.accepts_line(&file("a.py"), 2));
        assert!(!common.accepts_line(&file("b.py"), 3));
        assert!(common.accepts_line(&file("b.py"), 4));
        assert!(common.accepts_line(&file("c.py"), 1));
    }

    #[test]
    fn malformed_excluded_lines_are_rejected() {
        assert!(extract(json!({"excluded_lines": ["no-colon"]})).is_err());
    }

    #[test]
    fn ignore_pattern_is_case_insensitive_and_configurable() {
        let default = extract(json!({})).unwrap();
        assert!(default.is_suppressed(&file("a.py"), 1, 1));
        assert!(!default.is_suppressed(&file("a.py"), 2, 2));
        let custom = extract(json!({"ignore_pattern": "#\\s*noqa"})).unwrap();
        assert!(!custom.is_suppressed(&file("a.py"), 1, 2));
    }

    #[test]
    fn ignore_pattern_must_be_a_valid_regex() {
        assert!(extract(json!({"ignore_pattern": "("})).is_err());
    }

    #[test]
    fn suppression_covers_every_line_of_a_span() {
        let common = extract(json!({})).unwrap();
        assert!(common.is_suppressed(&file("a.py"), 1, 2));
    }
}
