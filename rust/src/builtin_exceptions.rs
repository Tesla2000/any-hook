pub const BUILTIN_EXCEPTIONS: &[(&str, &[&str])] = &[
    (
        "ArithmeticError",
        &["ArithmeticError", "Exception", "BaseException"],
    ),
    (
        "AssertionError",
        &["AssertionError", "Exception", "BaseException"],
    ),
    (
        "AttributeError",
        &["AttributeError", "Exception", "BaseException"],
    ),
    ("BaseException", &["BaseException"]),
    (
        "BaseExceptionGroup",
        &["BaseExceptionGroup", "BaseException"],
    ),
    (
        "BlockingIOError",
        &["BlockingIOError", "OSError", "Exception", "BaseException"],
    ),
    (
        "BrokenPipeError",
        &[
            "BrokenPipeError",
            "ConnectionError",
            "OSError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "BufferError",
        &["BufferError", "Exception", "BaseException"],
    ),
    (
        "BytesWarning",
        &["BytesWarning", "Warning", "Exception", "BaseException"],
    ),
    (
        "ChildProcessError",
        &["ChildProcessError", "OSError", "Exception", "BaseException"],
    ),
    (
        "ConnectionAbortedError",
        &[
            "ConnectionAbortedError",
            "ConnectionError",
            "OSError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "ConnectionError",
        &["ConnectionError", "OSError", "Exception", "BaseException"],
    ),
    (
        "ConnectionRefusedError",
        &[
            "ConnectionRefusedError",
            "ConnectionError",
            "OSError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "ConnectionResetError",
        &[
            "ConnectionResetError",
            "ConnectionError",
            "OSError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "DeprecationWarning",
        &[
            "DeprecationWarning",
            "Warning",
            "Exception",
            "BaseException",
        ],
    ),
    ("EOFError", &["EOFError", "Exception", "BaseException"]),
    (
        "EncodingWarning",
        &["EncodingWarning", "Warning", "Exception", "BaseException"],
    ),
    (
        "EnvironmentError",
        &["OSError", "Exception", "BaseException"],
    ),
    ("Exception", &["Exception", "BaseException"]),
    (
        "ExceptionGroup",
        &[
            "ExceptionGroup",
            "BaseExceptionGroup",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "FileExistsError",
        &["FileExistsError", "OSError", "Exception", "BaseException"],
    ),
    (
        "FileNotFoundError",
        &["FileNotFoundError", "OSError", "Exception", "BaseException"],
    ),
    (
        "FloatingPointError",
        &[
            "FloatingPointError",
            "ArithmeticError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "FutureWarning",
        &["FutureWarning", "Warning", "Exception", "BaseException"],
    ),
    ("GeneratorExit", &["GeneratorExit", "BaseException"]),
    ("IOError", &["OSError", "Exception", "BaseException"]),
    (
        "ImportError",
        &["ImportError", "Exception", "BaseException"],
    ),
    (
        "ImportWarning",
        &["ImportWarning", "Warning", "Exception", "BaseException"],
    ),
    (
        "IndentationError",
        &[
            "IndentationError",
            "SyntaxError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "IndexError",
        &["IndexError", "LookupError", "Exception", "BaseException"],
    ),
    (
        "InterruptedError",
        &["InterruptedError", "OSError", "Exception", "BaseException"],
    ),
    (
        "IsADirectoryError",
        &["IsADirectoryError", "OSError", "Exception", "BaseException"],
    ),
    (
        "KeyError",
        &["KeyError", "LookupError", "Exception", "BaseException"],
    ),
    ("KeyboardInterrupt", &["KeyboardInterrupt", "BaseException"]),
    (
        "LookupError",
        &["LookupError", "Exception", "BaseException"],
    ),
    (
        "MemoryError",
        &["MemoryError", "Exception", "BaseException"],
    ),
    (
        "ModuleNotFoundError",
        &[
            "ModuleNotFoundError",
            "ImportError",
            "Exception",
            "BaseException",
        ],
    ),
    ("NameError", &["NameError", "Exception", "BaseException"]),
    (
        "NotADirectoryError",
        &[
            "NotADirectoryError",
            "OSError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "NotImplementedError",
        &[
            "NotImplementedError",
            "RuntimeError",
            "Exception",
            "BaseException",
        ],
    ),
    ("OSError", &["OSError", "Exception", "BaseException"]),
    (
        "OverflowError",
        &[
            "OverflowError",
            "ArithmeticError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "PendingDeprecationWarning",
        &[
            "PendingDeprecationWarning",
            "Warning",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "PermissionError",
        &["PermissionError", "OSError", "Exception", "BaseException"],
    ),
    (
        "ProcessLookupError",
        &[
            "ProcessLookupError",
            "OSError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "PythonFinalizationError",
        &[
            "PythonFinalizationError",
            "RuntimeError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "RecursionError",
        &[
            "RecursionError",
            "RuntimeError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "ReferenceError",
        &["ReferenceError", "Exception", "BaseException"],
    ),
    (
        "ResourceWarning",
        &["ResourceWarning", "Warning", "Exception", "BaseException"],
    ),
    (
        "RuntimeError",
        &["RuntimeError", "Exception", "BaseException"],
    ),
    (
        "RuntimeWarning",
        &["RuntimeWarning", "Warning", "Exception", "BaseException"],
    ),
    (
        "StopAsyncIteration",
        &["StopAsyncIteration", "Exception", "BaseException"],
    ),
    (
        "StopIteration",
        &["StopIteration", "Exception", "BaseException"],
    ),
    (
        "SyntaxError",
        &["SyntaxError", "Exception", "BaseException"],
    ),
    (
        "SyntaxWarning",
        &["SyntaxWarning", "Warning", "Exception", "BaseException"],
    ),
    (
        "SystemError",
        &["SystemError", "Exception", "BaseException"],
    ),
    ("SystemExit", &["SystemExit", "BaseException"]),
    (
        "TabError",
        &[
            "TabError",
            "IndentationError",
            "SyntaxError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "TimeoutError",
        &["TimeoutError", "OSError", "Exception", "BaseException"],
    ),
    ("TypeError", &["TypeError", "Exception", "BaseException"]),
    (
        "UnboundLocalError",
        &[
            "UnboundLocalError",
            "NameError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "UnicodeDecodeError",
        &[
            "UnicodeDecodeError",
            "UnicodeError",
            "ValueError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "UnicodeEncodeError",
        &[
            "UnicodeEncodeError",
            "UnicodeError",
            "ValueError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "UnicodeError",
        &["UnicodeError", "ValueError", "Exception", "BaseException"],
    ),
    (
        "UnicodeTranslateError",
        &[
            "UnicodeTranslateError",
            "UnicodeError",
            "ValueError",
            "Exception",
            "BaseException",
        ],
    ),
    (
        "UnicodeWarning",
        &["UnicodeWarning", "Warning", "Exception", "BaseException"],
    ),
    (
        "UserWarning",
        &["UserWarning", "Warning", "Exception", "BaseException"],
    ),
    ("ValueError", &["ValueError", "Exception", "BaseException"]),
    ("Warning", &["Warning", "Exception", "BaseException"]),
    (
        "ZeroDivisionError",
        &[
            "ZeroDivisionError",
            "ArithmeticError",
            "Exception",
            "BaseException",
        ],
    ),
];

pub fn ancestors(name: &str) -> Option<&'static [&'static str]> {
    BUILTIN_EXCEPTIONS
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map(|(_, mro)| *mro)
}

pub fn is_subclass(name: &str, parent: &str) -> bool {
    let Some(parent_mro) = ancestors(parent) else {
        return false;
    };
    ancestors(name).is_some_and(|mro| mro.contains(&parent_mro[0]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subclasses_follow_the_builtin_hierarchy() {
        assert!(is_subclass("KeyError", "LookupError"));
        assert!(is_subclass("KeyError", "Exception"));
        assert!(is_subclass("KeyError", "KeyError"));
        assert!(!is_subclass("LookupError", "KeyError"));
        assert!(!is_subclass("KeyboardInterrupt", "Exception"));
    }

    #[test]
    fn aliases_resolve_to_the_canonical_class() {
        assert!(is_subclass("IOError", "OSError"));
        assert!(is_subclass("OSError", "EnvironmentError"));
        assert!(is_subclass("FileNotFoundError", "IOError"));
    }

    #[test]
    fn unknown_names_are_never_subclasses() {
        assert!(!is_subclass("CustomError", "Exception"));
        assert!(!is_subclass("ValueError", "CustomError"));
    }
}
