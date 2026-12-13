use std::path::Path;

use fancy_regex::Regex;

use crate::fixing::filter::Filter;

pub struct Scope<'a> {
    pub path: &'a Path,
    pub ignore: &'a Regex,
    pub filter: &'a Filter,
}
