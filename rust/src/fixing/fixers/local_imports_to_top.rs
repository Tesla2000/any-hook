use std::collections::BTreeSet;

use anyhow::Result;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{Expr, Stmt};
use ruff_text_size::{Ranged, TextRange};
use serde::Deserialize;

use crate::fixing::fix::changes::ModuleChange;
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::layout::{Unit, indent_at, is_indented_block, reindented, units};
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::resolve::is_external_module;
use crate::fixing::source::SourceFile;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalImportsToTop {
    #[serde(default)]
    include_src_imports: bool,
}

struct Moved {
    code: String,
    statement: String,
}

struct Lift<'a> {
    options: &'a LocalImportsToTop,
    guard: Guard<'a>,
    file: &'a SourceFile,
    depth: usize,
    moved: Vec<Moved>,
    edits: Edits,
}

fn is_import(statement: &Stmt) -> bool {
    matches!(statement, Stmt::Import(_) | Stmt::ImportFrom(_))
}

fn statement_code(file: &SourceFile, statement: &Stmt, indent: &str) -> String {
    let followed_by_semicolon = file
        .tokens()
        .iter()
        .find(|token| token.start() >= statement.end())
        .is_some_and(|token| token.kind() == TokenKind::Semi);
    let separator = if followed_by_semicolon { ";" } else { "" };
    format!(
        "{}{separator}",
        reindented(file, statement.range(), indent, "")
    )
}

fn insertion_point(body: &[Unit]) -> usize {
    body.iter()
        .enumerate()
        .position(|(index, unit)| {
            let docstring = index == 0
                && matches!(unit.first(), Stmt::Expr(expression)
                    if matches!(expression.value.as_ref(), Expr::StringLiteral(_) | Expr::FString(_) | Expr::BytesLiteral(_)));
            !unit.is_simple() || !(is_import(unit.first()) || docstring)
        })
        .unwrap_or(body.len())
}

impl Lift<'_> {
    fn should_move(&self, statement: &Stmt) -> bool {
        let include = self.options.include_src_imports;
        match statement {
            Stmt::ImportFrom(import) if import.level > 0 => include,
            Stmt::ImportFrom(import) => import
                .module
                .as_ref()
                .is_none_or(|module| module.contains('.') || include || is_external_module(module)),
            Stmt::Import(import) => import.names.iter().all(|alias| {
                alias.name.contains('.') || include || is_external_module(&alias.name)
            }),
            _ => false,
        }
    }

    fn lift(&mut self, unit: &Unit) -> bool {
        let first = unit.first();
        if !is_import(first) || self.guard.ignored(first.start()) || !self.should_move(first) {
            return false;
        }
        let indent = indent_at(&self.file.content, first.start());
        let line = reindented(
            self.file,
            TextRange::new(first.start(), unit.end),
            indent,
            "",
        );
        self.moved.push(Moved {
            code: line.trim().to_owned(),
            statement: statement_code(self.file, first, indent),
        });
        true
    }

    fn remove(&mut self, body: &[Unit], lifted: &[bool]) {
        if lifted.iter().all(|&moved| moved)
            && let (Some(first), Some(last)) = (body.first(), body.last())
        {
            let indent = indent_at(&self.file.content, first.first().start());
            self.edits.replace(
                TextRange::new(first.leading, last.end),
                format!("{indent}pass\n"),
            );
            return;
        }
        for (unit, _) in body.iter().zip(lifted).filter(|(_, moved)| **moved) {
            self.edits.delete(TextRange::new(unit.leading, unit.end));
        }
    }
}

impl<'b> SourceOrderVisitor<'b> for Lift<'_> {
    fn visit_body(&mut self, body: &'b [Stmt]) {
        let movable = self.depth > 0 && is_indented_block(&self.file.content, body);
        let grouped = units(self.file, body, false);
        let mut lifted = Vec::new();
        for unit in &grouped {
            let moved = movable && unit.is_simple() && self.lift(unit);
            lifted.push(moved);
            if !moved {
                for statement in unit.statements {
                    self.visit_stmt(statement);
                }
            }
        }
        self.remove(&grouped, &lifted);
    }

    fn visit_stmt(&mut self, statement: &'b Stmt) {
        match statement {
            Stmt::ClassDef(class) => {
                self.guard.enter(class.name.start());
                self.depth += 1;
                walk_stmt(self, statement);
                self.depth -= 1;
                self.guard.leave();
            }
            Stmt::FunctionDef(_) => {
                self.depth += 1;
                walk_stmt(self, statement);
                self.depth -= 1;
            }
            _ => walk_stmt(self, statement),
        }
    }
}

impl Fixer for LocalImportsToTop {
    fn applies(&self, content: &str) -> bool {
        content.contains("import ") || content.contains("from ")
    }

    fn moves_statements(&self) -> bool {
        true
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let file = &document.file;
        let top = units(file, file.body(), true);
        let existing: BTreeSet<String> = top
            .iter()
            .filter(|unit| unit.is_simple() && is_import(unit.first()))
            .map(|unit| {
                file.content[TextRange::new(unit.leading, unit.end)]
                    .trim()
                    .to_owned()
            })
            .collect();
        let mut visitor = Lift {
            options: self,
            guard,
            file,
            depth: 0,
            moved: Vec::new(),
            edits: Edits::default(),
        };
        for statement in file.body() {
            visitor.visit_stmt(statement);
        }
        let mut seen = BTreeSet::new();
        let lines: Vec<String> = visitor
            .moved
            .into_iter()
            .filter(|moved| {
                !existing.contains(&moved.code)
                    && !existing.contains(&moved.statement)
                    && seen.insert(moved.code.clone())
            })
            .map(|moved| moved.code)
            .collect();
        let changes = if lines.is_empty() {
            Vec::new()
        } else {
            vec![ModuleChange::Insert {
                index: insertion_point(&top),
                lines,
            }]
        };
        Ok(Fix {
            edits: visitor.edits,
            changes,
        })
    }
}
