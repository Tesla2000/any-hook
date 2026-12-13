import subprocess
from functools import partial
from pathlib import Path
from tempfile import TemporaryDirectory

import pytest

from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

ObjectToAny = partial(CliModifier, type="object-to-any")


class TestModifierValidation:
    def test_both_excluded_and_included_paths_raises_error(self):
        modifier = ObjectToAny(
            excluded_paths=("tests/*",),
            included_paths=("src/*",),
        )
        with pytest.raises(subprocess.CalledProcessError) as error:
            modifier.modify(
                [FileData(path=Path("test.py"), content="x = 1\n")]
            )
        assert (
            "Cannot specify both excluded_paths and included_paths"
            in error.value.stderr
        )

    def test_excluded_paths_filters_file(self):
        code = "x: object = 5\n"
        with TemporaryDirectory() as tmpdir:
            test_file = Path(tmpdir) / "test.py"
            test_file.write_text(code)
            modifier = ObjectToAny(excluded_paths=["*.py"])
            file_data = FileData(
                path=test_file,
                content=code,
            )
            assert modifier.modify([file_data]) is False

    def test_included_paths_filters_file(self):
        code = "x: object = 5\n"
        with TemporaryDirectory() as tmpdir:
            test_file = Path(tmpdir) / "test.py"
            test_file.write_text(code)
            modifier = ObjectToAny(included_paths=["src/*"])
            file_data = FileData(
                path=test_file,
                content=code,
            )
            assert modifier.modify([file_data]) is False

    def test_malformed_excluded_lines_entry_raises_error(self):
        modifier = ObjectToAny(excluded_lines=("no-colon-here",))
        with pytest.raises(subprocess.CalledProcessError) as error:
            modifier.modify(
                [FileData(path=Path("test.py"), content="x = 1\n")]
            )
        assert "excluded_lines entry" in error.value.stderr

    def test_excluded_lines_filters_specific_line(self):
        code = "x: object = 5\ny: object = 6\n"
        with TemporaryDirectory() as tmpdir:
            test_file = Path(tmpdir) / "test.py"
            test_file.write_text(code)
            modifier = ObjectToAny(excluded_lines=(f"{test_file}:1",))
            file_data = FileData(
                path=test_file,
                content=code,
            )
            assert modifier.modify([file_data]) is True
            assert test_file.read_text() == (
                "from typing import Any\nx: object = 5\ny: Any = 6\n"
            )

    def test_excluded_lines_non_matching_path_does_not_filter(self):
        code = "x: object = 5\n"
        with TemporaryDirectory() as tmpdir:
            test_file = Path(tmpdir) / "test.py"
            test_file.write_text(code)
            modifier = ObjectToAny(
                excluded_lines=("other_file.py:1",),
            )
            file_data = FileData(
                path=test_file,
                content=code,
            )
            assert modifier.modify([file_data]) is True

    def test_excluded_lines_range_filters_lines(self):
        code = "x: object = 5\ny: object = 6\nz: object = 7\n"
        with TemporaryDirectory() as tmpdir:
            test_file = Path(tmpdir) / "test.py"
            test_file.write_text(code)
            modifier = ObjectToAny(excluded_lines=(f"{test_file}:1-2",))
            file_data = FileData(
                path=test_file,
                content=code,
            )
            assert modifier.modify([file_data]) is True
            assert test_file.read_text() == (
                "from typing import Any\n"
                "x: object = 5\ny: object = 6\nz: Any = 7\n"
            )
