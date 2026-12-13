use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use ruff_python_ast::visitor::source_order::{SourceOrderVisitor, walk_stmt};
use ruff_python_ast::{Expr, Stmt, StmtAnnAssign, StmtImportFrom};
use ruff_text_size::Ranged;

use crate::fixing::base_name;
use crate::fixing::fix::layout::{indent_at, reindented};
use crate::fixing::fixers::parenthesized;
use crate::fixing::source::{SourceFile, normalize};

const PYDANTIC_BASES: [&str; 3] = ["BaseModel", "BaseSettings", "RootModel"];

#[derive(Clone)]
pub struct Field {
    pub name: String,
    pub annotation: String,
    pub has_default: bool,
}

pub type ClassKey = (PathBuf, String);
pub type Registry = BTreeMap<ClassKey, Vec<Field>>;

#[derive(Default)]
struct Module {
    pydantic_imports: BTreeSet<String>,
    imports: BTreeMap<String, Option<PathBuf>>,
    bases: BTreeMap<String, Vec<String>>,
    fields: BTreeMap<String, Vec<Field>>,
}

struct Collector<'a> {
    file: &'a SourceFile,
    classes: Vec<String>,
    module: Module,
}

fn has_default(value: Option<&Expr>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let Expr::Call(call) = value else {
        return true;
    };
    if !matches!(call.func.as_ref(), Expr::Name(name) if name.id.as_str() == "Field") {
        return true;
    }
    !call.arguments.args.is_empty()
        || call.arguments.keywords.iter().any(|keyword| {
            keyword
                .arg
                .as_ref()
                .is_none_or(|name| matches!(name.as_str(), "default" | "default_factory"))
        })
}

fn is_class_var(annotation: &Expr) -> bool {
    let name = match annotation {
        Expr::Subscript(subscript) => &subscript.value,
        other => return matches!(other, Expr::Name(name) if name.id.as_str() == "ClassVar"),
    };
    matches!(name.as_ref(), Expr::Name(name) if name.id.as_str() == "ClassVar")
}

fn is_field_call(expression: &Expr) -> bool {
    matches!(expression, Expr::Call(call)
        if matches!(call.func.as_ref(), Expr::Name(name) if name.id.as_str() == "Field"))
}

fn resolve_import(file: &Path, import: &StmtImportFrom) -> Option<PathBuf> {
    let parts: Vec<&str> = import
        .module
        .as_ref()
        .map(|module| module.as_str().split('.').collect())
        .unwrap_or_default();
    let mut base = file.parent()?.to_path_buf();
    for _ in 1..import.level {
        base = base.parent().map(Path::to_path_buf).unwrap_or(base);
    }
    let candidate = if import.module.is_none() {
        base.join("__init__.py")
    } else if import.level == 0 {
        let direct = parts.iter().collect::<PathBuf>().with_extension("py");
        if direct.exists() {
            direct
        } else {
            base.join(parts.iter().collect::<PathBuf>())
                .with_extension("py")
        }
    } else {
        base.join(parts.iter().collect::<PathBuf>())
            .with_extension("py")
    };
    candidate.exists().then(|| normalize(&candidate))
}

impl Collector<'_> {
    fn import(&mut self, import: &StmtImportFrom) {
        if import.names.iter().any(|alias| alias.name.as_str() == "*") {
            return;
        }
        let pydantic = import.level == 0
            && import
                .module
                .as_ref()
                .is_some_and(|module| module.split('.').next() == Some("pydantic"));
        let resolved = resolve_import(&self.file.path, import);
        for alias in &import.names {
            let local = alias.asname.as_ref().unwrap_or(&alias.name).to_string();
            if pydantic {
                self.module.pydantic_imports.insert(local.clone());
            }
            self.module.imports.insert(local, resolved.clone());
        }
    }

    fn field(&mut self, statement: &Stmt, assign: &StmtAnnAssign) {
        let Some(class) = self.classes.last() else {
            return;
        };
        let Expr::Name(target) = assign.target.as_ref() else {
            return;
        };
        if target.id.starts_with('_') || is_class_var(&assign.annotation) {
            return;
        }
        let annotation = assign.annotation.as_ref();
        let mut range = parenthesized(self.file, annotation, statement);
        let mut default = has_default(assign.value.as_deref());
        if let Expr::Subscript(subscript) = annotation
            && matches!(subscript.value.as_ref(), Expr::Name(name) if name.id.as_str() == "Annotated")
            && let Expr::Tuple(elements) = subscript.slice.as_ref()
            && let [inner, second, ..] = elements.elts.as_slice()
        {
            if !matches!(inner, Expr::Slice(_)) {
                range = parenthesized(self.file, inner, elements);
            }
            if is_field_call(second) {
                default = has_default(Some(second));
            }
        }
        let indent = indent_at(&self.file.content, statement.start());
        self.module
            .fields
            .entry(class.clone())
            .or_default()
            .push(Field {
                name: target.id.to_string(),
                annotation: reindented(self.file, range, indent, ""),
                has_default: default,
            });
    }
}

