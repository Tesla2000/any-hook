from pathlib import Path

import pytest

from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData
from tests.modifiers._recording_output import RecordingOutput


class TestExecutable:
    def test_executable_is_found_in_the_environment(self) -> None:
        assert CliModifier.executable().name == CliModifier.EXECUTABLE_NAME

    def test_environment_variable_overrides_the_lookup(
        self, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
    ) -> None:
        custom = tmp_path / CliModifier.EXECUTABLE_NAME
        monkeypatch.setenv(
            CliModifier.EXECUTABLE_ENVIRONMENT_VARIABLE, str(custom)
        )
        assert CliModifier.executable() == custom


class TestUnparsableFiles:
    def test_unparsable_files_are_reported(self) -> None:
        recorder = RecordingOutput()
        file_data = FileData(path=Path("a.py"), content="def f(:\n")
        assert CliModifier(type="mark-any", outputs=(recorder,)).modify(
            [file_data]
        )
        assert recorder.messages[0].startswith("a.py:1: Syntax error")
