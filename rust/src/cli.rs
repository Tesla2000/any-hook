use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::Parser;
use serde::Deserialize;
use serde_json::Value;

use crate::detectors::{self, FileInput};
use crate::post_edit;

const PYTHON_EXTENSION: &str = "py";
const VIOLATIONS_EXIT_CODE: u8 = 1;
const ERROR_EXIT_CODE: u8 = 2;
const POST_EDIT_ERROR_EXIT_CODE: u8 = 1;

#[derive(Parser)]
#[command(name = "any-hook-detectors", about = "Native detectors of any-hook")]
struct Cli {
    #[arg(long, help = "Print the names of the detectors and exit")]
    list_detectors: bool,
    #[arg(
        long,
        help = "Check the file of a Claude Code PostToolUse payload read from stdin"
    )]
    post_edit: bool,
    #[arg(
        long,
        value_name = "JSON",
        help = "JSON list of modifier configurations; only detectors are run"
    )]
    modifiers: Option<String>,
    #[arg(
        long,
        help = "Read the files to check from stdin as a JSON list of {path, content}"
    )]
    contents_from_stdin: bool,
    paths: Vec<PathBuf>,
}

#[derive(Deserialize)]
struct StdinFile {
    path: PathBuf,
    content: String,
}

pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let error_code = if cli.post_edit {
        POST_EDIT_ERROR_EXIT_CODE
    } else {
        ERROR_EXIT_CODE
    };
    match execute(&cli) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::from(error_code)
        }
    }
}

fn execute(cli: &Cli) -> Result<ExitCode> {
    if cli.list_detectors {
        for name in detectors::names() {
            println!("{name}");
        }
        return Ok(ExitCode::SUCCESS);
    }
    if cli.post_edit {
        return post_edit::run(std::io::stdin());
    }
    check(cli)
}

fn check(cli: &Cli) -> Result<ExitCode> {
    let Some(modifiers) = &cli.modifiers else {
        bail!("--modifiers is required unless --list-detectors or --post-edit is given");
    };
    let configs: Vec<Value> =
        serde_json::from_str(modifiers).context("--modifiers is not a valid JSON list")?;
    let detectors = detectors::build_all(&configs)?;
    let inputs = if cli.contents_from_stdin {
        read_stdin_files()?
    } else {
        read_files(&cli.paths)?
    };
    let violations = detectors::run_all(&detectors, inputs, &std::env::current_dir()?)?;
    for violation in &violations {
        println!("{violation}");
    }
    Ok(if violations.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(VIOLATIONS_EXIT_CODE)
    })
}

fn read_stdin_files() -> Result<Vec<FileInput>> {
    let mut raw = String::new();
    std::io::stdin().read_to_string(&mut raw)?;
    let files: Vec<StdinFile> =
        serde_json::from_str(&raw).context("stdin is not a valid JSON list of {path, content}")?;
    Ok(files
        .into_iter()
        .map(|file| FileInput {
            path: file.path,
            content: file.content,
        })
        .collect())
}

fn read_files(paths: &[PathBuf]) -> Result<Vec<FileInput>> {
    paths
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == PYTHON_EXTENSION))
        .map(|path| {
            Ok(FileInput {
                path: path.clone(),
                content: std::fs::read_to_string(path)
                    .with_context(|| format!("cannot read {}", path.display()))?,
            })
        })
        .collect()
}
