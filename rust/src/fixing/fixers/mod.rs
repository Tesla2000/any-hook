pub mod any_to_object;
pub mod combine_with;
pub mod len_as_bool;
pub mod local_imports_to_top;
mod name_swap;
pub mod object_to_any;
pub mod open_to_path;
pub mod pydantic_config_to_model_config;
pub mod pydantic_v1_to_v2;
pub mod remove_f_prefix;
pub mod return_tuple_parens_drop;
pub mod str_enum_inheritance;
pub mod typing_to_builtin;
pub mod utcnow_to_datetime_now;

use ruff_python_ast::token::parenthesized_range;
use ruff_python_ast::{AnyNodeRef, Expr};
use ruff_text_size::{Ranged, TextRange};

use crate::fixing::source::SourceFile;

pub fn parenthesized<'a>(
    file: &SourceFile,
    expression: &Expr,
    parent: impl Into<AnyNodeRef<'a>>,
) -> TextRange {
    parenthesized_range(expression.into(), parent.into(), file.token_stream())
        .unwrap_or_else(|| expression.range())
}

pub fn spaced(file: &SourceFile, range: TextRange, replacement: String) -> String {
    let word = |character: char| character.is_alphanumeric() || character == '_';
    let glued = file.content[..usize::from(range.start())]
        .chars()
        .next_back()
        .is_some_and(word)
        && replacement.chars().next().is_some_and(word);
    if glued {
        format!(" {replacement}")
    } else {
        replacement
    }
}
