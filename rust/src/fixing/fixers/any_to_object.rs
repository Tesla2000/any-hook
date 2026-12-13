use anyhow::Result;
use serde::Deserialize;

use crate::fixing::fix::changes::ModuleChange;
use crate::fixing::fix::document::Document;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::name_swap::swap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnyToObject {}

impl Fixer for AnyToObject {
    fn applies(&self, content: &str) -> bool {
        content.contains("Any")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let swapped = swap(document, guard, "Any", "object");
        let changes = if swapped.edits.is_empty() {
            Vec::new()
        } else {
            vec![ModuleChange::DropAnyImport]
        };
        Ok(Fix {
            edits: swapped.edits,
            changes,
        })
    }
}
