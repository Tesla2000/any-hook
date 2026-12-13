use anyhow::Result;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{per_file, Detector, FileDetector, NoOptions};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{children_by_field, first_line, for_each_node, last_line};

pub const NAME: &str = "absolute-private-import-check";

struct AbsolutePrivateImportCheck;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| {
        Ok(AbsolutePrivateImportCheck)
    })
}

impl FileDetector for AbsolutePrivateImportCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            if node.kind() == "import_from_statement" && is_absolute_private_import(file, node) {
                findings.push(Finding::new(
                    first_line(node),
                    last_line(node),
                    format!(
                        "Private element imported from private module: {}",
                        file.text(node)
                    ),
                ));
            }
        });
        Ok(findings)
    }
}

fn is_absolute_private_import(file: &SourceFile, node: Node<'_>) -> bool {
    let Some(module) = node.child_by_field_name("module_name") else {
        return false;
    };
    let Some(module_segment) = last_segment(file, module) else {
        return false;
    };
    is_private(module_segment)
        && children_by_field(node, "name").into_iter().any(|name| {
            let original = match name.kind() {
                "aliased_import" => name.child_by_field_name("name"),
                _ => Some(name),
            };
            original
                .and_then(|original| last_segment(file, original))
                .is_some_and(is_private)
        })
}

fn last_segment<'a>(file: &'a SourceFile, node: Node<'_>) -> Option<&'a str> {
    let dotted = match node.kind() {
        "relative_import" => {
            let mut cursor = node.walk();
            let found = node
                .named_children(&mut cursor)
                .find(|child| child.kind() == "dotted_name");
            found?
        }
        _ => node,
    };
    file.text(dotted).rsplit('.').next().map(str::trim)
}

fn is_private(name: &str) -> bool {
    name.starts_with('_') && !(name.starts_with("__") && name.ends_with("__"))
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::check;

    const CONFIG: &str = r#"{"type": "absolute-private-import-check"}"#;
    const MESSAGE: &str = "Private element imported from private module:";

    #[test]
    fn absolute_and_relative_private_imports_are_reported() {
        assert_eq!(
            check(
                CONFIG,
                "from pkg._mod import _name\nfrom ._mod import _name\n"
            ),
            [
                format!("a.py:1: {MESSAGE} from pkg._mod import _name"),
                format!("a.py:2: {MESSAGE} from ._mod import _name")
            ]
        );
    }

    #[test]
    fn one_private_name_among_public_ones_is_enough() {
        assert_eq!(
            check(CONFIG, "from pkg._mod import Public, _name\n").len(),
            1
        );
    }

    #[test]
    fn aliases_do_not_hide_the_private_name() {
        assert_eq!(
            check(CONFIG, "from pkg._mod import _name as public\n").len(),
            1
        );
        assert!(check(CONFIG, "from pkg._mod import Public as _alias\n").is_empty());
    }

    #[test]
    fn allowed_forms_are_not_reported() {
        for source in [
            "from . import _name\n",
            "from pkg._mod import Public\n",
            "from pkg.mod import _name\n",
            "from pkg._internal.utils import _name\n",
            "from pkg._mod import __version__\n",
            "from pkg._mod import *\n",
            "import pkg._mod\n",
        ] {
            assert!(check(CONFIG, source).is_empty(), "{source}");
        }
    }

    #[test]
    fn excluded_lines_are_skipped() {
        let config = r#"{"type": "absolute-private-import-check", "excluded_lines": ["a.py:1"]}"#;
        assert!(check(config, "from pkg._mod import _name\n").is_empty());
    }
}
