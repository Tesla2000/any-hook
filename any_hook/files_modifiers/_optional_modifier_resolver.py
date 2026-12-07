from abc import ABC, abstractmethod
from collections.abc import Mapping

from pydantic import BaseModel, ConfigDict, InstanceOf

from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._protocol import ModifierTypeResolverProtocol


class OptionalModifierResolver[T](BaseModel, ABC):
    model_config = ConfigDict(frozen=True)

    previous: InstanceOf[ModifierTypeResolverProtocol[T]]

    @classmethod
    @abstractmethod
    def modifier_class(cls) -> type[Modifier]: ...

    def _validate_own(self, value: Mapping[str, object]) -> Modifier:
        return self.modifier_class().model_validate(value)
