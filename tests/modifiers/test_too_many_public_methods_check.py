from functools import partial
from pathlib import Path
from textwrap import dedent

from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

TooManyPublicMethodsCheck = partial(
    CliModifier, type="too-many-public-methods-check"
)
MAX_PUBLIC_METHODS = 2


class TestTooManyPublicMethodsCheck:
    def test_reports_three_public_methods(self):
        code = dedent("""
            class A:
                def a(self): ...
                def b(self): ...
                def c(self): ...
        """).lstrip()
        assert self._check(code)

    def test_accepts_two_public_methods(self):
        code = dedent("""
            class A:
                def a(self): ...
                def b(self): ...
        """).lstrip()
        assert not self._check(code)

    def test_skips_properties(self):
        code = dedent("""
            class A:
                @property
                def a(self): ...
                @a.setter
                def a(self, value): ...
                @cached_property
                def b(self): ...
                def c(self): ...
                def d(self): ...
        """).lstrip()
        assert not self._check(code)

    def test_skips_private_methods(self):
        code = dedent("""
            class A:
                def a(self): ...
                def b(self): ...
                def _c(self): ...
                def __init__(self): ...
        """).lstrip()
        assert not self._check(code)

    def test_reports_static_and_class_methods(self):
        code = dedent("""
            class A:
                @staticmethod
                def a(): ...
                @classmethod
                def b(cls): ...
                def c(self): ...
        """).lstrip()
        assert self._check(code)

    def test_writes_class_and_methods_to_output(self):
        code = dedent("""
            class A:
                def a(self): ...
                def b(self): ...
                def c(self): ...
        """).lstrip()
        recorder = RecordingOutput()
        TooManyPublicMethodsCheck(outputs=(recorder,)).modify(
            [self._wrap_code(code, Path("test.py"))]
        )
        assert recorder.messages == [
            "test.py:1: class A has 3 public methods "
            f"(max {MAX_PUBLIC_METHODS}): a, b, c"
        ]

    def test_excludes_path_from_check(self):
        code = dedent("""
            class A:
                def a(self): ...
                def b(self): ...
                def c(self): ...
        """).lstrip()
        assert not TooManyPublicMethodsCheck(
            excluded_paths=("test.py",)
        ).modify([self._wrap_code(code, Path("test.py"))])

    def _check(self, code: str, path: Path = Path("test.py")) -> bool:
        return TooManyPublicMethodsCheck().modify(
            [self._wrap_code(code, path)]
        )

    @staticmethod
    def _wrap_code(code: str, path: Path) -> FileData:
        return FileData(path=path, content=code)
