use std::collections::{BTreeSet, HashMap};

use anyhow::{Result, bail};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{ArgOrKeyword, Arguments, Expr, ExprCall, ExprDict, Stmt, StmtClassDef};
use ruff_text_size::{Ranged, TextRange, TextSize};
use serde::Deserialize;

use crate::fixing::base_name;
use crate::fixing::fix::changes::ModuleChange;
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::layout::{
    Unit, continued, footer_end, indent_at, is_indented_block, line_end, reindented, units,
};
use crate::fixing::fix::pieces::{List, Piece, closing_paren, join, split};
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::parenthesized;
use crate::fixing::settings::CONFIG_DICT_KEYS;
use crate::fixing::source::SourceFile;

const BASE_MODEL: &str = "BaseModel";
const CONFIG_DICT: &str = "ConfigDict";
const CLASS_VAR: &str = "ClassVar";
const MODEL_CONFIG: &str = "model_config";
const PYDANTIC: &str = "pydantic";
const TYPING: &str = "typing";

fn default_config_class() -> String {
    "Config".to_owned()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PydanticConfigToModelConfig {
    #[serde(default = "default_config_class")]
    config_class_name: String,
}

struct Call {
    function: String,
    lead: String,
    pieces: Vec<Piece>,
    keys: BTreeSet<String>,
    coerced: bool,
}

impl Call {
    fn render(&self) -> String {
        format!("{}({}{})", self.function, self.lead, join(&self.pieces))
    }

    fn extended(mut self, added: &[Piece], keys: &BTreeSet<String>) -> Result<Self> {
        let conflicting: Vec<&str> = keys.intersection(&self.keys).map(String::as_str).collect();
        if !conflicting.is_empty() {
            bail!(
                "Conflicting model_config keys defined in both inline class kwargs and model_config: {}",
                conflicting.join(", ")
            );
        }
        if let Some(last) = self.pieces.last_mut() {
            last.comma = Some(", ".to_owned());
        }
        self.pieces.extend_from_slice(added);
        Ok(self)
    }
}

fn annotated(call: &str) -> String {
    format!("{MODEL_CONFIG}: {CLASS_VAR}[{CONFIG_DICT}] = {call}")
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

fn from_call(file: &SourceFile, call: &ExprCall) -> Call {
    let coerced = matches!(call.func.as_ref(), Expr::Name(name) if name.id.as_str() == "dict");
    let mut list = arguments_list(file, &call.arguments, |range| {
        file.content[range].to_owned()
    });
    let closing = closing_paren(file, call);
    let opening = call.arguments.start() + TextSize::new(1);
    if let Some(last) = list.pieces.last_mut()
        && last.comma.is_none()
    {
        last.after = file.content[TextRange::new(list.end, closing)].to_owned();
    }
    Call {
        function: if coerced {
            CONFIG_DICT.to_owned()
        } else {
            file.text(call.func.as_ref()).to_owned()
        },
        lead: file.content[TextRange::new(opening, list.start)].to_owned(),
        pieces: list.pieces,
        keys: call
            .arguments
            .keywords
            .iter()
            .filter_map(|keyword| keyword.arg.as_ref().map(ToString::to_string))
            .collect(),
        coerced,
    }
}

fn is_identifier(key: &str) -> bool {
    let mut characters = key.chars();
    characters
        .next()
        .is_some_and(|first| first.is_alphabetic() || first == '_')
        && characters.all(|rest| rest.is_alphanumeric() || rest == '_')
}

fn from_dict(file: &SourceFile, dict: &ExprDict) -> Option<Call> {
    let mut pieces = Vec::new();
    let mut keys = BTreeSet::new();
    for item in &dict.items {
        let Some(Expr::StringLiteral(key)) = &item.key else {
            return None;
        };
        let key = key.value.to_str();
        if !is_identifier(key) {
            return None;
        }
        let value = &file.content[parenthesized(file, &item.value, dict)];
        keys.insert(key.to_owned());
        pieces.push(Piece::new(format!("{key}={value}")));
    }
    Some(Call {
        function: CONFIG_DICT.to_owned(),
        lead: String::new(),
        pieces,
        keys,
        coerced: true,
    })
}

fn coerce(file: &SourceFile, value: &Expr) -> Option<Call> {
    match value {
        Expr::Call(call) => Some(from_call(file, call)),
        Expr::Dict(dict) => from_dict(file, dict),
        _ => None,
    }
}

fn is_model_config(target: &Expr) -> bool {
    matches!(target, Expr::Name(name) if name.id.as_str() == MODEL_CONFIG)
}

fn declares_model_config(unit: &Unit) -> bool {
    match unit.statements {
        [Stmt::Assign(assign)] => assign.targets.iter().any(is_model_config),
        [Stmt::AnnAssign(assign)] => is_model_config(&assign.target),
        _ => false,
    }
}

struct Inline {
    pieces: Vec<Piece>,
    keys: BTreeSet<String>,
    kept: Vec<Piece>,
    bases: Vec<Piece>,
    list: Option<TextRange>,
}

fn inline_arguments(file: &SourceFile, class: &StmtClassDef, indent: &str, body: &str) -> Inline {
    let mut inline = Inline {
        pieces: Vec::new(),
        keys: BTreeSet::new(),
        kept: Vec::new(),
        bases: Vec::new(),
        list: None,
    };
    let Some(arguments) = &class.arguments else {
        return inline;
    };
    let plain = arguments_list(file, arguments, |range| file.content[range].to_owned());
    let moved = arguments_list(file, arguments, |range| {
        continued(file, range, indent, body)
    });
    inline.list = Some(plain.range());
    for ((argument, piece), nested) in arguments
        .iter_source_order()
        .zip(plain.pieces)
        .zip(moved.pieces)
    {
        let ArgOrKeyword::Keyword(keyword) = argument else {
            inline.bases.push(piece);
            continue;
        };
        match &keyword.arg {
            Some(name) if !CONFIG_DICT_KEYS.contains(&name.as_str()) => inline.kept.push(piece),
            name => {
                inline.keys.extend(name.iter().map(ToString::to_string));
                inline.pieces.push(nested);
            }
        }
    }
    inline
}

fn strip_keywords(inline: &Inline, edits: &mut Edits) {
    let Some(range) = inline.list else {
        return;
    };
    let mut bases = inline.bases.clone();
    let mut kept = inline.kept.clone();
    if let Some(last) = bases.last_mut() {
        last.comma = None;
    }
    if let Some(last) = kept.last_mut() {
        last.comma = None;
    }
    if !kept.is_empty()
        && let Some(last) = bases.last_mut()
    {
        last.comma = Some(", ".to_owned());
    }
    bases.extend(kept);
    edits.replace(range, join(&bases));
}

fn config_arguments(file: &SourceFile, config: &StmtClassDef, body: &str) -> Option<Vec<Piece>> {
    if !is_indented_block(&file.content, &config.body) {
        return None;
    }
    let indent = indent_at(&file.content, config.body.first()?.start());
    let mut pieces = Vec::new();
    for statement in &config.body {
        let Stmt::Assign(assign) = statement else {
            continue;
        };
        let value = reindented(
            file,
            parenthesized(file, &assign.value, assign),
            indent,
            body,
        );
        for target in &assign.targets {
            if let Expr::Name(name) = target {
                pieces.push(Piece::new(format!("{}={value}", name.id)));
            }
        }
    }
    Some(pieces)
}

fn merge_inline(
    file: &SourceFile,
    body: &[Unit],
    inline: &Inline,
    edits: &mut Edits,
) -> Result<()> {
    for unit in body {
        match unit.statements {
            [statement @ Stmt::AnnAssign(assign)] if is_model_config(&assign.target) => {
                let Some(value) = &assign.value else {
                    continue;
                };
                let Some(call) = coerce(file, value) else {
                    continue;
                };
                let call = call.extended(&inline.pieces, &inline.keys)?;
                edits.replace(parenthesized(file, value, statement), call.render());
            }
            [statement @ Stmt::Assign(assign)] if assign.targets.iter().any(is_model_config) => {
                let Some(call) = coerce(file, &assign.value) else {
                    bail!(
                        "Potential conflict between inline class kwargs ({}) and model_config assignment",
                        inline.keys.iter().cloned().collect::<Vec<_>>().join(", ")
                    );
                };
                let call = call.extended(&inline.pieces, &inline.keys)?;
                edits.replace(statement, annotated(&call.render()));
            }
            _ => {}
        }
    }
    Ok(())
}

fn upgrade(file: &SourceFile, body: &[Unit], edits: &mut Edits) {
    for unit in body {
        if let [statement @ Stmt::Assign(assign)] = unit.statements
            && assign.targets.iter().any(is_model_config)
            && let Some(call) = coerce(file, &assign.value)
            && call.coerced
        {
            edits.replace(statement, annotated(&call.render()));
        }
    }
}

struct Migrate<'a> {
    options: &'a PydanticConfigToModelConfig,
    guard: Guard<'a>,
    file: &'a SourceFile,
    classes: HashMap<&'a str, &'a StmtClassDef>,
    depth: usize,
    has_config_dict: bool,
    has_class_var: bool,
    edits: Edits,
    failure: Option<anyhow::Error>,
}

impl<'a> Migrate<'a> {
    fn is_model(&self, class: &StmtClassDef, visited: &mut BTreeSet<String>) -> bool {
        class
            .arguments
            .iter()
            .flat_map(|arguments| &arguments.args)
            .filter_map(base_name)
            .any(|base| {
                base == BASE_MODEL
                    || self.classes.get(base).is_some_and(|parent| {
                        visited.insert(base.to_owned()) && self.is_model(parent, visited)
                    })
            })
    }

    fn convert(&mut self, class: &StmtClassDef) -> Result<()> {
        let content = self.file.content.as_str();
        let Some(first) = class.body.first() else {
            return Ok(());
        };
        let indent = indent_at(content, class.name.start());
        let body_indent = indent_at(content, first.start());
        let inline = inline_arguments(self.file, class, indent, body_indent);
        let body = units(self.file, &class.body, false);
        let mut declared = false;
        let mut inserted = false;
        let mut edits = Edits::default();
        for unit in &body {
            declared |= declares_model_config(unit);
            let Stmt::ClassDef(config) = unit.first() else {
                continue;
            };
            if config.name.as_str() != self.options.config_class_name || declared {
                continue;
            }
            let Some(added) = config_arguments(self.file, config, body_indent) else {
                continue;
            };
            let mut pieces = inline.pieces.clone();
            pieces.extend(added);
            let end = footer_end(content, line_end(content, config.end()), body_indent.len());
            edits.replace(
                TextRange::new(config.start(), end),
                format!(
                    "{}\n",
                    annotated(&format!("{CONFIG_DICT}({})", join(&pieces)))
                ),
            );
            inserted = true;
        }
        let has_inline = !inline.pieces.is_empty();
        match (has_inline, declared, inserted) {
            (true, true, false) => {
                merge_inline(self.file, &body, &inline, &mut edits)?;
                strip_keywords(&inline, &mut edits);
            }
            (true, false, false) => {
                strip_keywords(&inline, &mut edits);
                let call = format!("{CONFIG_DICT}({})", join(&inline.pieces));
                if let Some(unit) = body.first() {
                    edits.insert(unit.leading, format!("{body_indent}{}\n", annotated(&call)));
                }
            }
            (true, false, true) => strip_keywords(&inline, &mut edits),
            (false, true, false) => upgrade(self.file, &body, &mut edits),
            _ => {}
        }
        edits.transfer(&mut self.edits);
        Ok(())
    }
}

impl<'b> SourceOrderVisitor<'b> for Migrate<'_> {
    fn visit_stmt(&mut self, statement: &'b Stmt) {
        match statement {
            Stmt::ImportFrom(import) => {
                let module = import.module.as_ref().map(|module| module.as_str());
                for alias in &import.names {
                    self.has_config_dict |=
                        module == Some(PYDANTIC) && alias.name.as_str() == CONFIG_DICT;
                    self.has_class_var |=
                        module == Some(TYPING) && alias.name.as_str() == CLASS_VAR;
                }
            }
            Stmt::ClassDef(class) => {
                self.guard.enter(class.name.start());
                self.depth += 1;
                walk_stmt(self, statement);
                self.depth -= 1;
                let ignored = self.guard.leave();
                if self.depth == 0
                    && !ignored
                    && self.failure.is_none()
                    && is_indented_block(&self.file.content, &class.body)
                    && self.is_model(class, &mut BTreeSet::new())
                {
                    self.failure = self.convert(class).err();
                }
            }
            _ => walk_stmt(self, statement),
        }
    }
}

