use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_expr, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtImportFrom};
use ruff_text_size::{Ranged, TextRange};

use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::layout::{Unit, units};
use crate::fixing::fix::pieces::{Piece, join, split};
use crate::fixing::source::SourceFile;

const FUTURE: &str = "__future__";
const ANY: &str = "Any";
const TYPING: &str = "typing";
const ENUM: &str = "Enum";
const ENUM_MODULE: &str = "enum";

pub enum ModuleChange {
    Imports {
        module: &'static str,
        add: Vec<&'static str>,
        remove: Vec<&'static str>,
    },
    DropAnyImport,
    Insert {
        index: usize,
        lines: Vec<String>,
    },
    StrEnumImports {
        add: Vec<&'static str>,
    },
}

pub fn imports_module(import: &StmtImportFrom, module: &str) -> bool {
    import.level == 0
        && import
            .module
            .as_ref()
            .is_some_and(|name| name.as_str() == module)
}

fn is_star(import: &StmtImportFrom) -> bool {
    import.names.iter().any(|alias| alias.name.as_str() == "*")
}

fn names_list(
    file: &SourceFile,
    import: &StmtImportFrom,
) -> (crate::fixing::fix::pieces::List, bool) {
    let items: Vec<TextRange> = import.names.iter().map(Ranged::range).collect();
    let parenthesized = file.text(import).ends_with(')');
    let closing = if parenthesized {
        import.end() - ruff_text_size::TextSize::new(1)
    } else {
        import.end()
    };
    (
        split(file, &items, closing, |range| {
            file.content[range].to_owned()
        }),
        parenthesized,
    )
}

fn first_import<'a>(units: &[Unit<'a>], module: &str) -> Option<(usize, &'a StmtImportFrom)> {
    units
        .iter()
        .enumerate()
        .find_map(|(index, unit)| match unit.statements {
            [Stmt::ImportFrom(import)] if imports_module(import, module) && !is_star(import) => {
                Some((index, import))
            }
            _ => None,
        })
}

fn after_future(units: &[Unit]) -> usize {
    units
        .iter()
        .rposition(|unit| {
            matches!(unit.first(), Stmt::ImportFrom(import) if imports_module(import, FUTURE))
        })
        .map_or(0, |index| index + 1)
}

fn insert_lines(units: &[Unit], index: usize, lines: &[String], edits: &mut Edits) {
    let position = match (units.get(index), units.last()) {
        (Some(unit), _) => unit.leading,
        (None, Some(last)) => last.end,
        (None, None) => Default::default(),
    };
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    edits.insert(position, text);
}

fn adjust_imports(
    file: &SourceFile,
    units: &[Unit],
    module: &str,
    add: &[&str],
    remove: &[&str],
) -> Edits {
    let mut edits = Edits::default();
    if add.is_empty() && remove.is_empty() {
        return edits;
    }
    let Some((index, import)) = first_import(units, module) else {
        if !add.is_empty() {
            let line = format!("from {module} import {}", add.join(", "));
            insert_lines(units, after_future(units), &[line], &mut edits);
        }
        return edits;
    };
    let (list, _) = names_list(file, import);
    let mut merged: Vec<Piece> = list
        .pieces
        .iter()
        .zip(&import.names)
        .filter(|(_, alias)| !remove.contains(&alias.name.as_str()))
        .map(|(piece, _)| piece.clone())
        .collect();
    merged.extend(
        add.iter()
            .filter(|name| {
                !import
                    .names
                    .iter()
                    .any(|alias| alias.name.as_str() == **name)
            })
            .map(|name| Piece::new(*name)),
    );
    match merged.last_mut() {
        Some(last) => {
            last.comma = None;
            edits.replace(list.range(), join(&merged));
        }
        None => edits.delete(TextRange::new(units[index].leading, units[index].end)),
    }
    edits
}

fn is_any_only(statement: &Stmt) -> bool {
    matches!(statement, Stmt::ImportFrom(import)
        if imports_module(import, TYPING)
            && matches!(import.names.as_slice(), [alias] if alias.name.as_str() == ANY))
}

fn remove_any_alias(file: &SourceFile, statement: &Stmt, edits: &mut Edits) {
    let Stmt::ImportFrom(import) = statement else {
        return;
    };
    if !imports_module(import, TYPING) || is_star(import) {
        return;
    }
    let (list, parenthesized) = names_list(file, import);
    let mut remaining: Vec<Piece> = list
        .pieces
        .iter()
        .zip(&import.names)
        .filter(|(_, alias)| alias.name.as_str() != ANY)
        .map(|(piece, _)| piece.clone())
        .collect();
    if remaining.len() == import.names.len() {
        return;
    }
    if let Some(last) = remaining.last_mut()
        && !parenthesized
    {
        last.comma = None;
    }
    edits.replace(list.range(), join(&remaining));
}

fn drop_any_import(file: &SourceFile, units: &[Unit]) -> Edits {
    let mut edits = Edits::default();
    for unit in units.iter().filter(|unit| unit.is_simple()) {
        let kept = unit
            .statements
            .iter()
            .filter(|statement| !is_any_only(statement))
            .count();
        if kept == unit.statements.len() {
            for statement in unit.statements {
                remove_any_alias(file, statement, &mut edits);
            }
            continue;
        }
        if kept == 0 {
            edits.delete(TextRange::new(unit.leading, unit.end));
            continue;
        }
        for (index, statement) in unit.statements.iter().enumerate() {
            if is_any_only(statement) {
                let end = unit
                    .statements
                    .get(index + 1)
                    .map_or(statement.end(), Ranged::start);
                edits.delete(TextRange::new(statement.start(), end));
            }
        }
    }
    edits
}

struct NameSearch {
    found: bool,
}

impl<'a> SourceOrderVisitor<'a> for NameSearch {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::ImportFrom(_) => {}
            Stmt::ClassDef(class) if class.name.as_str() == ENUM => self.found = true,
            Stmt::FunctionDef(function) if function.name.as_str() == ENUM => self.found = true,
            other => walk_stmt(self, other),
        }
    }

    fn visit_expr(&mut self, expression: &'a Expr) {
        match expression {
            Expr::Name(name) if name.id.as_str() == ENUM => self.found = true,
            Expr::Attribute(attribute) if attribute.attr.as_str() == ENUM => self.found = true,
            _ => {}
        }
        walk_expr(self, expression);
    }
}

fn uses_enum(units: &[Unit]) -> bool {
    let mut search = NameSearch { found: false };
    for unit in units.iter().filter(|unit| !unit.is_simple()) {
        search.visit_stmt(unit.first());
    }
    search.found
}

impl ModuleChange {
    pub fn edits(&self, file: &SourceFile) -> Edits {
        let units = units(file, file.body(), true);
        match self {
            Self::Imports {
                module,
                add,
                remove,
            } => adjust_imports(file, &units, module, add, remove),
            Self::DropAnyImport => drop_any_import(file, &units),
            Self::Insert { index, lines } => {
                let mut edits = Edits::default();
                insert_lines(&units, *index, lines, &mut edits);
                edits
            }
            Self::StrEnumImports { add } => {
                let remove: &[&str] = if uses_enum(&units) { &[] } else { &[ENUM] };
                adjust_imports(file, &units, ENUM_MODULE, add, remove)
            }
        }
    }
}
