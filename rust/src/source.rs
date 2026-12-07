use std::ops::Range;
use std::path::PathBuf;

use anyhow::{anyhow, Result};
use tree_sitter::{Node, Parser, Tree};

pub struct SourceFile {
    pub path: PathBuf,
    pub content: String,
    tree: Tree,
    line_ranges: Vec<Range<usize>>,
}

impl SourceFile {
    pub fn parse(path: PathBuf, content: String) -> Result<Self> {
        let tree = parse_tree(&content)?;
        let root = tree.root_node();
        if root.has_error() {
            return Err(anyhow!(
                "{}: syntax error at line {}",
                crate::finding::display_path(&path),
                first_error_line(root)
            ));
        }
        let line_ranges = line_ranges(&content);
        Ok(Self {
            path,
            content,
            tree,
            line_ranges,
        })
    }

    pub fn root(&self) -> Node<'_> {
        self.tree.root_node()
    }

    pub fn text(&self, node: Node<'_>) -> &str {
        &self.content[node.byte_range()]
    }

    pub fn rendered_text(&self, node: Node<'_>) -> String {
        let text = self.text(node);
        let indentation = self.statement_indentation(node);
        let mut offset = node.start_byte();
        let mut rendered = String::with_capacity(text.len());
        for (index, line) in text.split_inclusive('\n').enumerate() {
            let keeps_indentation = index == 0 || self.is_inside_string(offset);
            let stripped = line.strip_prefix(indentation);
            rendered.push_str(match stripped {
                Some(rest) if !keeps_indentation => rest,
                _ => line,
            });
            offset += line.len();
        }
        rendered
    }

    fn statement_indentation(&self, node: Node<'_>) -> &str {
        let mut statement = node;
        while let Some(parent) = statement.parent() {
            if matches!(parent.kind(), "block" | "module") {
                break;
            }
            statement = parent;
        }
        let line = self.line(statement.start_position().row + 1);
        let width = line
            .find(|character: char| !matches!(character, ' ' | '\t' | '\x0c'))
            .unwrap_or(line.len());
        &line[..width]
    }

    fn is_inside_string(&self, offset: usize) -> bool {
        let mut current = self.root().descendant_for_byte_range(offset, offset);
        while let Some(node) = current {
            if node.kind() == "string" && node.start_byte() < offset && offset < node.end_byte() {
                return true;
            }
            current = node.parent();
        }
        false
    }

    pub fn line(&self, number: usize) -> &str {
        number
            .checked_sub(1)
            .and_then(|index| self.line_ranges.get(index))
            .map_or("", |range| &self.content[range.clone()])
    }

    pub fn line_count(&self) -> usize {
        self.line_ranges.len()
    }
}

fn line_ranges(content: &str) -> Vec<Range<usize>> {
    let mut start = 0;
    content
        .split_inclusive('\n')
        .map(|line| {
            let range = start..start + line.trim_end_matches(['\n', '\r']).len();
            start += line.len();
            range
        })
        .collect()
}

pub fn parse_tree(content: &str) -> Result<Tree> {
    let mut parser = Parser::new();
    parser.set_language(&tree_sitter_python::LANGUAGE.into())?;
    parser
        .parse(content, None)
        .ok_or_else(|| anyhow!("the parser was cancelled"))
}

fn first_error_line(root: Node<'_>) -> usize {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.is_error() || node.is_missing() {
            return node.start_position().row + 1;
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev().filter(Node::has_error));
    }
    root.start_position().row + 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(content: &str) -> Result<SourceFile> {
        SourceFile::parse(PathBuf::from("a.py"), content.to_string())
    }

    #[test]
    fn valid_source_parses() {
        assert!(parse("x = 1\n").is_ok());
    }

    #[test]
    fn modern_syntax_parses() {
        assert!(parse("type X = int\nclass A[T]: ...\nprint(f\"{d[\"k\"]}\")\n").is_ok());
    }

    #[test]
    fn syntax_error_reports_the_line() {
        let error = parse("x = 1\ndef f(:\n").err().unwrap().to_string();
        assert_eq!(error, "a.py: syntax error at line 2");
    }

    #[test]
    fn lines_are_one_based_and_trimmed() {
        let file = parse("a = 1\r\nb = 2\nc = 3").unwrap();
        assert_eq!(file.line_count(), 3);
        assert_eq!(file.line(1), "a = 1");
        assert_eq!(file.line(2), "b = 2");
        assert_eq!(file.line(3), "c = 3");
        assert_eq!(file.line(0), "");
        assert_eq!(file.line(4), "");
    }

    fn rendered_call(content: &str) -> String {
        let file = parse(content).unwrap();
        let mut found = None;
        crate::syntax::for_each_node(file.root(), |node| {
            if node.kind() == "call" && found.is_none() {
                found = Some(file.rendered_text(node));
            }
        });
        found.unwrap()
    }

    #[test]
    fn rendered_text_drops_the_enclosing_block_indentation() {
        let source =
            "def f():\n    if x:\n        print(\n            1,\n            'a',\n        )\n";
        assert_eq!(rendered_call(source), "print(\n    1,\n    'a',\n)");
    }

    #[test]
    fn rendered_text_of_top_level_nodes_is_verbatim() {
        assert_eq!(rendered_call("print(\n    1,\n)\n"), "print(\n    1,\n)");
        assert_eq!(rendered_call("print(1)\n"), "print(1)");
    }

    #[test]
    fn rendered_text_keeps_string_contents() {
        let source = "def f():\n    print(\"\"\"a\n    b\"\"\", 1,\n        2)\n";
        assert_eq!(
            rendered_call(source),
            "print(\"\"\"a\n    b\"\"\", 1,\n    2)"
        );
    }

    #[test]
    fn rendered_text_keeps_lines_less_indented_than_the_block() {
        let source = "def f():\n    print(\n1,\n    )\n";
        assert_eq!(rendered_call(source), "print(\n1,\n)");
    }

    #[test]
    fn rendered_text_of_nested_calls_uses_the_statement_indentation() {
        let source = "class A:\n    def f(self):\n        x = outer(1,\n                inner(\n                    2))\n";
        assert_eq!(
            rendered_call(source),
            "outer(1,\n        inner(\n            2))"
        );
    }

    #[test]
    fn text_slices_the_node() {
        let file = parse("value = 1\n").unwrap();
        let statement = file.root().named_child(0).unwrap();
        assert_eq!(file.text(statement), "value = 1");
    }
}
