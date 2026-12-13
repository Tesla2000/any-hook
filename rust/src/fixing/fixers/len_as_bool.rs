use anyhow::Result;
use ruff_python_ast::visitor::source_order::{
    SourceOrderVisitor, walk_elif_else_clause, walk_expr, walk_stmt,
};
use ruff_python_ast::{AnyNodeRef, ElifElseClause, Expr, ExprCall, Stmt, UnaryOp};
use ruff_text_size::{Ranged, TextRange};
use serde::Deserialize;

use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::pieces::closing_paren;
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::{parenthesized, spaced};
use crate::fixing::source::SourceFile;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LenAsBool {}

struct Measured<'a> {
    call: &'a ExprCall,
    argument: &'a Expr,
}

fn sole_argument(call: &ExprCall) -> Option<&Expr> {
    match (&*call.arguments.args, &*call.arguments.keywords) {
        ([Expr::Starred(starred)], []) => Some(&starred.value),
        ([argument], []) => Some(argument),
        ([], [keyword]) => Some(&keyword.value),
        _ => None,
    }
}

fn is_named(call: &ExprCall, name: &str) -> bool {
    matches!(call.func.as_ref(), Expr::Name(function) if function.id.as_str() == name)
}

fn measured(expression: &Expr) -> Option<Measured<'_>> {
    let Expr::Call(call) = expression else {
        return None;
    };
    if !is_named(call, "len") {
        return None;
    }
    Some(Measured {
        call,
        argument: sole_argument(call)?,
    })
}

struct Simplify<'a> {
    guard: Guard<'a>,
    file: &'a SourceFile,
    edits: Edits,
}

impl Simplify<'_> {
    fn argument_text(&self, measured: &Measured) -> String {
        let range = parenthesized(self.file, measured.argument, &measured.call.arguments);
        self.edits.render(&self.file.content, range)
    }

    fn replace(&mut self, range: TextRange, replacement: String) {
        self.edits
            .replace(range, spaced(self.file, range, replacement));
    }

    fn condition<'n>(&mut self, test: &Expr, parent: impl Into<AnyNodeRef<'n>>) {
        let Some(found) = measured(test) else {
            return;
        };
        let replacement = self.argument_text(&found);
        self.replace(parenthesized(self.file, test, parent), replacement);
    }

    fn negation(&mut self, expression: &Expr) {
        let Expr::UnaryOp(unary) = expression else {
            return;
        };
        if unary.op != UnaryOp::Not || self.guard.ignored(expression.start()) {
            return;
        }
        let Some(found) = measured(&unary.operand) else {
            return;
        };
        let replacement = self.argument_text(&found);
        self.replace(parenthesized(self.file, &unary.operand, unary), replacement);
    }

    fn truthiness(&mut self, expression: &Expr) {
        let Expr::Call(call) = expression else {
            return;
        };
        if !is_named(call, "bool")
            || call.arguments.len() != 1
            || self.guard.ignored(expression.start())
        {
            return;
        }
        let Some(found) = sole_argument(call).and_then(measured) else {
            return;
        };
        let replacement = self.argument_text(&found);
        let closing = closing_paren(self.file, call);
        let start = self
            .file
            .tokens_in(call.arguments.range())
            .iter()
            .skip(1)
            .find(|token| !token.kind().is_trivia())
            .map_or(closing, Ranged::start);
        self.edits
            .replace(TextRange::new(start, closing), replacement);
    }
}

impl<'b> SourceOrderVisitor<'b> for Simplify<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        match statement {
            Stmt::If(branch) => {
                self.guard.enter(statement.start());
                walk_stmt(self, statement);
                for clause in branch.elif_else_clauses.iter().rev() {
                    if let Some(test) = &clause.test
                        && !self.guard.leave()
                    {
                        self.condition(test, clause);
                    }
                }
                if !self.guard.leave() {
                    self.condition(&branch.test, branch);
                }
            }
            Stmt::While(looped) => {
                self.guard.enter(statement.start());
                walk_stmt(self, statement);
                if !self.guard.leave() {
                    self.condition(&looped.test, looped);
                }
            }
            _ => walk_stmt(self, statement),
        }
    }

    fn visit_elif_else_clause(&mut self, clause: &'b ElifElseClause) {
        if clause.test.is_some() {
            self.guard.enter(clause.start());
        }
        walk_elif_else_clause(self, clause);
    }

    fn visit_expr(&mut self, expression: &'b Expr) {
        walk_expr(self, expression);
        self.negation(expression);
        self.truthiness(expression);
    }
}

impl Fixer for LenAsBool {
    fn applies(&self, content: &str) -> bool {
        content.contains("len(")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Simplify {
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
