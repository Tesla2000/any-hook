use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{per_file, Detector, FileDetector, NoOptions};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{first_line, for_each_node, last_line};

pub const NAME: &str = "arbitrary-types-allowed-check";

const MODEL_CONFIG: &str = "model_config";
const CONFIG_DICT: &str = "ConfigDict";
const ARBITRARY_TYPES_ALLOWED: &str = "arbitrary_types_allowed";

struct ArbitraryTypesAllowedCheck;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| {
        Ok(ArbitraryTypesAllowedCheck)
    })
}

impl FileDetector for ArbitraryTypesAllowedCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            if node.kind() != "assignment" || is_chained_tail(node) {
                return;
            }
            let (targets, value) = unchain(node);
            let assigns_model_config = targets
                .iter()
                .any(|target| target.kind() == "identifier" && file.text(*target) == MODEL_CONFIG);
            if assigns_model_config
                && value.is_some_and(|value| allows_arbitrary_types(file, value))
            {
                findings.push(Finding::new(
                    first_line(node),
                    last_line(node),
                    "arbitrary_types_allowed=True detected in model_config; use InstanceOf instead"
                        .to_string(),
                ));
            }
        });
        Ok(findings)
    }
}

fn is_chained_tail(node: Node<'_>) -> bool {
    node.parent().is_some_and(|parent| {
        parent.kind() == "assignment"
            && parent
                .child_by_field_name("right")
                .is_some_and(|right| right.id() == node.id())
    })
}

fn unchain(node: Node<'_>) -> (Vec<Node<'_>>, Option<Node<'_>>) {
    let mut targets = Vec::new();
    let mut current = node;
    loop {
        targets.extend(current.child_by_field_name("left"));
        match current.child_by_field_name("right") {
            Some(next) if next.kind() == "assignment" => current = next,
            value => return (targets, value),
        }
    }
}

fn allows_arbitrary_types(file: &SourceFile, value: Node<'_>) -> bool {
    if value.kind() != "call" {
        return false;
    }
    let is_config_dict = value
        .child_by_field_name("function")
        .is_some_and(|function| {
            function.kind() == "identifier" && file.text(function) == CONFIG_DICT
        });
    let Some(arguments) = value.child_by_field_name("arguments") else {
        return false;
    };
    is_config_dict
        && keyword_arguments(arguments).into_iter().any(|argument| {
            let name = argument.child_by_field_name("name");
            let value = argument.child_by_field_name("value");
            name.is_some_and(|name| file.text(name) == ARBITRARY_TYPES_ALLOWED)
                && value.is_some_and(|value| value.kind() == "true")
        })
}

fn keyword_arguments(arguments: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = arguments.walk();
    arguments
        .named_children(&mut cursor)
        .filter(|argument| argument.kind() == "keyword_argument")
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "arbitrary-types-allowed-check"}"#;
    const MESSAGE: &str =
        "arbitrary_types_allowed=True detected in model_config; use InstanceOf instead";

    #[test]
    fn plain_and_annotated_assignments_are_reported() {
        let source = "class A(BaseModel):\n    model_config = ConfigDict(arbitrary_types_allowed=True)\nclass B(BaseModel):\n    model_config: ClassVar[ConfigDict] = ConfigDict(extra='forbid', arbitrary_types_allowed=True)\n";
        assert_eq!(
            check(CONFIG, source),
            [format!("a.py:2: {MESSAGE}"), format!("a.py:4: {MESSAGE}")]
        );
    }

    #[test]
    fn chained_assignments_are_reported_once() {
        let source = "model_config = other = ConfigDict(arbitrary_types_allowed=True)\n";
        assert_eq!(check(CONFIG, source).len(), 1);
        let source = "other = model_config = ConfigDict(arbitrary_types_allowed=True)\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn other_forms_are_not_reported() {
        for source in [
            "model_config = ConfigDict(arbitrary_types_allowed=False)\n",
            "model_config = ConfigDict(arbitrary_types_allowed=flag)\n",
            "model_config = ConfigDict(frozen=True)\n",
            "model_config = dict(arbitrary_types_allowed=True)\n",
            "model_config = {'arbitrary_types_allowed': True}\n",
            "model_config: ClassVar[ConfigDict]\nx = ConfigDict(arbitrary_types_allowed=True)\n",
            "other: ClassVar[ConfigDict] = ConfigDict(arbitrary_types_allowed=True)\n",
            "class Config:\n    arbitrary_types_allowed = True\n",
            "model_config = ConfigDict()\n",
        ] {
            assert!(check(CONFIG, source).is_empty(), "{source}");
        }
    }

    #[test]
    fn ignore_comment_on_the_statement_suppresses() {
        let source = "model_config = ConfigDict(arbitrary_types_allowed=True)  # ignore\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn ignore_comment_elsewhere_does_not_suppress() {
        let source = "x = 1  # ignore arbitrary_types_allowed\nmodel_config = ConfigDict(arbitrary_types_allowed=True)\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }
}
