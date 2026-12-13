pub mod filter;
pub mod fix;
pub mod fixers;
pub mod generators;
pub mod resolve;
pub mod settings;
pub mod source;
pub mod stdlib;

use ruff_python_ast::Expr;

pub fn base_name(expression: &Expr) -> Option<&str> {
    match expression {
        Expr::Name(name) => Some(name.id.as_str()),
        Expr::Attribute(attribute) => Some(attribute.attr.as_str()),
        _ => None,
    }
}
