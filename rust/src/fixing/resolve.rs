use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;

use anyhow::{Context, Result};
use ruff_python_ast::{ModModule, Stmt, StmtImport, StmtImportFrom};
use ruff_python_parser::parse_module;

use crate::fixing::source::normalize;
use crate::fixing::stdlib::STDLIB_MODULES;

const PACKAGE_INIT: &str = "__init__.py";

pub fn default_source_roots() -> Vec<PathBuf> {
    vec![PathBuf::from(".")]
}

pub struct Imported {
    pub name: String,
    pub path: PathBuf,
    pub module: Rc<ModModule>,
}

pub struct Resolver<'a> {
    source_roots: &'a [PathBuf],
    extra_sys_path: &'a [PathBuf],
    cache: HashMap<PathBuf, Rc<ModModule>>,
}

fn path_file_entries(directory: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "pth"))
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|file| fs::read_to_string(file).ok())
        .flat_map(|content| {
            content
                .lines()
                .filter(|line| !line.starts_with('#') && !line.starts_with("import "))
                .map(|line| directory.join(line.trim_end()))
                .collect::<Vec<_>>()
        })
        .filter(|entry| entry.is_dir())
        .collect()
}

fn installed_packages() -> &'static [PathBuf] {
    static DIRECTORIES: OnceLock<Vec<PathBuf>> = OnceLock::new();
    DIRECTORIES.get_or_init(|| {
        let Ok(executable) = env::current_exe().and_then(|path| path.canonicalize()) else {
            return Vec::new();
        };
        let Some(environment) = executable.parent().and_then(Path::parent) else {
            return Vec::new();
        };
        let versions = fs::read_dir(environment.join("lib"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| entry.path());
        let sites: Vec<PathBuf> = versions
            .map(|version| version.join("site-packages"))
            .chain([environment.join("Lib").join("site-packages")])
            .filter(|directory| directory.is_dir())
            .collect();
        let linked: Vec<PathBuf> = sites
            .iter()
            .flat_map(|site| path_file_entries(site))
            .collect();
        sites.into_iter().chain(linked).collect()
    })
}

fn module_origin(name: &str) -> Option<PathBuf> {
    let configured: Vec<PathBuf> = env::var_os("PYTHONPATH")
        .filter(|value| !value.is_empty())
        .map(|value| env::split_paths(&value).collect())
        .unwrap_or_default();
    configured
        .iter()
        .chain(installed_packages())
        .find_map(|root| {
            let package = root.join(name).join(PACKAGE_INIT);
            let module = root.join(format!("{name}.py"));
            [package, module].into_iter().find(|file| file.is_file())
        })
}

pub fn is_external_module(name: &str) -> bool {
    if STDLIB_MODULES.contains(&name) {
        return true;
    }
    let Some(origin) = module_origin(name).and_then(|origin| origin.canonicalize().ok()) else {
        return true;
    };
    let Ok(current) = env::current_dir().and_then(|directory| directory.canonicalize()) else {
        return true;
    };
    let origin = origin.to_string_lossy();
    origin.contains("site-packages") || !origin.starts_with(current.to_string_lossy().as_ref())
}

fn module_file(base: &Path, parts: &[&str]) -> Option<PathBuf> {
    let target: PathBuf = std::iter::once(base)
        .chain(parts.iter().map(Path::new))
        .collect();
    let file = target.with_extension("py");
    if !parts.is_empty() && file.exists() {
        return Some(normalize(&file));
    }
    let init = target.join(PACKAGE_INIT);
    init.exists().then(|| normalize(&init))
}

impl<'a> Resolver<'a> {
    pub fn new(source_roots: &'a [PathBuf], extra_sys_path: &'a [PathBuf]) -> Self {
        Self {
            source_roots,
            extra_sys_path,
            cache: HashMap::new(),
        }
    }

    pub fn resolve(&mut self, name: &str, body: &[Stmt], path: &Path) -> Result<Option<Imported>> {
        for statement in body {
            let found = match statement {
                Stmt::ImportFrom(import) => self.resolve_from(import, name, path),
                Stmt::Import(import) => self.resolve_plain(import, name, path),
                _ => None,
            };
            if let Some((name, file)) = found {
                return Ok(Some(Imported {
                    name,
                    module: self.parse(&file)?,
                    path: file,
                }));
            }
        }
        Ok(None)
    }

    fn resolve_from(
        &self,
        import: &StmtImportFrom,
        name: &str,
        path: &Path,
    ) -> Option<(String, PathBuf)> {
        let alias = import.names.iter().find(|alias| {
            alias.name.as_str() != "*"
                && alias.asname.as_ref().unwrap_or(&alias.name).as_str() == name
        })?;
        let parts: Vec<&str> = import
            .module
            .as_ref()
            .map(|module| module.as_str().split('.').collect())
            .unwrap_or_default();
        let file = self.locate(&parts, import.level, path)?;
        Some((alias.name.to_string(), file))
    }

    fn resolve_plain(
        &self,
        import: &StmtImport,
        name: &str,
        path: &Path,
    ) -> Option<(String, PathBuf)> {
        let (first, rest) = name.split_once('.')?;
        let alias = import.names.iter().find(|alias| {
            let local = match &alias.asname {
                Some(asname) => asname.as_str(),
                None => alias.name.split('.').next().unwrap_or_default(),
            };
            local == first
        })?;
        let mut parts: Vec<&str> = alias.name.split('.').chain(rest.split('.')).collect();
        let target = parts.pop()?;
        Some((target.to_owned(), self.locate(&parts, 0, path)?))
    }

    fn locate(&self, parts: &[&str], level: u32, path: &Path) -> Option<PathBuf> {
        if level > 0 {
            let mut base = path.parent()?;
            for _ in 1..level {
                base = base.parent().unwrap_or(base);
            }
            return module_file(base, parts);
        }
        self.source_roots
            .iter()
            .chain(self.extra_sys_path)
            .chain(installed_packages())
            .find_map(|root| module_file(root, parts))
    }

    fn parse(&mut self, path: &Path) -> Result<Rc<ModModule>> {
        if let Some(module) = self.cache.get(path) {
            return Ok(Rc::clone(module));
        }
        let context = || format!("cannot parse imported module {}", path.display());
        let content = fs::read_to_string(path).with_context(context)?;
        let module = Rc::new(parse_module(&content).with_context(context)?.into_syntax());
        self.cache.insert(path.to_path_buf(), Rc::clone(&module));
        Ok(module)
    }
}
