use ruff_python_ast::token::TokenKind;
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::fixing::source::SourceFile;

#[derive(Clone)]
pub struct Piece {
    pub body: String,
    pub comma: Option<String>,
    pub after: String,
}

impl Piece {
    pub fn new(body: impl Into<String>) -> Self {
        Self {
            body: body.into(),
            comma: None,
            after: String::new(),
        }
    }
}

pub fn join(pieces: &[Piece]) -> String {
    let mut joined = String::new();
    for (index, piece) in pieces.iter().enumerate() {
        joined.push_str(&piece.body);
        match &piece.comma {
            Some(comma) => joined.push_str(comma),
            None if index + 1 < pieces.len() => joined.push_str(", "),
            None => {}
        }
        joined.push_str(&piece.after);
    }
    joined
}

pub struct List {
    pub pieces: Vec<Piece>,
    pub start: TextSize,
    pub end: TextSize,
}

impl List {
    pub fn range(&self) -> TextRange {
        TextRange::new(self.start, self.end)
    }
}

pub fn split(
    file: &SourceFile,
    items: &[TextRange],
    closing: TextSize,
    text: impl Fn(TextRange) -> String,
) -> List {
    let mut pieces = Vec::new();
    let mut end = items.last().map_or(closing, |item| item.end());
    for (index, item) in items.iter().enumerate() {
        let next = items.get(index + 1).map_or(closing, |next| next.start());
        let between = TextRange::new(item.end(), next);
        let comma = file
            .tokens_in(between)
            .iter()
            .any(|token| token.kind() == TokenKind::Comma);
        if comma && index + 1 == items.len() {
            end = next;
        }
        pieces.push(Piece {
            body: text(*item),
            comma: comma.then(|| text(between)),
            after: String::new(),
        });
    }
    List {
        pieces,
        start: items.first().map_or(closing, |item| item.start()),
        end,
    }
}

pub fn closing_paren(file: &SourceFile, range: impl Ranged) -> TextSize {
    file.tokens_in(range.range())
        .iter()
        .rev()
        .find(|token| token.kind() == TokenKind::Rpar)
        .map_or(range.range().end(), Ranged::start)
}

#[cfg(test)]
mod tests {
    use ruff_python_ast::Stmt;

    use super::*;

    fn pieces_of(code: &str) -> (SourceFile, Vec<TextRange>, TextSize) {
        let file = SourceFile::parse("test.py".into(), code.to_owned()).expect("valid code");
        let Stmt::ImportFrom(import) = &file.body()[0] else {
            panic!("expected an import");
        };
        let ranges = import.names.iter().map(Ranged::range).collect();
        let closing = closing_paren(&file, import);
        (file, ranges, closing)
    }

    fn listed(code: &str) -> (String, List) {
        let (file, ranges, closing) = pieces_of(code);
        let list = split(&file, &ranges, closing, |range| file.text(range).to_owned());
        (file.text(list.range()).to_owned(), list)
    }

    #[test]
    fn the_range_spans_every_item_exactly_once() {
        let (covered, list) = listed("from typing import List, Literal, Any\n");
        assert_eq!(covered, "List, Literal, Any");
        assert_eq!(join(&list.pieces), "List, Literal, Any");
    }

    #[test]
    fn a_trailing_comma_belongs_to_the_last_piece() {
        let (covered, list) = listed("from typing import (List, Any,)\n");
        assert_eq!(covered, "List, Any,");
        assert_eq!(list.pieces[1].comma.as_deref(), Some(","));
        assert_eq!(join(&list.pieces), "List, Any,");
    }

    #[test]
    fn a_missing_comma_is_added_between_pieces_only() {
        let pieces = [Piece::new("a"), Piece::new("b"), Piece::new("c")];
        assert_eq!(join(&pieces), "a, b, c");
    }

    #[test]
    fn explicit_separators_and_trailing_text_are_kept() {
        let pieces = [
            Piece {
                body: "a".to_owned(),
                comma: Some(",\n    ".to_owned()),
                after: String::new(),
            },
            Piece {
                body: "b".to_owned(),
                comma: None,
                after: "  # note".to_owned(),
            },
        ];
        assert_eq!(join(&pieces), "a,\n    b  # note");
    }

    #[test]
    fn the_closing_parenthesis_is_found_from_the_right() {
        let (file, _, closing) = pieces_of("from typing import (List, Any)\n");
        assert_eq!(&file.content[usize::from(closing)..], ")\n");
    }
}
