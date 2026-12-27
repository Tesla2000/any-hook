use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{Detector, Scope, options};
use crate::finding::Violation;
use crate::imports::PACKAGE_FILE;
use crate::source::SourceFile;

pub const NAME: &str = "small-package-check";

fn default_max_other_files() -> usize {
    1
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    #[serde(default = "default_max_other_files")]
    max_other_files: usize,
}

struct SmallPackageCheck {
    max_other_files: usize,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    let options: Options = options(NAME, config)?;
    Ok(Box::new(SmallPackageCheck {
        max_other_files: options.max_other_files,
    }))
}

impl Detector for SmallPackageCheck {
    fn scope(&self) -> Scope {
        Scope::Repository
    }

    fn run(&self, files: &[SourceFile], cwd: &Path) -> Result<Vec<Violation>> {
        let directories: BTreeSet<&Path> = files
            .iter()
            .filter_map(|file| file.path.parent())
            .collect();
        directories
            .into_iter()
            .map(|directory| self.violation(cwd, directory))
            .filter_map(Result::transpose)
            .collect()
    }
}

impl SmallPackageCheck {
    fn violation(&self, cwd: &Path, directory: &Path) -> Result<Option<Violation>> {
        let absolute = cwd.join(directory);
        if !absolute.join(PACKAGE_FILE).is_file() {
            return Ok(None);
        }
        let count = other_python_files(&absolute)?;
        if count > self.max_other_files {
            return Ok(None);
        }
        Ok(Some(Violation::plain(format!(
            "{}: package has {count} other .py file(s) besides {PACKAGE_FILE}",
            directory.display()
        ))))
    }
}

fn other_python_files(directory: &Path) -> Result<usize> {
    let mut count = 0;
    for entry in fs::read_dir(directory)
        .with_context(|| format!("cannot read {}", directory.display()))?
    {
        let path = entry?.path();
        count += usize::from(is_other_python_file(&path));
    }
    Ok(count)
}

fn is_other_python_file(path: &Path) -> bool {
    path.is_file()
        && path.extension().is_some_and(|extension| extension == "py")
        && path
            .file_name()
            .is_some_and(|name| name != OsStr::new(PACKAGE_FILE))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::*;

    fn package(root: &Path, modules: &[&str]) {
        let directory = root.join("pkg");
        fs::create_dir(&directory).unwrap();
        fs::write(directory.join(PACKAGE_FILE), "").unwrap();
        for module in modules {
            fs::write(directory.join(module), "").unwrap();
        }
    }

    fn run(config: Value, cwd: &Path) -> Vec<String> {
        let Value::Object(config) = config else {
            unreachable!()
        };
        let files = [SourceFile::parse(PathBuf::from("pkg/__init__.py"), String::new()).unwrap()];
        build(config)
            .unwrap()
            .run(&files, cwd)
            .unwrap()
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    fn default_config() -> Value {
        json!({"type": NAME})
    }

    fn expected(count: usize) -> String {
        format!("pkg: package has {count} other .py file(s) besides {PACKAGE_FILE}")
    }

    #[test]
    fn reports_package_with_only_init() {
        let directory = tempfile::tempdir().unwrap();
        package(directory.path(), &[]);
        assert_eq!(run(default_config(), directory.path()), [expected(0)]);
    }

    #[test]
    fn reports_package_with_init_and_one_other_file() {
        let directory = tempfile::tempdir().unwrap();
        package(directory.path(), &["mod.py"]);
        assert_eq!(run(default_config(), directory.path()), [expected(1)]);
    }

    #[test]
    fn ignores_package_with_two_other_files() {
        let directory = tempfile::tempdir().unwrap();
        package(directory.path(), &["a.py", "b.py"]);
        assert!(run(default_config(), directory.path()).is_empty());
    }

    #[test]
    fn ignores_folder_without_init() {
        let directory = tempfile::tempdir().unwrap();
        package(directory.path(), &["mod.py"]);
        fs::remove_file(directory.path().join("pkg").join(PACKAGE_FILE)).unwrap();
        assert!(run(default_config(), directory.path()).is_empty());
    }

    #[test]
    fn counts_only_python_files() {
        let directory = tempfile::tempdir().unwrap();
        package(directory.path(), &["a.py", "data.txt", "stub.pyi"]);
        assert_eq!(run(default_config(), directory.path()), [expected(1)]);
    }

    #[test]
    fn subpackages_are_not_counted() {
        let directory = tempfile::tempdir().unwrap();
        package(directory.path(), &[]);
        fs::create_dir(directory.path().join("pkg").join("sub")).unwrap();
        assert_eq!(run(default_config(), directory.path()), [expected(0)]);
    }

    #[test]
    fn max_other_files_is_configurable() {
        let directory = tempfile::tempdir().unwrap();
        package(directory.path(), &["a.py", "b.py"]);
        let config = json!({"type": NAME, "max_other_files": 2});
        assert_eq!(run(config, directory.path()), [expected(2)]);
    }

    #[test]
    fn unknown_options_are_rejected() {
        let Value::Object(config) = json!({"type": NAME, "unknown": 1}) else {
            unreachable!()
        };
        assert!(build(config).is_err());
    }
}
