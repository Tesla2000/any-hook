use std::fmt::{self, Display, Formatter};
use std::path::{Component, Path};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    path: Option<String>,
    line: Option<usize>,
    message: String,
}

impl Violation {
    pub fn at_line(path: &Path, line: usize, message: String) -> Self {
        Self {
            path: Some(display_path(path)),
            line: Some(line),
            message,
        }
    }

    pub fn in_file(path: &Path, message: String) -> Self {
        Self {
            path: Some(display_path(path)),
            line: None,
            message,
        }
    }

    pub fn plain(message: String) -> Self {
        Self {
            path: None,
            line: None,
            message,
        }
    }
}

impl Display for Violation {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match (&self.path, self.line) {
            (Some(path), Some(line)) => {
                write!(formatter, "{path}:{line}: {}", self.message)
            }
            (Some(path), None) => write!(formatter, "{path}: {}", self.message),
            _ => write!(formatter, "{}", self.message),
        }
    }
}

const FILE_LEVEL: usize = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub line: usize,
    pub suppress_from: usize,
    pub last_line: usize,
    pub message: String,
    pub suppressible: bool,
}

impl Finding {
    pub fn new(line: usize, last_line: usize, message: String) -> Self {
        Self {
            line,
            suppress_from: line,
            last_line,
            message,
            suppressible: true,
        }
    }

    pub fn suppressed_from(mut self, first_line: usize) -> Self {
        self.suppress_from = first_line;
        self
    }

    pub fn file_level(message: String) -> Self {
        Self {
            line: FILE_LEVEL,
            suppress_from: FILE_LEVEL,
            last_line: FILE_LEVEL,
            message,
            suppressible: false,
        }
    }

    pub fn unsuppressible(line: usize, message: String) -> Self {
        Self {
            line,
            suppress_from: line,
            last_line: line,
            message,
            suppressible: false,
        }
    }
}

impl Finding {
    pub fn is_file_level(&self) -> bool {
        self.line == FILE_LEVEL
    }
}

pub fn display_path(path: &Path) -> String {
    let components: Vec<String> = path
        .components()
        .filter(|component| !matches!(component, Component::CurDir))
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    let joined = components.join("/");
    match joined.strip_prefix("//") {
        Some(rest) => format!("/{rest}"),
        None => joined,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_path_drops_current_directory() {
        assert_eq!(display_path(Path::new("./a/b.py")), "a/b.py");
        assert_eq!(display_path(Path::new("/tmp/a.py")), "/tmp/a.py");
    }

    #[test]
    fn findings_are_suppressed_from_their_own_line_unless_told_otherwise() {
        let finding = Finding::new(5, 7, "m".into());
        assert_eq!(
            (finding.line, finding.suppress_from, finding.last_line),
            (5, 5, 7)
        );
        let finding = finding.suppressed_from(2);
        assert_eq!(
            (finding.line, finding.suppress_from, finding.last_line),
            (5, 2, 7)
        );
    }

    #[test]
    fn violations_render_with_available_location() {
        let path = Path::new("a.py");
        assert_eq!(
            Violation::at_line(path, 3, "m".into()).to_string(),
            "a.py:3: m"
        );
        assert_eq!(Violation::in_file(path, "m".into()).to_string(), "a.py: m");
        assert_eq!(Violation::plain("m".into()).to_string(), "m");
    }
}
