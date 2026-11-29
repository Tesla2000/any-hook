import re
from typing import TYPE_CHECKING, Annotated, Literal

from libcst import (
    Attribute,
    Dot,
    Import,
    ImportFrom,
    Name,
)
from pydantic import Field

if TYPE_CHECKING:
    from libcst import ImportAttribute
else:
    ImportAttribute = Attribute

from any_hook._file_data import FileData
from any_hook.files_modifiers._ignore_aware_transformer import (
    IgnoreAwareTransformer,
)
from any_hook.files_modifiers._modifier_type import BaseModifierType
from any_hook.files_modifiers.separate_modifier import SeparateModifier


class _PydanticV1ToV2Transformer(IgnoreAwareTransformer):
    def __init__(self, ignore_pattern: re.Pattern[str]) -> None:
        super().__init__(ignore_pattern)
        self._made_changes = False

    def leave_ImportFrom(
        self, original: ImportFrom, updated_node: ImportFrom
    ) -> ImportFrom:
        if self._is_ignored(original):
            return updated_node
        if not original.module:
            return updated_node
        module_parts = self._get_module_parts(original.module)
        if (
            len(module_parts) >= 2
            and module_parts[0] == "pydantic"
            and module_parts[1] == "v1"
        ):
            self._made_changes = True
            if len(module_parts) == 2:
                return updated_node.with_changes(module=Name("pydantic"))
            new_module_parts = ["pydantic"] + module_parts[2:]
            new_module = self._build_module_name(new_module_parts)
            return updated_node.with_changes(module=new_module)
        return updated_node

    def leave_Import(self, original: Import, updated_node: Import) -> Import:
        if self._is_ignored(original):
            return updated_node
        new_names = []
        made_change = False
        new_name: Name | ImportAttribute
        for original_alias, updated_alias in zip(
            original.names, updated_node.names
        ):
            module_parts = self._get_module_parts(original_alias.name)
            if (
                len(module_parts) >= 2
                and module_parts[0] == "pydantic"
                and module_parts[1] == "v1"
            ):
                made_change = True
                if len(module_parts) == 2:
                    new_name = Name("pydantic")
                else:
                    new_module_parts = ["pydantic"] + module_parts[2:]
                    new_name = self._build_module_name(new_module_parts)
                new_names.append(updated_alias.with_changes(name=new_name))
            else:
                new_names.append(updated_alias)
        if made_change:
            self._made_changes = True
            return updated_node.with_changes(names=new_names)
        return updated_node

    def leave_Attribute(
        self, original_node: Attribute, updated_node: Attribute
    ) -> Attribute:
        if self._is_ignored(original_node):
            return updated_node
        if not isinstance(updated_node.value, Attribute):
            return updated_node
        inner = updated_node.value
        if not isinstance(inner.value, Name):
            return updated_node
        if inner.value.value == "pydantic" and inner.attr.value == "v1":
            self._made_changes = True
            return updated_node.with_changes(value=inner.value)
        return updated_node

    def _get_module_parts(self, node: Name | ImportAttribute) -> list[str]:
        if isinstance(node, Name):
            return [node.value]
        parts = self._get_module_parts(node.value)
        parts.append(node.attr.value)
        return parts

    @staticmethod
    def _build_module_name(
        parts: Annotated[list[str], Field(min_length=2)],
    ) -> ImportAttribute:
        base = ImportAttribute(
            value=Name(parts[0]), attr=Name(parts[1]), dot=Dot()
        )
        for part in parts[2:]:
            base = ImportAttribute(value=base, attr=Name(part), dot=Dot())
        return base


class PydanticV1ToV2(SeparateModifier[_PydanticV1ToV2Transformer]):
    """Migrates pydantic.v1 imports to pydantic v2.

    Removes the .v1 compatibility layer by converting all pydantic.v1 imports
    to direct pydantic imports. This handles both from-imports and regular
    imports, as well as attribute access like pydantic.v1.BaseModel.

    Examples:
        Before:
            >>> from pydantic.v1 import BaseModel
            >>> import pydantic.v1
            >>> model = pydantic.v1.BaseModel

        After:
            >>> from pydantic import BaseModel
            >>> import pydantic
            >>> model = pydantic.BaseModel

    Note:
        This modifier only changes import statements. You may need to use
        other modifiers like PydanticConfigToModelConfig to complete the
        migration from Pydantic v1 to v2.
    """

    type: Literal[BaseModifierType.pydantic_v1_to_v2] = (
        BaseModifierType.pydantic_v1_to_v2
    )

    def create_transformer(
        self, ignore_pattern: re.Pattern[str]
    ) -> _PydanticV1ToV2Transformer:
        return _PydanticV1ToV2Transformer(ignore_pattern)

    def _modify_file(self, file_data: FileData) -> bool:
        if "pydantic.v1" not in file_data.content:
            return False
        return super()._modify_file(file_data)
