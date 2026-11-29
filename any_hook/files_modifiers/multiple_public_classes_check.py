import ast
from collections.abc import Iterable
from pathlib import Path
from typing import Literal

from libcst import ClassDef, Module

from any_hook._file_data import FileData
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import BaseModifierType

_INIT_FILENAME = "__init__.py"


def _top_level_class_names(module: Module) -> list[str]:
    return [
        statement.name.value
        for statement in module.body
        if isinstance(statement, ClassDef)
    ]


def _exported_names_of(statement: ast.stmt) -> Iterable[str]:
    match statement:
        case ast.ImportFrom(names=aliases):
            return (alias.asname or alias.name for alias in aliases)
        case ast.Assign(
            targets=[ast.Name(id="__all__")],
            value=ast.List(elts=elts) | ast.Tuple(elts=elts),
        ):
            return (
                element.value
                for element in elts
                if isinstance(element, ast.Constant)
                and isinstance(element.value, str)
            )
    return ()


def _exported_names(init_path: Path) -> frozenset[str]:
    if not init_path.is_file():
        return frozenset()
    tree = ast.parse(init_path.read_text())
    return frozenset(
        name
        for statement in tree.body
        for name in _exported_names_of(statement)
    )


class MultiplePublicClassesCheck(Modifier):
    """Detects files that define more than one public top-level class.

    A class is public when its name does not start with an underscore, or when
    the sibling ``__init__.py`` exports it (via ``from ... import`` or
    ``__all__``). Only classes defined directly at module level are counted.

    Examples:
        Violation:
            >>> class First: ...
            >>> class Second: ...

        Violation (private name exported from ``__init__.py``):
            >>> # __init__.py: from .module import _Helper
            >>> class _Helper: ...
            >>> class Public: ...

        No violation:
            >>> class Public: ...
            >>> class _Helper: ...
    """

    type: Literal[BaseModifierType.multiple_public_classes_check] = (
        BaseModifierType.multiple_public_classes_check
    )

    def modify(self, data: Iterable[FileData]) -> bool:
        return any(list(map(self._check_file, data)))

    def _check_file(self, file_data: FileData) -> bool:
        if not self.should_process_file(file_data.path):
            return False
        class_names = _top_level_class_names(file_data.module)
        if len(class_names) < 2:
            return False
        exported = _exported_names(file_data.path.parent / _INIT_FILENAME)
        public_names = [
            name
            for name in class_names
            if not name.startswith("_") or name in exported
        ]
        if len(public_names) < 2:
            return False
        self._output(
            f"{file_data.path}: Multiple public classes defined: "
            f"{', '.join(public_names)}"
        )
        return True
