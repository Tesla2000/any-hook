use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{per_file, Detector, FileDetector};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{
    decorated_function, decorator_expression, decorators, first_line, last_line, unwrap_type, walk,
    Visit,
};

pub const NAME: &str = "test-if-checker";

const DEFAULT_TEST_FUNCTION_PATTERN: &str = "^test_";
const DEFAULT_IGNORED_DECORATOR: &str = "pytest.mark.parametrize";
const DEFAULT_INCLUDED_PATHS: [&str; 2] = ["tests/*", "test_*.py"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    test_function_pattern: Option<String>,
    ignored_decorators: Option<Vec<String>>,
}

struct TestIfChecker {
    test_function: Regex,
    ignored_decorators: Vec<String>,
}

struct CurrentFunction<'t> {
    name: &'t str,
    reportable: bool,
    body_id: Option<usize>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &DEFAULT_INCLUDED_PATHS, |options: Options| {
        let pattern = options
            .test_function_pattern
            .unwrap_or_else(|| DEFAULT_TEST_FUNCTION_PATTERN.to_string());
        Ok(TestIfChecker {
            test_function: Regex::new(&format!("\\A(?:{pattern})"))
                .with_context(|| format!("invalid test_function_pattern {pattern:?}"))?,
            ignored_decorators: options
                .ignored_decorators
                .unwrap_or_else(|| vec![DEFAULT_IGNORED_DECORATOR.to_string()]),
        })
    })
}

impl FileDetector for TestIfChecker {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        let mut depth = 0_usize;
        let mut current: Option<CurrentFunction<'_>> = None;
        walk(file.root(), |event| {
            match event {
                Visit::Enter(node) => {
                    if let Some(function) = scope_function(node) {
                        depth += 1;
                        if depth == 1 {
                            current = Some(self.describe(file, node, function));
                        }
                        return true;
                    }
                    if depth != 1 {
                        return true;
                    }
                    let Some(function) = current.as_ref().filter(|f| f.reportable) else {
                        return true;
                    };
                    if let Some((line, last)) = self.conditional_span(node, function) {
                        findings.push(Finding::new(
                            line,
                            last,
                            format!(
                                "test function '{}' contains conditional logic",
                                function.name
                            ),
                        ));
                    }
                }
                Visit::Leave(node) => {
                    if scope_function(node).is_some() {
                        depth -= 1;
                        if depth == 0 {
                            current = None;
                        }
                    }
                }
            }
            true
        });
        Ok(findings)
    }
}

impl TestIfChecker {
    fn describe<'t>(
        &self,
        file: &'t SourceFile,
        scope: Node<'t>,
        function: Node<'t>,
    ) -> CurrentFunction<'t> {
        let name = function
            .child_by_field_name("name")
            .map_or("", |name| file.text(name));
        let ignored = decorators(scope).into_iter().any(|decorator| {
            decorator_expression(decorator)
                .and_then(|expression| decorator_name(file, expression))
                .is_some_and(|name| self.ignored_decorators.contains(&name))
        });
        CurrentFunction {
            name,
            reportable: self.test_function.is_match(name) && !ignored,
            body_id: function.child_by_field_name("body").map(|body| body.id()),
        }
    }

    fn conditional_span(
        &self,
        node: Node<'_>,
        function: &CurrentFunction<'_>,
    ) -> Option<(usize, usize)> {
        match node.kind() {
            "conditional_expression" => Some((first_line(node), last_line(node))),
            "if_statement" => {
                let is_top_level = node.parent().map(|parent| parent.id()) == function.body_id
                    && function.body_id.is_some();
                let header_end = node
                    .child_by_field_name("condition")
                    .map_or_else(|| last_line(node), last_line);
                is_top_level.then_some((first_line(node), header_end))
            }
            _ => None,
        }
    }
}

