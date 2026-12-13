use ruff_text_size::{Ranged, TextRange, TextSize};

struct Edit {
    range: TextRange,
    text: String,
}

struct Segment {
    new_start: usize,
    old_start: usize,
    copied: bool,
}

pub struct Applied {
    pub content: String,
    segments: Vec<Segment>,
}

impl Applied {
    pub fn original_offset(&self, offset: usize) -> usize {
        let index = self
            .segments
            .partition_point(|segment| segment.new_start <= offset);
        let Some(segment) = self.segments.get(index.saturating_sub(1)) else {
            return offset;
        };
        if segment.copied {
            segment.old_start + (offset - segment.new_start)
        } else {
            segment.old_start
        }
    }
}

#[derive(Default)]
pub struct Edits(Vec<Edit>);

fn covers(outer: TextRange, inner: TextRange) -> bool {
    if inner.is_empty() {
        outer.start() < inner.start() && inner.start() < outer.end()
    } else {
        outer.contains_range(inner)
    }
}

impl Edits {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn replace(&mut self, range: impl Ranged, text: impl Into<String>) {
        let range = range.range();
        self.0.retain(|edit| !covers(range, edit.range));
        self.0.push(Edit {
            range,
            text: text.into(),
        });
    }

    pub fn insert(&mut self, offset: TextSize, text: impl Into<String>) {
        self.replace(TextRange::empty(offset), text);
    }

    pub fn delete(&mut self, range: impl Ranged) {
        self.replace(range, "");
    }

    pub fn transfer(self, target: &mut Self) {
        for edit in self.0 {
            target.replace(edit.range, edit.text);
        }
    }

    fn within(&self, range: TextRange) -> Vec<&Edit> {
        let mut edits: Vec<&Edit> = self
            .0
            .iter()
            .filter(|edit| range.contains_range(edit.range))
            .collect();
        edits.sort_by_key(|edit| (edit.range.start(), edit.range.end()));
        edits
    }

    pub fn render(&self, content: &str, range: impl Ranged) -> String {
        self.splice(content, range.range()).content
    }

    pub fn apply(&self, content: &str) -> Applied {
        let length = TextSize::try_from(content.len()).unwrap_or_default();
        self.splice(content, TextRange::up_to(length))
    }

    fn splice(&self, content: &str, range: TextRange) -> Applied {
        let mut output = String::new();
        let mut segments = Vec::new();
        let mut copied = usize::from(range.start());
        for edit in self.within(range) {
            let start = usize::from(edit.range.start()).max(copied);
            segments.push(Segment {
                new_start: output.len(),
                old_start: copied,
                copied: true,
            });
            output.push_str(&content[copied..start]);
            segments.push(Segment {
                new_start: output.len(),
                old_start: usize::from(edit.range.start()),
                copied: false,
            });
            output.push_str(&edit.text);
            copied = usize::from(edit.range.end()).max(start);
        }
        segments.push(Segment {
            new_start: output.len(),
            old_start: copied,
            copied: true,
        });
        output.push_str(&content[copied..usize::from(range.end())]);
        Applied {
            content: output,
            segments,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(start: u32, end: u32) -> TextRange {
        TextRange::new(TextSize::new(start), TextSize::new(end))
    }

    #[test]
    fn an_outer_replacement_discards_the_edits_it_covers() {
        let mut edits = Edits::default();
        edits.replace(range(2, 3), "x");
        assert_eq!(edits.render("abcdef", range(1, 4)), "bxd");
        edits.replace(range(1, 4), "y");
        assert_eq!(edits.apply("abcdef").content, "ayef");
    }

    #[test]
    fn offsets_map_back_to_the_original_text() {
        let mut edits = Edits::default();
        edits.delete(range(0, 2));
        edits.insert(TextSize::new(4), "++");
        let applied = edits.apply("abcdef");
        assert_eq!(applied.content, "cd++ef");
        assert_eq!(applied.original_offset(0), 2);
        assert_eq!(applied.original_offset(3), 4);
        assert_eq!(applied.original_offset(4), 4);
    }
}
