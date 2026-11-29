from unittest.mock import patch

from any_hook.files_modifiers import LenAsBool
from any_hook.files_modifiers._modifier_resolver import (
    BuiltinModifierResolver,
    ModifierResolver,
    default_modifier_resolver,
)
from any_hook.files_modifiers._modifier_type import (
    WorkflowEnvToExampleModifierType,
)


class TestUnresolvedValue:
    def test_returns_modifier_instance_unchanged(self) -> None:
        modifier = LenAsBool()
        assert default_modifier_resolver.resolve(modifier) is modifier

    def test_returns_value_for_unknown_type(self) -> None:
        value = {"type": "unknown-modifier"}
        assert default_modifier_resolver.resolve(value) is value

    def test_returns_value_when_parsed_type_is_not_resolvable(self) -> None:
        value = {
            "type": WorkflowEnvToExampleModifierType.workflow_env_to_example
        }
        resolver = ModifierResolver(type_resolver=BuiltinModifierResolver())
        with patch.object(
            BuiltinModifierResolver,
            BuiltinModifierResolver.parse_type.__name__,
            autospec=True,
            return_value=WorkflowEnvToExampleModifierType.workflow_env_to_example,
        ):
            assert resolver.resolve(value) is value
