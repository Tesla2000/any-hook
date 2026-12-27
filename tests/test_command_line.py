import json
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import NamedTuple

import pytest

from tests.modifiers._cli_modifier import CliModifier

_LOCAL_IMPORTS = {"type": "local-imports"}
_PRINT = {"type": "forbidden-functions", "forbidden_functions": ["print"]}
_REMOVE_F_PREFIX = {"type": "remove-f-prefix"}
_SOURCE = 'def f():\n    import os\n    print(os, f"x")\n'


class _Run(NamedTuple):
    code: int
    reports: list[str]
    source: str


class TestCommandLine:
    def test_first_reporting_detector_ends_the_run(self, tmp_path: Path):
        run = self._run(tmp_path, (_LOCAL_IMPORTS, _PRINT))
        assert run.reports == ["Local import detected"]
        assert run.code == 1

    def test_modifiers_read_from_a_file(self, tmp_path: Path):
        modifiers = tmp_path / "modifiers.json"
        modifiers.write_text(json.dumps([_LOCAL_IMPORTS, _PRINT]))
        sample = tmp_path / "sample.py"
        sample.write_text(_SOURCE)
        completed = CliModifier.run_cli(
            ("--modifiers", str(modifiers), sample.name), cwd=tmp_path
        )
        assert completed.returncode == 1
        assert "Local import detected" in completed.stdout

    def test_every_detector_runs_without_agito(self, tmp_path: Path):
        run = self._run(
            tmp_path,
            (_LOCAL_IMPORTS, _PRINT),
            ("--convert_to_agito", "False"),
        )
        assert run.reports == [
            "Local import detected",
            "print usage detected",
        ]

    @pytest.mark.parametrize(
        ("fixer", "removed"),
        (
            (_REMOVE_F_PREFIX, 'f"x"'),
            ({"type": "local-imports-to-top"}, "    import os"),
        ),
    )
    def test_fixers_run_after_a_detector_reports(
        self, tmp_path: Path, fixer: Mapping[str, object], removed: str
    ):
        run = self._run(tmp_path, (fixer, _LOCAL_IMPORTS))
        assert run.reports[0] == "Local import detected"
        assert removed not in run.source
        assert run.code == 1

    def test_nested_agito_is_checked_and_fixed(self, tmp_path: Path):
        agito = {
            "type": "agito",
            "modifiers": [_LOCAL_IMPORTS, _REMOVE_F_PREFIX],
        }
        run = self._run(tmp_path, (agito,))
        assert run.reports[0] == "Local import detected"
        assert 'f"x"' not in run.source

    def test_fixer_alone_reports_modification(self, tmp_path: Path):
        run = self._run(tmp_path, (_REMOVE_F_PREFIX,))
        assert run.code == 1
        assert 'f"x"' not in run.source

    def test_clean_run_succeeds(self, tmp_path: Path):
        run = self._run(
            tmp_path,
            (
                {
                    "type": "forbidden-functions",
                    "forbidden_functions": ["eval"],
                },
            ),
        )
        assert run.code == 0
        assert not run.reports

    def test_fixer_and_detector_run_in_one_configuration(
        self, tmp_path: Path
    ) -> None:
        source = tmp_path / "a.py"
        source.write_text("x = f'a'\nhasattr(x, 'b')\n")
        completed = CliModifier.run_cli((
            "--modifiers",
            json.dumps([
                _REMOVE_F_PREFIX,
                {
                    "type": "forbidden-functions",
                    "forbidden_functions": ["hasattr"],
                },
            ]),
            str(source),
        ))
        assert completed.returncode == 1
        assert source.read_text() == "x = 'a'\nhasattr(x, 'b')\n"
        assert f"{source}:2: hasattr usage detected" in completed.stdout

    def test_syntax_errors_are_reported_for_every_modifier(
        self, tmp_path: Path
    ) -> None:
        source = tmp_path / "a.py"
        source.write_text("def f(:\n")
        completed = CliModifier.run_cli(
            ("--modifiers", json.dumps([{"type": "mark-any"}]), str(source))
        )
        assert completed.returncode == 1
        assert f"{source}:1: Syntax error" in completed.stdout

    @pytest.mark.parametrize(
        ("modifiers", "message"),
        (
            ("not json", "--modifiers is not valid JSON"),
            (
                '[{"type": "nonexistent"}]',
                'unknown modifier type "nonexistent"',
            ),
            (
                '[{"type": "forbidden-functions"}]',
                "invalid configuration of forbidden-functions",
            ),
        ),
    )
    def test_invalid_configuration_exits_with_an_error(
        self, tmp_path: Path, modifiers: str, message: str
    ) -> None:
        source = tmp_path / "a.py"
        source.write_text("x = 1\n")
        completed = CliModifier.run_cli(
            ("--modifiers", modifiers, str(source))
        )
        assert completed.returncode == 2
        assert message in completed.stderr

    def test_listed_modifiers_cover_every_type(self) -> None:
        completed = CliModifier.run_cli(("--list-modifiers",))
        assert completed.returncode == 0
        assert {
            "agito",
            "local-imports",
            "local-imports-to-top",
            "generate-stubs",
        } <= set(completed.stdout.splitlines())

    @staticmethod
    def _run(
        root: Path,
        modifiers: Sequence[Mapping[str, object]],
        options: Sequence[str] = (),
    ) -> _Run:
        sample = root / "sample.py"
        sample.write_text(_SOURCE)
        result = CliModifier.run_cli(
            (
                "--modifiers",
                json.dumps(modifiers),
                *options,
                sample.name,
            ),
            cwd=root,
        )
        return _Run(
            result.returncode,
            [
                line.split(": ")[1]
                for line in result.stdout.splitlines()
                if ": " in line
            ],
            sample.read_text(),
        )