impl<'a> SourceOrderVisitor<'a> for Collector<'_> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::ImportFrom(import) => self.import(import),
            Stmt::AnnAssign(assign) => self.field(statement, assign),
            Stmt::ClassDef(class) => {
                let name = class.name.to_string();
                let bases = class
                    .arguments
                    .iter()
                    .flat_map(|arguments| &arguments.args)
                    .filter_map(base_name)
                    .map(ToOwned::to_owned)
                    .collect();
                self.module.bases.insert(name.clone(), bases);
                self.module.fields.insert(name.clone(), Vec::new());
                self.classes.push(name);
                walk_stmt(self, statement);
                self.classes.pop();
            }
            _ => walk_stmt(self, statement),
        }
    }
}

fn collect(path: &Path) -> Result<Module> {
    let content =
        fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let file = SourceFile::parse(path.to_path_buf(), content).map_err(anyhow::Error::msg)?;
    let mut collector = Collector {
        file: &file,
        classes: Vec::new(),
        module: Module::default(),
    };
    for statement in file.body() {
        collector.visit_stmt(statement);
    }
    Ok(collector.module)
}

fn stub_of(file: &Path, output: &Path) -> PathBuf {
    if file.extension().is_some_and(|extension| extension == "py") {
        output.join(file.with_extension("pyi"))
    } else {
        file.to_path_buf()
    }
}

struct Resolution<'a> {
    modules: &'a BTreeMap<PathBuf, Module>,
    output: &'a Path,
    models: BTreeSet<ClassKey>,
    registry: Registry,
}

impl Resolution<'_> {
    fn parent(&self, file: &Path, base: &str) -> Option<ClassKey> {
        let local = (file.to_path_buf(), base.to_owned());
        if self.models.contains(&local) {
            return Some(local);
        }
        let source = self.modules.get(file)?.imports.get(base)?.as_ref()?;
        let imported = (stub_of(source, self.output), base.to_owned());
        self.models.contains(&imported).then_some(imported)
    }

    fn find_models(&mut self) {
        for (file, module) in self.modules {
            for (class, bases) in &module.bases {
                if bases.iter().any(|base| {
                    module.pydantic_imports.contains(base)
                        || PYDANTIC_BASES.contains(&base.as_str())
                }) {
                    self.models.insert((file.clone(), class.clone()));
                }
            }
        }
        loop {
            let found: Vec<ClassKey> = self
                .modules
                .iter()
                .flat_map(|(file, module)| module.bases.iter().map(move |entry| (file, entry)))
                .filter(|(file, (class, bases))| {
                    !self.models.contains(&((*file).clone(), (*class).clone()))
                        && bases.iter().any(|base| self.parent(file, base).is_some())
                })
                .map(|(file, (class, _))| (file.clone(), class.clone()))
                .collect();
            if found.is_empty() {
                return;
            }
            self.models.extend(found);
        }
    }

    fn fields(&mut self, key: &ClassKey, seen: &mut BTreeSet<ClassKey>) -> Vec<Field> {
        if let Some(known) = self.registry.get(key) {
            return known.clone();
        }
        if !seen.insert(key.clone()) {
            return Vec::new();
        }
        let Some(module) = self.modules.get(&key.0) else {
            return Vec::new();
        };
        let mut fields = Vec::new();
        for base in module.bases.get(&key.1).into_iter().flatten() {
            if let Some(parent) = self.parent(&key.0, base) {
                fields.extend(self.fields(&parent, seen));
            }
        }
        fields.extend(module.fields.get(&key.1).into_iter().flatten().cloned());
        self.registry.insert(key.clone(), fields.clone());
        seen.remove(key);
        fields
    }
}

pub fn build(files: &[PathBuf], output: &Path) -> Result<Registry> {
    let mut modules = BTreeMap::new();
    let mut queue: VecDeque<PathBuf> = files.iter().cloned().collect();
    let mut seen = BTreeSet::new();
    while let Some(file) = queue.pop_front() {
        if !file.exists() || !seen.insert(file.clone()) {
            continue;
        }
        let module = collect(&file)?;
        queue.extend(module.imports.values().flatten().cloned());
        modules.insert(stub_of(&file, output), module);
    }
    let mut resolution = Resolution {
        modules: &modules,
        output,
        models: BTreeSet::new(),
        registry: BTreeMap::new(),
    };
    resolution.find_models();
    for key in resolution.models.clone() {
        resolution.fields(&key, &mut BTreeSet::new());
    }
    Ok(resolution.registry)
}
