use anyhow::Result;
use ruff_python_ast::token::{Token, TokenKind};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{Expr, ExprTuple, Stmt};
use ruff_text_size::{Ranged, TextRange, TextSize};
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
pub struct ReturnTupleParensDrop {}

fn breaks_line(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::NonLogicalNewline | TokenKind::Comment)
}

fn depth_change(kind: TokenKind) -> isize {
    match kind {
        TokenKind::Lpar | TokenKind::Lsqb | TokenKind::Lbrace => 1,
        TokenKind::Rpar | TokenKind::Rsqb | TokenKind::Rbrace => -1,
        _ => 0,
    }
}

fn wrapped_on_one_line(tokens: &[Token], tuple: TextSize) -> bool {
    let wrapping = tokens
        .iter()
        .take_while(|token| token.start() <= tuple)
        .filter(|token| token.kind() == TokenKind::Lpar)
        .count();
    let closing_breaks = tokens
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, token)| token.kind() == TokenKind::Rpar)
        .take(wrapping)
        .any(|(index, _)| index > 0 && breaks_line(tokens[index - 1].kind()));
    let mut depth = 0;
    for (index, token) in tokens.iter().enumerate() {
        let opening = token.kind() == TokenKind::Lpar && token.start() <= tuple;
        let separator = depth == wrapping.cast_signed() && token.kind() == TokenKind::Comma;
        if (opening || separator)
            && tokens
                .get(index + 1)
                .is_some_and(|next| breaks_line(next.kind()))
        {
            return false;
        }
        depth += depth_change(token.kind());
    }
    !closing_breaks
}

fn stays_valid(file: &SourceFile, content: TextRange) -> bool {
    let mut depth = 0;
    file.tokens_in(content).iter().all(|token| {
        depth += depth_change(token.kind());
        depth > 0 || token.kind() != TokenKind::NonLogicalNewline
    })
}

struct Unwrap<'a> {
    guard: Guard<'a>,
    file: &'a SourceFile,
    edits: Edits,
}

impl Unwrap<'_> {
    fn unwrap(&mut self, statement: &Stmt, value: &Expr, tuple: &ExprTuple) {
        let (Some(first), Some(last)) = (tuple.elts.first(), tuple.elts.last()) else {
            return;
        };
        let outer = parenthesized(self.file, value, statement);
        let last = parenthesized(self.file, last, tuple).end();
        if !wrapped_on_one_line(self.file.tokens_in(outer), tuple.start()) {
            return;
        }
        let closing = closing_paren(self.file, tuple);
        let trailing_comma = self
            .file
            .tokens_in(TextRange::new(last, closing))
            .iter()
            .any(|token| token.kind() == TokenKind::Comma);
        let content = TextRange::new(
            parenthesized(self.file, first, tuple).start(),
            if trailing_comma { closing } else { last },
        );
        if !stays_valid(self.file, content) {
            return;
        }
        let replacement = self.file.content[content].to_owned();
        self.edits
            .replace(outer, spaced(self.file, outer, replacement));
    }
}

impl<'b> SourceOrderVisitor<'b> for Unwrap<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        walk_stmt(self, statement);
        let Stmt::Return(returned) = statement else {
            return;
        };
        let Some(value) = &returned.value else {
            return;
        };
        if let Expr::Tuple(tuple) = value.as_ref()
            && tuple.parenthesized
            && !self.guard.ignored(statement.start())
        {
            self.unwrap(statement, value, tuple);
        }
    }
}

impl Fixer for ReturnTupleParensDrop {
    fn applies(&self, content: &str) -> bool {
        content.contains("return (")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Unwrap {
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
