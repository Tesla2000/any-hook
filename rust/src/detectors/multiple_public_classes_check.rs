use std::collections::HashSet;
use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{per_file, Detector, FileDetector, NoOptions};
use crate::finding::Finding;
use crate::source::SourceFile;
use crate::syntax::{children_by_field, named_children, string_value};

pub const NAME: &str = "multiple-public-classes-check";

const INIT_FILENAME: &str = "__init__.py";
const ALL_NAME: &str = "__all__";

struct MultiplePublicClassesCheck;

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |_: NoOptions| {
        Ok(MultiplePublicClassesCheck)
    })
}

impl FileDetector for MultiplePublicClassesCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let class_names = top_level_class_names(file);
        if class_names.len() < 2 {
            return Ok(Vec::new());
        }
        let exported = exported_names(&sibling_init(&file.path))?;
        let public: Vec<&str> = class_names
            .iter()
            .copied()
            .filter(|name| !name.starts_with('_') || exported.contains(*name))
            .collect();
        if public.len() < 2 {
            return Ok(Vec::new());
        }
        Ok(vec![Finding::file_level(format!(
            "Multiple public classes defined: {}",
            public.join(", ")
        ))])
    }
}

fn sibling_init(path: &Path) -> std::path::PathBuf {
    path.parent()
        .unwrap_or_else(|| Path::new(""))
        .join(INIT_FILENAME)
}

fn top_level_class_names(file: &SourceFile) -> Vec<&str> {
    named_children(file.root())
        .into_iter()
        .filter_map(|statement| class_definition(statement))
        .filter_map(|class| class.child_by_field_name("name"))
        .map(|name| file.text(name))
        .collect()
}

fn class_definition(statement: Node<'_>) -> Option<Node<'_>> {
    let definition = match statement.kind() {
        "decorated_definition" => statement.child_by_field_name("definition")?,
        _ => statement,
    };
    (definition.kind() == "class_definition").then_some(definition)
}

fn exported_names(init_path: &Path) -> Result<HashSet<String>> {
    if !init_path.is_file() {
        return Ok(HashSet::new());
    }
    let content = std::fs::read_to_string(init_path)
        .with_context(|| format!("cannot read {}", init_path.display()))?;
    let init = SourceFile::parse(init_path.to_path_buf(), content)?;
    let mut names = HashSet::new();
    for statement in named_children(init.root()) {
        match statement.kind() {
            "import_from_statement" => {
                names.extend(imported_names(&init, statement));
            }
            "expression_statement" => {
                names.extend(all_names(&init, statement));
            }
            _ => {}
        }
    }
    Ok(names)
}

fn imported_names(file: &SourceFile, statement: Node<'_>) -> Vec<String> {
    children_by_field(statement, "name")
        .into_iter()
        .filter_map(|name| match name.kind() {
            "aliased_import" => name.child_by_field_name("alias"),
            _ => Some(name),
        })
        .map(|name| file.text(name).to_string())
        .collect()
}

fn all_names(file: &SourceFile, statement: Node<'_>) -> Vec<String> {
    let Some(assignment) = statement
        .named_child(0)
        .filter(|node| node.kind() == "assignment")
    else {
        return Vec::new();
    };
    let target = assignment.child_by_field_name("left");
    let value = assignment.child_by_field_name("right");
    let (Some(target), Some(value)) = (target, value) else {
        return Vec::new();
    };
    if target.kind() != "identifier"
        || file.text(target) != ALL_NAME
        || !matches!(value.kind(), "list" | "tuple")
    {
        return Vec::new();
    }
    named_children(value)
        .into_iter()
        .filter_map(|element| string_value(file, element))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::detectors::testing::{check, check_files};

    const CONFIG: &str = r#"{"type": "multiple-public-classes-check"}"#;

    #[test]
    fn two_public_classes_are_reported_without_a_line() {
        assert_eq!(
            check(CONFIG, "class First: ...\nclass Second: ...\n"),
            ["a.py: Multiple public classes defined: First, Second"]
        );
    }

    #[test]
    fn decorated_classes_are_counted() {
        let source = "@dataclass\nclass First: ...\nclass Second: ...\n";
        assert_eq!(check(CONFIG, source).len(), 1);
    }

    #[test]
    fn private_and_nested_classes_are_not_counted() {
        assert!(check(CONFIG, "class A:\n    class B: ...\nclass _C: ...\n").is_empty());
        assert!(check(CONFIG, "class _A: ...\nclass _B: ...\n").is_empty());
        assert!(check(CONFIG, "class A: ...\n").is_empty());
    }

    #[test]
    fn classes_in_conditionals_are_not_counted() {
        assert!(check(CONFIG, "class A: ...\nif x:\n    class B: ...\n").is_empty());
    }

    fn with_init(init: &str) -> Vec<String> {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("__init__.py"), init).unwrap();
        let path = directory.path().join("module.py");
        let path = path.to_str().unwrap();
        let messages = check_files(CONFIG, &[(path, "class Public: ...\nclass _Helper: ...\n")]);
        messages
            .into_iter()
            .map(|message| message.replace(directory.path().to_str().unwrap(), ""))
            .collect()
    }

    #[test]
    fn private_classes_exported_by_the_init_are_public() {
        let expected = ["/module.py: Multiple public classes defined: Public, _Helper"];
        assert_eq!(with_init("from ._module import _Helper\n"), expected);
        assert_eq!(with_init("__all__ = ['_Helper']\n"), expected);
        assert_eq!(with_init("__all__ = ('_Helper',)\n"), expected);
    }

    #[test]
    fn aliased_or_unrelated_exports_keep_classes_private() {
        assert!(with_init("from ._module import _Helper as Helper\n").is_empty());
        assert!(with_init("__version__ = '1.0'\n").is_empty());
        assert!(with_init("__all__ = [1, b'_Helper']\n").is_empty());
    }

    #[test]
    fn missing_init_keeps_classes_private() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("module.py");
        let messages = check_files(
            CONFIG,
            &[(
                path.to_str().unwrap(),
                "class Public: ...\nclass _Helper: ...\n",
            )],
        );
        assert!(messages.is_empty());
    }

    #[test]
    fn excluded_paths_are_skipped() {
        let config = r#"{"type": "multiple-public-classes-check", "excluded_paths": ["a.py"]}"#;
        assert!(check(config, "class A: ...\nclass B: ...\n").is_empty());
    }
}
