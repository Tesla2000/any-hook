from functools import partial
from pathlib import Path
from textwrap import dedent

from libcst import parse_module

from any_hook import FileData
from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli import CliDetector

AbsolutePrivateImportCheck = partial(
    CliDetector, type="absolute-private-import-check"
)

_MESSAGE = (
    "test.py:{line}: Private element imported from private module: {code}"
)


class TestAbsolutePrivateImportCheck:
    def test_absolute_import_of_private_name_from_private_module_is_violation(
        self,
    ):
        code = dedent("""
            from pkg._mod import _name
        """).lstrip()
        assert self._check(code) == [
            _MESSAGE.format(line=1, code="from pkg._mod import _name")
        ]

    def test_relative_import_of_private_name_from_private_module_is_violation(
        self,
    ):
        code = dedent("""
            from ._mod import _name
        """).lstrip()
        assert self._check(code) == [
            _MESSAGE.format(line=1, code="from ._mod import _name")
        ]

    def test_relative_import_from_package_of_private_name_no_violation(self):
        code = dedent("""
            from . import _name
        """).lstrip()
        assert self._check(code) == []

    def test_absolute_import_of_public_name_from_private_module_no_violation(
        self,
    ):
        code = dedent("""
            from pkg._mod import Public
        """).lstrip()
        assert self._check(code) == []

    def test_absolute_import_of_private_name_from_public_module_no_violation(
        self,
    ):
        code = dedent("""
            from pkg.mod import _name
        """).lstrip()
        assert self._check(code) == []

    def test_private_segment_in_middle_of_path_no_violation(self):
        code = dedent("""
            from pkg._internal.utils import _name
        """).lstrip()
        assert self._check(code) == []

    def test_dunder_name_not_private(self):
        code = dedent("""
            from pkg._mod import __version__
        """).lstrip()
        assert self._check(code) == []

    def test_import_star_no_violation(self):
        code = dedent("""
            from pkg._mod import *
        """).lstrip()
        assert self._check(code) == []

    def test_bare_import_no_violation(self):
        code = dedent("""
            import pkg._mod
        """).lstrip()
        assert self._check(code) == []

    def test_one_private_name_among_public_is_violation(self):
        code = dedent("""
            from pkg._mod import Public, _name
        """).lstrip()
        assert self._check(code) == [
            _MESSAGE.format(line=1, code="from pkg._mod import Public, _name")
        ]

    def test_each_violating_import_reported_with_its_line(self):
        code = dedent("""
            from pkg._mod import _first
            from pkg._mod import Public
            from pkg._other import _second
        """).lstrip()
        assert self._check(code) == [
            _MESSAGE.format(line=1, code="from pkg._mod import _first"),
            _MESSAGE.format(line=3, code="from pkg._other import _second"),
        ]

    def test_excluded_path_not_checked(self):
        code = dedent("""
            from pkg._mod import _name
        """).lstrip()
        recorder = RecordingOutput()
        assert not AbsolutePrivateImportCheck(
            excluded_paths=("test.py",), outputs=(recorder,)
        ).modify([self._file_data(code, Path("test.py"))])
        assert recorder.messages == []

    def test_excluded_line_not_reported(self):
        code = dedent("""
            from pkg._mod import _name
        """).lstrip()
        recorder = RecordingOutput()
        assert not AbsolutePrivateImportCheck(
            excluded_lines=("test.py:1",), outputs=(recorder,)
        ).modify([self._file_data(code, Path("test.py"))])
        assert recorder.messages == []

    def _check(self, code: str, path: Path = Path("test.py")) -> list[str]:
        recorder = RecordingOutput()
        AbsolutePrivateImportCheck(outputs=(recorder,)).modify(
            [self._file_data(code, path)]
        )
        return recorder.messages

    @staticmethod
    def _file_data(code: str, path: Path) -> FileData:
        return FileData(path=path, content=code, module=parse_module(code))
