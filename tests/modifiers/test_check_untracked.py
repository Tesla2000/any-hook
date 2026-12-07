import subprocess
from functools import partial
from pathlib import Path

import pytest

from any_hook.files_modifiers.output import RecordingOutput
from tests.modifiers._cli import CliDetector

CheckUntracked = partial(CliDetector, type="check-untracked")


@pytest.fixture
def repository(tmp_path: Path) -> Path:
    subprocess.run(("git", "init", "-q"), cwd=tmp_path, check=True)
    (tmp_path / "src").mkdir()
    (tmp_path / "docs").mkdir()
    return tmp_path


class TestCheckUntracked:
    def test_returns_true_when_untracked_files_exist(self, repository: Path):
        (repository / "src" / "new_file.py").write_text("")
        recorder = RecordingOutput()
        modifier = CheckUntracked(directories=("src",), outputs=(recorder,))
        assert modifier.run_in(repository)
        assert recorder.messages == [
            "Untracked files found:",
            "src/new_file.py",
        ]

    def test_returns_false_when_no_untracked_files(self, repository: Path):
        assert not CheckUntracked(directories=("src",)).run_in(repository)

    def test_returns_false_for_staged_files(self, repository: Path):
        (repository / "src" / "staged.py").write_text("")
        subprocess.run(("git", "add", "src"), cwd=repository, check=True)
        assert not CheckUntracked(directories=("src",)).run_in(repository)

    def test_does_not_stage_files(self, repository: Path):
        (repository / "src" / "new.py").write_text("")
        CheckUntracked(directories=("src",)).run_in(repository)
        staged = subprocess.run(
            ("git", "ls-files"),
            cwd=repository,
            capture_output=True,
            text=True,
            check=True,
        )
        assert not staged.stdout

    def test_checks_all_directories(self, repository: Path):
        (repository / "docs" / "new.md").write_text("")
        assert CheckUntracked(directories=("src", "docs")).run_in(repository)

    def test_ignores_files_outside_directories(self, repository: Path):
        (repository / "docs" / "new.md").write_text("")
        assert not CheckUntracked(directories=("src",)).run_in(repository)

    def test_resolves_directories_from_git_root(self, repository: Path):
        (repository / "src" / "new.py").write_text("")
        assert CheckUntracked(directories=("src",)).run_in(repository / "docs")
