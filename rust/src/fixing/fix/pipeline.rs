use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result};
use fancy_regex::Regex;

use crate::fixing::filter::Filter;
use crate::fixing::fix::Fixer;
use crate::fixing::fix::changes::ModuleChange;
use crate::fixing::fix::document::Document;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::scope::Scope;

pub struct FixStep {
    pub name: &'static str,
    pub fixer: Box<dyn Fixer>,
    pub ignore: Regex,
    pub filter: Filter,
    pub enclosing: Vec<Arc<Filter>>,
}

impl FixStep {
    pub fn allows(&self, path: &Path) -> Result<bool> {
        for filter in &self.enclosing {
            if !filter.allows_path(path)? {
                return Ok(false);
            }
        }
        self.filter.allows_path(path)
    }
}

fn run_step(
    step: &FixStep,
    path: &Path,
    mut document: Document,
    changes: &mut Vec<ModuleChange>,
) -> Result<Document> {
    loop {
        let scope = Scope {
            path,
            ignore: &step.ignore,
            filter: &step.filter,
        };
        let fix = step.fixer.fix(&document, Guard::new(&document, &scope)?)?;
        let repeat = step.fixer.repeats() && !fix.edits.is_empty();
        changes.extend(fix.changes);
        document = document
            .apply(&fix.edits)
            .with_context(|| format!("{} produced invalid Python", step.name))?;
        if !repeat {
            return Ok(document);
        }
    }
}

pub fn rewrite(steps: &[&FixStep], path: &Path, content: &str) -> Result<Option<String>> {
    let context = || format!("cannot fix {}", path.display());
    rewritten(steps, path, content).with_context(context)
}

fn rewritten(steps: &[&FixStep], path: &Path, content: &str) -> Result<Option<String>> {
    let mut document = Document::new(path.to_path_buf(), content.to_owned())?;
    let mut changes: Vec<Vec<ModuleChange>> = steps.iter().map(|_| Vec::new()).collect();
    let ordered = steps
        .iter()
        .enumerate()
        .filter(|(_, step)| !step.fixer.moves_statements())
        .chain(
            steps
                .iter()
                .enumerate()
                .filter(|(_, step)| step.fixer.moves_statements()),
        );
    for (index, step) in ordered {
        document = run_step(step, path, document, &mut changes[index])?;
    }
    for change in changes.into_iter().flatten() {
        let edits = change.edits(&document.file);
        document = document
            .apply(&edits)
            .context("rewriting the imports produced invalid Python")?;
    }
    let rewritten = document.into_content();
    Ok((rewritten != content).then_some(rewritten))
}
