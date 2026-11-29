from any_hook.files_modifiers._modifier_resolver import (
    default_modifier_resolver,
)
from any_hook.files_modifiers._modifier_type import (
    GenerateStubsModifierType,
    WorkflowEnvToExampleModifierType,
)
from any_hook.files_modifiers.generate_stubs import GenerateStubs
from any_hook.files_modifiers.workflow_env_to_example import (
    WorkflowEnvToExample,
)


class TestOptionalResolution:
    def test_resolves_workflow_env_to_example(self) -> None:
        modifier = default_modifier_resolver.resolve(
            {
                "type": (
                    WorkflowEnvToExampleModifierType.workflow_env_to_example
                ),
                "workflow_paths": ("workflow.yml",),
            }
        )
        assert isinstance(modifier, WorkflowEnvToExample)

    def test_resolves_generate_stubs(self) -> None:
        modifier = default_modifier_resolver.resolve(
            {
                "type": GenerateStubsModifierType.generate_stubs,
                "directories": ("any_hook",),
            }
        )
        assert isinstance(modifier, GenerateStubs)
