pub mod changes;
pub mod document;
pub mod edits;
pub mod guard;
pub mod layout;
pub mod pieces;
pub mod pipeline;
pub mod scope;

use anyhow::Result;

use crate::fixing::fix::changes::ModuleChange;
use crate::fixing::fix::document::Document;
use crate::fixing::fix::edits::Edits;
use crate::fixing::fix::guard::Guard;

#[derive(Default)]
pub struct Fix {
    pub edits: Edits,
    pub changes: Vec<ModuleChange>,
}

pub trait Fixer: Send + Sync {
    fn applies(&self, content: &str) -> bool;

    fn moves_statements(&self) -> bool {
        false
    }

    fn repeats(&self) -> bool {
        false
    }

    fn fix(&self, document: &Document, guard: Guard) -> Result<Fix>;
}
