use std::collections::HashSet;

use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{per_file, Detector, FileDetector, NoOptions};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{
    base_name, children_by_field, first_line, last_line, named_children, subscripted,
    union_operands, unwrap_type, walk, Visit,
};

pub const NAME: &str = "leaky-mapping-typing";

const LEAKY_VALUES: [&str; 2] = ["object", "Any"];
const MAPPING_NAMES: [&str; 2] = ["Mapping", "MutableMapping"];
const DICT_NAMES: [&str; 2] = ["dict", "Dict"];
const TRACKED_MODULES: [&str; 3] = ["typing", "collections.abc", "typing_extensions"];
const DICT_ARGUMENTS: usize = 2;

struct LeakyMappingTyping;

struct Names {
    leaky_values: HashSet<String>,
    mapping_names: HashSet<String>,
    dict_names: HashSet<String>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| Ok(LeakyMappingTyping))
}

impl Names {
    fn new() -> Self {
        let owned = |names: &[&str]| names.iter().map(ToString::to_string).collect();
        Self {
            leaky_values: owned(&LEAKY_VALUES),
            mapping_names: owned(&MAPPING_NAMES),
            dict_names: owned(&DICT_NAMES),
        }
    }

    fn track_import(&mut self, file: &SourceFile, statement: Node<'_>) {
        let Some(module) = statement.child_by_field_name("module_name") else {
            return;
        };
        if module.kind() != "dotted_name" || !TRACKED_MODULES.contains(&file.text(module)) {
            return;
        }
        for name in children_by_field(statement, "name") {
            let (original, local) = match name.kind() {
                "aliased_import" => (
                    name.child_by_field_name("name"),
                    name.child_by_field_name("alias"),
                ),
                _ => (Some(name), Some(name)),
            };
            let (Some(original), Some(local)) = (original, local) else {
                continue;
            };
            let (original, local) = (file.text(original), file.text(local));
            if LEAKY_VALUES.contains(&original) {
                self.leaky_values.insert(local.to_string());
            } else if MAPPING_NAMES.contains(&original) {
                self.mapping_names.insert(local.to_string());
            } else if original == "Dict" {
                self.dict_names.insert(local.to_string());
            }
        }
    }

    fn contains_leaky_type(&self, file: &SourceFile, node: Node<'_>) -> bool {
        let node = unwrap_type(node);
        if let Some(subscript) = subscripted(node) {
            let base = base_name(file, subscript.value);
            if base.is_some_and(|base| self.mapping_names.contains(base)) {
                return true;
            }
            let is_dict = base.is_some_and(|base| self.dict_names.contains(base));
            if is_dict
                && subscript.elements.len() == DICT_ARGUMENTS
                && base_name(file, subscript.elements[1])
                    .is_some_and(|value| self.leaky_values.contains(value))
            {
                return true;
            }
            return subscript
                .elements
                .iter()
                .any(|element| self.contains_leaky_type(file, *element));
        }
        if let Some((left, right)) = union_operands(node) {
            return self.contains_leaky_type(file, left) || self.contains_leaky_type(file, right);
        }
        matches!(node.kind(), "identifier" | "attribute")
            && base_name(file, node).is_some_and(|base| self.mapping_names.contains(base))
    }
}

impl FileDetector for LeakyMappingTyping {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        let mut names = Names::new();
        walk(file.root(), |event| {
            let Visit::Enter(node) = event else {
                return true;
            };
            match node.kind() {
                "import_from_statement" => {
                    names.track_import(file, node);
                    false
                }
                "function_definition" => {
                    for annotation in annotations(node) {
                        if names.contains_leaky_type(file, annotation) {
                            findings.push(Finding::new(
                                first_line(annotation),
                                last_line(annotation),
                                format!(
                                    "leaky type hint detected: {}",
                                    file.rendered_text(annotation)
                                ),
                            ));
                        }
                    }
                    true
                }
                _ => true,
            }
        });
        Ok(findings)
    }
}

