import json
from collections.abc import Sequence
from pathlib import Path

import pytest

from tests.modifiers._cli_modifier import CliModifier

_WORKFLOW = Path(".github/workflows/workflow.yml")
_OUTPUT = Path(".env.example")
_UPDATE_MESSAGE = f"Updated {_OUTPUT} with 1 new environment variable(s)"
_LEN_AS_BOOL = {"type": "len-as-bool"}
_WORKFLOW_ENV_TO_EXAMPLE = {
    "type": "workflow-env-to-example",
    "workflow_paths": [str(_WORKFLOW)],
    "output_path": str(_OUTPUT),
}


class TestAgitoGlobalModifiers:
    @pytest.mark.parametrize(
        "companions", ((), (_LEN_AS_BOOL,)), ids=("alone", "with-fixer")
    )
    def test_workflow_env_to_example_runs_once_for_multiple_files(
        self, tmp_path: Path, companions: Sequence[object]
    ) -> None:
        (tmp_path / _WORKFLOW).parent.mkdir(parents=True)
        (tmp_path / _WORKFLOW).write_text(
            "name: test\nenv:\n  VARIABLE: value\njobs: {}\n"
        )
        files = ("a.py", "b.py")
        for name in files:
            (tmp_path / name).write_text("x = 1\n")
        agito = {
            "type": "agito",
            "modifiers": [*companions, _WORKFLOW_ENV_TO_EXAMPLE],
        }
        completed = CliModifier.run_cli(
            ("--modifiers", json.dumps([agito]), *files), cwd=tmp_path
        )
        assert completed.stdout.splitlines() == [_UPDATE_MESSAGE]
        assert (tmp_path / _OUTPUT).read_text() == (
            f"# From: {_WORKFLOW}\nVARIABLE=value\n"
        )
