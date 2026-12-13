import json
from functools import partial
from pathlib import Path

from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

RemoveFPrefix = partial(CliModifier, type="remove-f-prefix")
_MODIFIED_EXIT_CODE = 1
_ERROR_EXIT_CODE = 2
_F_STRING = "x = f'hello'"
_CONFLICT = (
    "from pydantic import BaseModel, ConfigDict\n"
    "class Foo(BaseModel, frozen=True):\n"
    "    model_config = ConfigDict(frozen=False)\n"
)


class TestCore:
    def test_python_files_are_fixed_and_other_files_are_filtered(
        self, tmp_path: Path
    ) -> None:
        py_file = tmp_path / "test.py"
        txt_file = tmp_path / "test.txt"
        py_file.write_text(_F_STRING)
        txt_file.write_text(_F_STRING)
        completed = CliModifier.run_cli(
            (
                "--modifiers",
                json.dumps([{"type": "remove-f-prefix"}]),
                str(py_file),
                str(txt_file),
            )
        )
        assert completed.returncode == _MODIFIED_EXIT_CODE
        assert py_file.read_text() == "x = 'hello'"
        assert txt_file.read_text() == _F_STRING

    def test_error_in_a_later_modifier_leaves_every_file_untouched(
        self, tmp_path: Path
    ) -> None:
        f_string_file = tmp_path / "f_string.py"
        conflict_file = tmp_path / "conflict.py"
        f_string_file.write_text(_F_STRING)
        conflict_file.write_text(_CONFLICT)
        completed = CliModifier.run_cli(
            (
                "--modifiers",
                json.dumps(
                    [
                        {"type": "remove-f-prefix"},
                        {"type": "pydantic-config-to-model-config"},
                    ]
                ),
                "--convert_to_agito",
                "false",
                str(f_string_file),
                str(conflict_file),
            )
        )
        assert completed.returncode == _ERROR_EXIT_CODE
        assert "Conflicting model_config" in completed.stderr
        assert "was modified" not in completed.stdout
        assert f_string_file.read_text() == _F_STRING
        assert conflict_file.read_text() == _CONFLICT

    def test_excluded_path_is_not_modified(self, tmp_path: Path) -> None:
        test_file = tmp_path / "test.py"
        modifier = RemoveFPrefix(excluded_paths=(str(test_file),))
        file_data = FileData(path=test_file, content=_F_STRING)
        assert modifier.modify([file_data]) is False
        assert test_file.read_text() == _F_STRING

    def test_only_included_paths_are_modified(self, tmp_path: Path) -> None:
        included = tmp_path / "src" / "test.py"
        excluded = tmp_path / "test2.py"
        modifier = RemoveFPrefix(included_paths=("src/*.py",))
        assert modifier.modify(
            [
                FileData(path=included, content=_F_STRING),
                FileData(path=excluded, content=_F_STRING),
            ]
        )
        assert included.read_text() == "x = 'hello'"
        assert excluded.read_text() == _F_STRING
