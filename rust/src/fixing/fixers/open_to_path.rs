use std::collections::BTreeSet;

use anyhow::Result;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{ArgOrKeyword, Arguments, Expr, ExprCall, Stmt, StmtWith, WithItem};
use ruff_text_size::{Ranged, TextRange};
use serde::Deserialize;

use crate::fixing::fix::changes::{ModuleChange, imports_module};
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::layout::{
    Unit, footer_end, indent_at, is_indented_block, line_end, reindented, units,
};
use crate::fixing::fix::pieces::{List, Piece, closing_paren, join, split};
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::parenthesized;
use crate::fixing::source::SourceFile;

const PATHLIB: &str = "pathlib";
const PATH: &str = "Path";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenToPath {}

#[derive(Clone, Copy)]
enum Method {
    ReadText,
    ReadBytes,
    WriteText,
    WriteBytes,
}

impl Method {
    fn of_mode(mode: &str) -> Option<Self> {
        match mode {
            "r" | "rt" | "tr" | "" => Some(Self::ReadText),
            "rb" | "br" => Some(Self::ReadBytes),
            "w" | "wt" | "tw" => Some(Self::WriteText),
            "wb" | "bw" => Some(Self::WriteBytes),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::ReadText => "read_text",
            Self::ReadBytes => "read_bytes",
            Self::WriteText => "write_text",
            Self::WriteBytes => "write_bytes",
        }
    }

    fn replaces(self) -> &'static str {
        match self {
            Self::ReadText | Self::ReadBytes => "read",
            Self::WriteText | Self::WriteBytes => "write",
        }
    }

    fn keywords(self) -> &'static [&'static str] {
        match self {
            Self::ReadText => &["encoding", "errors"],
            Self::WriteText => &["encoding", "errors", "newline"],
            Self::ReadBytes | Self::WriteBytes => &[],
        }
    }
}

struct Opened<'a> {
    variable: &'a str,
    method: Method,
    path: String,
    keywords: Vec<Piece>,
}

struct Replacement {
    range: TextRange,
    call: String,
}

fn arguments_list(
    file: &SourceFile,
    arguments: &Arguments,
    text: impl Fn(TextRange) -> String,
) -> List {
    let items: Vec<TextRange> = arguments
        .iter_source_order()
        .map(|argument| match argument {
            ArgOrKeyword::Arg(value) => parenthesized(file, value, arguments),
            ArgOrKeyword::Keyword(keyword) => keyword.range(),
        })
        .collect();
    split(file, &items, closing_paren(file, arguments), text)
}

fn mode(expression: &Expr) -> Option<String> {
    match expression {
        Expr::StringLiteral(string) if !string.value.is_implicit_concatenated() => {
            Some(string.value.to_str().to_owned())
        }
        Expr::BytesLiteral(bytes) if !bytes.value.is_implicit_concatenated() => {
            Some(String::from_utf8_lossy(&bytes.value.bytes().collect::<Vec<_>>()).into_owned())
        }
        _ => None,
    }
}

fn opened<'a>(file: &SourceFile, item: &'a WithItem) -> Option<Opened<'a>> {
    let Expr::Name(variable) = item.optional_vars.as_deref()? else {
        return None;
    };
    let Expr::Call(call) = &item.context_expr else {
        return None;
    };
    if !matches!(call.func.as_ref(), Expr::Name(name) if name.id.as_str() == "open") {
        return None;
    }
    let list = arguments_list(file, &call.arguments, |range| {
        file.content[range].to_owned()
    });
    let mut positional = Vec::new();
    let mut named = Vec::new();
    for (argument, piece) in call.arguments.iter_source_order().zip(list.pieces) {
        match argument {
            ArgOrKeyword::Arg(Expr::Starred(starred)) => positional.push(starred.value.as_ref()),
            ArgOrKeyword::Arg(value) => positional.push(value),
            ArgOrKeyword::Keyword(keyword) => match &keyword.arg {
                Some(name) => named.push((name.as_str(), piece)),
                None => positional.push(&keyword.value),
            },
        }
    }
    let (path, mode) = match positional.as_slice() {
        [path] => (*path, String::new()),
        [path, given] => (*path, mode(given)?),
        _ => return None,
    };
    let method = Method::of_mode(&mode)?;
    if named
        .iter()
        .any(|(name, _)| !method.keywords().contains(name))
    {
        return None;
    }
    Some(Opened {
        variable: variable.id.as_str(),
        method,
        path: file.content[parenthesized(file, path, &call.arguments)].to_owned(),
        keywords: named.into_iter().map(|(_, piece)| piece).collect(),
    })
}

