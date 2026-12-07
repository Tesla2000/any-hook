use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{per_file, Detector, FileDetector, NoOptions};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{
    decorated_function, decorator_expression, decorators, first_line, for_each_node,
    named_children, walk, Visit,
};

pub const NAME: &str = "model-validator-return-check";

const MODEL_VALIDATOR: &str = "model_validator";

struct ModelValidatorReturnCheck;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| {
        Ok(ModelValidatorReturnCheck)
    })
}

impl FileDetector for ModelValidatorReturnCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |decorated| {
            let Some(function) = decorated_function(decorated) else {
                return;
            };
            let Some(decorator) = decorators(decorated)
                .into_iter()
                .find(|decorator| is_model_validator(file, *decorator))
            else {
                return;
            };
            if returns_value(function) {
                return;
            }
            let name = function
                .child_by_field_name("name")
                .map_or("", |name| file.text(name));
            findings.push(
                Finding::new(
                    first_line(function),
                    first_line(decorator),
                    format!("model_validator {name} does not return a value"),
                )
                .suppressed_from(first_line(decorator)),
            );
        });
        Ok(findings)
    }
}

fn is_model_validator(file: &SourceFile, decorator: Node<'_>) -> bool {
    let Some(call) = decorator_expression(decorator).filter(|e| e.kind() == "call") else {
        return false;
    };
    let Some(callee) = call.child_by_field_name("function") else {
        return false;
    };
    let name = match callee.kind() {
        "identifier" => Some(callee),
        "attribute" => callee.child_by_field_name("attribute"),
        _ => None,
    };
    name.is_some_and(|name| file.text(name) == MODEL_VALIDATOR)
}

fn returns_value(function: Node<'_>) -> bool {
    let Some(body) = function.child_by_field_name("body") else {
        return false;
    };
    let mut returns = Vec::new();
    walk(body, |event| match event {
        Visit::Enter(node) => {
            match node.kind() {
                "function_definition" | "class_definition" => return false,
                "return_statement" => returns.push(node),
                _ => {}
            }
            true
        }
        Visit::Leave(_) => true,
    });
    !returns.is_empty()
        && returns.iter().all(|statement| {
            named_children(*statement)
                .iter()
                .any(|child| child.kind() != "comment")
        })
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "model-validator-return-check"}"#;

    fn validator(body: &str) -> String {
        format!(
            "class Model(BaseModel):\n    @model_validator(mode=\"after\")\n    def check(self):\n{body}"
        )
    }

    #[test]
    fn missing_return_is_reported_at_the_definition() {
        assert_eq!(
            check(CONFIG, &validator("        pass\n")),
            ["a.py:3: model_validator check does not return a value"]
        );
    }

    #[test]
    fn returning_a_value_is_enough() {
        assert!(check(CONFIG, &validator("        return self\n")).is_empty());
        let branch = "        if self.a:\n            return self\n        raise ValueError()\n";
        assert!(check(CONFIG, &validator(branch)).is_empty());
    }

    #[test]
    fn bare_returns_are_reported() {
        let source = validator("        if self.a:\n            return\n        return self\n");
        assert_eq!(check(CONFIG, &source).len(), 1);
    }

    #[test]
    fn returns_of_nested_scopes_do_not_count() {
        let function =
            validator("        def helper():\n            return self\n        helper()\n");
        assert_eq!(check(CONFIG, &function).len(), 1);
        let class =
            validator("        class H:\n            def get(self):\n                return 1\n");
        assert_eq!(check(CONFIG, &class).len(), 1);
    }

    #[test]
    fn attribute_decorators_are_checked() {
        let source = "@pydantic.model_validator(mode=\"after\")\ndef check(self):\n    pass\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn only_called_model_validators_are_checked() {
        for decorator in [
            "@model_validator",
            "@get_validator()(mode=\"after\")",
            "@field_validator(\"a\")",
        ] {
            let source = format!("{decorator}\ndef check(self):\n    pass\n");
            assert!(check(CONFIG, &source).is_empty(), "{decorator}");
        }
    }

    #[test]
    fn ignore_comment_on_the_decorator_suppresses() {
        let source = "@model_validator(mode=\"after\")  # ignore\ndef check(self):\n    pass\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn excluded_lines_apply_to_the_decorator_line() {
        let config = r#"{"type": "model-validator-return-check", "excluded_lines": ["a.py:2-3"]}"#;
        assert!(check(config, &validator("        pass\n")).is_empty());
    }
}
