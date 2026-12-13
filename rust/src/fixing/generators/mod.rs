pub mod generate_stubs;
mod stub_registry;
pub mod workflow_env_to_example;
mod yaml;

use std::path::PathBuf;

use anyhow::Result;

pub struct Generated {
    pub messages: Vec<String>,
    pub changed: bool,
}

pub trait Generator: Send + Sync {
    fn generate(&self, paths: &[PathBuf]) -> Result<Generated>;
}
