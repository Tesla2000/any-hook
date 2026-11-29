from collections.abc import Mapping
from typing import Protocol, runtime_checkable

from any_hook.files_modifiers._base import Modifier


@runtime_checkable
class ModifierTypeResolverProtocol[T](Protocol):
    def parse_type(self, raw: str) -> T | None: ...

    def resolve_type(
        self, type_: T, value: Mapping[str, object]
    ) -> Modifier | None: ...
