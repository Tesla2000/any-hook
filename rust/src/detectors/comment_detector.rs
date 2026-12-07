use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{per_file, Detector, FileDetector};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{first_line, for_each_node};

pub const NAME: &str = "comment-detector";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    patterns: Vec<String>,
}

struct CommentDetector {
    patterns: Vec<Regex>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |options: Options| {
        Ok(CommentDetector {
            patterns: options
                .patterns
                .iter()
                .map(|pattern| {
                    Regex::new(pattern).with_context(|| format!("invalid pattern {pattern:?}"))
                })
                .collect::<Result<_>>()?,
        })
    })
}

impl FileDetector for CommentDetector {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            if node.kind() != "comment" {
                return;
            }
            let text = file.text(node);
            if self.patterns.iter().any(|pattern| pattern.is_match(text)) {
                findings.push(Finding::unsuppressible(
                    first_line(node),
                    format!("Forbidden comment detected: {text}"),
                ));
            }
        });
        Ok(findings)
    }
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::{check, check_with};

    const CONFIG: &str = r#"{"type": "comment-detector", "patterns": ["TODO"]}"#;

    #[test]
    fn reports_inline_and_standalone_comments() {
        let source = "# TODO: a\nx = 1  # TODO: b\n";
        assert_eq!(
            check(CONFIG, source),
            [
                "a.py:1: Forbidden comment detected: # TODO: a",
                "a.py:2: Forbidden comment detected: # TODO: b"
            ]
        );
    }

    #[test]
    fn any_pattern_may_match() {
        let config = r#"{"type": "comment-detector", "patterns": ["TODO", "FIXME"]}"#;
        assert_eq!(check(config, "x = 1  # FIXME\n").len(), 1);
    }

    #[test]
    fn patterns_are_regular_expressions() {
        let config = r#"{"type": "comment-detector", "patterns": ["TODO\\(\\w+\\)"]}"#;
        assert_eq!(check(config, "x = 1  # TODO(alice): y\n").len(), 1);
        assert!(check(config, "x = 1  # TODO: y\n").is_empty());
    }

    #[test]
    fn matching_is_case_sensitive() {
        assert!(check(CONFIG, "x = 1  # todo\n").is_empty());
    }

    #[test]
    fn strings_are_not_comments() {
        assert!(check(CONFIG, "x = '# TODO'\n").is_empty());
    }

    #[test]
    fn ignore_pattern_does_not_suppress_comments() {
        assert_eq!(check(CONFIG, "x = 1  # TODO ignore\n").len(), 1);
    }

    #[test]
    fn no_patterns_reports_nothing() {
        let config = r#"{"type": "comment-detector", "patterns": []}"#;
        assert!(check(config, "x = 1  # TODO\n").is_empty());
    }

    #[test]
    fn invalid_pattern_is_an_error() {
        let config = r#"{"type": "comment-detector", "patterns": ["("]}"#;
        assert!(check_with(config, "x = 1\n").is_err());
    }
}
