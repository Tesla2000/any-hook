import json
from pathlib import Path

import pytest

from tests.modifiers._cli_modifier import CliModifier

_POST_EDIT = "--post-edit"
_VIOLATIONS_EXIT_CODE = 2
_ERROR_EXIT_CODE = 1
_MODIFIERS = json.dumps(
    [
        {"type": "remove-f-prefix"},
        {"type": "forbidden-functions", "forbidden_functions": ["hasattr"]},
        {"type": "check-untracked", "directories": ["src"]},
    ]
)
_PRE_COMMIT_CONFIG = f"""repos:
  - repo: https://github.com/Tesla2000/any-hook
    rev: v1
    hooks:
      - id: any-hook
        args: [--modifiers, '{_MODIFIERS}']
"""


def _payload(path: str, cwd: Path) -> str:
    return json.dumps(
        {
            "cwd": str(cwd),
            "tool_name": "Edit",
            "tool_input": {"file_path": path},
        }
    )


@pytest.fixture
def project(tmp_path: Path) -> Path:
    (tmp_path / ".pre-commit-config.yaml").write_text(_PRE_COMMIT_CONFIG)
    (tmp_path / "src").mkdir()
    return tmp_path


class TestPostEdit:
    def test_violations_are_printed_to_stderr(self, project: Path) -> None:
        (project / "src" / "a.py").write_text("hasattr(a, 'b')\n")
        completed = CliModifier.run_cli(
            (_POST_EDIT,),
            stdin=_payload("src/a.py", project),
        )
        assert completed.returncode == _VIOLATIONS_EXIT_CODE
        assert completed.stderr == (
            "src/a.py:1: hasattr usage detected: hasattr(a, 'b')\n"
        )
        assert not completed.stdout

    def test_absolute_paths_are_resolved_against_the_config(
        self, project: Path
    ) -> None:
        edited = project / "src" / "a.py"
        edited.write_text("hasattr(a, 'b')\n")
        completed = CliModifier.run_cli(
            (_POST_EDIT,),
            stdin=json.dumps({"tool_input": {"file_path": str(edited)}}),
        )
        assert completed.returncode == _VIOLATIONS_EXIT_CODE
        assert completed.stderr.startswith("src/a.py:1:")

    @pytest.mark.parametrize(
        ("name", "content"),
        (
            ("a.py", "x = 1\n"),
            ("notes.txt", "hasattr(a, 'b')\n"),
            ("missing.py", None),
        ),
    )
    def test_nothing_is_reported_for_clean_or_ignored_files(
        self, project: Path, name: str, content: str | None
    ) -> None:
        if content is not None:
            (project / "src" / name).write_text(content)
        completed = CliModifier.run_cli(
            (_POST_EDIT,),
            stdin=_payload(f"src/{name}", project),
        )
        assert completed.returncode == 0
        assert not completed.stderr

    def test_projects_without_a_config_are_ignored(
        self, tmp_path: Path
    ) -> None:
        (tmp_path / "a.py").write_text("hasattr(a, 'b')\n")
        completed = CliModifier.run_cli(
            (_POST_EDIT,),
            stdin=_payload("a.py", tmp_path),
        )
        assert completed.returncode == 0

    @pytest.mark.parametrize(
        ("payload", "message"),
        (
            ("not json", "not valid JSON"),
            (None, "syntax error"),
        ),
    )
    def test_failures_exit_with_an_error(
        self, project: Path, payload: str | None, message: str
    ) -> None:
        (project / "src" / "a.py").write_text("def f(:\n")
        completed = CliModifier.run_cli(
            (_POST_EDIT,),
            stdin=payload or _payload("src/a.py", project),
        )
        assert completed.returncode == _ERROR_EXIT_CODE
        assert message in completed.stderr
