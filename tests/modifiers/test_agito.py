import pytest
from libcst import parse_module

from any_hook import FileData
from any_hook.files_modifiers.agito import Agito
from any_hook.files_modifiers.len_as_bool import LenAsBool
from any_hook.files_modifiers.local_imports_to_top import LocalImportsToTop
from any_hook.files_modifiers.return_tuple_parens_drop import (
    ReturnTupleParensDrop,
)
from any_hook.files_modifiers.typing_to_builtin import TypingToBuiltin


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
