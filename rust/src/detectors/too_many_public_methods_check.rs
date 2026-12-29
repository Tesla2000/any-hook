use anyhow::Result;
use serde::Deserialize;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{Detector, FileDetector, per_file};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{
    decorated_function, decorator_expression, decorators, first_line, for_each_node,
    named_children,
};

pub const NAME: &str = "too-many-public-methods-check";

const CLASS_DEFINITION: &str = "class_definition";
const FUNCTION_DEFINITION: &str = "function_definition";
const DECORATED_DEFINITION: &str = "decorated_definition";
const PROPERTY_DECORATORS: &[&str] = &[
    "property",
    "cached_property",
    "setter",
    "getter",
    "deleter",
];

fn default_max_public_methods() -> usize {
    2
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    #[serde(default = "default_max_public_methods")]
    max_public_methods: usize,
}

struct TooManyPublicMethodsCheck {
    max_public_methods: usize,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |options: Options| {
        Ok(TooManyPublicMethodsCheck {
            max_public_methods: options.max_public_methods,
        })
    })
}

impl FileDetector for TooManyPublicMethodsCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            if node.kind() != CLASS_DEFINITION {
                return;
            }
            let methods = public_methods(file, node);
            if methods.len() <= self.max_public_methods {
                return;
            }
            let class_name = node
                .child_by_field_name("name")
                .map_or("", |name| file.text(name));
            findings.push(
                Finding::new(
                    first_line(node),
                    first_line(node),
                    format!(
                        "class {class_name} has {} public methods (max {}): {}",
                        methods.len(),
                        self.max_public_methods,
                        methods.join(", ")
                    ),
                )
                .suppressed_from(first_line(node)),
            );
        });
        Ok(findings)
    }
}

fn public_methods<'a>(file: &'a SourceFile, class: Node<'a>) -> Vec<&'a str> {
    let Some(body) = class.child_by_field_name("body") else {
        return Vec::new();
    };
    named_children(body)
        .into_iter()
        .filter(|statement| !is_property(file, *statement))
        .filter_map(function_definition)
        .filter_map(|function| function.child_by_field_name("name"))
        .map(|name| file.text(name))
        .filter(|name| !name.starts_with('_'))
        .collect()
}

fn function_definition(statement: Node<'_>) -> Option<Node<'_>> {
    match statement.kind() {
        FUNCTION_DEFINITION => Some(statement),
        DECORATED_DEFINITION => decorated_function(statement),
        _ => None,
    }
}

fn is_property(file: &SourceFile, statement: Node<'_>) -> bool {
    decorators(statement)
        .into_iter()
        .any(|decorator| is_property_decorator(file, decorator))
}

fn is_property_decorator(file: &SourceFile, decorator: Node<'_>) -> bool {
    let Some(expression) = decorator_expression(decorator) else {
        return false;
    };
    let name = match expression.kind() {
        "identifier" => Some(expression),
        "attribute" => expression.child_by_field_name("attribute"),
        _ => None,
    };
    name.is_some_and(|name| PROPERTY_DECORATORS.contains(&file.text(name)))
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "too-many-public-methods-check"}"#;

    #[test]
    fn three_public_methods_are_reported_at_the_class_line() {
        let source = "class A:\n    def a(self): ...\n    def b(self): ...\n    def c(self): ...\n";
        assert_eq!(
            check(CONFIG, source),
            ["a.py:1: class A has 3 public methods (max 2): a, b, c"]
        );
    }

    #[test]
    fn two_public_methods_are_accepted() {
        let source = "class A:\n    def a(self): ...\n    def b(self): ...\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn properties_are_not_counted() {
        let source = "class A:\n    @property\n    def a(self): ...\n    @a.setter\n    def a(self, value): ...\n    @cached_property\n    def b(self): ...\n    def c(self): ...\n    def d(self): ...\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn private_methods_and_dunders_are_not_counted() {
        let source = "class A:\n    def a(self): ...\n    def b(self): ...\n    def _c(self): ...\n    def __init__(self): ...\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn static_and_class_methods_are_counted() {
        let source = "class A:\n    @staticmethod\n    def a(): ...\n    @classmethod\n    def b(cls): ...\n    def c(self): ...\n";
        assert_eq!(
            check(CONFIG, source),
            ["a.py:1: class A has 3 public methods (max 2): a, b, c"]
        );
    }

    #[test]
    fn nested_class_methods_belong_to_the_nested_class() {
        let source = "class A:\n    def a(self): ...\n    def b(self): ...\n    class B:\n        def c(self): ...\n        def d(self): ...\n        def e(self): ...\n";
        assert_eq!(
            check(CONFIG, source),
            ["a.py:4: class B has 3 public methods (max 2): c, d, e"]
        );
    }

    #[test]
    fn max_public_methods_is_configurable() {
        let config = r#"{"type": "too-many-public-methods-check", "max_public_methods": 3}"#;
        let three = "class A:\n    def a(self): ...\n    def b(self): ...\n    def c(self): ...\n";
        let four = "class A:\n    def a(self): ...\n    def b(self): ...\n    def c(self): ...\n    def d(self): ...\n";
        assert!(check(config, three).is_empty());
        assert_eq!(check(config, four).len(), 1);
    }

    #[test]
    fn ignore_comment_on_the_class_line_suppresses() {
        let source = "class A:  # ignore\n    def a(self): ...\n    def b(self): ...\n    def c(self): ...\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn excluded_lines_apply_to_the_class_line() {
        let config =
            r#"{"type": "too-many-public-methods-check", "excluded_lines": ["a.py:1"]}"#;
        let source = "class A:\n    def a(self): ...\n    def b(self): ...\n    def c(self): ...\n";
        assert!(check(config, source).is_empty());
    }

    #[test]
    fn excluded_paths_are_skipped() {
        let config =
            r#"{"type": "too-many-public-methods-check", "excluded_paths": ["a.py"]}"#;
        let source = "class A:\n    def a(self): ...\n    def b(self): ...\n    def c(self): ...\n";
        assert!(check(config, source).is_empty());
    }
}
