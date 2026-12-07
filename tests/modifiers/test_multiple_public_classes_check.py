from functools import partial
from pathlib import Path
from textwrap import dedent

from libcst import parse_module

from any_hook import FileData
from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli import CliDetector

MultiplePublicClassesCheck = partial(
    CliDetector, type="multiple-public-classes-check"
)


class TestMultiplePublicClassesCheck:
    def test_two_public_classes_is_violation(self):
        code = dedent("""
            class First: ...
            class Second: ...
        """).lstrip()
        assert self._check(code)

    def test_single_public_class_no_violation(self):
        code = dedent("""
            class First: ...
        """).lstrip()
        assert not self._check(code)

    def test_public_and_private_class_no_violation(self):
        code = dedent("""
            class Public: ...
            class _Helper: ...
        """).lstrip()
        assert not self._check(code)

    def test_two_private_classes_no_violation(self):
        code = dedent("""
            class _First: ...
            class _Second: ...
        """).lstrip()
        assert not self._check(code)

    def test_nested_class_not_counted(self):
        code = dedent("""
            class Outer:
                class Inner: ...
            class _Other: ...
        """).lstrip()
        assert not self._check(code)

    def test_private_class_exported_by_init_import_is_public(
        self, tmp_path: Path
    ):
        (tmp_path / "__init__.py").write_text("from ._module import _Helper\n")
        code = dedent("""
            class Public: ...
            class _Helper: ...
        """).lstrip()
        assert self._check(code, tmp_path / "module.py")

    def test_private_class_exported_under_alias_is_public(
        self, tmp_path: Path
    ):
        (tmp_path / "__init__.py").write_text(
            "from ._module import _Helper as Helper\n"
        )
        code = dedent("""
            class Public: ...
            class _Helper: ...
        """).lstrip()
        assert not self._check(code, tmp_path / "module.py")

    def test_private_class_exported_in_all_is_public(self, tmp_path: Path):
        (tmp_path / "__init__.py").write_text('__all__ = ["_Helper"]\n')
        code = dedent("""
            class Public: ...
            class _Helper: ...
        """).lstrip()
        assert self._check(code, tmp_path / "module.py")

    def test_private_class_exported_in_all_tuple_is_public(
        self, tmp_path: Path
    ):
        (tmp_path / "__init__.py").write_text('__all__ = ("_Helper",)\n')
        code = dedent("""
            class Public: ...
            class _Helper: ...
        """).lstrip()
        assert self._check(code, tmp_path / "module.py")

    def test_init_without_exports_keeps_private_class_private(
        self, tmp_path: Path
    ):
        (tmp_path / "__init__.py").write_text('__version__ = "1.0"\n')
        code = dedent("""
            class Public: ...
            class _Helper: ...
        """).lstrip()
        assert not self._check(code, tmp_path / "module.py")

    def test_missing_init_keeps_private_class_private(self, tmp_path: Path):
        code = dedent("""
            class Public: ...
            class _Helper: ...
        """).lstrip()
        assert not self._check(code, tmp_path / "module.py")

    def test_output_lists_public_class_names(self):
        code = dedent("""
            class First: ...
            class Second: ...
        """).lstrip()
        recorder = RecordingOutput()
        MultiplePublicClassesCheck(outputs=(recorder,)).modify(
            [self._file_data(code, Path("test.py"))]
        )
        assert recorder.messages == [
            "test.py: Multiple public classes defined: First, Second"
        ]

    def test_excluded_path_not_checked(self):
        code = dedent("""
            class First: ...
            class Second: ...
        """).lstrip()
        assert not MultiplePublicClassesCheck(
            excluded_paths=("test.py",)
        ).modify([self._file_data(code, Path("test.py"))])

    def _check(self, code: str, path: Path = Path("test.py")) -> bool:
        return MultiplePublicClassesCheck().modify(
            [self._file_data(code, path)]
        )

    @staticmethod
    def _file_data(code: str, path: Path) -> FileData:
        return FileData(path=path, content=code, module=parse_module(code))