fn annotations(function: Node<'_>) -> Vec<Node<'_>> {
    let parameters = function
        .child_by_field_name("parameters")
        .map(named_children)
        .unwrap_or_default();
    parameters
        .into_iter()
        .filter(|parameter| {
            matches!(
                parameter.kind(),
                "typed_parameter" | "typed_default_parameter"
            )
        })
        .filter_map(|parameter| parameter.child_by_field_name("type"))
        .chain(function.child_by_field_name("return_type"))
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "leaky-mapping-typing"}"#;

    fn flagged(source: &str) -> bool {
        !check(CONFIG, source).is_empty()
    }

    #[test]
    fn reports_the_annotation_text_and_line() {
        assert_eq!(
            check(CONFIG, "x = 1\ndef f(a: dict[str, Any]) -> None: ...\n"),
            ["a.py:2: leaky type hint detected: dict[str, Any]"]
        );
    }

    #[test]
    fn dict_with_leaky_values_in_every_signature_position() {
        for signature in [
            "def f(x: dict[str, Any]): ...",
            "def f(x: dict[str, object]): ...",
            "def f() -> dict[str, Any]: ...",
            "def f(x: Dict[str, Any]): ...",
            "def f(x: typing.Dict[str, Any]): ...",
            "def f(x: dict[str, typing.Any]): ...",
            "def f(x: dict[str, Any], /): ...",
            "def f(*, x: dict[str, Any]): ...",
            "def f(*args: dict[str, Any]): ...",
            "def f(**kwargs: dict[str, Any]): ...",
            "def f(x: dict[str, Any] = {}): ...",
            "async def f(x: dict[str, Any]): ...",
            "class A:\n    def f(self, x: dict[str, Any]): ...",
            "def outer():\n    def inner(x: dict[str, Any]): ...",
        ] {
            assert!(flagged(signature), "{signature}");
        }
    }

    #[test]
    fn mappings_are_flagged_bare_and_subscripted() {
        for annotation in [
            "Mapping[str, int]",
            "MutableMapping[str, str]",
            "Mapping",
            "MutableMapping",
            "typing.Mapping[str, int]",
            "collections.abc.Mapping[str, int]",
        ] {
            assert!(
                flagged(&format!("def f(x: {annotation}): ...")),
                "{annotation}"
            );
        }
    }

    #[test]
    fn nested_and_union_annotations_are_searched() {
        for annotation in [
            "Optional[dict[str, Any]]",
            "list[Mapping[str, str]]",
            "dict[str, Any] | None",
            "None | Mapping[str, int]",
        ] {
            assert!(
                flagged(&format!("def f(x: {annotation}): ...")),
                "{annotation}"
            );
        }
    }

    #[test]
    fn imports_from_tracked_modules_add_aliases() {
        let cases = [
            "from typing import Any as A\ndef f(x: dict[str, A]): ...",
            "from typing import Dict as D\ndef f(x: D[str, Any]): ...",
            "from collections.abc import Mapping as M\ndef f(x: M): ...",
            "from typing import MutableMapping as MM\ndef f(x: MM[str, int]): ...",
            "from typing_extensions import Any as A\ndef f(x: dict[str, A]): ...",
            "from typing import *\ndef f(x: dict[str, Any]): ...",
        ];
        for source in cases {
            assert!(flagged(source), "{source}");
        }
    }

    #[test]
    fn aliases_from_other_modules_are_not_tracked() {
        assert!(!flagged(
            "from mymodule import Any as A\ndef f(x: dict[str, A]): ..."
        ));
        assert!(!flagged(
            "from . import Any as A\ndef f(x: dict[str, A]): ..."
        ));
    }

    #[test]
    fn aliases_apply_only_after_their_import() {
        let source = "def f(x: dict[str, A]): ...\nfrom typing import Any as A\n";
        assert!(!flagged(source));
    }

    #[test]
    fn precise_annotations_are_not_flagged() {
        for source in [
            "def f(x: dict[str, int]): ...",
            "def f(x: dict[str, User]): ...",
            "def f(x: Any): ...",
            "def f(x: object): ...",
            "x: dict[str, Any] = {}",
            "def f() -> Callable[..., str]: ...",
            "def f(x, y): ...",
            "def f(x: dict[str]): ...",
            "def f(x: dict[str, int | str]): ...",
            "def f(x: 'dict[str, Any]'): ...",
        ] {
            assert!(!flagged(source), "{source}");
        }
    }

    #[test]
    fn one_finding_per_leaky_annotation() {
        let source = "def f(x: dict[str, Any], y: Mapping[str, int]) -> Mapping: ...\n";
        assert_eq!(check(CONFIG, source).len(), 3);
    }

    #[test]
    fn ignore_comment_on_the_annotation_line_suppresses() {
        assert!(!flagged(
            "def f(x: dict[str, Any]) -> None:  # ignore\n    ...\n"
        ));
        assert!(!flagged(
            "def f(\n    x: dict[str, Any],  # ignore\n) -> None: ...\n"
        ));
    }

    #[test]
    fn ignore_comment_on_another_line_does_not_suppress() {
        assert!(flagged(
            "def f(  # ignore\n    x: dict[str, Any],\n) -> None: ...\n"
        ));
    }
}
