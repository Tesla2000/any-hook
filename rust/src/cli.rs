use std::io::{self, Write, stdout};
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::builder::BoolishValueParser;
use clap::{ArgAction, Parser};

use crate::modifiers::execute;
use crate::modifiers::plan::{modifier_names, plan};
use crate::post_edit;

const ERROR_EXIT_CODE: u8 = 2;
const POST_EDIT_ERROR_EXIT_CODE: u8 = 1;

#[derive(Parser)]
#[command(
    name = "any-hook",
    version,
    about = "Group of pre-commit hooks of various purposes"
)]
struct Cli {
    #[arg(long, action = ArgAction::Append, value_name = "JSON", help = "JSON list of modifier configurations, or the path of a JSON file containing it")]
    modifiers: Vec<String>,
    #[arg(
        long = "convert_to_agito",
        action = ArgAction::Set,
        default_value = "true",
        value_parser = BoolishValueParser::new(),
        help = "Run every modifier through one Agito, which stops running detectors after the first one that reports"
    )]
    convert_to_agito: bool,
    #[arg(
        long,
        help = "Check the file of a Claude Code PostToolUse payload read from stdin"
    )]
    post_edit: bool,
    #[arg(
        long,
        value_name = "PATH",
        help = "Check the contents on stdin as if they were the Python file at PATH, which need not exist yet"
    )]
    check_stdin_as: Option<PathBuf>,
    #[arg(long, help = "Print the names of the modifiers and exit")]
    list_modifiers: bool,
    paths: Vec<PathBuf>,
}

fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error
        .chain()
        .filter_map(|cause| cause.downcast_ref::<io::Error>())
        .any(|cause| cause.kind() == io::ErrorKind::BrokenPipe)
}

pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let error_code = if cli.post_edit || cli.check_stdin_as.is_some() {
        POST_EDIT_ERROR_EXIT_CODE
    } else {
        ERROR_EXIT_CODE
    };
    match execute(&cli) {
        Ok(code) => code,
        Err(error) if is_broken_pipe(&error) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error:#}");
            ExitCode::from(error_code)
        }
    }
}

fn execute(cli: &Cli) -> Result<ExitCode> {
    if cli.list_modifiers {
        let mut out = stdout().lock();
        for name in modifier_names() {
            writeln!(out, "{name}")?;
        }
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(path) = &cli.check_stdin_as {
        return post_edit::run_stdin_as(path, std::io::stdin());
    }
    if cli.post_edit {
        return post_edit::run(std::io::stdin());
    }
    let groups = plan(&cli.modifiers, cli.convert_to_agito)?;
    let code = execute::run(&groups, &cli.paths, &mut stdout().lock())?;
    Ok(ExitCode::from(code))
}
