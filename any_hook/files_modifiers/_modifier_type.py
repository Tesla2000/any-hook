from enum import StrEnum, auto

from any_hook.files_modifiers._generate_stubs_modifier_type import (
    GenerateStubsModifierType,
)
from any_hook.files_modifiers._native_detector_type import NativeDetectorType
from any_hook.files_modifiers._workflow_env_to_example_modifier_type import (
    WorkflowEnvToExampleModifierType,
)

__all__ = [
    "BaseModifierType",
    "DefaultModifierType",
    "GenerateStubsModifierType",
    "NativeDetectorType",
    "WorkflowEnvToExampleModifierType",
]


class BaseModifierType(StrEnum):
    any_to_object = "any-to-object"
    object_to_any = "object-to-any"
    pydantic_config_to_model_config = "pydantic-config-to-model-config"
    pydantic_v1_to_v2 = "pydantic-v1-to-v2"
    str_enum_inheritance = "str-enum-inheritance"
    local_imports_to_top = "local-imports-to-top"
    utcnow_to_datetime_now = "utcnow-to-datetime-now"
    len_as_bool = "len-as-bool"
    typing_to_builtin = "typing-to-builtin"
    return_tuple_parens_drop = "return-tuple-parens-drop"
    remove_f_prefix = "remove-f-prefix"
    open_to_path = "open-to-path"
    agito = auto()
    combine_with = "combine-with"


type DefaultModifierType = (
    BaseModifierType
    | NativeDetectorType
    | WorkflowEnvToExampleModifierType
    | GenerateStubsModifierType
)
