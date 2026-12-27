use std::fs;
use std::path::Path;
use std::sync::Arc;

use anyhow::{Context, Result, anyhow, bail};
use fancy_regex::Regex;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::detectors::{self, Detector};
use crate::fixing::filter::Filter;
use crate::fixing::fix::Fixer;
use crate::fixing::fix::pipeline::FixStep;
use crate::fixing::fixers::any_to_object::AnyToObject;
use crate::fixing::fixers::combine_with::CombineWith;
use crate::fixing::fixers::len_as_bool::LenAsBool;
use crate::fixing::fixers::local_imports_to_top::LocalImportsToTop;
use crate::fixing::fixers::object_to_any::ObjectToAny;
use crate::fixing::fixers::open_to_path::OpenToPath;
use crate::fixing::fixers::pydantic_config_to_model_config::PydanticConfigToModelConfig;
use crate::fixing::fixers::pydantic_v1_to_v2::PydanticV1ToV2;
use crate::fixing::fixers::remove_f_prefix::RemoveFPrefix;
use crate::fixing::fixers::return_tuple_parens_drop::ReturnTupleParensDrop;
use crate::fixing::fixers::str_enum_inheritance::StrEnumInheritance;
use crate::fixing::fixers::typing_to_builtin::TypingToBuiltin;
use crate::fixing::fixers::utcnow_to_datetime_now::UtcnowToDatetimeNow;
use crate::fixing::generators::Generator;
use crate::fixing::generators::generate_stubs::GenerateStubs;
use crate::fixing::generators::workflow_env_to_example::WorkflowEnvToExample;
use crate::fixing::settings::DEFAULT_IGNORE_PATTERN;

const AGITO: &str = "agito";

type FixerBuilder = fn(Value) -> Result<Box<dyn Fixer>>;
type GeneratorBuilder = fn(Value) -> Result<Box<dyn Generator>>;

const FIXERS: [(&str, FixerBuilder); 13] = [
    ("any-to-object", fixer::<AnyToObject>),
    ("combine-with", fixer::<CombineWith>),
    ("len-as-bool", fixer::<LenAsBool>),
    ("local-imports-to-top", fixer::<LocalImportsToTop>),
    ("object-to-any", fixer::<ObjectToAny>),
    ("open-to-path", fixer::<OpenToPath>),
    (
        "pydantic-config-to-model-config",
        fixer::<PydanticConfigToModelConfig>,
    ),
    ("pydantic-v1-to-v2", fixer::<PydanticV1ToV2>),
    ("remove-f-prefix", fixer::<RemoveFPrefix>),
    ("return-tuple-parens-drop", fixer::<ReturnTupleParensDrop>),
    ("str-enum-inheritance", fixer::<StrEnumInheritance>),
    ("typing-to-builtin", fixer::<TypingToBuiltin>),
    ("utcnow-to-datetime-now", fixer::<UtcnowToDatetimeNow>),
];

const GENERATORS: [(&str, GeneratorBuilder); 2] = [
    ("generate-stubs", generator::<GenerateStubs>),
    ("workflow-env-to-example", generator::<WorkflowEnvToExample>),
];

fn fixer<F: Fixer + DeserializeOwned + 'static>(options: Value) -> Result<Box<dyn Fixer>> {
    Ok(Box::new(serde_json::from_value::<F>(options)?))
}

fn generator<G: Generator + DeserializeOwned + 'static>(
    options: Value,
) -> Result<Box<dyn Generator>> {
    Ok(Box::new(serde_json::from_value::<G>(options)?))
}

pub fn modifier_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = detectors::names()
        .into_iter()
        .chain(FIXERS.iter().map(|(name, _)| *name))
        .chain(GENERATORS.iter().map(|(name, _)| *name))
        .chain([AGITO])
        .collect();
    names.sort_unstable();
    names
}

pub enum Global {
    Detector(Box<dyn Detector>),
    Generator(Box<dyn Generator>),
}

pub struct Check {
    pub echoes: usize,
    pub global: Global,
}

