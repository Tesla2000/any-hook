use std::collections::HashSet;
use std::path::PathBuf;

use anyhow::Result;
use serde::Deserialize;
use serde_json::{Map, Value};
use tree_sitter::Node;

use super::{Detector, FileDetector, per_file};
use crate::finding::Finding;
use crate::imports::{ImportResolver, ModuleSummary, default_source_roots};
use crate::source::SourceFile;
use crate::syntax::{
    children_by_field, dotted_name, first_line, for_each_node, last_line, subscripted,
};

pub const NAME: &str = "instance-of-pydantic-model-detector";

const PYDANTIC: &str = "pydantic";
const INSTANCE_OF: &str = "InstanceOf";
const MODEL_BASE: &str = "BaseModel";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Options {
    #[serde(default = "default_source_roots")]
    source_roots: Vec<PathBuf>,
    #[serde(default)]
    extra_sys_path: Vec<PathBuf>,
}

struct InstanceOfPydanticModelDetector {
    resolver: ImportResolver,
}

#[derive(Default)]
struct PydanticNames {
    instance_of: HashSet<String>,
    modules: HashSet<String>,
}

pub fn build(config: Map<String, Value>) -> Result<Box<dyn Detector>> {
    per_file(NAME, config, &[], |options: Options| {
        Ok(InstanceOfPydanticModelDetector {
            resolver: ImportResolver::new(&options.source_roots, &options.extra_sys_path),
        })
    })
}

impl FileDetector for InstanceOfPydanticModelDetector {
    fn check(&self, file: &SourceFile) -> Result<Vec<Finding>> {
        let names = pydantic_names(file);
        let usages = instance_of_usages(file, &names);
        if usages.is_empty() {
            return Ok(Vec::new());
        }
        let module = ModuleSummary::from_source(file);
        let mut findings = Vec::new();
        for usage in usages {
            if !self
                .resolver
                .is_subclass(&usage.class_name, &module, &[MODEL_BASE])?
            {
                continue;
            }
            findings.push(Finding::new(
                usage.first_line,
                usage.last_line,
                format!(
                    "InstanceOf[{0}] is unneeded - {0} is already a Pydantic model",
                    usage.class_name
                ),
            ));
        }
        Ok(findings)
    }
}

struct Usage {
    class_name: String,
    first_line: usize,
    last_line: usize,
}

fn pydantic_names(file: &SourceFile) -> PydanticNames {
    let mut names = PydanticNames::default();
    for_each_node(file.root(), |node| match node.kind() {
        "import_from_statement" => collect_from_import(file, node, &mut names),
        "import_statement" => collect_import(file, node, &mut names),
        _ => {}
    });
    names
}

fn collect_from_import(file: &SourceFile, node: Node<'_>, names: &mut PydanticNames) {
    let from_pydantic = node
        .child_by_field_name("module_name")
        .is_some_and(|module| module.kind() == "dotted_name" && file.text(module) == PYDANTIC);
    if !from_pydantic {
        return;
    }
    for (original, local) in imported_names(file, node) {
        if original == INSTANCE_OF {
            names.instance_of.insert(local);
        }
    }
}

fn collect_import(file: &SourceFile, node: Node<'_>, names: &mut PydanticNames) {
    for (original, local) in imported_names(file, node) {
        if original == PYDANTIC {
            names.modules.insert(local);
        }
    }
}

fn imported_names(file: &SourceFile, node: Node<'_>) -> Vec<(String, String)> {
    children_by_field(node, "name")
        .into_iter()
        .filter_map(|name| match name.kind() {
            "aliased_import" => Some((
                file.text(name.child_by_field_name("name")?).to_string(),
                file.text(name.child_by_field_name("alias")?).to_string(),
            )),
            _ => Some((file.text(name).to_string(), file.text(name).to_string())),
        })
        .collect()
}

fn instance_of_usages(file: &SourceFile, names: &PydanticNames) -> Vec<Usage> {
    let mut usages = Vec::new();
    if names.instance_of.is_empty() && names.modules.is_empty() {
        return usages;
    }
    for_each_node(file.root(), |node| {
        if !matches!(node.kind(), "subscript" | "generic_type") {
            return;
        }
        let Some(subscripted) = subscripted(node) else {
            return;
        };
        if !is_instance_of(file, subscripted.value, names) {
            return;
        }
        let [element] = subscripted.elements[..] else {
            return;
        };
        if let Some(class_name) = dotted_name(file, element) {
            usages.push(Usage {
                class_name,
                first_line: first_line(node),
                last_line: last_line(node),
            });
        }
    });
    usages
}

