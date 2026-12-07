use tree_sitter::Node;

use crate::source::SourceFile;

pub enum Visit<'t> {
    Enter(Node<'t>),
    Leave(Node<'t>),
}

pub fn walk<'t>(root: Node<'t>, mut visit: impl FnMut(Visit<'t>) -> bool) {
    let mut cursor = root.walk();
    'outer: loop {
        if visit(Visit::Enter(cursor.node())) && cursor.goto_first_child() {
            continue 'outer;
        }
        loop {
            visit(Visit::Leave(cursor.node()));
            if cursor.node().id() == root.id() {
                return;
            }
            if cursor.goto_next_sibling() {
                continue 'outer;
            }
            cursor.goto_parent();
        }
    }
}

pub fn for_each_node<'t>(root: Node<'t>, mut visit: impl FnMut(Node<'t>)) {
    walk(root, |event| {
        if let Visit::Enter(node) = event {
            visit(node);
        }
        true
    });
}

pub fn named_children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}

pub fn children_by_field<'t>(node: Node<'t>, field: &str) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.children_by_field_name(field, &mut cursor).collect()
}

pub fn first_line(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

pub fn last_line(node: Node<'_>) -> usize {
    let end = node.end_position();
    if end.column == 0 && end.row > node.start_position().row {
        return end.row;
    }
    end.row + 1
}

pub fn unwrap_type(node: Node<'_>) -> Node<'_> {
    let mut current = node;
    while matches!(current.kind(), "type" | "parenthesized_expression") {
        match current.named_child(0) {
            Some(inner) => current = inner,
            None => break,
        }
    }
    current
}

pub fn base_name<'a>(file: &'a SourceFile, node: Node<'_>) -> Option<&'a str> {
    let node = unwrap_type(node);
    match node.kind() {
        "identifier" => Some(file.text(node)),
        "attribute" => node
            .child_by_field_name("attribute")
            .map(|attribute| file.text(attribute)),
        _ => None,
    }
}

pub fn string_value(file: &SourceFile, node: Node<'_>) -> Option<String> {
    if node.kind() != "string" {
        return None;
    }
    let start = node
        .child_by_field_name("string_start")
        .or_else(|| node.child(0))?;
    let prefix = file.text(start).to_ascii_lowercase();
    if prefix.contains(['b', 'f', 't']) {
        return None;
    }
    let content: String = named_children(node)
        .into_iter()
        .filter(|child| child.kind() == "string_content")
        .map(|child| file.text(child))
        .collect();
    Some(content)
}

pub fn dotted_name(file: &SourceFile, node: Node<'_>) -> Option<String> {
    let node = unwrap_type(node);
    match node.kind() {
        "identifier" => Some(file.text(node).to_string()),
        "dotted_name" => Some(file.text(node).replace(char::is_whitespace, "")),
        "attribute" => {
            let object = dotted_name(file, node.child_by_field_name("object")?)?;
            let attribute = file.text(node.child_by_field_name("attribute")?);
            Some(format!("{object}.{attribute}"))
        }
        _ => None,
    }
}

pub struct Subscripted<'t> {
    pub value: Node<'t>,
    pub elements: Vec<Node<'t>>,
}

pub fn subscripted(node: Node<'_>) -> Option<Subscripted<'_>> {
    let node = unwrap_type(node);
    match node.kind() {
        "subscript" => Some(Subscripted {
            value: node.child_by_field_name("value")?,
            elements: children_by_field(node, "subscript"),
        }),
        "generic_type" => {
            let value = node.named_child(0)?;
            let parameters = named_children(node)
                .into_iter()
                .find(|child| child.kind() == "type_parameter")?;
            Some(Subscripted {
                value,
                elements: named_children(parameters),
            })
        }
        _ => None,
    }
}

pub fn union_operands(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    let node = unwrap_type(node);
    match node.kind() {
        "union_type" => {
            let operands = named_children(node);
            Some((*operands.first()?, *operands.get(1)?))
        }
        "binary_operator" => Some((
            node.child_by_field_name("left")?,
            node.child_by_field_name("right")?,
        )),
        _ => None,
    }
}

pub fn decorators(decorated: Node<'_>) -> Vec<Node<'_>> {
    named_children(decorated)
        .into_iter()
        .filter(|child| child.kind() == "decorator")
        .collect()
}

pub fn decorator_expression(decorator: Node<'_>) -> Option<Node<'_>> {
    named_children(decorator)
        .into_iter()
        .find(|child| child.kind() != "comment")
}

pub fn decorated_function(decorated: Node<'_>) -> Option<Node<'_>> {
    if decorated.kind() != "decorated_definition" {
        return None;
    }
    decorated
        .child_by_field_name("definition")
        .filter(|definition| definition.kind() == "function_definition")
}

pub fn is_within<'t>(node: Node<'t>, kinds: &[&str]) -> bool {
    let mut parent = node.parent();
    while let Some(ancestor) = parent {
        if kinds.contains(&ancestor.kind()) {
            return true;
        }
        parent = ancestor.parent();
    }
    false
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn file(content: &str) -> SourceFile {
        SourceFile::parse(PathBuf::from("a.py"), content.to_string()).unwrap()
    }

    #[test]
    fn walk_reports_enter_and_leave_in_order() {
        let source = file("x = 1\n");
        let mut events = Vec::new();
        walk(source.root(), |event| {
            match event {
                Visit::Enter(node) => events.push(format!("+{}", node.kind())),
                Visit::Leave(node) => events.push(format!("-{}", node.kind())),
            }
            true
        });
        assert_eq!(events.first().unwrap(), "+module");
        assert_eq!(events.last().unwrap(), "-module");
        assert_eq!(
            events.iter().filter(|e| e.starts_with('+')).count(),
            events.iter().filter(|e| e.starts_with('-')).count()
        );
    }

    #[test]
    fn walk_can_skip_children_but_still_leaves() {
        let source = file("def f():\n    x = 1\n");
        let mut kinds = Vec::new();
        walk(source.root(), |event| match event {
            Visit::Enter(node) => {
                kinds.push(node.kind().to_string());
                node.kind() != "function_definition"
            }
            Visit::Leave(_) => true,
        });
        assert!(!kinds.contains(&"assignment".to_string()));
    }

    #[test]
    fn subscript_and_generic_type_are_normalised() {
        let source = file("a: dict[str, int]\nb = dict[str, int]\nc: x.Y[int]\n");
        let mut found = Vec::new();
        for_each_node(source.root(), |node| {
            if let Some(subscripted) = subscripted(node) {
                if matches!(node.kind(), "subscript" | "generic_type") {
                    found.push((
                        source.text(subscripted.value).to_string(),
                        subscripted.elements.len(),
                    ));
                }
            }
        });
        assert_eq!(
            found,
            vec![
                ("dict".to_string(), 2),
                ("dict".to_string(), 2),
                ("x.Y".to_string(), 1)
            ]
        );
    }

    #[test]
    fn union_operands_cover_both_syntaxes() {
        let source = file("a: int | str\nb = int | str\n");
        let mut count = 0;
        for_each_node(source.root(), |node| {
            if matches!(node.kind(), "union_type" | "binary_operator")
                && union_operands(node).is_some()
            {
                count += 1;
            }
        });
        assert_eq!(count, 2);
    }

    #[test]
    fn base_and_dotted_names() {
        let source = file("a.b.C\n");
        let expression = source
            .root()
            .named_child(0)
            .unwrap()
            .named_child(0)
            .unwrap();
        assert_eq!(base_name(&source, expression), Some("C"));
        assert_eq!(dotted_name(&source, expression).as_deref(), Some("a.b.C"));
    }

    #[test]
    fn string_values_exclude_bytes_and_f_strings() {
        let source = file("a = ['x', \"y\", b'z', f'{w}', r'q']\n");
        let list = source
            .root()
            .named_child(0)
            .unwrap()
            .named_child(0)
            .unwrap()
            .child_by_field_name("right")
            .unwrap();
        let values: Vec<Option<String>> = named_children(list)
            .into_iter()
            .map(|node| string_value(&source, node))
            .collect();
        assert_eq!(
            values,
            vec![
                Some("x".to_string()),
                Some("y".to_string()),
                None,
                None,
                Some("q".to_string())
            ]
        );
    }

    #[test]
    fn decorators_skip_comments_inside_the_decorator() {
        let source = file("@a(1)  # note\n@b\ndef f(): ...\n");
        let decorated = source.root().named_child(0).unwrap();
        let found = decorators(decorated);
        assert_eq!(found.len(), 2);
        let expression = decorator_expression(found[0]).unwrap();
        assert_eq!(source.text(expression), "a(1)");
        assert!(decorated_function(decorated).is_some());
    }

    #[test]
    fn last_line_excludes_trailing_newline_position() {
        let source = file("if x:\n    pass\ny = 1\n");
        assert_eq!(last_line(source.root().named_child(0).unwrap()), 2);
    }
}