impl Fixer for PydanticConfigToModelConfig {
    fn applies(&self, content: &str) -> bool {
        content.contains(&format!("class {}", self.config_class_name))
            || content
                .lines()
                .any(|line| line.starts_with("class ") && line.contains('(') && line.contains('='))
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let file = &document.file;
        let mut visitor = Migrate {
            options: self,
            guard,
            file,
            classes: file
                .body()
                .iter()
                .filter_map(|statement| match statement {
                    Stmt::ClassDef(class) => Some((class.name.as_str(), class)),
                    _ => None,
                })
                .collect(),
            depth: 0,
            has_config_dict: false,
            has_class_var: false,
            edits: Edits::default(),
            failure: None,
        };
        for statement in file.body() {
            visitor.visit_stmt(statement);
        }
        if let Some(failure) = visitor.failure {
            return Err(failure);
        }
        let mut changes = Vec::new();
        if !visitor.edits.is_empty() {
            let imports = [
                (visitor.has_config_dict, PYDANTIC, CONFIG_DICT),
                (visitor.has_class_var, TYPING, CLASS_VAR),
            ];
            changes.extend(imports.into_iter().filter(|(present, _, _)| !present).map(
                |(_, module, name)| ModuleChange::Imports {
                    module,
                    add: vec![name],
                    remove: Vec::new(),
                },
            ));
        }
        Ok(Fix {
            edits: visitor.edits,
            changes,
        })
    }
}
