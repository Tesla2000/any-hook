import re
from collections.abc import Iterable
from typing import Literal

from libcst import (
    ClassDef,
    CSTVisitor,
    FunctionDef,
    Import,
    ImportFrom,
    Module,
    SimpleStatementLine,
)
from libcst.metadata import MetadataWrapper, PositionProvider

from any_hook._file_data import FileData
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import BaseModifierType


class _LocalImportVisitor(CSTVisitor):
    METADATA_DEPENDENCIES = (PositionProvider,)

    def __init__(self, content: str, ignore_pattern: re.Pattern[str]) -> None:
        super().__init__()
        self._content = content
        self._ignore_pattern = ignore_pattern
        self._depth = 0
        self.violations: list[tuple[str, int]] = []

    def visit_FunctionDef(self, node: FunctionDef) -> bool:
        self._depth += 1
        return True

    def leave_FunctionDef(self, node: FunctionDef) -> None:
        self._depth -= 1

    def visit_ClassDef(self, node: ClassDef) -> bool:
        self._depth += 1
        return True

    def leave_ClassDef(self, node: ClassDef) -> None:
        self._depth -= 1

    def visit_Import(self, node: Import) -> bool:
        if self._depth > 0 and not self._has_ignore_comment(node):
            import_text = self._format_import(node)
            line_num = self.get_metadata(PositionProvider, node).start.line
            self.violations.append((import_text, line_num))
        return True

    def visit_ImportFrom(self, node: ImportFrom) -> bool:
        if self._depth > 0 and not self._has_ignore_comment(node):
            import_text = self._format_import_from(node)
            line_num = self.get_metadata(PositionProvider, node).start.line
            self.violations.append((import_text, line_num))
        return True

    def _has_ignore_comment(self, node: Import | ImportFrom) -> bool:
        statement = SimpleStatementLine(body=[node])
        temp_module = Module(body=[statement])
        code = temp_module.code.strip()
        for line in self._content.splitlines():
            if code in line and self._ignore_pattern.search(line):
                return True
        return False

    @staticmethod
    def _format_import(node: Import) -> str:
        statement = SimpleStatementLine(body=[node])
        temp_module = Module(body=[statement])
        return temp_module.code.strip()

    @staticmethod
    def _format_import_from(node: ImportFrom) -> str:
        statement = SimpleStatementLine(body=[node])
        temp_module = Module(body=[statement])
        return temp_module.code.strip()


class LocalImports(Modifier):
    """Detects import statements inside functions or classes.

    Reports any import or from-import statements that appear inside function
    or class definitions rather than at module level. Local imports can hide
    dependencies and make code harder to maintain.

    Examples:
        Violation detected:
            >>> def process_data():
            ...     import pandas as pd  # Local import detected
            ...     return pd.DataFrame()

        Violation detected:
            >>> class DataProcessor:
            ...     def run(self):
            ...         from typing import Dict  # Local import detected
            ...         return Dict[str, int]

        Allowed (with ignore comment):
            >>> def dynamic_import():
            ...     import importlib  # ignore
            ...     return importlib.import_module("foo")

    Note:
        Use the ignore_pattern to suppress warnings for specific imports
        using inline comments.
    """

    type: Literal[BaseModifierType.local_imports] = (
        BaseModifierType.local_imports
    )

    def modify(self, data: Iterable[FileData]) -> bool:
        return any(list(map(self._check_file, data)))

    def _check_file(self, file_data: FileData) -> bool:
        if not self.should_process_file(file_data.path):
            return False
        compiled_pattern = re.compile(self.ignore_pattern, re.IGNORECASE)
        visitor = _LocalImportVisitor(file_data.content, compiled_pattern)
        MetadataWrapper(file_data.module).visit(visitor)
        violations = [
            (import_text, line_num)
            for import_text, line_num in visitor.violations
            if self.should_process_line(file_data.path, line_num)
        ]
        if violations:
            for import_text, line_num in violations:
                self._output(
                    f"{file_data.path}:{line_num}: Local import detected: {import_text}"
                )
            return True
        return False
