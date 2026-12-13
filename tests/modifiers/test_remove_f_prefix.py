import tempfile
from functools import partial
from pathlib import Path

from tests.modifiers._base import TransformerTestCase
from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

RemoveFPrefix = partial(CliModifier, type="remove-f-prefix")


class TestRemoveFPrefix(TransformerTestCase):
    def test_simple_f_string_no_placeholder(self):
        code = 'x = f"hello world"'
        expected = 'x = "hello world"'
        self._assert_transformation(code, expected)

    def test_single_quote_f_string_no_placeholder(self):
        code = "x = f'hello world'"
        expected = "x = 'hello world'"
        self._assert_transformation(code, expected)

    def test_f_string_with_placeholder_not_changed(self):
        code = 'x = f"hello {name}"'
        self._assert_no_transformation(code)

    def test_f_string_with_only_placeholder_not_changed(self):
        code = 'x = f"{value}"'
        self._assert_no_transformation(code)

    def test_empty_f_string(self):
        code = 'x = f""'
        expected = 'x = ""'
        self._assert_transformation(code, expected)

    def test_f_string_with_mixed_content_not_changed(self):
        code = 'x = f"hello {name} world"'
        self._assert_no_transformation(code)

    def test_multiple_f_strings(self):
        code = 'a = f"foo"\nb = f"bar"'
        expected = 'a = "foo"\nb = "bar"'
        self._assert_transformation(code, expected)

    def test_f_string_no_placeholder_and_one_with_placeholder(self):
        code = 'a = f"static"\nb = f"dynamic {x}"'
        expected = 'a = "static"\nb = f"dynamic {x}"'
        self._assert_transformation(code, expected)

    def test_triple_double_quote_no_placeholder(self):
        code = 'x = f"""hello world"""'
        expected = 'x = """hello world"""'
        self._assert_transformation(code, expected)

    def test_triple_single_quote_no_placeholder(self):
        code = "x = f'''hello world'''"
        expected = "x = '''hello world'''"
        self._assert_transformation(code, expected)

    def test_triple_quote_with_placeholder_not_changed(self):
        code = 'x = f"""hello {name}"""'
        self._assert_no_transformation(code)

    def test_triple_single_quote_with_placeholder_not_changed(self):
        code = "x = f'''hello {name}'''"
        self._assert_no_transformation(code)

    def test_triple_quote_multiline_no_placeholder(self):
        code = 'x = f"""hello\nworld"""'
        expected = 'x = """hello\nworld"""'
        self._assert_transformation(code, expected)

    def test_regular_string_not_changed(self):
        code = 'x = "hello"'
        self._assert_no_transformation(code)

    def test_skip_modify_file_without_f_strings(self):

        modifier = RemoveFPrefix()
        file_data = FileData(
            path=Path("test.py"),
            content='x = "hello"',
        )
        assert modifier.modify([file_data]) is False

    def test_modify_file_with_single_quotes(self):

        with tempfile.TemporaryDirectory() as tmpdir:
            test_file = Path(tmpdir) / "test.py"
            test_file.write_text("x = f'hello'")
            modifier = RemoveFPrefix()
            file_data = FileData(
                path=test_file,
                content="x = f'hello'",
            )
            assert modifier.modify([file_data]) is True
            assert test_file.read_text() == "x = 'hello'"

    def test_f_string_ignored(self):
        code = 'x = f"hello"  # ignore'
        self._assert_no_transformation(code)

    def _modifier(self) -> CliModifier:
        return RemoveFPrefix()
