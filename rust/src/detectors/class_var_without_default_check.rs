use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{Detector, FileDetector, NoOptions, per_file};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{
    base_name, children_by_field, first_line, for_each_node, named_children, subscripted,
};

pub const NAME: &str = "class-var-without-default-check";

const CLASS_DEFINITION: &str = "class_definition";
const ASSIGNMENT: &str = "assignment";
const EXPRESSION_STATEMENT: &str = "expression_statement";
const CLASS_VAR: &str = "ClassVar";
const PROTOCOL: &str = "Protocol";

struct ClassVarWithoutDefaultCheck;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| {
        Ok(ClassVarWithoutDefaultCheck)
    })
}

impl FileDetector for ClassVarWithoutDefaultCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            if node.kind() != CLASS_DEFINITION || is_protocol(file, node) {
                return;
            }
            let Some(body) = node.child_by_field_name("body") else {
                return;
            };
            let statements = body_statements(body);
            let assigned = assigned_names(file, &statements);
            let class_name = node
                .child_by_field_name("name")
                .map_or("", |name| file.text(name));
            for statement in statements {
                let Some((name, annotation)) = annotated_name(file, statement) else {
                    continue;
                };
                if assigned.contains(&name) || !is_bare_class_var(file, annotation) {
                    continue;
                }
                findings.push(
                    Finding::new(
                        first_line(statement),
                        first_line(statement),
                        format!(
                            "class {class_name} declares ClassVar {name} without a value; \
                             accessing {class_name}.{name} raises AttributeError"
                        ),
                    )
                    .suppressed_from(first_line(statement)),
                );
            }
        });
        Ok(findings)
    }
}

fn is_protocol(file: &SourceFile, class: Node<'_>) -> bool {
    class
        .child_by_field_name("superclasses")
        .is_some_and(|bases| {
            named_children(bases)
                .into_iter()
                .any(|base| base_name_of(file, base) == Some(PROTOCOL))
        })
}

fn base_name_of<'a>(file: &'a SourceFile, base: Node<'_>) -> Option<&'a str> {
    match subscripted(base) {
        Some(parameterized) => base_name(file, parameterized.value),
        None => base_name(file, base),
    }
}

fn body_statements(body: Node<'_>) -> Vec<Node<'_>> {
    named_children(body)
        .into_iter()
        .filter_map(|statement| match statement.kind() {
            EXPRESSION_STATEMENT => statement.named_child(0),
            _ => Some(statement),
        })
        .collect()
}

fn assigned_names<'a>(file: &'a SourceFile, statements: &[Node<'_>]) -> Vec<&'a str> {
    statements
        .iter()
        .filter(|statement| {
            statement.kind() == ASSIGNMENT && statement.child_by_field_name("right").is_some()
        })
        .flat_map(|statement| children_by_field(*statement, "left"))
        .filter(|target| target.kind() == "identifier")
        .map(|target| file.text(target))
        .collect()
}

fn annotated_name<'a>(file: &'a SourceFile, statement: Node<'a>) -> Option<(&'a str, Node<'a>)> {
    if statement.kind() != ASSIGNMENT {
        return None;
    }
    let target = statement.child_by_field_name("left")?;
    let annotation = statement.child_by_field_name("type")?;
    (target.kind() == "identifier").then(|| (file.text(target), annotation))
}

fn is_bare_class_var(file: &SourceFile, annotation: Node<'_>) -> bool {
    let annotated = subscripted(annotation).map_or(annotation, |parameterized| parameterized.value);
    base_name(file, annotated) == Some(CLASS_VAR)
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "class-var-without-default-check"}"#;

    #[test]
    fn bare_subscripted_class_var_is_reported_at_its_line() {
        let source = "class A:\n    x: ClassVar[int]\n";
        assert_eq!(
            check(CONFIG, source),
            [
                "a.py:2: class A declares ClassVar x without a value; accessing A.x raises AttributeError"
            ]
        );
    }

    #[test]
    fn bare_class_var_without_subscript_is_reported() {
        let source = "class A:\n    x: ClassVar\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn qualified_class_var_is_reported() {
        let source = "import typing\n\nclass A:\n    x: typing.ClassVar[int]\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn class_var_with_a_value_is_accepted() {
        let source = "class A:\n    x: ClassVar[int] = 1\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn class_var_assigned_later_in_the_body_is_accepted() {
        let source = "class A:\n    x: ClassVar[int]\n    x = 1\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn instance_annotations_without_a_value_are_accepted() {
        let source = "class A:\n    x: int\n    y: list[int]\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn annotations_outside_a_class_body_are_accepted() {
        let source = "x: ClassVar[int]\n\ndef f():\n    y: ClassVar[int]\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn protocol_classes_are_exempt() {
        let source = "class A(Protocol):\n    x: ClassVar[int]\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn subscripted_and_qualified_protocols_are_exempt() {
        let source = "class A(Protocol[T]):\n    x: ClassVar[int]\n\nclass B(typing.Protocol):\n    y: ClassVar[int]\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn a_class_with_another_base_is_not_exempt() {
        let source = "class A(Base):\n    x: ClassVar[int]\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn nested_class_is_checked_on_its_own() {
        let source = "class A:\n    class B:\n        x: ClassVar[int]\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn ignore_comment_suppresses() {
        let source = "class A:\n    x: ClassVar[int]  # ignore\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn excluded_lines_apply() {
        let config = r#"{"type": "class-var-without-default-check", "excluded_lines": ["a.py:2"]}"#;
        let source = "class A:\n    x: ClassVar[int]\n";
        assert!(check(config, source).is_empty());
    }
}
