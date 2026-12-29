use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::common::Common;
use crate::finding::{Finding, Violation};
pub use crate::source::SourceFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    PerFile,
    Repository,
}

pub trait Detector {
    fn scope(&self) -> Scope;

    fn run(&self, files: &[SourceFile], cwd: &Path) -> Result<Vec<Violation>>;
}

pub trait FileDetector {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>>;
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoOptions {}

struct PerFile<D> {
    common: Common,
    detector: D,
}

impl<D: FileDetector> Detector for PerFile<D> {
    fn scope(&self) -> Scope {
        Scope::PerFile
    }

    fn run(&self, files: &[SourceFile], _cwd: &Path) -> Result<Vec<Violation>> {
        let mut violations = Vec::new();
        for file in files.iter().filter(|file| self.common.accepts_file(file)) {
            for finding in self.detector.check(file)? {
                if !self.is_reported(file, &finding) {
                    continue;
                }
                violations.push(if finding.is_file_level() {
                    Violation::in_file(&file.path, finding.message)
                } else {
                    Violation::at_line(&file.path, finding.line, finding.message)
                });
            }
        }
        Ok(violations)
    }
}

impl<D> PerFile<D> {
    fn is_reported(&self, file: &SourceFile, finding: &Finding) -> bool {
        if finding.is_file_level() {
            return true;
        }
        let suppressed = finding.suppressible
            && self
                .common
                .is_suppressed(file, finding.suppress_from, finding.last_line);
        !suppressed && self.common.accepts_line(file, finding.line)
    }
}

pub fn options<O: DeserializeOwned>(name: &str, mut config: Map<String, Value>) -> Result<O> {
    config.remove("type");
    config.remove("outputs");
    serde_json::from_value(Value::Object(config))
        .with_context(|| format!("invalid configuration of {name}"))
}

pub fn per_file<O, D>(
    name: &str,
    mut config: Map<String, Value>,
    default_included_paths: &[&str],
    make: impl FnOnce(O) -> Result<D>,
) -> Result<Box<dyn Detector>>
where
    O: DeserializeOwned,
    D: FileDetector + 'static,
{
    let common = Common::extract(&mut config, default_included_paths)
        .with_context(|| format!("invalid configuration of {name}"))?;
    let detector = make(options(name, config)?)?;
    Ok(Box::new(PerFile { common, detector }))
}

type Builder = fn(Map<String, Value>) -> Result<Box<dyn Detector>>;

const REGISTRY: &[(&str, Builder)] = &[
    (
        absolute_private_import_check::NAME,
        absolute_private_import_check::build,
    ),
    (
        arbitrary_types_allowed_check::NAME,
        arbitrary_types_allowed_check::build,
    ),
    (check_untracked::NAME, check_untracked::build),
    (
        class_var_without_default_check::NAME,
        class_var_without_default_check::build,
    ),
    (comment_detector::NAME, comment_detector::build),
    (field_validator_check::NAME, field_validator_check::build),
    (forbidden_functions::NAME, forbidden_functions::build),
    (
        instance_of_pydantic_model_detector::NAME,
        instance_of_pydantic_model_detector::build,
    ),
    (leaky_mapping_typing::NAME, leaky_mapping_typing::build),
    (local_imports::NAME, local_imports::build),
    (mark_any::NAME, mark_any::build),
    (
        model_validator_return_check::NAME,
        model_validator_return_check::build,
    ),
    (
        multiple_public_classes_check::NAME,
        multiple_public_classes_check::build,
    ),
    (
        private_import_detector::NAME,
        private_import_detector::build,
    ),
    (raise_annotation_check::NAME, raise_annotation_check::build),
    (
        static_method_class_reference::NAME,
        static_method_class_reference::build,
    ),
    (small_package_check::NAME, small_package_check::build),
    (test_if_checker::NAME, test_if_checker::build),
    (
        too_many_public_methods_check::NAME,
        too_many_public_methods_check::build,
    ),
];

pub fn names() -> Vec<&'static str> {
    REGISTRY.iter().map(|(name, _)| *name).collect()
}

pub fn build_all(configs: &[Value]) -> Result<Vec<Box<dyn Detector>>> {
    let mut detectors = Vec::new();
    for config in configs {
        let Value::Object(map) = config else {
            bail!("modifier configuration must be an object, got {config}");
        };
        let name = map
            .get("type")
            .and_then(Value::as_str)
            .ok_or_else(|| anyhow!("modifier configuration has no type"))?;
        if let Some((_, build)) = REGISTRY.iter().find(|(candidate, _)| *candidate == name) {
            detectors.push(build(map.clone())?);
        }
    }
    Ok(detectors)
}

pub struct FileInput {
    pub path: PathBuf,
    pub content: String,
}

pub fn run_all(
    detectors: &[Box<dyn Detector>],
    inputs: Vec<FileInput>,
    cwd: &Path,
) -> Result<Vec<Violation>> {
    let needs_files = detectors
        .iter()
        .any(|detector| detector.scope() == Scope::PerFile);
    let files = if needs_files {
        parse_all(inputs)?
    } else {
        Vec::new()
    };
    let mut violations = Vec::new();
    for detector in detectors {
        violations.extend(detector.run(&files, cwd)?);
    }
    Ok(violations)
}

pub fn parse_all(inputs: Vec<FileInput>) -> Result<Vec<SourceFile>> {
    let (files, errors): (Vec<_>, Vec<_>) = inputs
        .into_iter()
        .map(|input| SourceFile::parse(input.path, input.content))
        .partition(Result::is_ok);
    if !errors.is_empty() {
        let messages: Vec<String> = errors
            .into_iter()
            .filter_map(Result::err)
            .map(|error| error.to_string())
            .collect();
        bail!("{}", messages.join("\n"));
    }
    Ok(files.into_iter().filter_map(Result::ok).collect())
}

pub mod absolute_private_import_check;
pub mod arbitrary_types_allowed_check;
pub mod check_untracked;
pub mod class_var_without_default_check;
pub mod comment_detector;
pub mod field_validator_check;
pub mod forbidden_functions;
pub mod instance_of_pydantic_model_detector;
pub mod leaky_mapping_typing;
pub mod local_imports;
pub mod mark_any;
pub mod model_validator_return_check;
pub mod multiple_public_classes_check;
pub mod private_import_detector;
pub mod raise_annotation_check;
pub mod static_method_class_reference;
pub mod small_package_check;
pub mod test_if_checker;
pub mod too_many_public_methods_check;

#[cfg(test)]
pub mod testing {
    use std::path::{Path, PathBuf};

    use anyhow::Result;
    use serde_json::Value;

    use super::{FileInput, build_all, run_all};

    pub fn check_with(config: &str, source: &str) -> Result<Vec<String>> {
        check_files_with(config, &[("a.py", source)])
    }

    pub fn check(config: &str, source: &str) -> Vec<String> {
        check_with(config, source).unwrap()
    }

    pub fn check_files_with(config: &str, files: &[(&str, &str)]) -> Result<Vec<String>> {
        let configs: Vec<Value> = vec![serde_json::from_str(config).expect("test config is JSON")];
        let detectors = build_all(&configs)?;
        let inputs = files
            .iter()
            .map(|(path, content)| FileInput {
                path: PathBuf::from(path),
                content: (*content).to_string(),
            })
            .collect();
        Ok(run_all(&detectors, inputs, Path::new("."))?
            .iter()
            .map(ToString::to_string)
            .collect())
    }

    pub fn check_files(config: &str, files: &[(&str, &str)]) -> Vec<String> {
        check_files_with(config, files).unwrap()
    }
}
