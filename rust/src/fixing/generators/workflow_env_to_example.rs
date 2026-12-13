use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::fixing::generators::yaml::{Node, parse, upsert};
use crate::fixing::generators::{Generated, Generator};
use crate::fixing::source::normalize;

fn default_output_path() -> PathBuf {
    PathBuf::from(".env.example")
}

fn default_source_comment_prefix() -> String {
    "# From: ".to_owned()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowEnvToExample {
    workflow_paths: Vec<PathBuf>,
    #[serde(default = "default_output_path")]
    output_path: PathBuf,
    #[serde(default = "default_source_comment_prefix")]
    source_comment_prefix: String,
    #[serde(default)]
    ignored_names: Vec<String>,
}

type Variables = Vec<(String, String)>;

#[derive(Default)]
struct Existing {
    content: String,
    names: BTreeSet<String>,
    sections: Vec<(String, usize)>,
}

#[derive(Default)]
struct Additions {
    existing: Vec<(usize, Vec<String>)>,
    new: Vec<(String, Vec<String>)>,
    count: usize,
}

fn value_of(name: &str, node: &Node) -> Result<String> {
    match node {
        Node::Scalar(None) => Ok(String::new()),
        Node::Scalar(Some(value)) if value.contains("${{") => Ok(String::new()),
        Node::Scalar(Some(value)) => Ok(value.clone()),
        Node::Sequence(_) | Node::Mapping(_) => bail!("env variable {name} is not a scalar"),
    }
}

fn extract(node: &Node, variables: &mut Variables) -> Result<()> {
    match node {
        Node::Mapping(entries) => {
            if let Some((_, Node::Mapping(section))) = entries.iter().find(|(key, _)| key == "env")
            {
                for (name, value) in section {
                    upsert(variables, name.clone(), value_of(name, value)?);
                }
            }
            for (_, value) in entries {
                extract(value, variables)?;
            }
        }
        Node::Sequence(items) => {
            for item in items {
                extract(item, variables)?;
            }
        }
        Node::Scalar(_) => {}
    }
    Ok(())
}

impl WorkflowEnvToExample {
    fn collect(&self) -> Result<Vec<(String, Variables)>> {
        let mut sources = Vec::new();
        for path in &self.workflow_paths {
            let path = normalize(path);
            if !path.exists() {
                bail!("Workflow file {} does not exist", path.display());
            }
            let context = || format!("cannot read workflow {}", path.display());
            let document =
                parse(&fs::read_to_string(&path).with_context(context)?).with_context(context)?;
            let mut variables = Vec::new();
            if matches!(document, Node::Mapping(_)) {
                extract(&document, &mut variables)?;
            }
            if !variables.is_empty() {
                upsert(&mut sources, path.display().to_string(), variables);
            }
        }
        Ok(sources)
    }

    fn read_existing(&self) -> Result<Existing> {
        let mut existing = Existing::default();
        if !self.output_path.exists() {
            return Ok(existing);
        }
        existing.content = fs::read_to_string(&self.output_path)?;
        for (index, line) in existing.content.lines().enumerate() {
            let stripped = line.trim();
            if let Some(source) = stripped.strip_prefix(&self.source_comment_prefix) {
                upsert(&mut existing.sections, source.to_owned(), index);
            } else if let Some((name, _)) = line.split_once('=')
                && !stripped.starts_with('#')
            {
                existing.names.insert(name.trim().to_owned());
            }
        }
        Ok(existing)
    }

    fn additions(&self, sources: Vec<(String, Variables)>, existing: &Existing) -> Additions {
        let mut additions = Additions::default();
        let mut added = BTreeSet::new();
        for (source, variables) in sources {
            let lines: Vec<String> = variables
                .into_iter()
                .filter(|(name, _)| {
                    !existing.names.contains(name)
                        && !self.ignored_names.contains(name)
                        && added.insert(name.clone())
                })
                .map(|(name, value)| format!("{name}={value}"))
                .collect();
            if lines.is_empty() {
                continue;
            }
            match existing
                .sections
                .iter()
                .find(|(section, _)| *section == source)
            {
                Some((_, index)) => additions.existing.push((*index, lines)),
                None => additions.new.push((source, lines)),
            }
        }
        additions.count = added.len();
        additions
    }

    fn updated(&self, existing: Existing, additions: Additions) -> String {
        let mut content = existing.content;
        if !additions.existing.is_empty() {
            let mut lines: Vec<String> = content.lines().map(ToOwned::to_owned).collect();
            for (section, added) in additions.existing {
                let mut position = section + 1;
                while lines
                    .get(position)
                    .is_some_and(|line| !line.trim().is_empty() && !line.trim().starts_with('#'))
                {
                    position += 1;
                }
                let position = position.min(lines.len());
                lines.splice(position..position, added);
            }
            content = lines.join("\n");
        }
        let mut updated = content.trim_end().to_owned();
        if additions.new.is_empty() {
            return updated;
        }
        if !updated.is_empty() {
            updated.push_str("\n\n");
        }
        let mut sections = Vec::new();
        for (source, lines) in additions.new {
            sections.push(format!("{}{source}", self.source_comment_prefix));
            sections.extend(lines);
            sections.push(String::new());
        }
        updated.push_str(&sections.join("\n"));
        updated
    }
}

impl Generator for WorkflowEnvToExample {
    fn generate(&self, _paths: &[PathBuf]) -> Result<Generated> {
        let unchanged = Generated {
            messages: Vec::new(),
            changed: false,
        };
        let sources = self.collect()?;
        if sources.is_empty() {
            return Ok(unchanged);
        }
        let existing = self.read_existing()?;
        let additions = self.additions(sources, &existing);
        if additions.existing.is_empty() && additions.new.is_empty() {
            return Ok(unchanged);
        }
        let message = format!(
            "Updated {} with {} new environment variable(s)",
            self.output_path.display(),
            additions.count
        );
        fs::write(&self.output_path, self.updated(existing, additions))?;
        Ok(Generated {
            messages: vec![message],
            changed: true,
        })
    }
}
