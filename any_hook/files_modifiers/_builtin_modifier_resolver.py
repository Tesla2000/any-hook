from collections.abc import Mapping
from typing import assert_never

from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import BaseModifierType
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


class BuiltinModifierResolver[T]:
    def parse_type(self, raw: str) -> BaseModifierType | T | None:
        return BaseModifierType(raw) if raw in BaseModifierType else None

    def resolve_type(
        self, type_: BaseModifierType | T, value: Mapping[str, object]
    ) -> Modifier | None:
        match type_:
            case BaseModifierType():
                return self._resolve_base(type_, value)
            case _:
                return None

    @staticmethod
    def _resolve_base(
        type_: BaseModifierType, value: Mapping[str, object]
    ) -> Modifier:
        match type_:
            case BaseModifierType.any_to_object:
                return AnyToObject.model_validate(value)
            case BaseModifierType.object_to_any:
                return ObjectToAny.model_validate(value)
            case BaseModifierType.pydantic_config_to_model_config:
                return PydanticConfigToModelConfig.model_validate(value)
            case BaseModifierType.pydantic_v1_to_v2:
                return PydanticV1ToV2.model_validate(value)
            case BaseModifierType.str_enum_inheritance:
                return StrEnumInheritance.model_validate(value)
            case BaseModifierType.local_imports_to_top:
                return LocalImportsToTop.model_validate(value)
            case BaseModifierType.utcnow_to_datetime_now:
                return UtcNowToDatetimeNow.model_validate(value)
            case BaseModifierType.len_as_bool:
                return LenAsBool.model_validate(value)
            case BaseModifierType.typing_to_builtin:
                return TypingToBuiltin.model_validate(value)
            case BaseModifierType.return_tuple_parens_drop:
                return ReturnTupleParensDrop.model_validate(value)
            case BaseModifierType.remove_f_prefix:
                return RemoveFPrefix.model_validate(value)
            case BaseModifierType.open_to_path:
                return OpenToPath.model_validate(value)
            case BaseModifierType.agito:
                return Agito.model_validate(value)
            case BaseModifierType.combine_with:
                return CombineWith.model_validate(value)
            case _ as never:
                assert_never(never)
