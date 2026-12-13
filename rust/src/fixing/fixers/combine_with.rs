use anyhow::Result;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{Stmt, StmtWith};
use ruff_text_size::{Ranged, TextRange, TextSize};
use serde::Deserialize;

use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::layout::{footer_end, indent_at, is_indented_block, line_end, reindented};
use crate::fixing::fix::pieces::{List, join, split};
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::source::SourceFile;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CombineWith {}

struct Header {
    items: List,
    colon: TextSize,
}

fn header(file: &SourceFile, with: &StmtWith) -> Option<Header> {
    let items: Vec<TextRange> = with.items.iter().map(Ranged::range).collect();
    let last = items.last()?.end();
    let after = file.tokens_in(TextRange::new(last, with.body.first()?.start()));
    let colon = after
        .iter()
        .find(|token| token.kind() == TokenKind::Colon)?
        .start();
    let closing = after
        .iter()
        .find(|token| token.kind() == TokenKind::Rpar)
        .map_or(colon, Ranged::start);
    Some(Header {
        items: split(file, &items, closing, |range| {
            file.content[range].to_owned()
        }),
        colon,
    })
}

fn nested<'a>(file: &SourceFile, outer: &'a StmtWith) -> Option<&'a StmtWith> {
    match outer.body.as_slice() {
        [Stmt::With(inner)]
            if inner.is_async == outer.is_async
                && is_indented_block(&file.content, &outer.body)
                && is_indented_block(&file.content, &inner.body) =>
        {
            Some(inner)
        }
        _ => None,
    }
}

fn merge(file: &SourceFile, outer: &StmtWith, inner: &StmtWith, edits: &mut Edits) {
    let content = file.content.as_str();
    let (Some(mut first), Some(second)) = (header(file, outer), header(file, inner)) else {
        return;
    };
    if let Some(last) = first.items.pieces.last_mut() {
        last.comma = Some(", ".to_owned());
    }
    let mut pieces = first.items.pieces.clone();
    pieces.extend(second.items.pieces);
    let outer_indent = indent_at(content, outer.start());
    let inner_indent = indent_at(content, inner.start());
    let Some(statement) = inner.body.first() else {
        return;
    };
    let body_indent = indent_at(content, statement.start());
    let increment = body_indent.strip_prefix(inner_indent).unwrap_or("    ");
    let kept = footer_end(content, line_end(content, inner.end()), inner_indent.len());
    let replaced = footer_end(content, line_end(content, outer.end()), outer_indent.len());
    let body = reindented(
        file,
        TextRange::new(second.colon, kept),
        body_indent,
        &format!("{outer_indent}{increment}"),
    );
    let combined = format!(
        "{}{}{}{body}",
        &content[TextRange::new(outer.start(), first.items.start)],
        join(&pieces),
        &content[TextRange::new(first.items.end, first.colon)],
    );
    edits.replace(TextRange::new(outer.start(), replaced), combined);
}

struct Combine<'a> {
    guard: Guard<'a>,
    file: &'a SourceFile,
    edits: Edits,
}

impl<'b> SourceOrderVisitor<'b> for Combine<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        if let Stmt::With(outer) = statement
            && !self.guard.header_ignored(statement.start())
            && let Some(inner) = nested(self.file, outer)
        {
            merge(self.file, outer, inner, &mut self.edits);
            return;
        }
        walk_stmt(self, statement);
    }
}

impl Fixer for CombineWith {
    fn applies(&self, content: &str) -> bool {
        content.contains("with ")
    }

    fn repeats(&self) -> bool {
        true
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Combine {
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
