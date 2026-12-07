use std::collections::HashSet;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{per_file, Detector, FileDetector};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{first_line, for_each_node, last_line};

pub const NAME: &str = "forbidden-functions";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    forbidden_functions: Vec<String>,
}

struct ForbiddenFunctions {
    forbidden: HashSet<String>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |options: Options| {
        Ok(ForbiddenFunctions {
            forbidden: options.forbidden_functions.into_iter().collect(),
        })
    })
}

impl FileDetector for ForbiddenFunctions {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            if node.kind() != "call" {
                return;
            }
            let Some(function) = node.child_by_field_name("function") else {
                return;
            };
            if function.kind() != "identifier" {
                return;
            }
            let name = file.text(function);
            if self.forbidden.contains(name) {
                findings.push(Finding::new(
                    first_line(node),
                    last_line(node),
                    format!("{name} usage detected: {}", file.rendered_text(node)),
                ));
            }
        });
        Ok(findings)
    }
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::{check, check_with};

    const CONFIG: &str =
        r#"{"type": "forbidden-functions", "forbidden_functions": ["hasattr", "eval"]}"#;

    #[test]
    fn reports_calls_with_line_and_text() {
        let output = check(CONFIG, "x = 1\nif hasattr(obj, 'a'):\n    pass\n");
        assert_eq!(
            output,
            ["a.py:2: hasattr usage detected: hasattr(obj, 'a')"]
        );
    }

    #[test]
    fn nested_calls_are_all_reported() {
        let output = check(CONFIG, "eval(hasattr(a, 'b'))\n");
        assert_eq!(output.len(), 2);
    }

    #[test]
    fn calls_inside_f_strings_are_reported() {
        let output = check(CONFIG, "print(f\"{hasattr(a, 'b')}\")\n");
        assert_eq!(output.len(), 1);
    }

    #[test]
    fn attribute_calls_and_strings_are_not_reported() {
        let source = "obj.hasattr(1)\nname = 'hasattr'\nhasattr\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn empty_list_reports_nothing() {
        let config = r#"{"type": "forbidden-functions", "forbidden_functions": []}"#;
        assert!(check(config, "hasattr(a, 'b')\n").is_empty());
    }

    #[test]
    fn ignore_comment_on_any_line_of_the_call_suppresses() {
        let source = "hasattr(\n    a,  # ignore\n    'b',\n)\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn ignore_comment_on_another_statement_does_not_suppress() {
        let source = "x = 1  # ignore\nhasattr(a, 'b')\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn custom_ignore_pattern_replaces_the_default() {
        let config = r##"{"type": "forbidden-functions", "forbidden_functions": ["eval"], "ignore_pattern": "#\\s*noqa"}"##;
        assert!(check(config, "eval(x)  # NOQA\n").is_empty());
        assert_eq!(check(config, "eval(x)  # ignore\n").len(), 1);
    }

    #[test]
    fn excluded_lines_are_skipped() {
        let config = r#"{"type": "forbidden-functions", "forbidden_functions": ["eval"], "excluded_lines": ["a.py:1"]}"#;
        let output = check(config, "eval(a)\neval(b)\n");
        assert_eq!(output, ["a.py:2: eval usage detected: eval(b)"]);
    }

    #[test]
    fn excluded_paths_skip_the_file() {
        let config = r#"{"type": "forbidden-functions", "forbidden_functions": ["eval"], "excluded_paths": ["a.py"]}"#;
        assert!(check(config, "eval(a)\n").is_empty());
    }

    #[test]
    fn unknown_option_is_an_error() {
        let result = check_with(
            r#"{"type": "forbidden-functions", "forbidden_functions": [], "typo": 1}"#,
            "x = 1\n",
        );
        assert!(result.is_err());
    }

    #[test]
    fn missing_function_list_is_an_error() {
        let result = check_with(r#"{"type": "forbidden-functions"}"#, "x = 1\n");
        assert!(result.is_err());
    }
}
