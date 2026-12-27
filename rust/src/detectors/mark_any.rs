use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{Detector, FileDetector, NoOptions, per_file};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{first_line, for_each_node, is_within};

pub const NAME: &str = "mark-any";

const ANY: &str = "Any";
const ANNOTATION_OWNERS: [&str; 4] = [
    "typed_parameter",
    "typed_default_parameter",
    "function_definition",
    "assignment",
];

struct MarkAny;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| Ok(MarkAny))
}

impl FileDetector for MarkAny {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            if node.kind() != "identifier" || file.text(node) != ANY {
                return;
            }
            if is_within(node, &["attribute"]) {
                return;
            }
            if is_within(node, &["subscript"]) || in_annotation(node) {
                let line = first_line(node);
                findings.push(Finding::new(line, line, "Any usage detected".to_string()));
            }
        });
        Ok(findings)
    }
}

fn in_annotation(node: Node<'_>) -> bool {
    let mut outermost_type = None;
    let mut current = node.parent();
    while let Some(ancestor) = current {
        if ancestor.kind() == "type" {
            outermost_type = Some(ancestor);
        }
        current = ancestor.parent();
    }
    outermost_type
        .and_then(|annotation| annotation.parent())
        .is_some_and(|owner| ANNOTATION_OWNERS.contains(&owner.kind()))
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "mark-any"}"#;

    #[test]
    fn reports_parameters_and_returns() {
        let output = check(CONFIG, "def foo(x: Any) -> Any:\n    return x\n");
        assert_eq!(
            output,
            ["a.py:1: Any usage detected", "a.py:1: Any usage detected"]
        );
    }

    #[test]
    fn reports_any_nested_in_generics_and_unions() {
        let source =
            "def foo(x: list[Any], y: dict[Any, Any], z: Union[Any, str]) -> int | Any: ...\n";
        assert_eq!(check(CONFIG, source).len(), 5);
    }

    #[test]
    fn reports_variable_and_class_annotations() {
        let source = "class Foo:\n    x: Any\n    y: list[Any]\nz: Any = 1\n";
        assert_eq!(check(CONFIG, source).len(), 3);
    }

    #[test]
    fn attribute_access_is_not_reported() {
        let source = "import typing\ndef foo(x: typing.Any) -> list[typing.Any]: ...\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn plain_usages_are_not_reported() {
        assert!(
            check(
                CONFIG,
                "from typing import Any\nx = Any\ntype Alias = Any\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn subscripts_outside_annotations_are_reported() {
        assert_eq!(check(CONFIG, "x = cast(list[Any], y)\n").len(), 1);
    }

    #[test]
    fn ignore_comment_suppresses_the_line() {
        assert!(check(CONFIG, "x: Any = 5  # ignore\n").is_empty());
        assert_eq!(check(CONFIG, "x: Any = 5\ny: Any = 6  # ignore\n").len(), 1);
    }

    #[test]
    fn excluded_lines_filter_violations() {
        let config = r#"{"type": "mark-any", "excluded_lines": ["a.py:2"]}"#;
        assert_eq!(
            check(config, "x: Any = 5\ny: Any = 6\n"),
            ["a.py:1: Any usage detected"]
        );
    }
}