#[derive(Default)]
pub struct Group {
    pub checks: Vec<Check>,
    pub fixers: Vec<FixStep>,
    pub short_circuit: bool,
    pub precheck: bool,
    pub echoes: usize,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Output {
    Stdout {},
    Recording {
        #[serde(default, rename = "messages")]
        _messages: Vec<String>,
    },
}

struct Common {
    ignore: Regex,
    filter: Filter,
    echoes: usize,
}

fn strings(options: &mut Map<String, Value>, key: &str) -> Result<Option<Vec<String>>> {
    options
        .remove(key)
        .map(|value| serde_json::from_value(value).with_context(|| format!("invalid {key}")))
        .transpose()
}

fn regex(pattern: &str) -> Result<Regex> {
    Ok(Regex::new(&format!("(?i){pattern}"))?)
}

fn echoes(options: &mut Map<String, Value>) -> Result<usize> {
    let Some(value) = options.remove("outputs") else {
        return Ok(1);
    };
    let outputs: Vec<Output> = serde_json::from_value(value).context("invalid outputs")?;
    Ok(outputs
        .iter()
        .filter(|output| matches!(output, Output::Stdout {}))
        .count())
}

fn common(options: &mut Map<String, Value>) -> Result<Common> {
    let ignore_pattern = match options.remove("ignore_pattern") {
        Some(value) => serde_json::from_value::<String>(value)?,
        None => DEFAULT_IGNORE_PATTERN.to_owned(),
    };
    let echoes = echoes(options)?;
    let included = strings(options, "included_paths")?.unwrap_or_default();
    let excluded = strings(options, "excluded_paths")?.unwrap_or_default();
    let lines = strings(options, "excluded_lines")?.unwrap_or_default();
    Ok(Common {
        ignore: regex(&ignore_pattern)?,
        filter: Filter::new(&included, &excluded, &lines)?,
        echoes,
    })
}

#[derive(Clone)]
struct Enclosing {
    ignore: Regex,
    filters: Vec<Arc<Filter>>,
}

struct Composite {
    modifiers: Vec<Value>,
    common: Common,
}

fn type_of(modifier: &Value) -> Result<&str> {
    modifier
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("modifier without a type: {modifier}"))
}

fn options_of(modifier: &Value) -> Map<String, Value> {
    let mut options = modifier.as_object().cloned().unwrap_or_default();
    options.remove("type");
    options
}

fn composite(modifier: &Value) -> Result<Composite> {
    let mut options = options_of(modifier);
    let common = common(&mut options)?;
    let modifiers = match options.remove("modifiers") {
        Some(Value::Array(modifiers)) if !modifiers.is_empty() => modifiers,
        _ => bail!("agito needs a non-empty list of modifiers"),
    };
    if !options.is_empty() {
        bail!("invalid agito configuration: {options:?}");
    }
    Ok(Composite { modifiers, common })
}

fn add_composite(composite: Composite, outer: &[Arc<Filter>], group: &mut Group) -> Result<()> {
    let mut filters = outer.to_vec();
    filters.push(Arc::new(composite.common.filter));
    let enclosing = Enclosing {
        ignore: composite.common.ignore,
        filters,
    };
    for modifier in &composite.modifiers {
        add(modifier, Some(&enclosing), group)?;
    }
    Ok(())
}

fn add_detector(modifier: &Value, group: &mut Group) -> Result<()> {
    let echoes = echoes(&mut options_of(modifier))?;
    let detector = detectors::build_all(std::slice::from_ref(modifier))?
        .pop()
        .ok_or_else(|| anyhow!("unknown detector {modifier}"))?;
    group.checks.push(Check {
        echoes,
        global: Global::Detector(detector),
    });
    Ok(())
}

fn add(modifier: &Value, enclosing: Option<&Enclosing>, group: &mut Group) -> Result<()> {
    let name = type_of(modifier)?;
    if name == AGITO {
        let outer = enclosing
            .map(|outer| outer.filters.as_slice())
            .unwrap_or_default();
        return add_composite(composite(modifier)?, outer, group);
    }
    if detectors::names().contains(&name) {
        return add_detector(modifier, group);
    }
    let invalid = || format!("invalid {name} configuration");
    if let Some((_, build)) = GENERATORS.iter().find(|(candidate, _)| *candidate == name) {
        let mut options = options_of(modifier);
        let common = common(&mut options)?;
        group.checks.push(Check {
            echoes: common.echoes,
            global: Global::Generator(build(Value::Object(options)).with_context(invalid)?),
        });
        return Ok(());
    }
    let (fixer_name, build) = FIXERS
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .ok_or_else(|| anyhow!("unknown modifier type {name:?}"))?;
    let mut options = options_of(modifier);
    let common = common(&mut options)?;
    group.fixers.push(FixStep {
        name: fixer_name,
        fixer: build(Value::Object(options)).with_context(invalid)?,
        ignore: enclosing.map_or(common.ignore, |outer| outer.ignore.clone()),
        filter: common.filter,
        enclosing: enclosing
            .map(|outer| outer.filters.clone())
            .unwrap_or_default(),
    });
    Ok(())
}

fn fused(modifiers: &[Value]) -> Result<Group> {
    let mut group = Group {
        short_circuit: true,
        echoes: 1,
        ..Group::default()
    };
    let enclosing = Enclosing {
        ignore: regex(DEFAULT_IGNORE_PATTERN)?,
        filters: Vec::new(),
    };
    for modifier in modifiers {
        add(modifier, Some(&enclosing), &mut group)?;
    }
    Ok(group)
}

fn separate(modifier: &Value) -> Result<Group> {
    let agito = type_of(modifier)? == AGITO;
    let mut group = Group {
        short_circuit: agito,
        precheck: !agito,
        echoes: echoes(&mut options_of(modifier))?,
        ..Group::default()
    };
    add(modifier, None, &mut group)?;
    Ok(group)
}

