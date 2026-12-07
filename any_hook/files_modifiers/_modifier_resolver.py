import logging
from collections.abc import Mapping

from pydantic import BaseModel, ConfigDict, InstanceOf

from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._builtin_modifier_resolver import (
    BuiltinModifierResolver,
)
from any_hook.files_modifiers._modifier_type import (
    BaseModifierType,
    DefaultModifierType,
    GenerateStubsModifierType,
    NativeDetectorType,
    WorkflowEnvToExampleModifierType,
)
from any_hook.files_modifiers._native_detector_resolver import (
    NativeDetectorResolver,
)
from any_hook.files_modifiers._optional_modifier_resolver import (
    OptionalModifierResolver,
)
from any_hook.files_modifiers._protocol import ModifierTypeResolverProtocol

_logger = logging.getLogger(__name__)


default_type_resolver: ModifierTypeResolverProtocol[
    DefaultModifierType
] = NativeDetectorResolver[
    BaseModifierType
    | WorkflowEnvToExampleModifierType
    | GenerateStubsModifierType
](
    previous=BuiltinModifierResolver[
        NativeDetectorType
        | WorkflowEnvToExampleModifierType
        | GenerateStubsModifierType
    ]()
)
try:
    from any_hook.files_modifiers.workflow_env_to_example import (
        WorkflowEnvToExample,
    )
except ImportError as e:
    _logger.warning(
        "Package necessary to use workflow-env-to-example is not installed, "
        f"workflow-env-to-example is disabled.\n{e}"
    )
else:

    class WorkflowEnvToExampleResolver[T](
        OptionalModifierResolver[T | WorkflowEnvToExampleModifierType]
    ):
        @classmethod
        def modifier_class(cls) -> type[Modifier]:
            return WorkflowEnvToExample

        def parse_type(
            self, raw: str
        ) -> T | WorkflowEnvToExampleModifierType | None:
            if raw in WorkflowEnvToExampleModifierType:
                return WorkflowEnvToExampleModifierType(raw)
            return self.previous.parse_type(raw)

        def resolve_type(
            self,
            type_: T | WorkflowEnvToExampleModifierType,
            value: Mapping[str, object],
        ) -> Modifier | None:
            match type_:
                case WorkflowEnvToExampleModifierType():
                    return self._validate_own(value)
                case _ as previous_type:
                    return self.previous.resolve_type(previous_type, value)

    default_type_resolver = WorkflowEnvToExampleResolver[
        BaseModifierType | NativeDetectorType | GenerateStubsModifierType
    ](previous=default_type_resolver)
try:
    from any_hook.files_modifiers.generate_stubs import GenerateStubs
except ImportError as e:
    _logger.warning(
        "Package necessary to use generate-stubs is not installed, "
        f"generate-stubs is disabled.\n{e}"
    )
else:

    class GenerateStubsResolver[T](
        OptionalModifierResolver[T | GenerateStubsModifierType]
    ):
        @classmethod
        def modifier_class(cls) -> type[Modifier]:
            return GenerateStubs

        def parse_type(self, raw: str) -> T | GenerateStubsModifierType | None:
            if raw in GenerateStubsModifierType:
                return GenerateStubsModifierType(raw)
            return self.previous.parse_type(raw)

        def resolve_type(
            self,
            type_: T | GenerateStubsModifierType,
            value: Mapping[str, object],
        ) -> Modifier | None:
            match type_:
                case GenerateStubsModifierType():
                    return self._validate_own(value)
                case _ as previous_type:
                    return self.previous.resolve_type(previous_type, value)

    default_type_resolver = GenerateStubsResolver[
        BaseModifierType
        | NativeDetectorType
        | WorkflowEnvToExampleModifierType
    ](previous=default_type_resolver)


class ModifierResolver(BaseModel):
    model_config = ConfigDict(frozen=True)

    type_resolver: InstanceOf[
        ModifierTypeResolverProtocol[DefaultModifierType]
    ]

    def resolve(
        self, value: Mapping[str, object] | Modifier
    ) -> Modifier | Mapping[str, object]:
        if isinstance(value, Modifier):
            return value
        type_ = self.type_resolver.parse_type(str(value["type"]))
        if type_ is None:
            return value
        modifier = self.type_resolver.resolve_type(type_, value)
        if modifier is None:
            return value
        return modifier


default_modifier_resolver = ModifierResolver(
    type_resolver=default_type_resolver
)
