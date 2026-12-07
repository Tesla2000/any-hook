from collections.abc import Mapping

from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._native_detector_type import NativeDetectorType
from any_hook.files_modifiers._optional_modifier_resolver import (
    OptionalModifierResolver,
)
from any_hook.files_modifiers.native_detector import NativeDetector


class NativeDetectorResolver[T](
    OptionalModifierResolver[T | NativeDetectorType]
):
    @classmethod
    def modifier_class(cls) -> type[Modifier]:
        return NativeDetector

    def parse_type(self, raw: str) -> T | NativeDetectorType | None:
        if raw in NativeDetectorType:
            return NativeDetectorType(raw)
        return self.previous.parse_type(raw)

    def resolve_type(
        self,
        type_: T | NativeDetectorType,
        value: Mapping[str, object],
    ) -> Modifier | None:
        match type_:
            case NativeDetectorType():
                return self._validate_own(value)
            case _ as previous_type:
                return self.previous.resolve_type(previous_type, value)