fn is_instance_of(file: &SourceFile, value: Node<'_>, names: &PydanticNames) -> bool {
    match value.kind() {
        "identifier" => names.instance_of.contains(file.text(value)),
        "attribute" => {
            let object = value.child_by_field_name("object");
            let attribute = value.child_by_field_name("attribute");
            matches!((object, attribute), (Some(object), Some(attribute))
                if object.kind() == "identifier"
                    && names.modules.contains(file.text(object))
                    && file.text(attribute) == INSTANCE_OF)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;
    use tempfile::TempDir;

    use crate::detectors::testing::{check, check_files, check_with};

    const CONFIG: &str = r#"{"type": "instance-of-pydantic-model-detector"}"#;

    fn run(source: &str) -> Vec<String> {
        check(CONFIG, source)
    }

    #[test]
    fn same_file_models_are_flagged() {
        let found = run(
            "from pydantic import BaseModel, InstanceOf\nclass Model(BaseModel):\n    pass\nclass Container(BaseModel):\n    model: InstanceOf[Model]\n",
        );
        assert_eq!(
            found,
            vec!["a.py:5: InstanceOf[Model] is unneeded - Model is already a Pydantic model"]
        );
    }

    #[test]
    fn non_models_are_ignored() {
        assert!(run("from pydantic import BaseModel, InstanceOf\nclass External:\n    pass\nclass Container(BaseModel):\n    value: InstanceOf[External]\n").is_empty());
    }

    #[test]
    fn aliased_imports_are_followed() {
        assert_eq!(run("from pydantic import BaseModel, InstanceOf as IO\nclass Model(BaseModel): ...\nclass C(BaseModel):\n    m: IO[Model]\n").len(), 1);
    }

    #[test]
    fn attribute_access_is_followed() {
        assert_eq!(run("import pydantic\nclass Model(pydantic.BaseModel): ...\nclass C(pydantic.BaseModel):\n    m: pydantic.InstanceOf[Model]\n").len(), 1);
        assert_eq!(
            run(
                "import pydantic as pd\nclass Model(pd.BaseModel): ...\nx = pd.InstanceOf[Model]\n"
            )
            .len(),
            1
        );
    }

    #[test]
    fn unimported_names_are_ignored() {
        assert!(
            run("class Model(BaseModel): ...\nx: InstanceOf[Model]\ny: other.InstanceOf[Model]\n")
                .is_empty()
        );
        assert!(run("from other import InstanceOf, BaseModel\nclass Model(BaseModel): ...\nx: InstanceOf[Model]\n").is_empty());
    }

    #[test]
    fn imports_after_the_usage_still_count() {
        assert_eq!(run("class Model(BaseModel): ...\nx: InstanceOf[Model]\nfrom pydantic import BaseModel, InstanceOf\n").len(), 1);
    }

    #[test]
    fn unsupported_arguments_are_ignored() {
        let header = "from pydantic import BaseModel, InstanceOf\nclass Model(BaseModel): ...\nclass Other: ...\n";
        for argument in [
            "Model, Other",
            "1:2",
            "42",
            "Model | Other",
            "list[Model]",
            "'Model'",
        ] {
            let found = run(&format!(
                "{header}x: InstanceOf[{argument}]\ny = InstanceOf[{argument}]\n"
            ));
            assert!(found.is_empty(), "{argument}: {found:?}");
        }
    }

    #[test]
    fn plain_subscripts_are_ignored() {
        assert!(run("from pydantic import InstanceOf\nx = data[0][1]\ny: list[int]\n").is_empty());
    }

    #[test]
    fn expression_usages_are_flagged() {
        assert_eq!(run("from pydantic import BaseModel, InstanceOf\nclass Model(BaseModel): ...\nAlias = InstanceOf[Model]\n").len(), 1);
    }

    #[test]
    fn ignore_comments_suppress() {
        assert!(run("from pydantic import BaseModel, InstanceOf\nclass Model(BaseModel): ...\nx: InstanceOf[Model]  # ignore\n").is_empty());
        let custom = check_with(
            r##"{"type": "instance-of-pydantic-model-detector", "ignore_pattern": "#\\s*noqa"}"##,
            "from pydantic import BaseModel, InstanceOf\nclass Model(BaseModel): ...\nx: InstanceOf[Model]  # ignore\n",
        )
        .unwrap();
        assert_eq!(custom.len(), 1);
    }

    #[test]
    fn excluded_paths_and_lines_apply() {
        let source = "from pydantic import BaseModel, InstanceOf\nclass Model(BaseModel): ...\nx: InstanceOf[Model]\n";
        let excluded = check_with(
            r#"{"type": "instance-of-pydantic-model-detector", "excluded_paths": ["a.py"]}"#,
            source,
        )
        .unwrap();
        assert!(excluded.is_empty());
        let line = check_with(
            r#"{"type": "instance-of-pydantic-model-detector", "excluded_lines": ["a.py:3"]}"#,
            source,
        )
        .unwrap();
        assert!(line.is_empty());
    }

    #[test]
    fn cross_file_models_are_resolved_through_source_roots() {
        let directory = TempDir::new().unwrap();
        fs::write(
            directory.path().join("models.py"),
            "from pydantic import BaseModel\nclass Model(BaseModel):\n    pass\nclass Plain:\n    pass\n",
        )
        .unwrap();
        let config = json!({
            "type": "instance-of-pydantic-model-detector",
            "source_roots": [directory.path()],
        })
        .to_string();
        let usage = directory.path().join("usage.py");
        let usage = usage.to_str().unwrap();
        let from_import = check_files(
            &config,
            &[(
                usage,
                "from pydantic import InstanceOf\nfrom models import Model, Plain\nclass C:\n    a: InstanceOf[Model]\n    b: InstanceOf[Plain]\n",
            )],
        );
        assert_eq!(from_import.len(), 1);
        assert!(from_import[0].ends_with(
            "usage.py:4: InstanceOf[Model] is unneeded - Model is already a Pydantic model"
        ));
        let module_import = check_files(
            &config,
            &[(
                usage,
                "import models\nfrom pydantic import InstanceOf\nclass C:\n    a: InstanceOf[models.Model]\n    b: InstanceOf[models.Plain]\n",
            )],
        );
        assert_eq!(module_import.len(), 1);
        assert!(module_import[0].contains("InstanceOf[models.Model]"));
    }

    #[test]
    fn unknown_options_are_rejected() {
        assert!(
            check_with(
                r#"{"type": "instance-of-pydantic-model-detector", "bogus": 1}"#,
                "x = 1\n"
            )
            .is_err()
        );
    }
}
