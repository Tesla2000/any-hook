from enum import StrEnum, auto


class BaseModifierType(StrEnum):
    any_to_object = "any-to-object"
    object_to_any = "object-to-any"
    pydantic_config_to_model_config = "pydantic-config-to-model-config"
    pydantic_v1_to_v2 = "pydantic-v1-to-v2"
    str_enum_inheritance = "str-enum-inheritance"
    local_imports = "local-imports"
    local_imports_to_top = "local-imports-to-top"
    forbidden_functions = "forbidden-functions"
    leaky_mapping_typing = "leaky-mapping-typing"
    field_validator_check = "field-validator-check"
    model_validator_return_check = "model-validator-return-check"
    multiple_public_classes_check = "multiple-public-classes-check"
    absolute_private_import_check = "absolute-private-import-check"
    utcnow_to_datetime_now = "utcnow-to-datetime-now"
    len_as_bool = "len-as-bool"
    typing_to_builtin = "typing-to-builtin"
    return_tuple_parens_drop = "return-tuple-parens-drop"
    remove_f_prefix = "remove-f-prefix"
    open_to_path = "open-to-path"
    check_untracked = "check-untracked"
    test_if_checker = "test-if-checker"
    agito = auto()
    combine_with = "combine-with"
    comment_detector = "comment-detector"
    private_import_detector = "private-import-detector"
    arbitrary_types_allowed_check = "arbitrary-types-allowed-check"
    instance_of_pydantic_model_detector = "instance-of-pydantic-model-detector"
    mark_any = "mark-any"
    raise_annotation_check = "raise-annotation-check"


class WorkflowEnvToExampleModifierType(StrEnum):
    workflow_env_to_example = "workflow-env-to-example"


class GenerateStubsModifierType(StrEnum):
    generate_stubs = "generate-stubs"


type DefaultModifierType = (
    BaseModifierType
    | WorkflowEnvToExampleModifierType
    | GenerateStubsModifierType
)
