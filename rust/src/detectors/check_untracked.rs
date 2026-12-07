use std::path::Path;
use std::process::Command;

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{options, Detector, Scope};
use crate::finding::Violation;
use crate::source::SourceFile;

pub const NAME: &str = "check-untracked";

const HEADER: &str = "Untracked files found:";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    directories: Vec<String>,
}

struct CheckUntracked {
    directories: Vec<String>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    let options: Options = options(NAME, config)?;
    if options.directories.is_empty() {
        bail!("invalid configuration of {NAME}: directories must not be empty");
    }
    Ok(Box::new(CheckUntracked {
        directories: options.directories,
    }))
}

impl Detector for CheckUntracked {
    fn scope(&self) -> Scope {
        Scope::Repository
    }

    fn run(&self, _files: &[SourceFile], cwd: &Path) -> Result<Vec<Violation>> {
        let root = git_root(cwd)?;
        let untracked = self.untracked_files(Path::new(&root))?;
        if untracked.is_empty() {
            return Ok(Vec::new());
        }
        Ok(std::iter::once(HEADER.to_string())
            .chain(untracked)
            .map(Violation::plain)
            .collect())
    }
}

impl CheckUntracked {
    fn untracked_files(&self, root: &Path) -> Result<Vec<String>> {
        let output = git(
            root,
            &["ls-files", "--others", "--exclude-standard", "-z", "--"],
            &self.directories,
        )?;
        Ok(output
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(ToString::to_string)
            .collect())
    }
}

fn git_root(cwd: &Path) -> Result<String> {
    Ok(git(cwd, &["rev-parse", "--show-toplevel"], &[])?
        .trim()
        .to_string())
}

fn git(cwd: &Path, arguments: &[&str], paths: &[String]) -> Result<String> {
    let output = Command::new("git")
        .args(arguments)
        .args(paths)
        .current_dir(cwd)
        .output()
        .context("cannot run git")?;
    if !output.status.success() {
        bail!(
            "git {} failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    use serde_json::json;

    use super::*;

    fn repository() -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        let status = Command::new("git")
            .args(["init", "-q"])
            .current_dir(directory.path())
            .status()
            .unwrap();
        assert!(status.success());
        fs::create_dir(directory.path().join("src")).unwrap();
        fs::create_dir(directory.path().join("docs")).unwrap();
        directory
    }

    fn run(directories: &[&str], cwd: &Path) -> Result<Vec<String>> {
        let Value::Object(config) = json!({"type": NAME, "directories": directories}) else {
            unreachable!()
        };
        Ok(build(config)?
            .run(&[], cwd)?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    #[test]
    fn reports_untracked_files() {
        let directory = repository();
        fs::write(directory.path().join("src/new.py"), "").unwrap();
        assert_eq!(
            run(&["src"], directory.path()).unwrap(),
            [HEADER, "src/new.py"]
        );
    }

    #[test]
    fn staged_files_are_not_reported_and_nothing_is_staged() {
        let directory = repository();
        fs::write(directory.path().join("src/staged.py"), "").unwrap();
        Command::new("git")
            .args(["add", "src"])
            .current_dir(directory.path())
            .status()
            .unwrap();
        assert!(run(&["src"], directory.path()).unwrap().is_empty());
        fs::write(directory.path().join("src/new.py"), "").unwrap();
        run(&["src"], directory.path()).unwrap();
        let staged = git(directory.path(), &["ls-files"], &[]).unwrap();
        assert_eq!(staged.trim(), "src/staged.py");
    }

    #[test]
    fn only_configured_directories_are_checked() {
        let directory = repository();
        fs::write(directory.path().join("docs/new.md"), "").unwrap();
        assert!(run(&["src"], directory.path()).unwrap().is_empty());
        assert_eq!(run(&["src", "docs"], directory.path()).unwrap().len(), 2);
    }

    #[test]
    fn directories_are_resolved_from_the_git_root() {
        let directory = repository();
        fs::write(directory.path().join("src/new.py"), "").unwrap();
        let from_subdirectory = directory.path().join("docs");
        assert_eq!(run(&["src"], &from_subdirectory).unwrap().len(), 2);
    }

    #[test]
    fn ignored_files_are_not_reported() {
        let directory = repository();
        fs::write(directory.path().join(".gitignore"), "*.log\n").unwrap();
        fs::write(directory.path().join("src/a.log"), "").unwrap();
        assert!(run(&["src"], directory.path()).unwrap().is_empty());
    }

    #[test]
    fn outside_a_repository_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        assert!(run(&["src"], directory.path()).is_err());
    }

    #[test]
    fn directories_are_required() {
        assert!(run(&[], Path::new(".")).is_err());
    }
}
