use anyhow::Result;
use serde::Deserialize;

use crate::fixing::fix::changes::ModuleChange;
use crate::fixing::fix::document::Document;
use crate::fixing::fix::guard::Guard;
use crate::fixing::fix::{Fix, Fixer};
use crate::fixing::fixers::name_swap::swap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectToAny {}

impl Fixer for ObjectToAny {
    fn applies(&self, content: &str) -> bool {
        content.contains("object")
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix> {
        let swapped = swap(document, guard, "object", "Any");
        let changes = if swapped.edits.is_empty() || swapped.any_imported {
            Vec::new()
        } else {
            vec![ModuleChange::Imports {
                module: "typing",
                add: vec!["Any"],
                remove: Vec::new(),
            }]
        };
        Ok(Fix {
            edits: swapped.edits,
            changes,
        })
    }
}
