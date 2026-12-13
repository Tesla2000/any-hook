use anyhow::Result;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtClassDef};
use ruff_text_size::{Ranged, TextRange};
use serde::Deserialize;

use crate::fixing::fix::changes::{ModuleChange, imports_module};
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::pieces::{Piece, closing_paren, join, split};
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::{parenthesized, spaced};
use crate::fixing::source::SourceFile;

const ENUM_MODULE: &str = "enum";
const STR_ENUM: &str = "StrEnum";
const AUTO: &str = "auto";

fn enabled() -> bool {
    true
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrEnumInheritance {
    #[serde(default = "enabled")]
    convert_to_auto: bool,
    #[serde(default = "enabled")]
    convert_existing_str_enum: bool,
}

fn base_names(class: &StmtClassDef) -> Option<Vec<&str>> {
    class
        .arguments
        .iter()
        .flat_map(|arguments| &arguments.args)
        .map(|base| match base {
            Expr::Name(name) => Some(name.id.as_str()),
            _ => None,
        })
        .collect()
}

fn mixes_str_and_enum(class: &StmtClassDef) -> bool {
    matches!(
        base_names(class).as_deref(),
        Some(["str", "Enum"] | ["Enum", "str"])
    )
}

struct Modernize<'a> {
    options: &'a StrEnumInheritance,
    guard: Guard<'a>,
    file: &'a SourceFile,
    in_enum: bool,
    has_str_enum: bool,
    has_auto: bool,
    needs_auto: bool,
    edits: Edits,
}

impl Modernize<'_> {
    fn replace_bases(&mut self, class: &StmtClassDef) {
        let Some(arguments) = &class.arguments else {
            return;
        };
        let items: Vec<TextRange> = arguments
            .iter_source_order()
            .map(|argument| argument.range())
            .collect();
        let list = split(
            self.file,
            &items,
            closing_paren(self.file, arguments.as_ref()),
            |range| self.file.content[range].to_owned(),
        );
        let mut pieces = vec![Piece::new(STR_ENUM)];
        pieces.extend(list.pieces.iter().skip(2).cloned());
        self.edits.replace(list.range(), join(&pieces));
    }

    fn replace_with_auto(&mut self, statement: &Stmt, target: &Expr, value: &Expr) {
        if !self.options.convert_to_auto || !self.in_enum || self.guard.ignored(statement.start()) {
            return;
        }
        let Expr::Name(member) = target else {
            return;
        };
        let simple = match value {
            Expr::StringLiteral(string) => !string.value.is_implicit_concatenated(),
            _ => false,
        };
        if !simple || self.file.text(value).trim_matches(['"', '\'']) != member.id.to_lowercase() {
            return;
        }
        self.needs_auto = true;
        let range = parenthesized(self.file, value, statement);
        self.edits
            .replace(range, spaced(self.file, range, format!("{AUTO}()")));
    }
}

impl<'b> SourceOrderVisitor<'b> for Modernize<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        match statement {
            Stmt::ImportFrom(import) if imports_module(import, ENUM_MODULE) => {
                for alias in &import.names {
                    let name = alias.name.as_str();
                    self.has_str_enum |= name == STR_ENUM || name == "*";
                    self.has_auto |= name == AUTO || name == "*";
                }
            }
            Stmt::ClassDef(class) => {
                self.guard.enter(class.name.start());
                let existing = self.options.convert_existing_str_enum
                    && matches!(base_names(class).as_deref(), Some([STR_ENUM]));
                self.in_enum |= existing || mixes_str_and_enum(class);
                walk_stmt(self, statement);
                self.in_enum = false;
                if !self.guard.leave() && mixes_str_and_enum(class) {
                    self.replace_bases(class);
                }
            }
            _ => {
                walk_stmt(self, statement);
                match statement {
                    Stmt::Assign(assign) => {
                        if let [target] = assign.targets.as_slice() {
                            self.replace_with_auto(statement, target, &assign.value);
                        }
                    }
                    Stmt::AnnAssign(assign) => {
                        if let Some(value) = &assign.value {
                            self.replace_with_auto(statement, &assign.target, value);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

impl Fixer for StrEnumInheritance {
    fn applies(&self, content: &str) -> bool {
        (content.contains("Enum") && content.contains("str"))
            || (self.convert_existing_str_enum && content.contains(STR_ENUM))
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Modernize {
            options: self,
            guard,
            file: &document.file,
            in_enum: false,
            has_str_enum: false,
            has_auto: false,
            needs_auto: false,
            edits: Edits::default(),
        };
        for statement in document.file.body() {
            visitor.visit_stmt(statement);
        }
        let mut add = Vec::new();
        if !visitor.has_str_enum {
            add.push(STR_ENUM);
        }
        if visitor.needs_auto && !visitor.has_auto {
            add.push(AUTO);
        }
        let changes = if visitor.edits.is_empty() {
            Vec::new()
        } else {
            vec![ModuleChange::StrEnumImports { add }]
        };
        Ok(Fix {
            edits: visitor.edits,
            changes,
        })
    }
}
