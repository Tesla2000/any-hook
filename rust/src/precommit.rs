use std::path::Path;

use anyhow::{Context, Result};
use regex::Regex;
use serde::Deserialize;
use serde_json::Value;

use crate::modifiers::plan::modifiers_json;

pub const CONFIG_FILE: &str = ".pre-commit-config.yaml";
const HOOK_ID: &str = "any-hook";
const MODIFIERS_FLAG: &str = "--modifiers";

#[derive(Deserialize)]
struct Config {
    #[serde(default)]
    repos: Vec<Repository>,
    files: Option<String>,
    exclude: Option<String>,
}

#[derive(Deserialize)]
struct Repository {
    #[serde(default)]
    hooks: Vec<Hook>,
}

#[derive(Deserialize)]
struct Hook {
    id: String,
    #[serde(default)]
    args: Vec<String>,
    files: Option<String>,
    exclude: Option<String>,
}

pub fn modifier_configs(config_path: &Path, relative_path: &str) -> Result<Vec<Value>> {
    let text = std::fs::read_to_string(config_path)
        .with_context(|| format!("cannot read {}", config_path.display()))?;
    let config: Config = serde_yaml_ng::from_str(&text)
        .with_context(|| format!("cannot parse {}", config_path.display()))?;
    if !selects(&config.files, &config.exclude, relative_path)? {
        return Ok(Vec::new());
    }
    let mut configs = Vec::new();
    for hook in config
        .repos
        .iter()
        .flat_map(|repository| &repository.hooks)
        .filter(|hook| hook.id == HOOK_ID)
    {
        if !selects(&hook.files, &hook.exclude, relative_path)? {
            continue;
        }
        if let Some(json) = modifiers_argument(&hook.args) {
            let text = modifiers_json(json)?;
            let parsed: Vec<Value> = serde_json::from_str(&text)
                .with_context(|| format!("invalid {MODIFIERS_FLAG} of the {HOOK_ID} hook"))?;
            configs.extend(parsed);
        }
    }
    Ok(configs)
}

fn modifiers_argument(args: &[String]) -> Option<&str> {
    let prefix = format!("{MODIFIERS_FLAG}=");
    let mut found = None;
    let mut arguments = args.iter();
    while let Some(argument) = arguments.next() {
        if argument == MODIFIERS_FLAG {
            found = arguments.next().map(String::as_str);
        } else if let Some(value) = argument.strip_prefix(&prefix) {
            found = Some(value);
        }
    }
    found
}

fn selects(files: &Option<String>, exclude: &Option<String>, relative_path: &str) -> Result<bool> {
    if let Some(pattern) = files.as_deref().filter(|pattern| !pattern.is_empty())
        && !Regex::new(pattern)?.is_match(relative_path)
    {
        return Ok(false);
    }
    if let Some(pattern) = exclude.as_deref().filter(|pattern| !pattern.is_empty())
        && Regex::new(pattern)?.is_match(relative_path)
    {
        return Ok(false);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configs(yaml: &str, path: &str) -> Vec<Value> {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join(CONFIG_FILE);
        std::fs::write(&config, yaml).unwrap();
        modifier_configs(&config, path).unwrap()
    }

    const HOOK: &str = "repos:\n  - repo: https://example.com/any-hook\n    rev: v1\n    hooks:\n      - id: any-hook\n        args: [--modifiers, '[{\"type\": \"mark-any\"}]']\n";

    #[test]
    fn reads_modifiers_of_the_any_hook_hook() {
        let found = configs(HOOK, "a.py");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0]["type"], "mark-any");
    }

    #[test]
    fn reads_the_equals_form() {
        let yaml = "repos:\n  - repo: x\n    hooks:\n      - id: any-hook\n        args: ['--modifiers=[{\"type\": \"mark-any\"}]']\n";
        assert_eq!(configs(yaml, "a.py").len(), 1);
    }

    #[test]
    fn ignores_other_hooks_and_missing_arguments() {
        let yaml = "repos:\n  - repo: x\n    hooks:\n      - id: black\n      - id: any-hook\n";
        assert!(configs(yaml, "a.py").is_empty());
    }

    #[test]
    fn hook_exclude_skips_matching_paths() {
        let yaml = format!("{HOOK}        exclude: ^tests/\n");
        assert!(configs(&yaml, "tests/a.py").is_empty());
        assert_eq!(configs(&yaml, "src/a.py").len(), 1);
    }

    #[test]
    fn hook_files_restricts_paths() {
        let yaml = format!("{HOOK}        files: ^src/\n");
        assert!(configs(&yaml, "tests/a.py").is_empty());
        assert_eq!(configs(&yaml, "src/a.py").len(), 1);
    }

    #[test]
    fn global_exclude_skips_matching_paths() {
        let yaml = format!("exclude: ^docs/\n{HOOK}");
        assert!(configs(&yaml, "docs/a.py").is_empty());
    }

    #[test]
    fn invalid_modifiers_json_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join(CONFIG_FILE);
        std::fs::write(
            &config,
            "repos:\n  - repo: x\n    hooks:\n      - id: any-hook\n        args: [--modifiers, 'not json']\n",
        )
        .unwrap();
        assert!(modifier_configs(&config, "a.py").is_err());
    }
}
