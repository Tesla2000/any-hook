use anyhow::Result;
use serde_json::{Map, Value};

use super::{Detector, FileDetector, NoOptions, per_file};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{Visit, first_line, last_line, walk};

pub const NAME: &str = "local-imports";

const SCOPE_KINDS: [&str; 2] = ["function_definition", "class_definition"];
const IMPORT_KINDS: [&str; 2] = ["import_statement", "import_from_statement"];

struct LocalImports;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| Ok(LocalImports))
}

impl FileDetector for LocalImports {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        let mut depth = 0_usize;
        walk(file.root(), |event| {
            match event {
                Visit::Enter(node) if SCOPE_KINDS.contains(&node.kind()) => {
                    depth += 1;
                }
                Visit::Leave(node) if SCOPE_KINDS.contains(&node.kind()) => {
                    depth -= 1;
                }
                Visit::Enter(node) if depth > 0 && IMPORT_KINDS.contains(&node.kind()) => {
                    findings.push(Finding::new(
                        first_line(node),
                        last_line(node),
                        format!("Local import detected: {}", file.rendered_text(node)),
                    ));
                }
                _ => {}
            }
            true
        });
        Ok(findings)
    }
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "local-imports"}"#;

    #[test]
    fn reports_imports_in_functions_and_classes() {
        let source = "def f():\n    import os\n\nclass A:\n    from sys import path\n";
        assert_eq!(
            check(CONFIG, source),
            [
                "a.py:2: Local import detected: import os",
                "a.py:5: Local import detected: from sys import path"
            ]
        );
    }

    #[test]
    fn reports_imports_in_nested_functions_and_methods() {
        let source = "class A:\n    def m(self):\n        def inner():\n            import os\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn top_level_imports_are_allowed() {
        assert!(
            check(
                CONFIG,
                "import os\nfrom sys import path\n\ndef f():\n    return os\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn imports_in_top_level_conditionals_are_allowed() {
        assert!(
            check(
                CONFIG,
                "if x:\n    import os\ntry:\n    import y\nexcept ImportError:\n    pass\n"
            )
            .is_empty()
        );
    }

    #[test]
    fn ignore_comment_suppresses() {
        assert!(check(CONFIG, "def f():\n    import os  # ignore\n").is_empty());
    }

    #[test]
    fn multiline_imports_are_suppressed_by_any_line() {
        let source =
            "def f():\n    from os import (\n        path,  # ignore\n        sep,\n    )\n";
        assert!(check(CONFIG, source).is_empty());
    }

    #[test]
    fn scope_ends_with_the_function() {
        let source = "def f():\n    pass\nimport os\n";
        assert!(check(CONFIG, source).is_empty());
    }
}
