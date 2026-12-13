use anyhow::Result;
use ruff_python_ast::FString;
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_f_string};
use ruff_text_size::{Ranged, TextRange, TextSize};
use serde::Deserialize;

use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::source::SourceFile;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoveFPrefix {}

struct Strip<'a> {
    guard: Guard<'a>,
    file: &'a SourceFile,
    edits: Edits,
}

impl<'b> SourceOrderVisitor<'b> for Strip<'_> {
    fn visit_f_string(&mut self, string: &'b FString) {
        if string.elements.iter().all(|element| element.is_literal())
            && !self.guard.ignored(string.start())
            && let Some(prefix) = self.file.text(string).find(['"', '\''])
            && let Ok(length) = TextSize::try_from(prefix)
        {
            self.edits.delete(TextRange::at(string.start(), length));
        }
        walk_f_string(self, string);
    }
}

impl Fixer for RemoveFPrefix {
    fn applies(&self, content: &str) -> bool {
        content.contains("f\"") || content.contains("f'")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let mut visitor = Strip {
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
