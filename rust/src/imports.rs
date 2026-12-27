use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use anyhow::{Context, Result};
use tree_sitter::Node;

use crate::exceptions::annotated_exceptions;
use crate::source::SourceFile;
use crate::syntax::{children_by_field, dotted_name, named_children};

const PYTHON_PATH: &str = "PYTHONPATH";
const MODULE_SUFFIX: &str = "py";
pub const PACKAGE_FILE: &str = "__init__.py";
const DEFAULT_SOURCE_ROOT: &str = ".";

pub fn default_source_roots() -> Vec<PathBuf> {
    vec![PathBuf::from(DEFAULT_SOURCE_ROOT)]
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleSpec {
    dots: usize,
    parts: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    pub name: String,
    pub module: ModuleSpec,
}

enum Import {
    From {
        local: String,
        original: String,
        module: ModuleSpec,
    },
    Module {
        parts: Vec<String>,
        alias: Option<String>,
    },
}

impl Import {
    fn bind(&self, path: &[&str]) -> Option<Binding> {
        match self {
            Import::From {
                local,
                original,
                module,
            } => (path == [local.as_str()]).then(|| Binding {
                name: original.clone(),
                module: module.clone(),
            }),
            Import::Module { parts, alias } => {
                let (first, rest) = path.split_first()?;
                let (name, modules) = rest.split_last()?;
                let prefix = match alias {
                    Some(alias) if alias == first => parts.clone(),
                    None if parts[0] == *first => vec![(*first).to_string()],
                    _ => return None,
                };
                Some(Binding {
                    name: (*name).to_string(),
                    module: ModuleSpec {
                        dots: 0,
                        parts: prefix
                            .into_iter()
                            .chain(modules.iter().map(ToString::to_string))
                            .collect(),
                    },
                })
            }
        }
    }
}

pub struct ModuleSummary {
    pub path: PathBuf,
    classes: HashMap<String, Vec<String>>,
    functions: HashMap<String, BTreeSet<String>>,
    imports: Vec<Import>,
}

impl ModuleSummary {
    pub fn from_source(file: &SourceFile) -> Self {
        let mut summary = Self {
            path: file.path.clone(),
            classes: HashMap::new(),
            functions: HashMap::new(),
            imports: Vec::new(),
        };
        for statement in named_children(file.root()) {
            summary.add_statement(file, statement);
        }
        summary
    }

    fn add_statement(&mut self, file: &SourceFile, statement: Node<'_>) {
        match statement.kind() {
            "import_statement" => self.imports.extend(module_imports(file, statement)),
            "import_from_statement" => self.imports.extend(from_imports(file, statement)),
            "class_definition" => {
                if let Some(name) = statement.child_by_field_name("name") {
                    self.classes
                        .insert(file.text(name).to_string(), base_classes(file, statement));
                }
            }
            "function_definition" => {
                if let Some(name) = statement.child_by_field_name("name") {
                    self.functions
                        .entry(file.text(name).to_string())
                        .or_insert_with(|| annotated_exceptions(file, statement));
                }
            }
            "decorated_definition" => {
                if let Some(definition) = statement.child_by_field_name("definition") {
                    self.add_statement(file, definition);
                }
            }
            _ => {}
        }
    }

    pub fn bindings(&self, name: &str) -> Vec<Binding> {
        let path: Vec<&str> = name.split('.').collect();
        self.imports
            .iter()
            .filter_map(|import| import.bind(&path))
            .collect()
    }
}

fn base_classes(file: &SourceFile, class: Node<'_>) -> Vec<String> {
    let Some(superclasses) = class.child_by_field_name("superclasses") else {
        return Vec::new();
    };
    named_children(superclasses)
        .into_iter()
        .filter(|base| matches!(base.kind(), "identifier" | "attribute"))
        .filter_map(|base| dotted_name(file, base))
        .collect()
}

fn parts_of(file: &SourceFile, node: Node<'_>) -> Vec<String> {
    file.text(node)
        .split('.')
        .map(|part| part.trim().to_string())
        .collect()
}

fn relative_module(file: &SourceFile, node: Node<'_>) -> ModuleSpec {
    match node.kind() {
        "relative_import" => {
            let named = named_children(node);
            let dots = named
                .iter()
                .find(|child| child.kind() == "import_prefix")
                .map_or(0, |prefix| file.text(*prefix).matches('.').count());
            let parts = named
                .iter()
                .find(|child| child.kind() == "dotted_name")
                .map(|module| parts_of(file, *module))
                .unwrap_or_default();
            ModuleSpec { dots, parts }
        }
        _ => ModuleSpec {
            dots: 0,
            parts: parts_of(file, node),
        },
    }
}

fn imported_name(name: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    match name.kind() {
        "aliased_import" => Some((
            name.child_by_field_name("name")?,
            Some(name.child_by_field_name("alias")?),
        )),
        _ => Some((name, None)),
    }
}

fn from_imports(file: &SourceFile, statement: Node<'_>) -> Vec<Import> {
    let Some(module) = statement.child_by_field_name("module_name") else {
        return Vec::new();
    };
    let module = relative_module(file, module);
    children_by_field(statement, "name")
        .into_iter()
        .filter_map(imported_name)
        .map(|(original, alias)| {
            let original = file.text(original).to_string();
            Import::From {
                local: alias.map_or_else(|| original.clone(), |alias| file.text(alias).to_string()),
                original,
                module: module.clone(),
            }
        })
        .collect()
}

fn module_imports(file: &SourceFile, statement: Node<'_>) -> Vec<Import> {
    children_by_field(statement, "name")
        .into_iter()
        .filter_map(imported_name)
        .map(|(module, alias)| Import::Module {
            parts: parts_of(file, module),
            alias: alias.map(|alias| file.text(alias).to_string()),
        })
        .collect()
}

pub fn is_target(name: &str, targets: &[&str]) -> bool {
    let last = name.rsplit('.').next().unwrap_or(name);
    targets.contains(&last)
}

type Visited = HashSet<(PathBuf, String)>;

pub struct ImportResolver {
    search_roots: Vec<PathBuf>,
    modules: RefCell<HashMap<PathBuf, Rc<ModuleSummary>>>,
}

impl ImportResolver {
    pub fn new(source_roots: &[PathBuf], extra_sys_path: &[PathBuf]) -> Self {
        let python_path: Vec<PathBuf> = env::var_os(PYTHON_PATH)
            .map(|value| env::split_paths(&value).collect())
            .unwrap_or_default();
        Self {
            search_roots: source_roots
                .iter()
                .chain(extra_sys_path)
                .cloned()
                .chain(python_path)
                .collect(),
            modules: RefCell::new(HashMap::new()),
        }
    }

    pub fn is_subclass(
        &self,
        name: &str,
        module: &ModuleSummary,
        targets: &[&str],
    ) -> Result<bool> {
        self.subclass_of(name, module, targets, &mut Visited::new())
    }

    pub fn declared_exceptions(
        &self,
        name: &str,
        module: &ModuleSummary,
    ) -> Result<Option<BTreeSet<String>>> {
        self.declared(name, module, &mut Visited::new())
    }

    fn subclass_of(
        &self,
        name: &str,
        module: &ModuleSummary,
        targets: &[&str],
        visited: &mut Visited,
    ) -> Result<bool> {
        if is_target(name, targets) {
            return Ok(true);
        }
        if !visited.insert((module.path.clone(), name.to_string())) {
            return Ok(false);
        }
        if let Some(bases) = module.classes.get(name) {
            for base in bases {
                if self.subclass_of(base, module, targets, visited)? {
                    return Ok(true);
                }
            }
            return Ok(false);
        }
        for binding in module.bindings(name) {
            if is_target(&binding.name, targets) {
                return Ok(true);
            }
            let Some(target) = self.load(&binding.module, &module.path)? else {
                continue;
            };
            if self.subclass_of(&binding.name, &target, targets, visited)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn declared(
        &self,
        name: &str,
        module: &ModuleSummary,
        visited: &mut Visited,
    ) -> Result<Option<BTreeSet<String>>> {
        if let Some(declared) = module.functions.get(name) {
            return Ok(Some(declared.clone()));
        }
        if !visited.insert((module.path.clone(), name.to_string())) {
            return Ok(None);
        }
        for binding in module.bindings(name) {
            let Some(target) = self.load(&binding.module, &module.path)? else {
                continue;
            };
            if let Some(declared) = self.declared(&binding.name, &target, visited)? {
                return Ok(Some(declared));
            }
        }
        Ok(None)
    }

    fn load(&self, module: &ModuleSpec, importer: &Path) -> Result<Option<Rc<ModuleSummary>>> {
        let Some(path) = self.module_file(module, importer) else {
            return Ok(None);
        };
        if let Some(summary) = self.modules.borrow().get(&path) {
            return Ok(Some(Rc::clone(summary)));
        }
        let content =
            fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let summary = Rc::new(ModuleSummary::from_source(&SourceFile::parse(
            path.clone(),
            content,
        )?));
        self.modules.borrow_mut().insert(path, Rc::clone(&summary));
        Ok(Some(summary))
    }

    fn module_file(&self, module: &ModuleSpec, importer: &Path) -> Option<PathBuf> {
        if module.dots == 0 {
            return self
                .search_roots
                .iter()
                .find_map(|root| module_parts_to_file(root, &module.parts));
        }
        let mut base = parent_of(importer);
        for _ in 1..module.dots {
            base = parent_of(&base);
        }
        module_parts_to_file(&base, &module.parts)
    }
}

fn parent_of(path: &Path) -> PathBuf {
    path.parent().unwrap_or(path).to_path_buf()
}

fn module_parts_to_file(base: &Path, parts: &[String]) -> Option<PathBuf> {
    if parts.is_empty() {
        let package = base.join(PACKAGE_FILE);
        return package.is_file().then_some(package);
    }
    let target = parts
        .iter()
        .fold(base.to_path_buf(), |path, part| path.join(part));
    let module = target.with_extension(MODULE_SUFFIX);
    if module.is_file() {
        return Some(module);
    }
    let package = target.join(PACKAGE_FILE);
    package.is_file().then_some(package)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    fn summary(path: &str, source: &str) -> ModuleSummary {
        ModuleSummary::from_source(
            &SourceFile::parse(PathBuf::from(path), source.to_string()).unwrap(),
        )
    }

    fn project(files: &[(&str, &str)]) -> TempDir {
        let directory = TempDir::new().unwrap();
        for (name, content) in files {
            let path = directory.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        directory
    }

    fn resolver(directory: &TempDir) -> ImportResolver {
        ImportResolver::new(&[directory.path().to_path_buf()], &[])
    }

    fn is_model(resolver: &ImportResolver, directory: &TempDir, name: &str, source: &str) -> bool {
        let module = summary(directory.path().join("main.py").to_str().unwrap(), source);
        resolver.is_subclass(name, &module, &["BaseModel"]).unwrap()
    }

    #[test]
    fn from_imports_bind_original_names_and_aliases() {
        let module = summary(
            "a.py",
            "from .x import a, b as c\nfrom .. import d\nfrom y.z import e\n",
        );
        assert_eq!(
            module.bindings("c"),
            vec![Binding {
                name: "b".into(),
                module: ModuleSpec {
                    dots: 1,
                    parts: vec!["x".into()]
                }
            }]
        );
        assert_eq!(
            module.bindings("d")[0].module,
            ModuleSpec {
                dots: 2,
                parts: vec![]
            }
        );
        assert_eq!(
            module.bindings("e")[0].module,
            ModuleSpec {
                dots: 0,
                parts: vec!["y".into(), "z".into()]
            }
        );
        assert!(module.bindings("b").is_empty());
        assert!(module.bindings("a.b").is_empty());
    }

    #[test]
    fn module_imports_bind_attribute_access() {
        let module = summary("a.py", "import pkg.sub\nimport other as o\nimport plain\n");
        assert_eq!(
            module.bindings("pkg.sub.Thing")[0],
            Binding {
                name: "Thing".into(),
                module: ModuleSpec {
                    dots: 0,
                    parts: vec!["pkg".into(), "sub".into()]
                }
            }
        );
        assert_eq!(module.bindings("o.Thing")[0].module.parts, vec!["other"]);
        assert_eq!(
            module.bindings("plain.Thing")[0].module.parts,
            vec!["plain"]
        );
        assert!(module.bindings("plain").is_empty());
        assert!(module.bindings("other.Thing").is_empty());
    }

    #[test]
    fn star_imports_bind_nothing() {
        assert!(
            summary("a.py", "from x import *\n")
                .bindings("y")
                .is_empty()
        );
    }

    #[test]
    fn targets_match_on_the_last_segment() {
        assert!(is_target("BaseModel", &["BaseModel"]));
        assert!(is_target("pydantic.BaseModel", &["BaseModel"]));
        assert!(!is_target("Model", &["BaseModel"]));
    }

    #[test]
    fn local_hierarchies_are_followed() {
        let directory = project(&[]);
        let resolver = resolver(&directory);
        let source =
            "class A(BaseModel): ...\nclass B(A): ...\nclass C: ...\n@dec\nclass D(B): ...\n";
        assert!(is_model(&resolver, &directory, "B", source));
        assert!(is_model(&resolver, &directory, "D", source));
        assert!(!is_model(&resolver, &directory, "C", source));
        assert!(!is_model(&resolver, &directory, "Unknown", source));
    }

    #[test]
    fn cyclic_local_hierarchies_terminate() {
        let directory = project(&[]);
        let resolver = resolver(&directory);
        assert!(!is_model(
            &resolver,
            &directory,
            "A",
            "class A(B): ...\nclass B(A): ...\n"
        ));
    }

    #[test]
    fn imported_classes_are_resolved_through_files() {
        let directory = project(&[
            (
                "models.py",
                "from pydantic import BaseModel\nclass Model(BaseModel): ...\nclass Plain: ...\n",
            ),
            ("pkg/__init__.py", "from .inner import Deep\n"),
            (
                "pkg/inner.py",
                "from models import Model\nclass Deep(Model): ...\n",
            ),
        ]);
        let resolver = resolver(&directory);
        let source = "from models import Model, Plain\nimport models\nfrom pkg import Deep\nclass Local(Model): ...\nclass ViaAttribute(models.Model): ...\n";
        assert!(is_model(&resolver, &directory, "Model", source));
        assert!(!is_model(&resolver, &directory, "Plain", source));
        assert!(is_model(&resolver, &directory, "models.Model", source));
        assert!(!is_model(&resolver, &directory, "models.Plain", source));
        assert!(is_model(&resolver, &directory, "Deep", source));
        assert!(is_model(&resolver, &directory, "Local", source));
        assert!(is_model(&resolver, &directory, "ViaAttribute", source));
    }

    #[test]
    fn relative_imports_use_the_importing_file() {
        let directory = project(&[
            ("pkg/base.py", "class Base(BaseModel): ...\n"),
            (
                "pkg/child.py",
                "from .base import Base\nclass Child(Base): ...\n",
            ),
        ]);
        let resolver = resolver(&directory);
        let module = summary(
            directory.path().join("pkg/main.py").to_str().unwrap(),
            "from .child import Child\n",
        );
        assert!(
            resolver
                .is_subclass("Child", &module, &["BaseModel"])
                .unwrap()
        );
    }

    #[test]
    fn aliased_target_imports_need_no_file() {
        let directory = project(&[]);
        let resolver = resolver(&directory);
        assert!(is_model(
            &resolver,
            &directory,
            "Alias",
            "from pydantic import BaseModel as Alias\n"
        ));
    }

    #[test]
    fn import_cycles_terminate() {
        let directory = project(&[
            ("a.py", "from .b import Thing\n"),
            ("b.py", "from .a import Thing\n"),
        ]);
        let resolver = resolver(&directory);
        let module = summary(
            directory.path().join("main.py").to_str().unwrap(),
            "from a import Thing\n",
        );
        assert!(
            !resolver
                .is_subclass("Thing", &module, &["BaseModel"])
                .unwrap()
        );
        assert!(
            resolver
                .declared_exceptions("Thing", &module)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn declared_exceptions_follow_reexports() {
        let directory = project(&[
            (
                "risky.py",
                "def risky() -> Annotated[int, ValueError]: ...\ndef safe() -> int: ...\n",
            ),
            ("facade.py", "from risky import risky as renamed, safe\n"),
        ]);
        let resolver = resolver(&directory);
        let module = summary(
            directory.path().join("main.py").to_str().unwrap(),
            "from facade import renamed, safe\n",
        );
        let declared = resolver
            .declared_exceptions("renamed", &module)
            .unwrap()
            .unwrap();
        assert_eq!(declared.into_iter().collect::<Vec<_>>(), vec!["ValueError"]);
        assert!(
            resolver
                .declared_exceptions("safe", &module)
                .unwrap()
                .unwrap()
                .is_empty()
        );
        assert!(
            resolver
                .declared_exceptions("missing", &module)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn unresolvable_modules_are_skipped() {
        let directory = project(&[]);
        let resolver = resolver(&directory);
        assert!(!is_model(
            &resolver,
            &directory,
            "Thing",
            "from nowhere import Thing\n"
        ));
    }

    #[test]
    fn syntax_errors_in_imported_modules_surface() {
        let directory = project(&[("broken.py", "def f(:\n")]);
        let resolver = resolver(&directory);
        let module = summary(
            directory.path().join("main.py").to_str().unwrap(),
            "from broken import Thing\n",
        );
        assert!(
            resolver
                .is_subclass("Thing", &module, &["BaseModel"])
                .is_err()
        );
    }

    #[test]
    fn extra_search_paths_are_consulted() {
        let sources = project(&[]);
        let packages = project(&[("lib.py", "class Thing(BaseModel): ...\n")]);
        let resolver = ImportResolver::new(
            &[sources.path().to_path_buf()],
            &[packages.path().to_path_buf()],
        );
        let module = summary(
            sources.path().join("main.py").to_str().unwrap(),
            "from lib import Thing\n",
        );
        assert!(
            resolver
                .is_subclass("Thing", &module, &["BaseModel"])
                .unwrap()
        );
    }
}
