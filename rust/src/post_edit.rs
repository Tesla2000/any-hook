use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::detectors::{self, FileInput, Scope};
use crate::precommit::{self, CONFIG_FILE};

const PYTHON_EXTENSION: &str = "py";
const VIOLATIONS_EXIT_CODE: u8 = 2;

#[derive(Deserialize)]
struct Payload {
    cwd: Option<PathBuf>,
    #[serde(default)]
    tool_input: ToolInput,
}

#[derive(Deserialize, Default)]
struct ToolInput {
    file_path: Option<PathBuf>,
}

pub fn run(mut input: impl Read) -> Result<ExitCode> {
    let mut raw = String::new();
    input.read_to_string(&mut raw)?;
    let payload: Payload =
        serde_json::from_str(&raw).context("the PostToolUse payload is not valid JSON")?;
    let Some(file_path) = edited_python_file(&payload) else {
        return Ok(ExitCode::SUCCESS);
    };
    let content = std::fs::read_to_string(&file_path)
        .with_context(|| format!("cannot read {}", file_path.display()))?;
    check(&file_path, content)
}

pub fn run_stdin_as(path: &Path, mut input: impl Read) -> Result<ExitCode> {
    if path
        .extension()
        .is_none_or(|extension| extension != PYTHON_EXTENSION)
    {
        return Ok(ExitCode::SUCCESS);
    }
    let mut content = String::new();
    input.read_to_string(&mut content)?;
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    check(&absolute, content)
}

fn check(file_path: &Path, content: String) -> Result<ExitCode> {
    let Some(config_path) = find_config(file_path) else {
        return Ok(ExitCode::SUCCESS);
    };
    let root = config_path
        .parent()
        .context("the pre-commit config has no parent directory")?
        .to_path_buf();
    let relative = file_path
        .strip_prefix(&root)
        .unwrap_or(file_path)
        .to_path_buf();
    let configs = precommit::modifier_configs(&config_path, &relative.to_string_lossy())?;
    let detectors: Vec<_> = detectors::build_all(&configs)?
        .into_iter()
        .filter(|detector| detector.scope() == Scope::PerFile)
        .collect();
    if detectors.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    std::env::set_current_dir(&root)?;
    let violations = detectors::run_all(
        &detectors,
        vec![FileInput {
            path: relative,
            content,
        }],
        &root,
    )?;
    for violation in &violations {
        eprintln!("{violation}");
    }
    Ok(if violations.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(VIOLATIONS_EXIT_CODE)
    })
}

fn edited_python_file(payload: &Payload) -> Option<PathBuf> {
    let path = payload.tool_input.file_path.as_ref()?;
    if path.extension()? != PYTHON_EXTENSION {
        return None;
    }
    let absolute = match &payload.cwd {
        Some(cwd) => cwd.join(path),
        None => std::env::current_dir().ok()?.join(path),
    };
    absolute.is_file().then_some(absolute)
}

fn find_config(file_path: &Path) -> Option<PathBuf> {
    file_path
        .ancestors()
        .skip(1)
        .map(|directory| directory.join(CONFIG_FILE))
        .find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const CONFIG: &str = "repos:\n  - repo: x\n    hooks:\n      - id: any-hook\n        args: [--modifiers, '[{\"type\": \"forbidden-functions\", \"forbidden_functions\": [\"hasattr\"]}, {\"type\": \"local-imports-to-top\"}]']\n";

    fn project() -> tempfile::TempDir {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join(CONFIG_FILE), CONFIG).unwrap();
        directory
    }

    fn payload(directory: &Path, file: &str) -> String {
        serde_json::json!({
            "cwd": directory,
            "tool_name": "Edit",
            "tool_input": {"file_path": directory.join(file)},
        })
        .to_string()
    }

    fn run_with(directory: &Path, file: &str) -> Result<ExitCode> {
        run(payload(directory, file).as_bytes())
    }

    #[test]
    fn violations_exit_with_status_two() {
        let directory = project();
        fs::write(directory.path().join("a.py"), "hasattr(x, 'y')\n").unwrap();
        assert_eq!(
            format!("{:?}", run_with(directory.path(), "a.py").unwrap()),
            format!("{:?}", ExitCode::from(VIOLATIONS_EXIT_CODE))
        );
    }

    #[test]
    fn clean_files_exit_successfully() {
        let directory = project();
        fs::write(directory.path().join("a.py"), "x = 1\n").unwrap();
        assert_eq!(
            format!("{:?}", run_with(directory.path(), "a.py").unwrap()),
            format!("{:?}", ExitCode::SUCCESS)
        );
    }

    #[test]
    fn non_python_files_are_skipped() {
        let directory = project();
        fs::write(directory.path().join("a.txt"), "hasattr(x, 'y')\n").unwrap();
        assert_eq!(
            format!("{:?}", run_with(directory.path(), "a.txt").unwrap()),
            format!("{:?}", ExitCode::SUCCESS)
        );
    }

    #[test]
    fn projects_without_a_config_are_skipped() {
        let directory = tempfile::tempdir().unwrap();
        fs::write(directory.path().join("a.py"), "hasattr(x, 'y')\n").unwrap();
        assert_eq!(
            format!("{:?}", run_with(directory.path(), "a.py").unwrap()),
            format!("{:?}", ExitCode::SUCCESS)
        );
    }

    #[test]
    fn missing_files_are_skipped() {
        let directory = project();
        assert_eq!(
            format!("{:?}", run_with(directory.path(), "gone.py").unwrap()),
            format!("{:?}", ExitCode::SUCCESS)
        );
    }

    #[test]
    fn stdin_content_is_checked_as_the_given_file() {
        let directory = project();
        let target = directory.path().join("new.py");
        assert_eq!(
            format!(
                "{:?}",
                run_stdin_as(&target, "hasattr(x, 'y')\n".as_bytes()).unwrap()
            ),
            format!("{:?}", ExitCode::from(VIOLATIONS_EXIT_CODE))
        );
        assert!(!target.exists());
    }

    #[test]
    fn stdin_content_of_other_files_is_skipped() {
        let directory = project();
        assert_eq!(
            format!(
                "{:?}",
                run_stdin_as(
                    &directory.path().join("a.txt"),
                    "hasattr(x, 'y')\n".as_bytes()
                )
                .unwrap()
            ),
            format!("{:?}", ExitCode::SUCCESS)
        );
    }

    #[test]
    fn invalid_payload_is_an_error() {
        assert!(run("not json".as_bytes()).is_err());
    }

    #[test]
    fn payload_without_a_file_is_skipped() {
        assert_eq!(
            format!("{:?}", run("{}".as_bytes()).unwrap()),
            format!("{:?}", ExitCode::SUCCESS)
        );
    }
}
