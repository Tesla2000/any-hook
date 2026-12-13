use anyhow::Result;
use ruff_python_ast::visitor::source_order::{
    SourceOrderVisitor, TraversalSignal, walk_expr, walk_stmt,
};
use ruff_python_ast::{AnyNodeRef, Expr, ExprCall, Stmt};
use ruff_text_size::{Ranged, TextRange};
use serde::Deserialize;

use crate::fixing::fix::changes::{ModuleChange, imports_module};
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::pieces::closing_paren;
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::parenthesized;
use crate::fixing::source::SourceFile;

const DATETIME: &str = "datetime";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UtcnowToDatetimeNow {}

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Class,
    Module,
}

impl Style {
    fn of(expression: &Expr) -> Option<Self> {
        let Expr::Attribute(attribute) = expression else {
            return None;
        };
        if attribute.attr.as_str() != "utcnow" {
            return None;
        }
        match attribute.value.as_ref() {
            Expr::Name(name) if name.id.as_str() == DATETIME => Some(Self::Class),
            Expr::Attribute(inner)
                if inner.attr.as_str() == DATETIME
                    && matches!(inner.value.as_ref(), Expr::Name(name) if name.id.as_str() == DATETIME) =>
            {
                Some(Self::Module)
            }
            _ => None,
        }
    }

    fn argument(self) -> &'static str {
        match self {
            Self::Class => "UTC",
            Self::Module => "datetime.UTC",
        }
    }

    fn function(self) -> &'static str {
        match self {
            Self::Class => "datetime.now",
            Self::Module => "datetime.datetime.now",
        }
    }
}

struct Replace<'a, 'b> {
    guard: Guard<'a>,
    file: &'a SourceFile,
    parents: Vec<AnyNodeRef<'b>>,
    in_call: bool,
    needs_utc: bool,
    has_utc: bool,
    edits: Edits,
}

impl<'b> Replace<'_, 'b> {
    fn call(&mut self, call: &'b ExprCall, style: Style) {
        if self.guard.ignored(call.start()) {
            return;
        }
        self.needs_utc |= style == Style::Class;
        self.edits
            .replace(parenthesized(self.file, &call.func, call), style.function());
        let closing = closing_paren(self.file, call);
        let start = self
            .file
            .tokens_in(call.arguments.range())
            .iter()
            .skip(1)
            .find(|token| !token.kind().is_trivia())
            .map_or(closing, Ranged::start);
        self.edits
            .replace(TextRange::new(start, closing), style.argument());
    }

    fn needs_parentheses(&self, expression: &Expr) -> bool {
        match self.parents.last() {
            Some(
                AnyNodeRef::ExprBoolOp(_)
                | AnyNodeRef::ExprBinOp(_)
                | AnyNodeRef::ExprUnaryOp(_)
                | AnyNodeRef::ExprCompare(_)
                | AnyNodeRef::ExprAwait(_)
                | AnyNodeRef::ExprStarred(_),
            ) => true,
            Some(AnyNodeRef::ExprIf(conditional)) => conditional.test.range() == expression.range(),
            _ => false,
        }
    }

    fn reference(&mut self, expression: &'b Expr, style: Style) {
        let Expr::Attribute(attribute) = expression else {
            return;
        };
        if self.in_call || self.guard.ignored(expression.start()) {
            return;
        }
        self.needs_utc |= style == Style::Class;
        let mut renamed = Edits::default();
        renamed.replace(&attribute.attr, "now");
        let lambda = format!(
            "lambda: {}({})",
            renamed.render(&self.file.content, expression),
            style.argument()
        );
        let wrap = self.needs_parentheses(expression)
            && !self.file.content[..usize::from(expression.start())]
                .trim_end()
                .ends_with('(');
        let lambda = if wrap { format!("({lambda})") } else { lambda };
        self.edits.replace(expression, lambda);
    }
}

impl<'b> SourceOrderVisitor<'b> for Replace<'_, 'b> {
    fn enter_node(&mut self, node: AnyNodeRef<'b>) -> TraversalSignal {
        self.parents.push(node);
        TraversalSignal::Traverse
    }

    fn leave_node(&mut self, _node: AnyNodeRef<'b>) {
        self.parents.pop();
    }

    fn visit_stmt(&mut self, statement: &'b Stmt) {
        if let Stmt::ImportFrom(import) = statement
            && imports_module(import, DATETIME)
            && import
                .names
                .iter()
                .any(|alias| alias.name.as_str() == "UTC" || alias.name.as_str() == "*")
        {
            self.has_utc = true;
        }
        walk_stmt(self, statement);
    }

    fn visit_expr(&mut self, expression: &'b Expr) {
        if let Expr::Call(call) = expression
            && let Some(style) = Style::of(&call.func)
        {
            self.in_call = true;
            walk_expr(self, expression);
            self.in_call = false;
            self.call(call, style);
            return;
        }
        walk_expr(self, expression);
        if let Some(style) = Style::of(expression) {
            self.reference(expression, style);
        }
    }
}

impl Fixer for UtcnowToDatetimeNow {
    fn applies(&self, content: &str) -> bool {
        content.contains("utcnow")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Replace {
            guard,
            file: &document.file,
            parents: Vec::new(),
            in_call: false,
            needs_utc: false,
            has_utc: false,
            edits: Edits::default(),
        };
        for statement in document.file.body() {
            visitor.visit_stmt(statement);
        }
        let changes = if visitor.needs_utc && !visitor.has_utc {
            vec![ModuleChange::Imports {
                module: DATETIME,
                add: vec!["UTC"],
                remove: Vec::new(),
            }]
        } else {
            Vec::new()
        };
        Ok(Fix {
            edits: visitor.edits,
            changes,
        })
    }
}