pub fn modifiers_json(argument: &str) -> Result<String> {
    let path = Path::new(argument);
    if !path.is_file() {
        return Ok(argument.to_owned());
    }
    fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))
}

pub fn plan(arguments: &[String], convert_to_agito: bool) -> Result<Vec<Group>> {
    let mut modifiers = Vec::new();
    for argument in arguments {
        let text = modifiers_json(argument)?;
        match serde_json::from_str(&text).context("--modifiers is not valid JSON")? {
            Value::Array(values) => modifiers.extend(values),
            value => modifiers.push(value),
        }
    }
    if modifiers.is_empty() {
        bail!("at least one modifier is required");
    }
    if convert_to_agito {
        return Ok(vec![fused(&modifiers)?]);
    }
    modifiers.iter().map(separate).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(modifiers: &str) -> Vec<String> {
        vec![modifiers.to_owned()]
    }

    const MIXED: &str = r#"[
        {"type": "len-as-bool"},
        {"type": "local-imports"},
        {"type": "agito", "modifiers": [{"type": "remove-f-prefix"}]}
    ]"#;

    #[test]
    fn the_default_fuses_everything_into_one_short_circuiting_group() {
        let groups = plan(&arguments(MIXED), true).unwrap();
        assert_eq!(groups.len(), 1);
        let group = &groups[0];
        assert_eq!(group.checks.len(), 1);
        assert_eq!(group.fixers.len(), 2);
        assert!(group.short_circuit);
        assert!(!group.precheck);
        assert_eq!(group.echoes, 1);
    }

    #[test]
    fn disabling_agito_gives_every_modifier_its_own_group() {
        let groups = plan(&arguments(MIXED), false).unwrap();
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].fixers.len(), 1);
        assert!(groups[0].precheck);
        assert!(!groups[0].short_circuit);
        assert_eq!(groups[1].checks.len(), 1);
        assert!(groups[2].short_circuit);
        assert!(!groups[2].precheck);
    }

    #[test]
    fn nested_agito_modifiers_are_flattened() {
        let nested = r#"[{"type": "agito", "modifiers": [
            {"type": "agito", "modifiers": [{"type": "len-as-bool"}]},
            {"type": "any-to-object"}
        ]}]"#;
        let groups = plan(&arguments(nested), true).unwrap();
        assert_eq!(groups[0].fixers.len(), 2);
    }

    #[test]
    fn outputs_decide_how_often_a_group_reports() {
        let doubled =
            r#"[{"type": "len-as-bool", "outputs": [{"type": "stdout"}, {"type": "stdout"}]}]"#;
        let silenced = r#"[{"type": "len-as-bool", "outputs": [{"type": "recording"}]}]"#;
        assert_eq!(plan(&arguments(doubled), false).unwrap()[0].echoes, 2);
        assert_eq!(plan(&arguments(silenced), false).unwrap()[0].echoes, 0);
        assert_eq!(
            plan(&arguments(r#"[{"type": "len-as-bool"}]"#), false).unwrap()[0].echoes,
            1
        );
    }

    #[test]
    fn several_arguments_are_concatenated() {
        let groups = plan(
            &[
                r#"{"type": "len-as-bool"}"#.to_owned(),
                r#"[{"type": "any-to-object"}]"#.to_owned(),
            ],
            false,
        )
        .unwrap();
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn an_existing_file_is_read_as_modifiers() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("modifiers.json");
        std::fs::write(&file, r#"[{"type": "len-as-bool"}, {"type": "any-to-object"}]"#).unwrap();
        let groups = plan(&[file.display().to_string()], false).unwrap();
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn a_file_with_invalid_json_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let file = directory.path().join("modifiers.json");
        std::fs::write(&file, "not json").unwrap();
        assert!(plan(&[file.display().to_string()], false).is_err());
    }

    #[test]
    fn a_missing_path_is_parsed_as_inline_json() {
        assert!(plan(&["modifiers.json".to_owned()], false).is_err());
    }

    #[test]
    fn modifiers_json_returns_inline_arguments_unchanged() {
        assert_eq!(modifiers_json(r#"[{"type": "mark-any"}]"#).unwrap(), r#"[{"type": "mark-any"}]"#);
    }

    #[test]
    fn invalid_configurations_are_reported() {
        let message =
            |text: &str, convert: bool| plan(&arguments(text), convert).err().unwrap().to_string();
        assert!(message("not json", true).contains("not valid JSON"));
        assert!(message("[]", true).contains("at least one modifier"));
        assert!(message(r#"[{"type": "nonexistent"}]"#, true).contains("unknown modifier type"));
        assert!(
            message(r#"[{"type": "forbidden-functions"}]"#, true).contains("invalid configuration")
        );
    }

    #[test]
    fn every_modifier_name_can_be_listed() {
        let names = modifier_names();
        assert!(names.contains(&"agito"));
        assert!(names.contains(&"local-imports-to-top"));
        assert!(names.contains(&"generate-stubs"));
        assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
