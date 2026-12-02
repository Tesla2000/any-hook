from collections.abc import Iterable
from typing import Literal

from libcst import (
    Attribute,
    CSTVisitor,
    ImportFrom,
    ImportStar,
    Name,
)
from libcst.metadata import MetadataWrapper, PositionProvider

from any_hook._file_data import FileData
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import BaseModifierType


def _last_segment(node: Name | Attribute) -> str:
    if isinstance(node, Name):
        return node.value
    return node.attr.value


def _is_private(name: str) -> bool:
    return name.startswith("_") and not (
        name.startswith("__") and name.endswith("__")
    )


class _AbsolutePrivateImportVisitor(CSTVisitor):
    METADATA_DEPENDENCIES = (PositionProvider,)

    def __init__(self) -> None:
        super().__init__()
        self.violations: list[tuple[ImportFrom, int]] = []

    def visit_ImportFrom(self, node: ImportFrom) -> bool:
        if self._is_absolute_private_import(node):
            line_num = self.get_metadata(PositionProvider, node).start.line
            self.violations.append((node, line_num))
        return True

    @staticmethod
    def _is_absolute_private_import(node: ImportFrom) -> bool:
        if node.module is None:
            return False
        if isinstance(node.names, ImportStar):
            return False
        return _is_private(_last_segment(node.module)) and any(
            _is_private(_last_segment(alias.name)) for alias in node.names
        )


class AbsolutePrivateImportCheck(Modifier):
    """Detects absolute imports of private elements from a private package.

    Flags ``from pkg._private import _name`` and ``from ._private import _name``
    alike: the module path ends in a private segment and the imported name is
    private, whatever the import path type.

    Examples:
        Violation:
            >>> from pkg._private import _name
            >>> from ._private import _name

        No violation:
            >>> from . import _name
            >>> from pkg._private import Public
            >>> from pkg.public import _name
    """

    type: Literal[BaseModifierType.absolute_private_import_check] = (
        BaseModifierType.absolute_private_import_check
    )

    def modify(self, data: Iterable[FileData]) -> bool:
        return any(list(map(self._check_file, data)))

    def _check_file(self, file_data: FileData) -> bool:
        if not self.should_process_file(file_data.path):
            return False
        visitor = _AbsolutePrivateImportVisitor()
        MetadataWrapper(file_data.module).visit(visitor)
        violations = [
            (node, line_num)
            for node, line_num in visitor.violations
            if self.should_process_line(file_data.path, line_num)
        ]
        for node, line_num in violations:
            statement = file_data.module.code_for_node(node).strip()
            self._output(
                f"{file_data.path}:{line_num}: Private element imported "
                f"from private module: {statement}"
            )
        return bool(violations)