fn scope_function(node: Node<'_>) -> Option<Node<'_>> {
    match node.kind() {
        "decorated_definition" => decorated_function(node),
        "function_definition"
            if node
                .parent()
                .is_none_or(|parent| parent.kind() != "decorated_definition") =>
        {
            Some(node)
        }
        _ => None,
    }
}

fn decorator_name(file: &SourceFile, node: Node<'_>) -> Option<String> {
    let node = unwrap_type(node);
    match node.kind() {
        "identifier" => Some(file.text(node).to_string()),
        "call" => decorator_name(file, node.child_by_field_name("function")?),
        "attribute" => {
            let base = decorator_name(file, node.child_by_field_name("object")?)?;
            let attribute = file.text(node.child_by_field_name("attribute")?);
            Some(format!("{base}.{attribute}"))
        }
        "subscript" => {
            let base = decorator_name(file, node.child_by_field_name("value")?)?;
            Some(format!("{base}[...]"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check_files;

    const CONFIG: &str = r#"{"type": "test-if-checker"}"#;
    const PATH: &str = "tests/test_a.py";

    fn run(config: &str, source: &str) -> Vec<String> {
        check_files(config, &[(PATH, source)])
    }

    fn violation(line: usize, name: &str) -> String {
        format!("{PATH}:{line}: test function '{name}' contains conditional logic")
    }

    #[test]
    fn top_level_if_is_reported_once_for_elif_chains() {
        let source = "def test_a():\n    if x:\n        pass\n    elif y:\n        pass\n    else:\n        pass\n";
        assert_eq!(run(CONFIG, source), [violation(2, "test_a")]);
    }

    #[test]
    fn each_top_level_if_is_reported() {
        let source = "def test_a():\n    if x:\n        pass\n    if y:\n        pass\n";
        assert_eq!(
            run(CONFIG, source),
            [violation(2, "test_a"), violation(4, "test_a")]
        );
    }

    #[test]
    fn nested_ifs_are_not_top_level() {
        let source = "def test_a():\n    for i in x:\n        if i:\n            pass\n    try:\n        if y:\n            pass\n    finally:\n        if z:\n            pass\n";
        assert!(run(CONFIG, source).is_empty());
    }

    #[test]
    fn conditional_expressions_are_reported_anywhere_in_the_test() {
        let source =
            "def test_a():\n    x = 1 if y else 2\n    for i in z:\n        w = 3 if i else 4\n";
        assert_eq!(
            run(CONFIG, source),
            [violation(2, "test_a"), violation(4, "test_a")]
        );
    }

    #[test]
    fn nested_functions_are_exempt() {
        let source = "def test_a():\n    def factory():\n        if x:\n            return 1 if y else 2\n    return factory\n";
        assert!(run(CONFIG, source).is_empty());
    }

    #[test]
    fn methods_of_classes_are_checked() {
        let source = "class TestA:\n    def test_m(self):\n        if x:\n            pass\n";
        assert_eq!(run(CONFIG, source), [violation(3, "test_m")]);
    }

    #[test]
    fn non_test_functions_are_not_checked() {
        assert!(run(CONFIG, "def helper():\n    if x:\n        pass\n").is_empty());
        assert!(run(CONFIG, "def my_test_a():\n    if x:\n        pass\n").is_empty());
    }

    #[test]
    fn parametrized_tests_are_exempt() {
        let source =
            "@pytest.mark.parametrize('x', [1])\ndef test_a(x):\n    if x:\n        pass\n";
        assert!(run(CONFIG, source).is_empty());
    }

    #[test]
    fn ignored_decorators_are_configurable() {
        let config = r#"{"type": "test-if-checker", "ignored_decorators": ["pytest.mark.skip", "a.b[...].c", "simple"]}"#;
        for decorator in [
            "@pytest.mark.skip",
            "@pytest.mark.skip()",
            "@a.b[0].c",
            "@simple",
        ] {
            let source = format!("{decorator}\ndef test_a():\n    if x:\n        pass\n");
            assert!(run(config, &source).is_empty(), "{decorator}");
        }
        let source =
            "@pytest.mark.parametrize('x', [1])\ndef test_a(x):\n    if x:\n        pass\n";
        assert_eq!(run(config, source).len(), 1);
    }

    #[test]
    fn unsupported_decorator_shapes_do_not_exempt() {
        for decorator in [
            "@(lambda x: x)",
            "@(lambda x: x).func",
            "@(lambda x: x)[0]",
            "@a + b",
            "@decorators[0]",
        ] {
            let source = format!("{decorator}\ndef test_a():\n    if x:\n        pass\n");
            assert_eq!(run(CONFIG, &source).len(), 1, "{decorator}");
        }
    }

    #[test]
    fn conditional_expression_in_a_decorator_is_reported() {
        let source = "@(a if b else c)\ndef test_a():\n    assert True\n";
        assert_eq!(run(CONFIG, source), [violation(1, "test_a")]);
    }

    #[test]
    fn custom_test_function_pattern() {
        let config = r#"{"type": "test-if-checker", "test_function_pattern": "^check_"}"#;
        assert!(run(config, "def test_a():\n    if x:\n        pass\n").is_empty());
        assert_eq!(
            run(config, "def check_a():\n    if x:\n        pass\n").len(),
            1
        );
    }

    #[test]
    fn default_included_paths_select_test_files() {
        let source = "def test_a():\n    if x:\n        pass\n";
        assert!(check_files(CONFIG, &[("module.py", source)]).is_empty());
        assert_eq!(check_files(CONFIG, &[("pkg/test_x.py", source)]).len(), 1);
        assert_eq!(check_files(CONFIG, &[("pkg/tests/x.py", source)]).len(), 1);
    }

    #[test]
    fn included_paths_replace_the_defaults() {
        let config = r#"{"type": "test-if-checker", "included_paths": ["checks/*"]}"#;
        let source = "def test_a():\n    if x:\n        pass\n";
        assert_eq!(check_files(config, &[("checks/a.py", source)]).len(), 1);
        assert!(check_files(config, &[("tests/a.py", source)]).is_empty());
    }

    #[test]
    fn excluded_paths_conflict_with_the_default_included_paths() {
        let config = r#"{"type": "test-if-checker", "excluded_paths": ["x/*"]}"#;
        assert!(crate::detectors::testing::check_with(config, "x = 1\n").is_err());
    }

    #[test]
    fn ignore_comment_on_the_if_header_suppresses() {
        let source = "def test_a():\n    if x:  # ignore\n        pass\n";
        assert!(run(CONFIG, source).is_empty());
    }

    #[test]
    fn ignore_comment_inside_the_body_does_not_suppress() {
        let source = "def test_a():\n    if x:\n        pass  # ignore\n";
        assert_eq!(run(CONFIG, source).len(), 1);
    }
}
