use ruff_python_ast::visitor::source_order::{
    SourceOrderVisitor, walk_expr, walk_keyword, walk_stmt,
};
use ruff_python_ast::{Expr, Keyword, Stmt};
use ruff_text_size::{Ranged, TextRange};

use crate::fixing::fix::changes::imports_module;
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;

const ANY: &str = "Any";
const TYPING: &str = "typing";

pub struct Swapped {
    pub edits: Edits,
    pub any_imported: bool,
}

struct Swap<'a> {
    guard: Guard<'a>,
    from: &'static str,
    to: &'static str,
    in_annotation: bool,
    subscripts: usize,
    in_attribute: bool,
    swapped: Swapped,
}

impl Swap<'_> {
    fn rename(&mut self, name: &str, range: TextRange) {
        if (self.in_annotation || self.subscripts > 0)
            && name == self.from
            && !self.in_attribute
            && !self.guard.ignored(range.start())
        {
            self.swapped.edits.replace(range, self.to);
        }
    }
}

impl<'a> SourceOrderVisitor<'a> for Swap<'_> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        if let Stmt::ImportFrom(import) = statement
            && imports_module(import, TYPING)
            && import
                .names
                .iter()
                .any(|alias| alias.name.as_str() == ANY || alias.name.as_str() == "*")
        {
            self.swapped.any_imported = true;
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
            Expr::Subscript(_) => {
                self.subscripts += 1;
                walk_expr(self, expression);
                self.subscripts -= 1;
            }
            Expr::Attribute(_) => {
                self.in_attribute = true;
                walk_expr(self, expression);
                self.in_attribute = false;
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

pub fn swap(document: &Document, guard: Guard, from: &'static str, to: &'static str) -> Swapped {
    let mut visitor = Swap {
        guard,
        from,
        to,
        in_annotation: false,
        subscripts: 0,
        in_attribute: false,
        swapped: Swapped {
            edits: Edits::default(),
            any_imported: false,
        },
    };
    for statement in document.file.body() {
        visitor.visit_stmt(statement);
    }
    visitor.swapped
}
