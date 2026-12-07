import json
import shutil
import sys
from pathlib import Path

import pytest
from libcst import parse_module

from any_hook import FileData, main
from any_hook._native import (
    EXECUTABLE_ENVIRONMENT_VARIABLE,
    EXECUTABLE_NAME,
    NativeDetectorError,
    delegate_to_native,
    find_executable,
    run_native,
)
from any_hook.files_modifiers._native_detector_type import NativeDetectorType
from tests.modifiers._cli import CliDetector

_LIST_DETECTORS = "--list-detectors"


class TestFindExecutable:
    def test_environment_variable_overrides_the_lookup(
        self, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
    ) -> None:
        custom = tmp_path / EXECUTABLE_NAME
        monkeypatch.setenv(EXECUTABLE_ENVIRONMENT_VARIABLE, str(custom))
        assert find_executable() == custom

    def test_executable_is_found_in_the_environment(
        self, monkeypatch: pytest.MonkeyPatch
    ) -> None:
        monkeypatch.delenv(EXECUTABLE_ENVIRONMENT_VARIABLE, raising=False)
        assert find_executable().name == EXECUTABLE_NAME

    def test_missing_executable_is_reported(
        self, monkeypatch: pytest.MonkeyPatch
    ) -> None:
        monkeypatch.delenv(EXECUTABLE_ENVIRONMENT_VARIABLE, raising=False)
        monkeypatch.setattr(
            shutil, shutil.which.__name__, lambda *args, **kwargs: None
        )
        with pytest.raises(NativeDetectorError, match=EXECUTABLE_NAME):
            find_executable()


class TestNativeProcess:
    def test_detector_types_match_the_binary(self) -> None:
        completed = run_native((_LIST_DETECTORS,))
        assert completed.returncode == 0
        assert set(completed.stdout.splitlines()) == set(NativeDetectorType)

    def test_standard_input_is_forwarded(self) -> None:
        completed = run_native(
            (
                "--modifiers",
                json.dumps([{"type": "mark-any"}]),
                "--contents-from-stdin",
            ),
            stdin=json.dumps([{"path": "a.py", "content": "x: Any = 1\n"}]),
        )
        assert completed.returncode == 1
        assert completed.stdout.startswith("a.py:1: Any usage detected")

    def test_flags_are_delegated_with_inherited_streams(
        self, capfd: pytest.CaptureFixture[str]
    ) -> None:
        assert delegate_to_native((_LIST_DETECTORS,)) == 0
        assert set(capfd.readouterr().out.splitlines()) == set(
            NativeDetectorType
        )


class TestMain:
    def test_native_flags_bypass_the_python_parser(
        self,
        monkeypatch: pytest.MonkeyPatch,
        capfd: pytest.CaptureFixture[str],
    ) -> None:
        monkeypatch.setattr(sys, "argv", ["any-hook", _LIST_DETECTORS])
        assert main() == 0
        assert set(capfd.readouterr().out.splitlines()) == set(
            NativeDetectorType
        )

    def test_native_detectors_run_next_to_the_python_modifiers(
        self,
        monkeypatch: pytest.MonkeyPatch,
        capsys: pytest.CaptureFixture[str],
        tmp_path: Path,
    ) -> None:
        source = tmp_path / "a.py"
        source.write_text("x = f'a'\nhasattr(x, 'b')\n")
        modifiers = [
            {"type": "remove-f-prefix"},
            {
                "type": "forbidden-functions",
                "forbidden_functions": ["hasattr"],
            },
        ]
        monkeypatch.setattr(
            sys,
            "argv",
            ["any-hook", str(source), "--modifiers", json.dumps(modifiers)],
        )
        assert main()
        assert source.read_text() == "x = 'a'\nhasattr(x, 'b')\n"
        assert f"{source}:2: hasattr usage detected" in capsys.readouterr().out


class TestNativeDetector:
    def test_invalid_options_are_reported(self) -> None:
        with pytest.raises(
            NativeDetectorError, match="forbidden-functions failed"
        ):
            CliDetector(type="forbidden-functions").modify(())

    def test_unparsable_files_are_reported(self) -> None:
        file_data = FileData(
            path=Path("a.py"),
            content="def f(:\n",
            module=parse_module(""),
        )
        with pytest.raises(NativeDetectorError, match="syntax error"):
            CliDetector(type="mark-any").modify([file_data])
