use anyhow::Result;
use ruff_python_ast::token::TokenKind;
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::fixing::fix::document::Document;
use crate::fixing::fix::scope::Scope;

pub struct Guard<'a> {
    document: &'a Document,
    ignored_lines: Vec<TextRange>,
    ignored_headers: Vec<TextRange>,
    excluded: Vec<(usize, usize)>,
    compounds: Vec<bool>,
}

fn starts_compound(kind: TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::If
            | TokenKind::Elif
            | TokenKind::Else
            | TokenKind::For
            | TokenKind::While
            | TokenKind::With
            | TokenKind::Def
            | TokenKind::Class
            | TokenKind::Try
            | TokenKind::Except
            | TokenKind::Finally
            | TokenKind::Async
            | TokenKind::Match
            | TokenKind::Case
            | TokenKind::At
    )
}

impl<'a> Guard<'a> {
    pub fn new(document: &'a Document, scope: &Scope) -> Result<Self> {
        let file = &document.file;
        let mut ignored_lines = Vec::new();
        let mut ignored_headers = Vec::new();
        let mut first = None;
        let mut last = None;
        let mut comment = None;
        for token in file.tokens() {
            match token.kind() {
                TokenKind::Comment => comment = Some(token.range()),
                TokenKind::NonLogicalNewline | TokenKind::Indent | TokenKind::Dedent => {
                    if first.is_none() {
                        comment = None;
                    }
                }
                TokenKind::Newline => {
                    if let (Some((start, kind)), Some(found)) = (first, comment)
                        && scope.ignore.is_match(&file.content[found])?
                    {
                        let line = TextRange::new(start, token.start());
                        if !starts_compound(kind) {
                            ignored_lines.push(line);
                        } else if last == Some(TokenKind::Colon) {
                            ignored_headers.push(line);
                        }
                    }
                    first = None;
                    comment = None;
                }
                kind => {
                    first.get_or_insert((token.start(), kind));
                    last = Some(kind);
                }
            }
        }
        Ok(Self {
            document,
            ignored_lines,
            ignored_headers,
            excluded: scope.filter.excluded_spans(scope.path)?,
            compounds: Vec::new(),
        })
    }

    pub fn ignored(&self, position: TextSize) -> bool {
        if self
            .ignored_lines
            .iter()
            .any(|line| line.contains(position))
            || self.compounds.last() == Some(&true)
        {
            return true;
        }
        let line = self
            .document
            .original_line(self.document.file.line_of(position));
        self.excluded
            .iter()
            .any(|(start, end)| (*start..=*end).contains(&line))
    }

    pub fn header_ignored(&self, header: TextSize) -> bool {
        self.ignored_headers
            .iter()
            .find(|line| line.end() > header)
            .is_some_and(|line| line.start() <= header)
    }

    pub fn enter(&mut self, header: TextSize) {
        let ignored = self.header_ignored(header);
        self.compounds.push(ignored);
    }

    pub fn leave(&mut self) -> bool {
        self.compounds.pop().unwrap_or_default()
    }
}
