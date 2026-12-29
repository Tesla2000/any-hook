from functools import partial
from pathlib import Path
from textwrap import dedent

from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

ClassVarWithoutDefaultCheck = partial(
    CliModifier, type="class-var-without-default-check"
)


class TestClassVarWithoutDefaultCheck:
    def test_reports_class_var_without_value(self):
        code = dedent("""
            class A:
                x: ClassVar[int]
        """).lstrip()
        assert self._check(code)

    def test_accepts_class_var_with_value(self):
        code = dedent("""
            class A:
                x: ClassVar[int] = 1
        """).lstrip()
        assert not self._check(code)

    def test_accepts_protocol_class(self):
        code = dedent("""
            class A(Protocol):
                x: ClassVar[int]
        """).lstrip()
        assert not self._check(code)

    def test_writes_class_and_name_to_output(self):
        code = dedent("""
            class A:
                x: ClassVar[int]
        """).lstrip()
        recorder = RecordingOutput()
        ClassVarWithoutDefaultCheck(outputs=(recorder,)).modify(
            [self._wrap_code(code, Path("test.py"))]
        )
        assert recorder.messages == [
            "test.py:2: class A declares ClassVar x without a value; "
            "accessing A.x raises AttributeError"
        ]

    def _check(self, code: str, path: Path = Path("test.py")) -> bool:
        return ClassVarWithoutDefaultCheck().modify(
            [self._wrap_code(code, path)]
        )

    @staticmethod
    def _wrap_code(code: str, path: Path) -> FileData:
        return FileData(path=path, content=code)
