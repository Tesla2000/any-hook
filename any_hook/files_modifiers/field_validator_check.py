import re
from collections.abc import Iterable
from typing import TYPE_CHECKING, Literal

from libcst import (
    Call,
    CSTVisitor,
    Decorator,
    Expr,
    FunctionDef,
    Module,
    Name,
    SimpleStatementLine,
    SimpleString,
)
from libcst.metadata import MetadataWrapper, PositionProvider
from pydantic import field_validator
from typing_extensions import TypeIs

from any_hook._file_data import FileData
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import BaseModifierType

if TYPE_CHECKING:
    from dataclasses import dataclass

    @dataclass(frozen=True)
    class _CallDecorator(Decorator):
        decorator: Call

else:
    _CallDecorator = Decorator


class _ClsUsageVisitor(CSTVisitor):
    def __init__(self) -> None:
        super().__init__()
        self.cls_used = False

    def visit_Name(self, node: Name) -> bool:
        if node.value == "cls":
            self.cls_used = True
        return True


class _FieldValidatorVisitor(CSTVisitor):
    METADATA_DEPENDENCIES = (PositionProvider,)

    def __init__(self, content: str, ignore_pattern: re.Pattern[str]) -> None:
        super().__init__()
        self._content = content
        self._ignore_pattern = ignore_pattern
        self.violations: list[tuple[str, int]] = []

    def visit_FunctionDef(self, node: FunctionDef) -> bool:
        decorator = self._find_field_validator_decorator(node)
        if decorator is None:
            return True
        if self._has_ignore_comment(decorator):
            return True
        field_names = self._extract_field_names(decorator)
        cls_used = self._is_cls_used(node)
        if not cls_used and "*" not in field_names:
            line_num = self.get_metadata(PositionProvider, node).start.line
            self.violations.append(
                (
                    f"{node.name.value}({', '.join(repr(f) for f in field_names)}): "
                    "cls is not used or '*' is not among validated fields",
                    line_num,
                )
            )
        return True

    @staticmethod
    def _find_field_validator_decorator(
        node: FunctionDef,
    ) -> _CallDecorator | None:
        return next(
            (
                d
                for d in node.decorators
                if _FieldValidatorVisitor._is_field_validator_call(d)
            ),
            None,
        )

    @staticmethod
    def _is_field_validator_call(
        decorator: Decorator,
    ) -> TypeIs[_CallDecorator]:
        return (
            isinstance(decorator.decorator, Call)
            and isinstance(decorator.decorator.func, Name)
            and decorator.decorator.func.value == field_validator.__name__
        )

    @staticmethod
    def _extract_field_names(decorator: _CallDecorator) -> list[str]:
        return [
            name
            for arg in decorator.decorator.args
            if arg.keyword is None
            for name in [
                _FieldValidatorVisitor._extract_string_value(arg.value)
            ]
            if isinstance(name, str)
        ]

    @staticmethod
    def _extract_string_value(value: object) -> str | bytes | None:
        if not isinstance(value, SimpleString):
            return None
        return value.evaluated_value

    @staticmethod
    def _is_cls_used(node: FunctionDef) -> bool:
        checker = _ClsUsageVisitor()
        node.body.visit(checker)
        return checker.cls_used

    def _has_ignore_comment(self, decorator: Decorator) -> bool:
        temp_module = Module(
            body=[SimpleStatementLine(body=[Expr(value=decorator.decorator)])]
        )
        decorator_code = temp_module.code.strip()
        for line in self._content.splitlines():
            if decorator_code in line and self._ignore_pattern.search(line):
                return True
        return False


class FieldValidatorCheck(Modifier):
    """Detects misused pydantic @field_validator decorators.

    Reports validators where cls is not referenced in the method body,
    or where the validated fields do not include '*'. Either condition
    suggests the validator may be simplified or restructured.

    Examples:
        Violation (cls unused):
            >>> @field_validator("name")
            ... @classmethod
            ... def validate_name(cls, v):
            ...     return v.strip()  # cls never used

        Violation (field not '*'):
            >>> @field_validator("name")
            ... @classmethod
            ... def validate_name(cls, v):
            ...     return cls._clean(v)

        No violation:
            >>> @field_validator("*")
            ... @classmethod
            ... def validate_all(cls, v):
            ...     return cls._clean(v)

        Suppressed:
            >>> @field_validator("name")  # ignore
            ... @classmethod
            ... def validate_name(cls, v):
            ...     return v.strip()
    """

    type: Literal[BaseModifierType.field_validator_check] = (
        BaseModifierType.field_validator_check
    )

    def modify(self, data: Iterable[FileData]) -> bool:
        return any(list(map(self._check_file, data)))

    def _check_file(self, file_data: FileData) -> bool:
        if "field_validator" not in file_data.content:
            return False
        if not self.should_process_file(file_data.path):
            return False
        compiled = re.compile(self.ignore_pattern, re.IGNORECASE)
        visitor = _FieldValidatorVisitor(file_data.content, compiled)
        MetadataWrapper(file_data.module).visit(visitor)
        violations = [
            (violation, line_num)
            for violation, line_num in visitor.violations
            if self.should_process_line(file_data.path, line_num)
        ]
        if not violations:
            return False
        for violation, line_num in violations:
            self._output(
                f"{file_data.path}:{line_num}: field_validator {violation}"
            )
        return True
