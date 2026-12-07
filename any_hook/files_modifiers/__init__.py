from typing import Annotated

from pydantic import BeforeValidator, InstanceOf

from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_resolver import (
    default_modifier_resolver,
)
from any_hook.files_modifiers.agito import Agito
from any_hook.files_modifiers.any_to_object import AnyToObject
from any_hook.files_modifiers.combine_with import CombineWith
from any_hook.files_modifiers.len_as_bool import LenAsBool
from any_hook.files_modifiers.local_imports_to_top import LocalImportsToTop
from any_hook.files_modifiers.object_to_any import ObjectToAny
from any_hook.files_modifiers.open_to_path import OpenToPath
from any_hook.files_modifiers.pydantic_config_to_model_config import (
    PydanticConfigToModelConfig,
)
from any_hook.files_modifiers.pydantic_v1_to_v2 import PydanticV1ToV2
from any_hook.files_modifiers.remove_f_prefix import RemoveFPrefix
from any_hook.files_modifiers.return_tuple_parens_drop import (
    ReturnTupleParensDrop,
)
from any_hook.files_modifiers.str_enum_inheritance import StrEnumInheritance
from any_hook.files_modifiers.typing_to_builtin import TypingToBuiltin
from any_hook.files_modifiers.utcnow_to_datetime_now import UtcNowToDatetimeNow

__all__ = [
    "Modifier",
    "Agito",
    "AnyToObject",
    "ObjectToAny",
    "RemoveFPrefix",
    "PydanticConfigToModelConfig",
    "PydanticV1ToV2",
    "StrEnumInheritance",
    "LocalImportsToTop",
    "UtcNowToDatetimeNow",
    "LenAsBool",
    "TypingToBuiltin",
    "ReturnTupleParensDrop",
    "OpenToPath",
    "CombineWith",
    "AnyModifier",
]
AnyModifier = Annotated[
    InstanceOf[Modifier],
    BeforeValidator(default_modifier_resolver.resolve),
]

Agito.model_rebuild(_types_namespace={"AnyModifier": AnyModifier})
