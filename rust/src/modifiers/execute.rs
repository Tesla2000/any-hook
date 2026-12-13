use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rayon::prelude::*;

use crate::detectors::{self, FileInput};
use crate::fixing::fix::pipeline::{FixStep, rewrite};
use crate::fixing::source::{SourceFile, normalize, read};
use crate::modifiers::plan::{Global, Group};

const PYTHON_EXTENSION: &str = "py";

struct Files {
    paths: Vec<PathBuf>,
    contents: Vec<String>,
}

fn load(paths: &[PathBuf]) -> Result<Files> {
    let paths: Vec<PathBuf> = paths
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == PYTHON_EXTENSION))
        .map(|path| normalize(path))
        .collect();
    let contents = paths
        .par_iter()
        .map(|path| read(path))
        .collect::<Result<Vec<_>>>()?;
    Ok(Files { paths, contents })
}

fn syntax_errors(files: &Files) -> Vec<String> {
    files
        .paths
        .par_iter()
        .zip(&files.contents)
        .filter_map(|(path, content)| {
            SourceFile::parse(path.clone(), content.clone())
                .err()
                .map(|report| report.to_string())
        })
        .collect()
}

fn applicable<'a>(
    fixers: &'a [FixStep],
    precheck: bool,
    path: &Path,
    content: &str,
) -> Result<Vec<&'a FixStep>> {
    let mut steps = Vec::new();
    for step in fixers {
        if !step.allows(path)? || (precheck && !step.fixer.applies(content)) {
            continue;
        }
        steps.push(step);
    }
    Ok(steps)
}

fn run_fixers(
    group: &Group,
    files: &Files,
    current: &[Option<String>],
) -> Result<Vec<Option<String>>> {
    let fixers = group.fixers.as_slice();
    let precheck = group.precheck;
    files
        .paths
        .par_iter()
        .zip(&files.contents)
        .zip(current)
        .map(|((path, original), rewritten)| {
            let content = rewritten.as_deref().unwrap_or(original);
            let steps = applicable(fixers, precheck, path, content)?;
            if steps.is_empty() {
                return Ok(None);
            }
            rewrite(&steps, path, content)
        })
        .collect()
}

struct Findings {
    messages: Vec<String>,
    changed: bool,
}

fn detector_files(files: &Files) -> Result<Vec<detectors::SourceFile>> {
    detectors::parse_all(
        files
            .paths
            .iter()
            .zip(&files.contents)
            .map(|(path, content)| FileInput {
                path: path.clone(),
                content: content.clone(),
            })
            .collect(),
    )
}

fn run_global(
    global: &Global,
    files: &Files,
    parsed: &mut Option<Vec<detectors::SourceFile>>,
) -> Result<Findings> {
    match global {
        Global::Detector(detector) => {
            if parsed.is_none() {
                *parsed = Some(detector_files(files)?);
            }
            let violations = detector.run(
                parsed.as_deref().unwrap_or_default(),
                &std::env::current_dir()?,
            )?;
            Ok(Findings {
                changed: !violations.is_empty(),
                messages: violations.iter().map(ToString::to_string).collect(),
            })
        }
        Global::Generator(generator) => {
            let generated = generator.generate(&files.paths)?;
            Ok(Findings {
                changed: generated.changed,
                messages: generated.messages,
            })
        }
    }
}

struct Line {
    text: String,
    modification: bool,
}

#[derive(Default)]
struct Report {
    lines: Vec<Line>,
}

impl Report {
    fn message(&mut self, text: String) {
        self.lines.push(Line {
            text,
            modification: false,
        });
    }

    fn modification(&mut self, text: String) {
        self.lines.push(Line {
            text,
            modification: true,
        });
    }

    fn flush(self, out: &mut impl Write, completed: bool) -> Result<()> {
        for line in self
            .lines
            .into_iter()
            .filter(|line| completed || !line.modification)
        {
            writeln!(out, "{}", line.text)?;
        }
        Ok(())
    }
}

fn execute(groups: &[Group], paths: &[PathBuf], report: &mut Report) -> Result<u8> {
    let files = load(paths)?;
    let invalid = syntax_errors(&files);
    if !invalid.is_empty() {
        for message in invalid {
            report.message(message);
        }
        return Ok(1);
    }
    let mut current: Vec<Option<String>> = vec![None; files.paths.len()];
    let mut parsed = None;
    let mut failed = false;
    for group in groups {
        for check in &group.checks {
            let findings = run_global(&check.global, &files, &mut parsed)?;
            for message in &findings.messages {
                for _ in 0..check.echoes {
                    report.message(message.clone());
                }
            }
            failed |= findings.changed;
            if findings.changed && group.short_circuit {
                break;
            }
        }
        if group.fixers.is_empty() {
            continue;
        }
        for (index, rewritten) in run_fixers(group, &files, &current)?.into_iter().enumerate() {
            let Some(content) = rewritten else {
                continue;
            };
            current[index] = Some(content);
            failed = true;
            for _ in 0..group.echoes {
                report.modification(format!(
                    "File {} was modified",
                    files.paths[index].display()
                ));
            }
        }
    }
    for (path, content) in files.paths.iter().zip(current) {
        if let Some(content) = content {
            fs::write(path, content).with_context(|| format!("cannot write {}", path.display()))?;
        }
    }
    Ok(u8::from(failed))
}

pub fn run(groups: &[Group], paths: &[PathBuf], out: &mut impl Write) -> Result<u8> {
    let mut report = Report::default();
    let outcome = execute(groups, paths, &mut report);
    report.flush(out, outcome.is_ok())?;
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flushed(report: Report, completed: bool) -> String {
        let mut out = Vec::new();
        report.flush(&mut out, completed).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn report() -> Report {
        let mut report = Report::default();
        report.message("a.py:1: finding".to_owned());
        report.modification("File a.py was modified".to_owned());
        report.message("b.py:2: finding".to_owned());
        report
    }

    #[test]
    fn a_completed_run_keeps_the_original_order() {
        assert_eq!(
            flushed(report(), true),
            "a.py:1: finding\nFile a.py was modified\nb.py:2: finding\n"
        );
    }

    #[test]
    fn a_failed_run_drops_claims_about_files_that_were_not_written() {
        assert_eq!(
            flushed(report(), false),
            "a.py:1: finding\nb.py:2: finding\n"
        );
    }
}
