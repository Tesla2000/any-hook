use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::{Write, stdout};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{Stmt, StmtClassDef};
use ruff_text_size::{Ranged, TextRange};
use serde::Deserialize;

use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::layout::{indent_at, is_indented_block, units};
use crate::fixing::generators::stub_registry::{Field, Registry, build};
use crate::fixing::generators::{Generated, Generator};
use crate::fixing::source::{SourceFile, normalize};

const STUBGEN: &str = "stubgen";
const AUTOIMPORT: &str = "autoimport";

fn default_output_dir() -> PathBuf {
    PathBuf::from(".")
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenerateStubs {
    directories: Vec<PathBuf>,
    #[serde(default = "default_output_dir")]
    output_dir: PathBuf,
}

fn constructor(fields: &[Field], indent: &str) -> String {
    let mut parameters = vec!["self".to_owned()];
    if !fields.is_empty() {
        parameters.push("*".to_owned());
    }
    parameters.extend(fields.iter().map(|field| {
        let default = if field.has_default { " = ..." } else { "" };
        let annotation = field.annotation.replace('\n', &format!("\n{indent}"));
        format!("{}: {annotation}{default}", field.name)
    }));
    format!(
        "{indent}def __init__({}) -> None: ...\n",
        parameters.join(", ")
    )
}

struct Inject<'a> {
    stub: &'a SourceFile,
    registry: &'a Registry,
    edits: Edits,
}

impl Inject<'_> {
    fn inject(&mut self, class: &StmtClassDef) {
        let key = (self.stub.path.clone(), class.name.to_string());
        let Some(fields) = self.registry.get(&key) else {
            return;
        };
        if !is_indented_block(&self.stub.content, &class.body) {
            return;
        }
        let body = units(self.stub, &class.body, false);
        let (Some(first), Some(last)) = (body.first(), body.last()) else {
            return;
        };
        let indent = indent_at(&self.stub.content, first.first().start());
        for unit in &body {
            if matches!(unit.first(), Stmt::FunctionDef(function) if function.name.as_str() == "__init__")
            {
                self.edits.delete(TextRange::new(unit.leading, unit.end));
            }
        }
        self.edits.insert(last.end, constructor(fields, indent));
    }
}

impl<'b> SourceOrderVisitor<'b> for Inject<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        walk_stmt(self, statement);
        if let Stmt::ClassDef(class) = statement {
            self.inject(class);
        }
    }
}

fn with_constructors(path: &Path, content: &str, registry: &Registry) -> Result<String> {
    let mut content = content.to_owned();
    if !content.is_empty() && !content.ends_with('\n') {
        content.push('\n');
    }
    let stub = SourceFile::parse(path.to_path_buf(), content).map_err(anyhow::Error::msg)?;
    let mut visitor = Inject {
        stub: &stub,
        registry,
        edits: Edits::default(),
    };
    for statement in stub.body() {
        visitor.visit_stmt(statement);
    }
    Ok(visitor.edits.apply(&stub.content).content)
}

fn sort_imports(stubs: &[PathBuf]) -> Result<()> {
    let status = Command::new(AUTOIMPORT)
        .args(stubs)
        .stdout(Stdio::null())
        .status()
        .with_context(|| format!("cannot run {AUTOIMPORT}; install any-hook[generate-stubs]"))?;
    if !status.success() {
        bail!("{AUTOIMPORT} failed with {status}");
    }
    Ok(())
}

fn write_all(stubs: &[PathBuf], contents: &[String]) -> Result<()> {
    for (stub, content) in stubs.iter().zip(contents) {
        fs::write(stub, content).with_context(|| format!("cannot write {}", stub.display()))?;
    }
    Ok(())
}

fn post_process(stubs: &[PathBuf], registry: &Registry) -> Result<Vec<String>> {
    if stubs.is_empty() {
        return Ok(Vec::new());
    }
    let originals = stubs
        .iter()
        .map(|stub| {
            fs::read_to_string(stub).with_context(|| format!("cannot read {}", stub.display()))
        })
        .collect::<Result<Vec<_>>>()?;
    let rewritten = stubs
        .iter()
        .zip(&originals)
        .map(|(stub, content)| with_constructors(stub, content, registry))
        .collect::<Result<Vec<_>>>()?;
    for ((stub, original), content) in stubs.iter().zip(&originals).zip(&rewritten) {
        if content != original {
            fs::write(stub, content).with_context(|| format!("cannot write {}", stub.display()))?;
        }
    }
    if let Err(error) = sort_imports(stubs) {
        write_all(stubs, &originals)?;
        return Err(error);
    }
    let mut messages = Vec::new();
    for (stub, original) in stubs.iter().zip(&originals) {
        let processed =
            fs::read_to_string(stub).with_context(|| format!("cannot read {}", stub.display()))?;
        if &processed != original {
            messages.push(format!("Stub {} was post-processed", stub.display()));
        }
    }
    Ok(messages)
}

fn stubs_under(directory: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            stubs_under(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "pyi") {
            found.push(normalize(&path));
        }
    }
    Ok(())
}

impl GenerateStubs {
    fn stubs(&self) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        for directory in &self.directories {
            let mut scanned = normalize(&self.output_dir.join(directory));
            if scanned.as_os_str().is_empty() {
                scanned = default_output_dir();
            }
            stubs_under(&scanned, &mut found)?;
        }
        found.sort();
        Ok(found)
    }

    fn snapshot(&self) -> Result<BTreeMap<PathBuf, String>> {
        self.stubs()?
            .into_iter()
            .map(|path| {
                let content = fs::read_to_string(&path)?;
                Ok((path, content))
            })
            .collect()
    }
}

impl Generator for GenerateStubs {
    fn generate(&self, paths: &[PathBuf]) -> Result<Generated> {
        let selected: Vec<PathBuf> = paths
            .iter()
            .filter(|path| {
                self.directories
                    .iter()
                    .any(|directory| path.starts_with(normalize(directory)))
            })
            .cloned()
            .collect();
        let mut messages = Vec::new();
        if selected.is_empty() {
            return Ok(Generated {
                messages,
                changed: false,
            });
        }
        let current = env::current_dir()?;
        let relative = normalize(&self.output_dir);
        let output = if relative.as_os_str().is_empty() {
            current
        } else {
            current.join(relative)
        };
        let before = self.snapshot()?;
        stdout().flush()?;
        let status = Command::new(STUBGEN)
            .arg("-o")
            .arg(&output)
            .args(&selected)
            .status()
            .with_context(|| format!("cannot run {STUBGEN}; install any-hook[generate-stubs]"))?;
        if !status.success() {
            bail!("{STUBGEN} failed with {status}");
        }
        let stubs = self.stubs()?;
        let registry = build(&selected, &output)?;
        messages.extend(post_process(&stubs, &registry)?);
        Ok(Generated {
            messages,
            changed: self.snapshot()? != before,
        })
    }
}
