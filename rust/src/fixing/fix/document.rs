use std::path::PathBuf;

use anyhow::{Result, anyhow};

use crate::fixing::fix::edits::Edits;
use crate::fixing::source::SourceFile;

pub struct Document {
    pub file: SourceFile,
    origins: Vec<usize>,
    newline_added: bool,
}

fn line_starts(content: &str) -> impl Iterator<Item = usize> {
    std::iter::once(0).chain(content.match_indices('\n').map(|(index, _)| index + 1))
}

fn parse(path: PathBuf, content: String) -> Result<SourceFile> {
    SourceFile::parse(path, content).map_err(|failure| anyhow!("{failure}"))
}

impl Document {
    pub fn new(path: PathBuf, mut content: String) -> Result<Self> {
        let newline_added = !content.is_empty() && !content.ends_with('\n');
        if newline_added {
            content.push('\n');
        }
        let origins = (1..=line_starts(&content).count()).collect();
        Ok(Self {
            file: parse(path, content)?,
            origins,
            newline_added,
        })
    }

    pub fn apply(self, edits: &Edits) -> Result<Self> {
        if edits.is_empty() {
            return Ok(self);
        }
        let applied = edits.apply(&self.file.content);
        let old_starts: Vec<usize> = line_starts(&self.file.content).collect();
        let origins = line_starts(&applied.content)
            .map(|start| {
                let offset = applied.original_offset(start);
                let line = old_starts.partition_point(|&other| other <= offset);
                self.origins[line.saturating_sub(1)]
            })
            .collect();
        Ok(Self {
            file: parse(self.file.path, applied.content)?,
            origins,
            newline_added: self.newline_added,
        })
    }

    pub fn original_line(&self, line: usize) -> usize {
        self.origins.get(line - 1).copied().unwrap_or(line)
    }

    pub fn into_content(self) -> String {
        let mut content = self.file.content;
        if self.newline_added && content.ends_with('\n') {
            content.pop();
        }
        content
    }
}
