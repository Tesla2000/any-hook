use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{Detector, FileDetector, per_file};
use crate::exceptions::{annotated_exceptions, is_covered};
use crate::finding::Finding;
use crate::imports::{ImportResolver, ModuleSummary, default_source_roots};
use crate::source::SourceFile;
use crate::syntax::{Visit, base_name, first_line, for_each_node, named_children, walk};

pub const NAME: &str = "raise-annotation-check";

const UNRESOLVED_RERAISE: &str = "<unresolved>";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    #[serde(default = "default_source_roots")]
    source_roots: Vec<PathBuf>,
    #[serde(default)]
    extra_sys_path: Vec<PathBuf>,
}

struct RaiseAnnotationCheck {
    resolver: ImportResolver,
}

struct Call {
    callee: String,
    line: usize,
    protected: BTreeSet<String>,
}

struct Function {
    name: String,
    declared: BTreeSet<String>,
    raised: Vec<(String, usize)>,
    calls: Vec<Call>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |options: Options| {
        Ok(RaiseAnnotationCheck {
            resolver: ImportResolver::new(&options.source_roots, &options.extra_sys_path),
        })
    })
}

impl FileDetector for RaiseAnnotationCheck {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let functions = collect_functions(file);
        let module = ModuleSummary::from_source(file);
        let declared_by_name: HashMap<&str, &BTreeSet<String>> = functions
            .iter()
            .map(|function| (function.name.as_str(), &function.declared))
            .collect();
        let mut findings = Vec::new();
        for function in &functions {
            findings.extend(raise_findings(function));
        }
        for function in &functions {
            for call in &function.calls {
                let resolved;
                let callee_exceptions = match declared_by_name.get(call.callee.as_str()) {
                    Some(declared) => Some(*declared),
                    None => {
                        resolved = self.resolver.declared_exceptions(&call.callee, &module)?;
                        resolved.as_ref()
                    }
                };
                let Some(callee_exceptions) = callee_exceptions.filter(|names| !names.is_empty())
                else {
                    continue;
                };
                if let Some(finding) = call_finding(function, call, callee_exceptions) {
                    findings.push(finding);
                }
            }
        }
        Ok(findings)
    }
}

fn raise_findings(function: &Function) -> Vec<Finding> {
    function
        .raised
        .iter()
        .filter(|(name, _)| !is_covered(name, &function.declared))
        .map(|(name, line)| Finding::new(*line, *line, raise_message(&function.name, name)))
        .collect()
}

fn raise_message(function: &str, name: &str) -> String {
    if name == UNRESOLVED_RERAISE {
        return format!(
            "{function} re-raises inside a bare 'except:' — the exception type can't be resolved statically; declare it explicitly in the Annotated return"
        );
    }
    format!("{function} raises {name} not declared in Annotated return")
}

fn call_finding(
    function: &Function,
    call: &Call,
    callee_exceptions: &BTreeSet<String>,
) -> Option<Finding> {
    let covered: BTreeSet<String> = call.protected.union(&function.declared).cloned().collect();
    let unhandled: Vec<&str> = callee_exceptions
        .iter()
        .filter(|name| !is_covered(name, &covered))
        .map(String::as_str)
        .collect();
    if unhandled.is_empty() {
        return None;
    }
    Some(Finding::new(
        call.line,
        call.line,
        format!(
            "call to {}() may raise {} unhandled in {}",
            call.callee,
            unhandled.join(", "),
            function.name
        ),
    ))
}

fn collect_functions(file: &SourceFile) -> Vec<Function> {
    let mut functions = Vec::new();
    for_each_node(file.root(), |node| {
        if node.kind() != "function_definition" {
            return;
        }
        let (Some(name), Some(body)) = (
            node.child_by_field_name("name"),
            node.child_by_field_name("body"),
        ) else {
            return;
        };
        functions.push(Function {
            name: file.text(name).to_string(),
            declared: annotated_exceptions(file, node),
            raised: collect_raises(file, body),
            calls: collect_calls(file, body),
        });
    });
    functions
}

fn is_scope_boundary(node: Node<'_>) -> bool {
    match node.kind() {
        "function_definition" | "lambda" => true,
        "decorated_definition" => node
            .child_by_field_name("definition")
            .is_some_and(|definition| definition.kind() == "function_definition"),
        _ => false,
    }
}

fn handler_names(file: &SourceFile, handler: Node<'_>) -> BTreeSet<String> {
    let Some(value) = handler.child_by_field_name("value") else {
        return BTreeSet::new();
    };
    let value = match value.kind() {
        "as_pattern" => match value.named_child(0) {
            Some(inner) => inner,
            None => return BTreeSet::new(),
        },
        _ => value,
    };
    let elements = match value.kind() {
        "tuple" => named_children(value),
        _ => vec![value],
    };
    elements
        .into_iter()
        .filter_map(|element| base_name(file, element))
        .map(str::to_string)
        .collect()
}