fn file_call(statement: &Stmt) -> Option<(&Expr, &ExprCall)> {
    let value = match statement {
        Stmt::Expr(expression) => expression.value.as_ref(),
        Stmt::Assign(assign) => assign.value.as_ref(),
        _ => return None,
    };
    match value {
        Expr::Call(call) => Some((value, call)),
        _ => None,
    }
}

fn replacement<'a>(
    file: &SourceFile,
    unit: &Unit,
    opened: &[Opened<'a>],
    from: &str,
    to: &str,
) -> Option<(&'a str, Replacement)> {
    let [statement] = unit.statements else {
        return None;
    };
    let (value, call) = file_call(statement)?;
    let Expr::Attribute(attribute) = call.func.as_ref() else {
        return None;
    };
    let Expr::Name(variable) = attribute.value.as_ref() else {
        return None;
    };
    let target = opened
        .iter()
        .rev()
        .find(|item| item.variable == variable.id.as_str())?;
    if attribute.attr.as_str() != target.method.replaces() {
        return None;
    }
    let list = arguments_list(file, &call.arguments, |range| {
        reindented(file, range, from, to)
    });
    let closing = closing_paren(file, call);
    let mut pieces = list.pieces;
    if let Some(last) = pieces.last_mut()
        && last.comma.is_none()
    {
        last.after = reindented(file, TextRange::new(list.end, closing), from, to);
    }
    pieces.extend(target.keywords.iter().cloned());
    Some((
        target.variable,
        Replacement {
            range: parenthesized(file, value, statement),
            call: format!(
                "{PATH}({}).{}({})",
                target.path,
                target.method.name(),
                join(&pieces)
            ),
        },
    ))
}

fn moved_comments(file: &SourceFile, unit: &Unit, from: &str, to: &str) -> String {
    file.content[TextRange::new(unit.leading, unit.start)]
        .split_inclusive('\n')
        .map(|line| match line.strip_prefix(from) {
            Some(rest) => format!("{to}{rest}"),
            None => line.to_owned(),
        })
        .collect()
}

fn converted(file: &SourceFile, with: &StmtWith) -> Option<String> {
    let content = file.content.as_str();
    let opened = with
        .items
        .iter()
        .map(|item| opened(file, item))
        .collect::<Option<Vec<_>>>()?;
    if !is_indented_block(content, &with.body) {
        return None;
    }
    let body = units(file, &with.body, false);
    if body.len() != opened.len() {
        return None;
    }
    let outer = indent_at(content, with.start());
    let inner = indent_at(content, with.body.first()?.start());
    let mut used = BTreeSet::new();
    let mut lines = String::new();
    for (index, unit) in body.iter().enumerate() {
        if !unit.is_simple() {
            return None;
        }
        let (variable, found) = replacement(file, unit, &opened, inner, outer)?;
        if !used.insert(variable) {
            return None;
        }
        if index > 0 {
            lines.push_str(&moved_comments(file, unit, inner, outer));
            lines.push_str(outer);
        }
        lines.push_str(&reindented(
            file,
            TextRange::new(unit.first().start(), found.range.start()),
            inner,
            outer,
        ));
        lines.push_str(&found.call);
        lines.push_str(&reindented(
            file,
            TextRange::new(found.range.end(), unit.end),
            inner,
            outer,
        ));
    }
    Some(lines)
}

struct Convert<'a> {
    guard: Guard<'a>,
    file: &'a SourceFile,
    has_path: bool,
    edits: Edits,
}

impl<'b> SourceOrderVisitor<'b> for Convert<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        if let Stmt::ImportFrom(import) = statement
            && imports_module(import, PATHLIB)
            && import
                .names
                .iter()
                .any(|alias| alias.name.as_str() == PATH || alias.name.as_str() == "*")
        {
            self.has_path = true;
        }
        walk_stmt(self, statement);
        let Stmt::With(with) = statement else {
            return;
        };
        if self.guard.header_ignored(statement.start()) {
            return;
        }
        let Some(lines) = converted(self.file, with) else {
            return;
        };
        let content = self.file.content.as_str();
        let end = footer_end(
            content,
            line_end(content, with.end()),
            indent_at(content, with.start()).len(),
        );
        self.edits.replace(TextRange::new(with.start(), end), lines);
    }
}

impl Fixer for OpenToPath {
    fn applies(&self, content: &str) -> bool {
        content.contains("open(")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Convert {
            guard,
            file: &document.file,
            has_path: false,
            edits: Edits::default(),
        };
        for statement in document.file.body() {
            visitor.visit_stmt(statement);
        }
        let changes = if visitor.edits.is_empty() || visitor.has_path {
            Vec::new()
        } else {
            vec![ModuleChange::Imports {
                module: PATHLIB,
                add: vec![PATH],
                remove: Vec::new(),
            }]
        };
        Ok(Fix {
            edits: visitor.edits,
            changes,
        })
    }
}
