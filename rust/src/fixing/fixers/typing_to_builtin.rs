use std::collections::BTreeSet;

use anyhow::Result;
use ruff_python_ast::visitor::source_order::{
    SourceOrderVisitor, walk_expr, walk_keyword, walk_stmt,
};
use ruff_python_ast::{Expr, Keyword, Stmt};
use ruff_text_size::{Ranged, TextRange};
use serde::Deserialize;

use crate::fixing::fix::changes::{ModuleChange, imports_module};
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::{Fix, Fixer};

const TYPING: &str = "typing";
const BUILTINS: [(&str, &str); 6] = [
    ("Dict", "dict"),
    ("List", "list"),
    ("Set", "set"),
    ("FrozenSet", "frozenset"),
    ("Tuple", "tuple"),
    ("Type", "type"),
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypingToBuiltin {}

struct Modernize<'a> {
    guard: Guard<'a>,
    imported: BTreeSet<&'static str>,
    in_annotation: bool,
    attributes: usize,
    edits: Edits,
    transformed: BTreeSet<&'static str>,
    kept: BTreeSet<&'static str>,
}

impl Modernize<'_> {
    fn rename(&mut self, name: &str, range: TextRange) {
        if !self.in_annotation || self.attributes > 0 {
            return;
        }
        let Some((old, new)) = BUILTINS
            .iter()
            .find(|(old, _)| *old == name && self.imported.contains(old))
        else {
            return;
        };
        if self.guard.ignored(range.start()) {
            self.kept.insert(old);
            return;
        }
        self.transformed.insert(old);
        self.edits.replace(range, *new);
    }
}

impl<'a> SourceOrderVisitor<'a> for Modernize<'_> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        if let Stmt::ImportFrom(import) = statement
            && imports_module(import, TYPING)
        {
            for alias in &import.names {
                self.imported.extend(
                    BUILTINS
                        .iter()
                        .map(|(old, _)| *old)
                        .filter(|old| alias.name.as_str() == *old || alias.name.as_str() == "*"),
                );
            }
        }
        walk_stmt(self, statement);
    }

    fn visit_annotation(&mut self, annotation: &'a Expr) {
        self.in_annotation = true;
        self.visit_expr(annotation);
        self.in_annotation = false;
    }

    fn visit_expr(&mut self, expression: &'a Expr) {
        match expression {
            Expr::Name(name) => self.rename(name.id.as_str(), name.range()),
            Expr::Attribute(_) => {
                self.attributes += 1;
                walk_expr(self, expression);
                self.attributes -= 1;
            }
            _ => walk_expr(self, expression),
        }
    }

    fn visit_keyword(&mut self, keyword: &'a Keyword) {
        if let Some(name) = &keyword.arg {
            self.rename(name.as_str(), name.range());
        }
        walk_keyword(self, keyword);
    }
}

impl Fixer for TypingToBuiltin {
    fn applies(&self, content: &str) -> bool {
        BUILTINS.iter().any(|(old, _)| content.contains(old))
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Modernize {
            guard,
            imported: BTreeSet::new(),
            in_annotation: false,
            attributes: 0,
            edits: Edits::default(),
            transformed: BTreeSet::new(),
            kept: BTreeSet::new(),
        };
        for statement in document.file.body() {
            visitor.visit_stmt(statement);
        }
        let remove: Vec<&'static str> = visitor
            .transformed
            .difference(&visitor.kept)
            .copied()
            .collect();
        Ok(Fix {
            edits: visitor.edits,
            changes: vec![ModuleChange::Imports {
                module: TYPING,
                add: Vec::new(),
                remove,
            }],
        })
    }
}
