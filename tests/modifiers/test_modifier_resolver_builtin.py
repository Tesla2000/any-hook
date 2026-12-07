from collections.abc import Mapping

import pytest

from any_hook.files_modifiers import (
    Agito,
    AnyToObject,
    CombineWith,
    LenAsBool,
    LocalImportsToTop,
    Modifier,
    ObjectToAny,
    OpenToPath,
    PydanticConfigToModelConfig,
    PydanticV1ToV2,
    RemoveFPrefix,
    ReturnTupleParensDrop,
    StrEnumInheritance,
    TypingToBuiltin,
    UtcNowToDatetimeNow,
)
from any_hook.files_modifiers._modifier_resolver import (
    default_modifier_resolver,
)
from any_hook.files_modifiers._modifier_type import BaseModifierType

_BUILTIN_CASES: tuple[tuple[Mapping[str, object], type[Modifier]], ...] = (
    ({"type": BaseModifierType.any_to_object}, AnyToObject),
    ({"type": BaseModifierType.object_to_any}, ObjectToAny),
    (
        {"type": BaseModifierType.pydantic_config_to_model_config},
        PydanticConfigToModelConfig,
    ),
    ({"type": BaseModifierType.pydantic_v1_to_v2}, PydanticV1ToV2),
    ({"type": BaseModifierType.str_enum_inheritance}, StrEnumInheritance),
    ({"type": BaseModifierType.local_imports_to_top}, LocalImportsToTop),
    ({"type": BaseModifierType.utcnow_to_datetime_now}, UtcNowToDatetimeNow),
    ({"type": BaseModifierType.len_as_bool}, LenAsBool),
    ({"type": BaseModifierType.typing_to_builtin}, TypingToBuiltin),
    (
        {"type": BaseModifierType.return_tuple_parens_drop},
        ReturnTupleParensDrop,
    ),
    ({"type": BaseModifierType.remove_f_prefix}, RemoveFPrefix),
    ({"type": BaseModifierType.open_to_path}, OpenToPath),
    (
        {
            "type": BaseModifierType.agito,
            "modifiers": ({"type": BaseModifierType.len_as_bool},),
        },
        Agito,
    ),
    ({"type": BaseModifierType.combine_with}, CombineWith),
)


class TestBuiltinResolution:
    @pytest.mark.parametrize(("config", "expected_class"), _BUILTIN_CASES)
    def test_resolves_to_modifier_class(
        self, config: Mapping[str, object], expected_class: type[Modifier]
    ) -> None:
        assert isinstance(
            default_modifier_resolver.resolve(config), expected_class
        )

    def test_cases_cover_every_builtin_type(self) -> None:
        assert {config["type"] for config, _ in _BUILTIN_CASES} == set(
            BaseModifierType
        )
