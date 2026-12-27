use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{Detector, FileDetector, NoOptions, per_file};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{
    decorated_function, decorator_expression, decorators, first_line, for_each_node, last_line,
    named_children, string_value,
};

pub const NAME: &str = "field-validator-check";

const FIELD_VALIDATOR: &str = "field_validator";
const WILDCARD: &str = "*";
const CLS: &str = "cls";

struct FieldValidatorCheck;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| Ok(FieldValidatorCheck))
}

impl FileDetector for FieldValidatorCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |decorated| {
            let Some(function) = decorated_function(decorated) else {
                return;
            };
            let Some((decorator, call)) = field_validator_call(file, decorated) else {
                return;
            };
            let fields = field_names(file, call);
            if cls_is_used(file, function) || fields.iter().any(|f| f == WILDCARD) {
                return;
            }
            let name = function
                .child_by_field_name("name")
                .map_or("", |name| file.text(name));
            let quoted: Vec<String> = fields.iter().map(|field| python_repr(field)).collect();
            findings.push(
                Finding::new(
                    first_line(function),
                    last_line(decorator),
                    format!(
                        "field_validator {name}({}): cls is not used or '*' is not among validated fields",
                        quoted.join(", ")
                    ),
                )
                .suppressed_from(first_line(decorator)),
            );
        });
        Ok(findings)
    }
}

fn field_validator_call<'t>(
    file: &SourceFile,
    decorated: Node<'t>,
) -> Option<(Node<'t>, Node<'t>)> {
    decorators(decorated).into_iter().find_map(|decorator| {
        let call = decorator_expression(decorator)?;
        let function = call.child_by_field_name("function")?;
        let is_field_validator = call.kind() == "call"
            && function.kind() == "identifier"
            && file.text(function) == FIELD_VALIDATOR;
        is_field_validator.then_some((decorator, call))
    })
}

fn field_names(file: &SourceFile, call: Node<'_>) -> Vec<String> {
    let Some(arguments) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    named_children(arguments)
        .into_iter()
        .filter(|argument| argument.kind() != "keyword_argument")
        .filter_map(|argument| string_value(file, argument))
        .collect()
}

fn cls_is_used(file: &SourceFile, function: Node<'_>) -> bool {
    let Some(body) = function.child_by_field_name("body") else {
        return false;
    };
    let mut used = false;
    for_each_node(body, |node| {
        used |= node.kind() == "identifier" && file.text(node) == CLS;
    });
    used
}

fn python_repr(value: &str) -> String {
    let quote = if value.contains('\'') && !value.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other if other == quote => {
                escaped.push('\\');
                escaped.push(other);
            }
            other => escaped.push(other),
        }
    }
    format!("{quote}{escaped}{quote}")
}

#[cfg(test)]
mod tests {
    use super::python_repr;
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "field-validator-check"}"#;

    fn validator(decorator: &str, body: &str) -> String {
        format!("{decorator}\n@classmethod\ndef validate(cls, v):\n    return {body}\n")
    }

    #[test]
    fn unused_cls_without_wildcard_is_reported_at_the_definition() {
        let output = check(
            CONFIG,
            &validator("@field_validator(\"name\", 'age')", "v.strip()"),
        );
        assert_eq!(
            output,
            [
                "a.py:3: field_validator validate('name', 'age'): cls is not used or '*' is not among validated fields"
            ]
        );
    }

    #[test]
    fn using_cls_or_the_wildcard_is_enough() {
        assert!(
            check(
                CONFIG,
                &validator("@field_validator(\"name\")", "cls._clean(v)")
            )
            .is_empty()
        );
        assert!(check(CONFIG, &validator("@field_validator(\"*\")", "v.strip()")).is_empty());
        assert!(check(CONFIG, &validator("@field_validator(\"a\", \"*\")", "v")).is_empty());
    }

    #[test]
    fn keyword_arguments_are_not_field_names() {
        let output = check(
            CONFIG,
            &validator("@field_validator(\"name\", mode=\"after\")", "v"),
        );
        assert_eq!(output.len(), 1);
        assert!(output[0].contains("validate('name'):"));
    }

    #[test]
    fn non_string_fields_are_skipped() {
        let source = format!(
            "field = 'a'\n{}",
            validator("@field_validator(field, \"b\")", "v")
        );
        assert!(check(CONFIG, &source)[0].contains("validate('b'):"));
    }

    #[test]
    fn only_called_field_validator_names_are_checked() {
        for decorator in [
            "@field_validator",
            "@other(\"name\")",
            "@get()(\"name\")",
            "@pydantic.field_validator(\"name\")",
        ] {
            assert!(
                check(CONFIG, &validator(decorator, "v")).is_empty(),
                "{decorator}"
            );
        }
    }

    #[test]
    fn the_validator_may_not_be_the_first_decorator() {
        let source = "@other\n@field_validator(\"a\")\ndef f(cls, v):\n    return v\n";
        assert_eq!(check(CONFIG, source)[0].split(':').nth(1), Some("3"));
    }

    #[test]
    fn ignore_comments_on_other_decorators_do_not_suppress() {
        let source = "@other  # ignore\n@field_validator(\"a\")\ndef f(cls, v):\n    return v\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn excluded_lines_apply_to_the_definition_line() {
        let source = "@field_validator(\"a\")\ndef f(cls, v):\n    return v\n";
        let config = r#"{"type": "field-validator-check", "excluded_lines": ["a.py:2"]}"#;
        assert!(check(config, source).is_empty());
        let config = r#"{"type": "field-validator-check", "excluded_lines": ["a.py:1"]}"#;
        assert_eq!(check(config, source).len(), 1);
    }

    #[test]
    fn ignore_comment_on_the_decorator_suppresses() {
        let source =
            "@field_validator(\"a\")  # ignore\n@classmethod\ndef f(cls, v):\n    return v\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn class_methods_are_checked() {
        let source =
            "class M:\n    @field_validator(\"a\")\n    def f(cls, v):\n        return v\n";
        assert!(check(CONFIG, source)[0].starts_with("a.py:3:"));
    }

    #[test]
    fn repr_matches_python() {
        assert_eq!(python_repr("name"), "'name'");
        assert_eq!(python_repr("it's"), "\"it's\"");
        assert_eq!(python_repr("a\\b"), "'a\\\\b'");
        assert_eq!(python_repr("it's \"q\""), "'it\\'s \"q\"'");
        assert_eq!(python_repr("a\nb"), "'a\\nb'");
    }
}
