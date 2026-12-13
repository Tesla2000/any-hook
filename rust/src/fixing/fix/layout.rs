use ruff_python_ast::Stmt;
use ruff_python_ast::token::TokenKind;
use ruff_text_size::{Ranged, TextRange, TextSize};

use crate::fixing::source::SourceFile;

pub struct Unit<'a> {
    pub statements: &'a [Stmt],
    pub leading: TextSize,
    pub start: TextSize,
    pub end: TextSize,
}

impl<'a> Unit<'a> {
    pub fn first(&self) -> &'a Stmt {
        &self.statements[0]
    }

    pub fn is_simple(&self) -> bool {
        !is_compound(self.first())
    }
}

pub fn is_compound(statement: &Stmt) -> bool {
    matches!(
        statement,
        Stmt::FunctionDef(_)
            | Stmt::ClassDef(_)
            | Stmt::If(_)
            | Stmt::For(_)
            | Stmt::While(_)
            | Stmt::With(_)
            | Stmt::Try(_)
            | Stmt::Match(_)
    )
}

fn offset(position: usize) -> TextSize {
    TextSize::try_from(position).unwrap_or_default()
}

pub fn line_start(content: &str, position: TextSize) -> TextSize {
    offset(
        content[..usize::from(position)]
            .rfind('\n')
            .map_or(0, |index| index + 1),
    )
}

pub fn line_end(content: &str, position: TextSize) -> TextSize {
    let position = usize::from(position);
    offset(
        content[position..]
            .find('\n')
            .map_or(content.len(), |index| position + index + 1),
    )
}

fn width(line: &str) -> usize {
    line.len() - line.trim_start_matches([' ', '\t', '\x0c']).len()
}

pub fn indent_at(content: &str, position: TextSize) -> &str {
    let line = &content[usize::from(line_start(content, position))..];
    &line[..width(line)]
}

fn is_blank_or_comment(line: &str) -> bool {
    let text = line.trim_start();
    text.is_empty() || text.starts_with('#')
}

fn previous_line(content: &str, start: TextSize) -> Option<(TextSize, &str)> {
    if usize::from(start) == 0 {
        return None;
    }
    let previous = line_start(content, start - TextSize::new(1));
    Some((
        previous,
        &content[usize::from(previous)..usize::from(start)],
    ))
}

pub fn is_indented_block(content: &str, body: &[Stmt]) -> bool {
    body.first().is_some_and(|first| {
        let start = line_start(content, first.start());
        content[usize::from(start)..usize::from(first.start())]
            .trim()
            .is_empty()
    })
}

pub fn footer_end(content: &str, end: TextSize, deeper_than: usize) -> TextSize {
    let mut footer = end;
    let mut position = usize::from(end);
    for line in content[position..].split_inclusive('\n') {
        if !is_blank_or_comment(line) {
            break;
        }
        position += line.len();
        if line.trim_start().starts_with('#') {
            if width(line) <= deeper_than {
                break;
            }
            footer = offset(position);
        }
    }
    footer
}

fn leading(content: &str, start: TextSize, previous: Option<&Unit>, module: bool) -> TextSize {
    let Some(previous) = previous else {
        if module {
            return start;
        }
        let mut leading = start;
        while let Some((position, line)) = previous_line(content, leading) {
            if !is_blank_or_comment(line) {
                break;
            }
            leading = position;
        }
        return leading;
    };
    if previous.is_simple() {
        return previous.end;
    }
    footer_end(content, previous.end, indent_at(content, start).len())
}

pub fn units<'a>(file: &SourceFile, body: &'a [Stmt], module: bool) -> Vec<Unit<'a>> {
    let content = file.content.as_str();
    let mut units: Vec<Unit<'a>> = Vec::new();
    let mut first = 0;
    while first < body.len() {
        let mut last = first;
        while let Some(next) = body.get(last + 1)
            && !content[TextRange::new(body[last].end(), next.start())].contains('\n')
        {
            last += 1;
        }
        let start = line_start(content, body[first].start());
        let unit = Unit {
            statements: &body[first..=last],
            leading: leading(content, start, units.last(), module),
            start,
            end: line_end(content, body[last].end()),
        };
        units.push(unit);
        first = last + 1;
    }
    units
}

fn rewrite_indent(
    file: &SourceFile,
    range: TextRange,
    from: &str,
    to: &str,
    open_ended: bool,
) -> String {
    let content = file.content.as_str();
    let mut output = String::new();
    let mut copied = range.start();
    for token in file.tokens_in(range) {
        if !matches!(
            token.kind(),
            TokenKind::Newline | TokenKind::NonLogicalNewline
        ) {
            continue;
        }
        let next = line_end(content, token.start());
        if next > range.end()
            || (next == range.end() && !open_ended)
            || !content[usize::from(next)..].starts_with(from)
        {
            continue;
        }
        output.push_str(&content[TextRange::new(copied, next)]);
        output.push_str(to);
        copied = (next + offset(from.len())).min(range.end());
    }
    output.push_str(&content[TextRange::new(copied, range.end())]);
    output
}

pub fn reindented(file: &SourceFile, range: TextRange, from: &str, to: &str) -> String {
    rewrite_indent(file, range, from, to, false)
}

pub fn continued(file: &SourceFile, range: TextRange, from: &str, to: &str) -> String {
    rewrite_indent(file, range, from, to, true)
}
