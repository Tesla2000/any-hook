use anyhow::Result;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_expr, walk_stmt};
use ruff_python_ast::{Expr, Identifier, Stmt};
use ruff_text_size::Ranged;
use serde::Deserialize;

use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::parenthesized;
use crate::fixing::source::SourceFile;

const PYDANTIC: &str = "pydantic";
const LEGACY: &str = "v1";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PydanticV1ToV2 {}

struct Upgrade<'a> {
    guard: Guard<'a>,
    file: &'a SourceFile,
    edits: Edits,
}

impl Upgrade<'_> {
    fn module(&mut self, statement: &Stmt, module: &Identifier) {
        let mut parts = module.as_str().split('.');
        if parts.next() != Some(PYDANTIC)
            || parts.next() != Some(LEGACY)
            || self.guard.ignored(statement.start())
        {
            return;
        }
        let upgraded: Vec<&str> = std::iter::once(PYDANTIC).chain(parts).collect();
        self.edits.replace(module, upgraded.join("."));
    }
}

impl<'b> SourceOrderVisitor<'b> for Upgrade<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        match statement {
            Stmt::ImportFrom(import) => {
                if let Some(module) = &import.module {
                    self.module(statement, module);
                }
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    self.module(statement, &alias.name);
                }
            }
            _ => walk_stmt(self, statement),
        }
    }

    fn visit_expr(&mut self, expression: &'b Expr) {
        walk_expr(self, expression);
        let Expr::Attribute(attribute) = expression else {
            return;
        };
        let Expr::Attribute(inner) = attribute.value.as_ref() else {
            return;
        };
        if matches!(inner.value.as_ref(), Expr::Name(name) if name.id.as_str() == PYDANTIC)
            && inner.attr.as_str() == LEGACY
            && !self.guard.ignored(expression.start())
        {
            let replacement =
                self.file.content[parenthesized(self.file, &inner.value, inner)].to_owned();
            self.edits.replace(
                parenthesized(self.file, &attribute.value, attribute),
                replacement,
            );
        }
    }
}

impl Fixer for PydanticV1ToV2 {
    fn applies(&self, content: &str) -> bool {
        content.contains("pydantic.v1")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Upgrade {
            guard,
            file: &document.file,
            edits: Edits::default(),
        };
        for statement in document.file.body() {
            visitor.visit_stmt(statement);
        }
        Ok(Fix {
            edits: visitor.edits,
            changes: Vec::new(),
        })
    }
}
