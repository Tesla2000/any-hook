use std::path::{Path, PathBuf};

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{per_file, Detector, FileDetector};
use crate::finding::Finding;
use crate::glob::path_parts;
use crate::source::SourceFile;
use crate::syntax::{children_by_field, first_line, for_each_node, last_line};

pub const NAME: &str = "private-import-detector";

const DEFAULT_SOURCE_ROOT: &str = ".";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    source_roots: Option<Vec<String>>,
}

struct PrivateImportDetector {
    source_roots: Vec<PathBuf>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |options: Options| {
        Ok(PrivateImportDetector {
            source_roots: options
                .source_roots
                .unwrap_or_else(|| vec![DEFAULT_SOURCE_ROOT.to_string()])
                .into_iter()
                .map(PathBuf::from)
                .collect(),
        })
    })
}

impl FileDetector for PrivateImportDetector {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let package = self.resolve_package(&file.path);
        let mut findings = Vec::new();
        for_each_node(file.root(), |node| {
            let violates = match node.kind() {
                "import_from_statement" => import_from_violates(file, node, &package),
                "import_statement" => import_violates(file, node, &package),
                _ => false,
            };
            if violates {
                findings.push(Finding::new(
                    first_line(node),
                    last_line(node),
                    format!(
                        "Private import from outside directory: {}",
                        file.rendered_text(node)
                    ),
                ));
            }
        });
        Ok(findings)
    }
}

impl PrivateImportDetector {
    fn resolve_package(&self, path: &Path) -> String {
        let parts = path_parts(path);
        for root in &self.source_roots {
            let root_parts = path_parts(root);
            let width = root_parts.len();
            for start in (0..=parts.len().saturating_sub(width)).rev() {
                if parts[start..start + width] != root_parts[..] {
                    continue;
                }
                let suffix = &parts[start + width..];
                if !suffix.is_empty() {
                    return package_of(suffix);
                }
                break;
            }
        }
        package_of(&parts)
    }
}

fn package_of(parts: &[String]) -> String {
    parts[..parts.len().saturating_sub(1)].join(".")
}

fn import_from_violates(file: &SourceFile, node: Node<'_>, package: &str) -> bool {
    let Some(module) = node
        .child_by_field_name("module_name")
        .filter(|module| module.kind() == "dotted_name")
    else {
        return false;
    };
    let module = compact(file.text(module));
    if has_private_segment(&module) {
        return !is_sibling(package, &module);
    }
    let parent = module.rsplit_once('.').map_or("", |(parent, _)| parent);
    children_by_field(node, "name").into_iter().any(|name| {
        let original = match name.kind() {
            "aliased_import" => name.child_by_field_name("name"),
            _ => Some(name),
        };
        original
            .is_some_and(|original| is_private(file.text(original)) && !is_allowed(package, parent))
    })
}

fn import_violates(file: &SourceFile, node: Node<'_>, package: &str) -> bool {
    for name in children_by_field(node, "name") {
        let module = match name.kind() {
            "aliased_import" => name.child_by_field_name("name"),
            _ => Some(name),
        };
        let Some(module) = module.map(|module| compact(file.text(module))) else {
            continue;
        };
        if has_private_segment(&module) && !is_sibling(package, &module) {
            return true;
        }
    }
    false
}

fn compact(text: &str) -> String {
    text.replace(char::is_whitespace, "")
}

fn is_private(name: &str) -> bool {
    name.starts_with('_') && !(name.starts_with("__") && name.ends_with("__"))
}

fn has_private_segment(module: &str) -> bool {
    module.split('.').any(is_private)
}

fn target_parent(module: &str) -> String {
    let parts: Vec<&str> = module.split('.').collect();
    let end = parts
        .iter()
        .position(|part| part.starts_with('_'))
        .unwrap_or(parts.len());
    parts[..end].join(".")
}

fn is_allowed(package: &str, target_parent: &str) -> bool {
    package == target_parent || package.starts_with(&format!("{target_parent}."))
}

fn is_sibling(package: &str, module: &str) -> bool {
    is_allowed(package, &target_parent(module))
}

#[cfg(test)]
mod tests {
    use crate::detectors::testing::{check_files, check_files_with};

    const CONFIG: &str = r#"{"type": "private-import-detector"}"#;

