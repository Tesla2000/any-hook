from pathlib import Path

import pytest
from libcst import parse_module

from any_hook import FileData
from any_hook.files_modifiers.agito import Agito
from any_hook.files_modifiers.len_as_bool import LenAsBool
from any_hook.files_modifiers.local_imports_to_top import LocalImportsToTop
from any_hook.files_modifiers.output import RecordingOutput
from any_hook.files_modifiers.return_tuple_parens_drop import (
    ReturnTupleParensDrop,
)
from any_hook.files_modifiers.typing_to_builtin import TypingToBuiltin
from tests.modifiers._cli import CliDetector


class TestAgitoTransformer:
    @pytest.fixture
    def run_agito(self, tmp_path):
        def run(code: str) -> str:
            test_file = tmp_path / "test.py"
            test_file.write_text(code)
            agito = Agito(
                modifiers=(
                    LenAsBool(),
                    ReturnTupleParensDrop(),
                    TypingToBuiltin(),
                )
            )
            file_data = FileData(
                path=test_file,
                content=code,
                module=parse_module(code),
            )
            agito.modify([file_data])
            return test_file.read_text()

        return run

    def test_applies_all_transformers_in_one_pass(self, run_agito):
        code = "from typing import List\ndef foo(x: List[int]):\n    if len(x):\n        return (x, 1)\n"
        expected = "def foo(x: list[int]):\n    if x:\n        return x, 1\n"
        assert run_agito(code) == expected

    def test_each_transformer_still_applies_independently(self, run_agito):
        code = "if len(items):\n    pass\n"
        expected = "if items:\n    pass\n"
        assert run_agito(code) == expected

    def test_return_tuple_parens_drop_applied(self, run_agito):
        code = "def f():\n    return (a, b)\n"
        expected = "def f():\n    return a, b\n"
        assert run_agito(code) == expected

    def test_unrelated_code_is_untouched(self, run_agito):
        code = "x = 1 + 2\n"
        assert run_agito(code) == code

    def test_no_change_when_nothing_matches(self, run_agito):
        code = "x = 1\n"
        assert run_agito(code) == code

    def test_removed_node_is_not_passed_to_later_transformers(self, tmp_path):
        test_file = tmp_path / "test.py"
        code = "def foo():\n    import os\n    return os.path\n"
        test_file.write_text(code)
        agito = Agito(modifiers=(LocalImportsToTop(), LenAsBool()))
        file_data = FileData(
            path=test_file,
            content=code,
            module=parse_module(code),
        )
        assert agito.modify([file_data])
        assert "import os\n" in test_file.read_text()
        assert "    import os" not in test_file.read_text()


class TestAgitoFiltersAndDetectors:
    @staticmethod
    def _file_data(path: Path, code: str) -> FileData:
        path.write_text(code)
        return FileData(path=path, content=code, module=parse_module(code))

    def test_excluded_path_skips_modification(self, tmp_path: Path) -> None:
        test_file = tmp_path / "test.py"
        agito = Agito(
            modifiers=(LenAsBool(),), excluded_paths=(str(test_file),)
        )
        code = "if len(x):\n    pass\n"
        assert not agito.modify([self._file_data(test_file, code)])
        assert test_file.read_text() == code

    def test_excluded_lines_applies_to_fused_transformer(
        self, tmp_path: Path
    ) -> None:
        test_file = tmp_path / "test.py"
        agito = Agito(
            modifiers=(LenAsBool(excluded_lines=(f"{test_file}:1",)),)
        )
        code = "a = bool(len(x))\nb = bool(len(y))\n"
        assert agito.modify([self._file_data(test_file, code)])
        assert test_file.read_text() == "a = bool(len(x))\nb = bool(y)\n"

    def test_sub_modifier_excluded_path_is_skipped_within_agito(
        self, tmp_path: Path
    ) -> None:
        test_file = tmp_path / "test.py"
        agito = Agito(
            modifiers=(
                LenAsBool(excluded_paths=(str(test_file),)),
                ReturnTupleParensDrop(),
            )
        )
        code = "if len(a):\n    pass\n"
        assert not agito.modify([self._file_data(test_file, code)])
        assert test_file.read_text() == code

    def test_native_detectors_run_once_for_all_files(
        self, tmp_path: Path
    ) -> None:
        recorder = RecordingOutput()
        agito = Agito(
            modifiers=(
                LenAsBool(),
                CliDetector(
                    type="forbidden-functions",
                    forbidden_functions=(hasattr.__name__,),
                    outputs=(recorder,),
                ),
            )
        )
        files = [
            self._file_data(tmp_path / name, "hasattr(a, 'b')\n")
            for name in ("a.py", "b.py", "c.py")
        ]
        assert agito.modify(files)
        assert [message.split(":")[0] for message in recorder.messages] == [
            str(tmp_path / name) for name in ("a.py", "b.py", "c.py")
        ]

    def test_native_detectors_see_the_files_before_they_are_fused(
        self, tmp_path: Path
    ) -> None:
        test_file = tmp_path / "test.py"
        code = "def foo():\n    import os\n    return os.path\n"
        recorder = RecordingOutput()
        agito = Agito(
            modifiers=(
                LocalImportsToTop(),
                CliDetector(type="local-imports", outputs=(recorder,)),
            )
        )
        assert agito.modify([self._file_data(test_file, code)])
        assert test_file.read_text().startswith("import os\n")
        assert recorder.messages == [
            f"{test_file}:2: Local import detected: import os"
        ]

    def test_only_native_detectors_leave_files_untouched(
        self, tmp_path: Path
    ) -> None:
        test_file = tmp_path / "test.py"
        code = "hasattr(a, 'b')\n"
        recorder = RecordingOutput()
        agito = Agito(
            modifiers=(
                CliDetector(
                    type="forbidden-functions",
                    forbidden_functions=(hasattr.__name__,),
                    outputs=(recorder,),
                ),
            )
        )
        assert agito.modify([self._file_data(test_file, code)])
        assert test_file.read_text() == code
        assert len(recorder.messages) == 1
