use std::collections::BTreeSet;

use tree_sitter::Node;

use crate::builtin_exceptions;
use crate::source::SourceFile;
use crate::syntax::{base_name, subscripted, unwrap_type, Subscripted};

const ANNOTATED: &str = "Annotated";
const MINIMUM_ANNOTATED_ELEMENTS: usize = 2;

pub fn annotated_exceptions(file: &SourceFile, function: Node<'_>) -> BTreeSet<String> {
    let Some(Subscripted { value, elements }) = function
        .child_by_field_name("return_type")
        .and_then(subscripted)
    else {
        return BTreeSet::new();
    };
    let value = unwrap_type(value);
    if value.kind() != "identifier"
        || file.text(value) != ANNOTATED
        || elements.len() < MINIMUM_ANNOTATED_ELEMENTS
    {
        return BTreeSet::new();
    }
    elements[1..]
        .iter()
        .filter_map(|element| base_name(file, *element))
        .map(str::to_string)
        .collect()
}

pub fn is_covered(raised: &str, declared: &BTreeSet<String>) -> bool {
    declared.contains(raised)
        || declared
            .iter()
            .any(|name| builtin_exceptions::is_subclass(raised, name))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn declared(source: &str) -> Vec<String> {
        let file = SourceFile::parse(PathBuf::from("a.py"), source.to_string()).unwrap();
        let function = file.root().named_child(0).unwrap();
        annotated_exceptions(&file, function).into_iter().collect()
    }

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn exceptions_follow_the_annotated_metadata() {
        assert_eq!(
            declared("def f() -> Annotated[int, ValueError, errors.MyError]: ...\n"),
            vec!["MyError", "ValueError"]
        );
    }

    #[test]
    fn annotations_without_metadata_declare_nothing() {
        assert!(declared("def f() -> Annotated[int]: ...\n").is_empty());
        assert!(declared("def f() -> int: ...\n").is_empty());
        assert!(declared("def f(): ...\n").is_empty());
        assert!(declared("def f() -> typing.Annotated[int, ValueError]: ...\n").is_empty());
        assert!(declared("def f() -> list[int, ValueError]: ...\n").is_empty());
    }

    #[test]
    fn metadata_that_is_not_a_name_is_skipped() {
        assert_eq!(
            declared("def f() -> Annotated[int, 'text', A | B, KeyError]: ...\n"),
            vec!["KeyError"]
        );
    }

    #[test]
    fn declared_exceptions_cover_themselves_and_their_subclasses() {
        assert!(is_covered("CustomError", &set(&["CustomError"])));
        assert!(is_covered("KeyError", &set(&["LookupError"])));
        assert!(is_covered("KeyError", &set(&["Exception"])));
        assert!(!is_covered("KeyError", &set(&["ValueError"])));
        assert!(!is_covered("CustomError", &set(&["Exception"])));
        assert!(!is_covered("KeyError", &set(&[])));
    }
}
