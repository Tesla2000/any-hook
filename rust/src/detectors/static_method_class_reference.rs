use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{Detector, FileDetector, NoOptions, per_file};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{
    Visit, decorated_function, decorator_expression, decorators, first_line, for_each_node, walk,
};

pub const NAME: &str = "static-method-class-reference";

const STATIC_METHOD: &str = "staticmethod";
const TYPE_CHECKS: &[&str] = &["isinstance", "issubclass"];

struct StaticMethodClassReference;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| {
        Ok(StaticMethodClassReference)
    })
}

impl FileDetector for StaticMethodClassReference {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |decorated| {
            let Some(function) = decorated_function(decorated) else {
                return;
            };
            let Some(decorator) = decorators(decorated)
                .into_iter()
                .find(|decorator| is_static_method(file, *decorator))
            else {
                return;
            };
            let Some(class_name) = enclosing_class_name(file, decorated) else {
                return;
            };
            let Some(body) = function.child_by_field_name("body") else {
                return;
            };
            if !references_name(file, body, class_name) {
                return;
            }
            let name = function
                .child_by_field_name("name")
                .map_or("", |name| file.text(name));
            findings.push(
                Finding::new(
                    first_line(function),
                    first_line(decorator),
                    format!(
                        "static method {name} references its class {class_name}; use a classmethod with cls"
                    ),
                )
                .suppressed_from(first_line(decorator)),
            );
        });
        Ok(findings)
    }
}

fn is_static_method(file: &SourceFile, decorator: Node<'_>) -> bool {
    let Some(expression) = decorator_expression(decorator) else {
        return false;
    };
    let name = match expression.kind() {
        "identifier" => Some(expression),
        "attribute" => expression.child_by_field_name("attribute"),
        _ => None,
    };
    name.is_some_and(|name| file.text(name) == STATIC_METHOD)
}

fn enclosing_class_name<'a>(file: &'a SourceFile, decorated: Node<'_>) -> Option<&'a str> {
    let block = decorated.parent().filter(|node| node.kind() == "block")?;
    let class = block
        .parent()
        .filter(|node| node.kind() == "class_definition")?;
    class
        .child_by_field_name("name")
        .map(|name| file.text(name))
}

fn references_name(file: &SourceFile, body: Node<'_>, class_name: &str) -> bool {
    let mut found = false;
    walk(body, |event| {
        let Visit::Enter(node) = event else {
            return true;
        };
        if node.kind() == "class_definition" {
            return false;
        }
        if node.kind() == "identifier"
            && file.text(node) == class_name
            && !is_label(node)
            && !is_type_check_argument(file, node)
        {
            found = true;
        }
        !found
    });
    found
}

fn is_type_check_argument(file: &SourceFile, identifier: Node<'_>) -> bool {
    let Some(arguments) = identifier
        .parent()
        .filter(|parent| parent.kind() == "argument_list")
    else {
        return false;
    };
    let Some(call) = arguments
        .parent()
        .filter(|parent| parent.kind() == "call")
    else {
        return false;
    };
    call.child_by_field_name("function")
        .is_some_and(|function| TYPE_CHECKS.contains(&file.text(function)))
}

fn is_label(identifier: Node<'_>) -> bool {
    let Some(parent) = identifier.parent() else {
        return false;
    };
    let label_field = match parent.kind() {
        "attribute" => "attribute",
        "keyword_argument" => "name",
        _ => return false,
    };
    parent
        .child_by_field_name(label_field)
        .is_some_and(|label| label.id() == identifier.id())
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "static-method-class-reference"}"#;

    fn method(decorator: &str, body: &str) -> String {
        format!(
            "class Slots:\n    {decorator}\n    def run(value):\n        {body}\n    def other(self):\n        return Slots\n"
        )
    }

    #[test]
    fn calling_a_sibling_by_class_name_is_reported_at_the_definition() {
        assert_eq!(
            check(CONFIG, &method("@staticmethod", "return Slots.other(value)")),
            ["a.py:3: static method run references its class Slots; use a classmethod with cls"]
        );
    }

    #[test]
    fn construction_of_the_class_is_reported() {
        assert_eq!(
            check(CONFIG, &method("@staticmethod", "return Slots()")).len(),
            1
        );
    }

    #[test]
    fn type_checks_against_the_class_are_accepted() {
        for body in [
            "return isinstance(value, Slots)",
            "return issubclass(value, Slots)",
        ] {
            assert!(check(CONFIG, &method("@staticmethod", body)).is_empty(), "{body}");
        }
    }

    #[test]
    fn references_in_nested_functions_are_reported() {
        let body = "return [Slots.other(item) for item in value]";
        assert_eq!(check(CONFIG, &method("@staticmethod", body)).len(), 1);
    }

    #[test]
    fn attribute_decorators_are_checked() {
        let source = "class Slots:\n    @builtins.staticmethod\n    def run():\n        return Slots.x\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn static_methods_without_the_class_name_are_accepted() {
        assert!(check(CONFIG, &method("@staticmethod", "return value + 1")).is_empty());
    }

    #[test]
    fn other_classes_are_accepted() {
        let body = "return Other.helper(value) if isinstance(value, Other) else None";
        assert!(check(CONFIG, &method("@staticmethod", body)).is_empty());
    }

    #[test]
    fn classmethods_and_instance_methods_are_accepted() {
        assert!(check(CONFIG, &method("@classmethod", "return Slots.x")).is_empty());
        assert!(check(CONFIG, &method("", "return Slots.x")).is_empty());
    }

    #[test]
    fn labels_named_like_the_class_are_accepted() {
        for body in ["return value.Slots", "return build(Slots=value)"] {
            assert!(check(CONFIG, &method("@staticmethod", body)).is_empty(), "{body}");
        }
    }

    #[test]
    fn nested_classes_are_not_inspected() {
        let body = "class Inner:\n            x = Slots\n        return Inner";
        assert!(check(CONFIG, &method("@staticmethod", body)).is_empty());
    }

    #[test]
    fn module_level_static_methods_are_ignored() {
        let source = "@staticmethod\ndef run():\n    return Slots\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn a_static_method_of_a_nested_class_belongs_to_that_class() {
        let source = "class Outer:\n    class Inner:\n        @staticmethod\n        def run():\n            return Outer.x\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn ignore_comment_on_the_decorator_suppresses() {
        let source = method("@staticmethod  # ignore", "return Slots.other(value)");
        assert!(check(CONFIG, &source).is_empty());
    }

    #[test]
    fn excluded_lines_apply_to_the_decorator_line() {
        let config =
            r#"{"type": "static-method-class-reference", "excluded_lines": ["a.py:2-3"]}"#;
        assert!(check(config, &method("@staticmethod", "return Slots.other(value)")).is_empty());
    }
}
