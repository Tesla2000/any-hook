import re
from collections.abc import Iterable
from typing import Literal

from libcst import (
    Attribute,
    BaseExpression,
    Call,
    ClassDef,
    CSTVisitor,
    Decorator,
    FunctionDef,
    Name,
    Return,
)
from libcst.metadata import MetadataWrapper, PositionProvider
from pydantic import model_validator

from any_hook._file_data import FileData
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import BaseModifierType


class _ReturnCollector(CSTVisitor):
    def __init__(self) -> None:
        super().__init__()
        self.returns: list[Return] = []

    def visit_Return(self, node: Return) -> bool:
        self.returns.append(node)
        return False

    def visit_FunctionDef(self, node: FunctionDef) -> bool:
        return False

    def visit_ClassDef(self, node: ClassDef) -> bool:
        return False


class _ModelValidatorReturnVisitor(CSTVisitor):
    METADATA_DEPENDENCIES = (PositionProvider,)

    def __init__(self, content: str, ignore_pattern: re.Pattern[str]) -> None:
        super().__init__()
        self._lines = content.splitlines()
        self._ignore_pattern = ignore_pattern
        self.violations: list[tuple[str, int]] = []

    def visit_FunctionDef(self, node: FunctionDef) -> bool:
        decorator = next(
            (d for d in node.decorators if self._is_model_validator(d)), None
        )
        if decorator is None:
            return True
        if self._is_ignored(decorator):
            return True
        if self._returns_value(node):
            return True
        line_num = self.get_metadata(PositionProvider, node).start.line
        self.violations.append((node.name.value, line_num))
        return True

    @staticmethod
    def _is_model_validator(decorator: Decorator) -> bool:
        if not isinstance(decorator.decorator, Call):
            return False
        return (
            _ModelValidatorReturnVisitor._callee_name(decorator.decorator.func)
            == model_validator.__name__
        )

    @staticmethod
    def _callee_name(func: BaseExpression) -> str | None:
        if isinstance(func, Name):
            return func.value
        if isinstance(func, Attribute):
            return func.attr.value
        return None

    @staticmethod
    def _returns_value(node: FunctionDef) -> bool:
        collector = _ReturnCollector()
        node.body.visit(collector)
        return bool(collector.returns) and all(
            r.value is not None for r in collector.returns
        )

    def _is_ignored(self, decorator: Decorator) -> bool:
        line_num = self.get_metadata(PositionProvider, decorator).start.line
        return bool(self._ignore_pattern.search(self._lines[line_num - 1]))


class ModelValidatorReturnCheck(Modifier):
    """Detects pydantic @model_validator methods that never return a value.

    A model validator has to return the (possibly modified) model instance or
    input data. A method without a ``return`` statement, or with a bare
    ``return``, silently yields ``None``, which breaks validation. Returns
    inside nested functions and classes are not counted.

    Examples:
        Violation:
            >>> @model_validator(mode="after")
            ... def check(self):
            ...     if self.a > self.b:
            ...         raise ValueError("a > b")

        No violation:
            >>> @model_validator(mode="after")
            ... def check(self):
            ...     if self.a > self.b:
            ...         raise ValueError("a > b")
            ...     return self

        Suppressed:
            >>> @model_validator(mode="after")  # ignore
            ... def check(self):
            ...     raise NotImplementedError
    """

    type: Literal[BaseModifierType.model_validator_return_check] = (
        BaseModifierType.model_validator_return_check
    )

    def modify(self, data: Iterable[FileData]) -> bool:
        return any(list(map(self._check_file, data)))

    def _check_file(self, file_data: FileData) -> bool:
        if model_validator.__name__ not in file_data.content:
            return False
        if not self.should_process_file(file_data.path):
            return False
        compiled = re.compile(self.ignore_pattern, re.IGNORECASE)
        visitor = _ModelValidatorReturnVisitor(file_data.content, compiled)
        MetadataWrapper(file_data.module).visit(visitor)
        violations = [
            (name, line_num)
            for name, line_num in visitor.violations
            if self.should_process_line(file_data.path, line_num)
        ]
        if not violations:
            return False
        for name, line_num in violations:
            self._output(
                f"{file_data.path}:{line_num}: model_validator {name} "
                "does not return a value"
            )
        return True
