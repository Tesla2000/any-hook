import logging
from abc import ABC, abstractmethod
from collections.abc import Mapping
from typing import assert_never

from pydantic import BaseModel, ConfigDict, InstanceOf

from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import (
    BaseModifierType,
    DefaultModifierType,
    GenerateStubsModifierType,
    WorkflowEnvToExampleModifierType,
)
from any_hook.files_modifiers._protocol import ModifierTypeResolverProtocol
from any_hook.files_modifiers.absolute_private_import_check import (
    AbsolutePrivateImportCheck,
)
from any_hook.files_modifiers.agito import Agito
from any_hook.files_modifiers.any_to_object import AnyToObject
from any_hook.files_modifiers.arbitrary_types_allowed_check import (
    ArbitraryTypesAllowedCheck,
)
from any_hook.files_modifiers.check_untracked import CheckUntracked
from any_hook.files_modifiers.combine_with import CombineWith
from any_hook.files_modifiers.comment_detector import CommentDetector
from any_hook.files_modifiers.field_validator_check import FieldValidatorCheck
from any_hook.files_modifiers.forbidden_functions import ForbiddenFunctions
from any_hook.files_modifiers.instance_of_pydantic_model_detector import (
    InstanceOfPydanticModelDetector,
)
from any_hook.files_modifiers.leaky_mapping_typing import LeakyMappingTyping
from any_hook.files_modifiers.len_as_bool import LenAsBool
from any_hook.files_modifiers.local_imports import LocalImports
from any_hook.files_modifiers.local_imports_to_top import LocalImportsToTop
from any_hook.files_modifiers.mark_any import MarkAny
from any_hook.files_modifiers.model_validator_return_check import (
    ModelValidatorReturnCheck,
)
from any_hook.files_modifiers.multiple_public_classes_check import (
    MultiplePublicClassesCheck,
)
from any_hook.files_modifiers.object_to_any import ObjectToAny
from any_hook.files_modifiers.open_to_path import OpenToPath
from any_hook.files_modifiers.private_import_detector import (
    PrivateImportDetector,
)
from any_hook.files_modifiers.pydantic_config_to_model_config import (
    PydanticConfigToModelConfig,
)
from any_hook.files_modifiers.pydantic_v1_to_v2 import PydanticV1ToV2
from any_hook.files_modifiers.raise_annotation_check import (
    RaiseAnnotationCheck,
)
from any_hook.files_modifiers.remove_f_prefix import RemoveFPrefix
from any_hook.files_modifiers.return_tuple_parens_drop import (
    ReturnTupleParensDrop,
)
from any_hook.files_modifiers.str_enum_inheritance import StrEnumInheritance
from any_hook.files_modifiers.test_if_checker import TestIfChecker
from any_hook.files_modifiers.typing_to_builtin import TypingToBuiltin
from any_hook.files_modifiers.utcnow_to_datetime_now import UtcNowToDatetimeNow

_logger = logging.getLogger(__name__)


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
            case BaseModifierType.local_imports:
                return LocalImports.model_validate(value)
            case BaseModifierType.local_imports_to_top:
                return LocalImportsToTop.model_validate(value)
            case BaseModifierType.forbidden_functions:
                return ForbiddenFunctions.model_validate(value)
            case BaseModifierType.leaky_mapping_typing:
                return LeakyMappingTyping.model_validate(value)
            case BaseModifierType.field_validator_check:
                return FieldValidatorCheck.model_validate(value)
            case BaseModifierType.model_validator_return_check:
                return ModelValidatorReturnCheck.model_validate(value)
            case BaseModifierType.multiple_public_classes_check:
                return MultiplePublicClassesCheck.model_validate(value)
            case BaseModifierType.absolute_private_import_check:
                return AbsolutePrivateImportCheck.model_validate(value)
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
            case BaseModifierType.check_untracked:
                return CheckUntracked.model_validate(value)
            case BaseModifierType.test_if_checker:
                return TestIfChecker.model_validate(value)
            case BaseModifierType.agito:
                return Agito.model_validate(value)
            case BaseModifierType.combine_with:
                return CombineWith.model_validate(value)
            case BaseModifierType.comment_detector:
                return CommentDetector.model_validate(value)
            case BaseModifierType.private_import_detector:
                return PrivateImportDetector.model_validate(value)
            case BaseModifierType.arbitrary_types_allowed_check:
                return ArbitraryTypesAllowedCheck.model_validate(value)
            case BaseModifierType.instance_of_pydantic_model_detector:
                return InstanceOfPydanticModelDetector.model_validate(value)
            case BaseModifierType.mark_any:
                return MarkAny.model_validate(value)
            case BaseModifierType.raise_annotation_check:
                return RaiseAnnotationCheck.model_validate(value)
            case _ as never:
                assert_never(never)


class OptionalModifierResolver[T](BaseModel, ABC):
    model_config = ConfigDict(frozen=True)

    previous: InstanceOf[ModifierTypeResolverProtocol[T]]

    @classmethod
    @abstractmethod
    def modifier_class(cls) -> type[Modifier]: ...

    def _validate_own(self, value: Mapping[str, object]) -> Modifier:
        return self.modifier_class().model_validate(value)


default_type_resolver: ModifierTypeResolverProtocol[DefaultModifierType] = (
    BuiltinModifierResolver[
        WorkflowEnvToExampleModifierType | GenerateStubsModifierType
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
        BaseModifierType | GenerateStubsModifierType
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
        BaseModifierType | WorkflowEnvToExampleModifierType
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