    fn flagged(path: &str, source: &str) -> bool {
        !check_files(CONFIG, &[(path, source)]).is_empty()
    }

    fn flagged_with(config: &str, path: &str, source: &str) -> bool {
        !check_files(config, &[(path, source)]).is_empty()
    }

    #[test]
    fn reports_the_statement_and_line() {
        assert_eq!(
            check_files(
                CONFIG,
                &[("some/module.py", "x = 1\nfrom pkg._mod import Foo\n")]
            ),
            ["some/module.py:2: Private import from outside directory: from pkg._mod import Foo"]
        );
    }

    #[test]
    fn private_modules_are_allowed_for_siblings_and_descendants() {
        let source = "from pkg._mod import Foo\n";
        assert!(flagged("other/bar.py", source));
        assert!(!flagged("pkg/bar.py", source));
        assert!(!flagged("pkg/__init__.py", source));
        assert!(!flagged("pkg/sub/bar.py", source));
        assert!(!flagged("pkg/sub/deep/bar.py", source));
    }

    #[test]
    fn nested_private_modules_need_the_exact_package() {
        let source = "from a.b.c._mod import Foo\n";
        assert!(flagged("a/b/bar.py", source));
        assert!(!flagged("a/b/c/bar.py", source));
    }

    #[test]
    fn private_names_are_checked_against_the_module_parent() {
        let source = "from pkg.mod import PublicName, _name\n";
        assert!(flagged("other/bar.py", source));
        assert!(!flagged("pkg/mod.py", source));
        assert!(!flagged("pkg/bar.py", source));
    }

    #[test]
    fn intermediate_private_segments_are_flagged() {
        let source = "from pkg._internal.utils import Foo\n";
        assert!(flagged("other/bar.py", source));
        assert!(!flagged("pkg/bar.py", source));
    }

    #[test]
    fn star_imports_from_private_modules_are_flagged() {
        assert!(flagged("other/bar.py", "from pkg._mod import *\n"));
        assert!(!flagged("other/bar.py", "from pkg.mod import *\n"));
    }

    #[test]
    fn bare_imports_report_the_first_violating_alias() {
        assert!(flagged("other/bar.py", "import pkg._sub, other\n"));
        assert!(flagged("pkg/bar.py", "import pkg._sub, other._mod\n"));
        assert!(!flagged("other/bar.py", "import os, sys\n"));
        assert_eq!(
            check_files(
                CONFIG,
                &[("pkg/bar.py", "import pkg._sub, other._mod, x._y\n")]
            )
            .len(),
            1
        );
    }

    #[test]
    fn relative_imports_and_dunders_are_allowed() {
        for source in [
            "from . import _foo\n",
            "from ._foo import Bar\n",
            "from . import something\n",
            "from pkg.mod import __version__\n",
            "from pkg.mod import PublicName\n",
        ] {
            assert!(!flagged("other/bar.py", source), "{source}");
        }
    }

    #[test]
    fn source_roots_are_stripped_from_the_path() {
        let source = "from pkg._mod import Foo\n";
        let config = r#"{"type": "private-import-detector", "source_roots": ["src"]}"#;
        assert!(!flagged_with(config, "src/pkg/bar.py", source));
        assert!(!flagged_with(config, "package/src/pkg/bar.py", source));
        assert!(flagged_with(config, "other/pkg/bar.py", source));
        let config = r#"{"type": "private-import-detector", "source_roots": ["lib", "src"]}"#;
        assert!(!flagged_with(config, "src/pkg/bar.py", source));
        assert!(flagged_with(config, "other/pkg/bar.py", source));
    }

    #[test]
    fn ignore_comment_suppresses() {
        assert!(!flagged(
            "other/bar.py",
            "from pkg._mod import Foo  # ignore\n"
        ));
        assert!(!flagged("other/bar.py", "import pkg._sub  # ignore\n"));
    }

    #[test]
    fn excluded_paths_are_skipped() {
        let config = r#"{"type": "private-import-detector", "excluded_paths": ["other/*"]}"#;
        assert!(!flagged_with(
            config,
            "other/bar.py",
            "from pkg._mod import Foo\n"
        ));
    }

    #[test]
    fn unknown_option_is_an_error() {
        let config = r#"{"type": "private-import-detector", "root": "src"}"#;
        assert!(check_files_with(config, &[("a.py", "x = 1\n")]).is_err());
    }
}