fn is_handler(node: Node<'_>) -> bool {
    node.kind() == "except_clause"
}

fn collect_raises(file: &SourceFile, body: Node<'_>) -> Vec<(String, usize)> {
    let mut caught: Vec<BTreeSet<String>> = Vec::new();
    let mut raised = Vec::new();
    walk(body, |event| {
        match event {
            Visit::Enter(node) if is_scope_boundary(node) => return false,
            Visit::Enter(node) if is_handler(node) => caught.push(handler_names(file, node)),
            Visit::Leave(node) if is_handler(node) => {
                caught.pop();
            }
            Visit::Enter(node) if node.kind() == "raise_statement" => {
                let line = first_line(node);
                raised.extend(
                    raised_names(file, node, caught.last())
                        .into_iter()
                        .map(|name| (name, line)),
                );
            }
            _ => {}
        }
        true
    });
    raised
}

fn raised_names(
    file: &SourceFile,
    statement: Node<'_>,
    caught: Option<&BTreeSet<String>>,
) -> BTreeSet<String> {
    let exception = named_children(statement)
        .into_iter()
        .find(|child| child.kind() != "comment");
    let Some(exception) = exception else {
        return match caught {
            Some(names) if !names.is_empty() => names.clone(),
            _ => BTreeSet::from([UNRESOLVED_RERAISE.to_string()]),
        };
    };
    let target = match exception.kind() {
        "call" => exception
            .child_by_field_name("function")
            .unwrap_or(exception),
        _ => exception,
    };
    base_name(file, target)
        .map(str::to_string)
        .into_iter()
        .collect()
}

