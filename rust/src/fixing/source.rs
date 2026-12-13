use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};
use ruff_python_ast::token::{Token, Tokens};
use ruff_python_ast::{ModModule, Stmt};
use ruff_python_parser::{Parsed, parse_module};
use ruff_source_file::LineIndex;
use ruff_text_size::{Ranged, TextRange, TextSize};

pub struct SourceFile {
    pub path: PathBuf,
    pub content: String,
    parsed: Parsed<ModModule>,
    index: LineIndex,
}

pub fn normalize(path: &Path) -> PathBuf {
    path.components()
        .filter(|component| !matches!(component, Component::CurDir))
        .collect()
}

pub fn parts(path: &Path) -> Vec<String> {
    normalize(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect()
}

pub fn read(path: &Path) -> Result<String> {
    let content =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    Ok(content.replace("\r\n", "\n").replace('\r', "\n"))
}

impl SourceFile {
    pub fn parse(path: PathBuf, content: String) -> Result<Self, String> {
        let index = LineIndex::from_source_text(&content);
        match parse_module(&content) {
            Ok(parsed) => Ok(Self {
                path,
                content,
                parsed,
                index,
            }),
            Err(error) => Err(format!(
                "{}:{}: Syntax error: {}",
                path.display(),
                index.line_index(error.location.start()),
                error.error
            )),
        }
    }

    pub fn body(&self) -> &[Stmt] {
        &self.parsed.syntax().body
    }

    pub fn tokens(&self) -> &[Token] {
        self.parsed.tokens()
    }

    pub fn token_stream(&self) -> &Tokens {
        self.parsed.tokens()
    }

    pub fn tokens_in(&self, range: TextRange) -> &[Token] {
        self.parsed.tokens().in_range(range)
    }

    pub fn text(&self, node: impl Ranged) -> &str {
        &self.content[node.range()]
    }

    pub fn line_of(&self, offset: TextSize) -> usize {
        self.index.line_index(offset).get()
    }
}