fn is_try_body(node: Node<'_>) -> Option<Node<'_>> {
    let parent = node
        .parent()
        .filter(|parent| parent.kind() == "try_statement")?;
    let body = parent.child_by_field_name("body")?;
    (body.id() == node.id()).then_some(parent)
}

fn handled_names(file: &SourceFile, statement: Node<'_>) -> BTreeSet<String> {
    named_children(statement)
        .into_iter()
        .filter(|child| is_handler(*child))
        .flat_map(|handler| handler_names(file, handler))
        .collect()
}

fn collect_calls(file: &SourceFile, body: Node<'_>) -> Vec<Call> {
    let mut protected: Vec<BTreeSet<String>> = Vec::new();
    let mut calls = Vec::new();
    walk(body, |event| {
        match event {
            Visit::Enter(node) if is_scope_boundary(node) => return false,
            Visit::Enter(node) => {
                if let Some(statement) = is_try_body(node) {
                    let mut names = protected.last().cloned().unwrap_or_default();
                    names.extend(handled_names(file, statement));
                    protected.push(names);
                }
                if let Some(callee) = called_name(file, node) {
                    calls.push(Call {
                        callee,
                        line: first_line(node),
                        protected: protected.last().cloned().unwrap_or_default(),
                    });
                }
            }
            Visit::Leave(node) => {
                if is_try_body(node).is_some() {
                    protected.pop();
                }
            }
        }
        true
    });
    calls
}

fn called_name(file: &SourceFile, node: Node<'_>) -> Option<String> {
    if node.kind() != "call" {
        return None;
    }
    let function = node.child_by_field_name("function")?;
    (function.kind() == "identifier").then(|| file.text(function).to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;
    use tempfile::TempDir;

    use crate::detectors::testing::{check, check_files, check_with};

    const CONFIG: &str = r#"{"type": "raise-annotation-check"}"#;

    fn run(source: &str) -> Vec<String> {
        check(CONFIG, source)
    }

    #[test]
    fn undeclared_raises_are_reported() {
        let found = run("def parse(v):\n    raise ValueError(v)\n");
        assert_eq!(
            found,
            vec!["a.py:2: parse raises ValueError not declared in Annotated return"]
        );
    }

    #[test]
    fn declared_raises_are_allowed() {
        assert!(
            run("def parse(v) -> Annotated[str, ValueError]:\n    raise ValueError(v)\n")
                .is_empty()
        );
        assert!(
            run("def parse(v) -> Annotated[str, Exception]:\n    raise ValueError(v)\n").is_empty()
        );
        assert!(
            run("def parse(v) -> Annotated[str, LookupError]:\n    raise KeyError\n").is_empty()
        );
        assert!(
            !run("def parse(v) -> Annotated[str, KeyError]:\n    raise LookupError\n").is_empty()
        );
    }

    #[test]
    fn raises_of_non_names_are_ignored() {
        assert!(run("def f():\n    raise errors[0]\n    raise make()()\n").is_empty());
    }

    #[test]
    fn calls_in_raises_are_resolved_to_the_class_name() {
        let found = run("def f():\n    raise make_error()\n");
        assert_eq!(
            found,
            vec!["a.py:2: f raises make_error not declared in Annotated return"]
        );
    }

    #[test]
    fn attribute_raises_use_the_last_segment() {
        let found = run("def f():\n    raise errors.MyError('x')\n");
        assert_eq!(
            found,
            vec!["a.py:2: f raises MyError not declared in Annotated return"]
        );
    }

    #[test]
    fn bare_raise_uses_the_enclosing_handler() {
        let found = run(
            "def f():\n    try:\n        pass\n    except (ValueError, TypeError):\n        raise\n",
        );
        assert_eq!(
            found,
            vec![
                "a.py:5: f raises TypeError not declared in Annotated return",
                "a.py:5: f raises ValueError not declared in Annotated return",
            ]
        );
    }

    #[test]
    fn bare_raise_without_a_resolvable_handler_is_reported() {
        for source in [
            "def f():\n    try:\n        pass\n    except:\n        raise\n",
            "def f():\n    raise\n",
        ] {
            let found = run(source);
            assert_eq!(found.len(), 1, "{source}");
            assert!(found[0].contains("bare 'except:'"));
            assert!(!found[0].contains("<unresolved>"));
        }
    }

    #[test]
    fn handler_aliases_do_not_hide_the_exception() {
        let found = run(
            "def f():\n    try:\n        pass\n    except ValueError as error:\n        raise\n",
        );
        assert_eq!(
            found,
            vec!["a.py:5: f raises ValueError not declared in Annotated return"]
        );
    }

    #[test]
    fn bare_raise_in_a_nested_handler_uses_the_innermost_one() {
        let found = run(
            "def f():\n    try:\n        pass\n    except KeyError:\n        try:\n            pass\n        except OSError:\n            raise\n        raise\n",
        );
        assert_eq!(
            found,
            vec![
                "a.py:8: f raises OSError not declared in Annotated return",
                "a.py:9: f raises KeyError not declared in Annotated return",
            ]
        );
    }

    #[test]
    fn nested_scopes_are_not_attributed_to_the_outer_function() {
        let source = "def outer() -> Annotated[int, KeyError]:\n    def inner():\n        raise ValueError\n    f = lambda: risky()\n    return 1\n";
        assert_eq!(
            run(source),
            vec!["a.py:3: inner raises ValueError not declared in Annotated return"]
        );
    }

    #[test]
    fn nested_class_bodies_belong_to_the_function() {
        let found = run("def f():\n    class A:\n        raise ValueError\n");
        assert_eq!(found.len(), 1);
    }

    #[test]
    fn methods_are_checked_and_resolved_by_name() {
        let source = "class A:\n    def risky(self) -> Annotated[int, ValueError]:\n        raise ValueError\ndef caller():\n    risky()\n";
        assert_eq!(
            run(source),
            vec!["a.py:5: call to risky() may raise ValueError unhandled in caller"]
        );
    }

    #[test]
    fn unhandled_calls_are_reported_sorted() {
        let source = "def risky() -> Annotated[int, ValueError, KeyError]:\n    ...\ndef caller():\n    return risky()\n";
        assert_eq!(
            run(source),
            vec!["a.py:4: call to risky() may raise KeyError, ValueError unhandled in caller"]
        );
    }

    #[test]
    fn handlers_declarations_and_broad_handlers_cover_calls() {
        let header = "def risky() -> Annotated[int, ValueError]:\n    ...\n";
        for caller in [
            "def caller():\n    try:\n        risky()\n    except ValueError:\n        pass\n",
            "def caller():\n    try:\n        risky()\n    except Exception:\n        pass\n",
            "def caller():\n    try:\n        risky()\n    except (OSError, ValueError):\n        pass\n",
            "def caller() -> Annotated[int, ValueError]:\n    risky()\n",
            "def caller() -> Annotated[int, Exception]:\n    risky()\n",
            "def caller():\n    try:\n        try:\n            pass\n        finally:\n            pass\n        risky()\n    except ValueError:\n        pass\n",
        ] {
            assert!(run(&format!("{header}{caller}")).is_empty(), "{caller}");
        }
    }

    #[test]
    fn handlers_of_other_types_do_not_cover_calls() {
        let source = "def risky() -> Annotated[int, ValueError]:\n    ...\ndef caller():\n    try:\n        risky()\n    except KeyError:\n        pass\n";
        assert_eq!(run(source).len(), 1);
    }

    #[test]
    fn only_the_try_body_is_protected() {
        let header = "def risky() -> Annotated[int, ValueError]:\n    ...\ndef caller():\n    try:\n        pass\n";
        for (clauses, line) in [
            ("    except ValueError:\n        risky()\n", 7),
            (
                "    except ValueError:\n        pass\n    else:\n        risky()\n",
                9,
            ),
            (
                "    except ValueError:\n        pass\n    finally:\n        risky()\n",
                9,
            ),
        ] {
            let found = run(&format!("{header}{clauses}"));
            assert_eq!(
                found,
                vec![format!(
                    "a.py:{line}: call to risky() may raise ValueError unhandled in caller"
                )]
            );
        }
    }

    #[test]
    fn nested_try_bodies_accumulate_protection() {
        let source = "def risky() -> Annotated[int, ValueError, KeyError]:\n    ...\ndef caller():\n    try:\n        try:\n            risky()\n        except ValueError:\n            pass\n    except KeyError:\n        pass\n";
        assert!(run(source).is_empty());
    }

    #[test]
    fn method_calls_are_not_direct_calls() {
        assert!(run("def risky() -> Annotated[int, ValueError]:\n    ...\ndef caller(o):\n    o.risky()\n    value.strip()\n").is_empty());
    }

    #[test]
    fn calls_inside_nested_scopes_are_skipped() {
        let source = "def risky() -> Annotated[int, ValueError]:\n    ...\ndef caller():\n    def inner():\n        pass\n    f = lambda: risky()\n";
        assert!(run(source).is_empty());
    }

    #[test]
    fn calls_nested_in_arguments_are_found() {
        let source = "def risky() -> Annotated[int, ValueError]:\n    ...\ndef caller():\n    print(risky())\n";
        assert_eq!(run(source).len(), 1);
    }

    #[test]
    fn functions_without_declarations_do_not_flag_callers() {
        assert!(
            run("def safe() -> int:\n    ...\ndef caller():\n    safe()\n    unknown()\n")
                .is_empty()
        );
    }

    #[test]
    fn ignore_comments_and_excluded_lines_suppress_findings() {
        assert!(run("def f():\n    raise ValueError  # ignore\n").is_empty());
        let source =
            "def risky() -> Annotated[int, ValueError]:\n    ...\ndef caller():\n    risky()\n";
        let excluded = check_with(
            r#"{"type": "raise-annotation-check", "excluded_lines": ["a.py:4"]}"#,
            source,
        )
        .unwrap();
        assert!(excluded.is_empty());
        assert_eq!(run(&format!("{source}    risky()  # ignore\n")).len(), 1);
    }

    #[test]
    fn imported_functions_are_resolved_from_disk() {
        let directory = TempDir::new().unwrap();
        fs::write(
            directory.path().join("risky.py"),
            "def risky_call() -> Annotated[int, ValueError]:\n    raise ValueError\n",
        )
        .unwrap();
        let caller = directory.path().join("caller.py");
        let caller = caller.to_str().unwrap();
        let found = check_files(
            CONFIG,
            &[(
                caller,
                "from .risky import risky_call\ndef run():\n    risky_call()\n",
            )],
        );
        assert_eq!(found.len(), 1);
        assert!(
            found[0].ends_with(
                "caller.py:3: call to risky_call() may raise ValueError unhandled in run"
            )
        );
    }

    #[test]
    fn imports_resolve_through_source_roots_and_packages() {
        let directory = TempDir::new().unwrap();
        fs::create_dir_all(directory.path().join("pkg")).unwrap();
        fs::write(
            directory.path().join("pkg/__init__.py"),
            "from .impl import risky\n",
        )
        .unwrap();
        fs::write(
            directory.path().join("pkg/impl.py"),
            "def risky() -> Annotated[int, KeyError]:\n    ...\n",
        )
        .unwrap();
        let config = json!({"type": "raise-annotation-check", "source_roots": [directory.path()]})
            .to_string();
        let found = check_files(
            &config,
            &[(
                "caller.py",
                "from pkg import risky\nimport pkg\ndef run():\n    risky()\n    pkg.risky()\n",
            )],
        );
        assert_eq!(
            found,
            vec!["caller.py:4: call to risky() may raise KeyError unhandled in run"]
        );
    }

    #[test]
    fn import_cycles_report_nothing() {
        let directory = TempDir::new().unwrap();
        fs::write(directory.path().join("a.py"), "from .b import foo\n").unwrap();
        fs::write(directory.path().join("b.py"), "from .a import foo\n").unwrap();
        let a = directory.path().join("a.py");
        let found = check_files(
            CONFIG,
            &[(
                a.to_str().unwrap(),
                "from .b import foo\ndef run():\n    foo()\n",
            )],
        );
        assert!(found.is_empty());
    }

    #[test]
    fn unknown_options_are_rejected() {
        assert!(
            check_with(
                r#"{"type": "raise-annotation-check", "bogus": 1}"#,
                "x = 1\n"
            )
            .is_err()
        );
    }
}
