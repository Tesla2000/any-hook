import subprocess
from collections.abc import Iterable
from typing import Literal

from pydantic import Field

from any_hook._file_data import FileData
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import BaseModifierType


class CheckUntracked(Modifier):
    """Checks for untracked files in specified directories.

    Returns True (exit code 1) if any untracked files are found in the
    configured directories, False otherwise. Useful as a pre-commit guard
    to ensure new files are explicitly staged before committing.

    Examples:
        Configuration:
            >>> modifier = CheckUntracked(directories=("src",))
            >>> modifier = CheckUntracked(directories=("src", "docs"))

    Note:
        Ignores FileData input — operates directly on the git index via
        subprocess. Does not stage any files.
    """

    type: Literal[BaseModifierType.check_untracked] = (
        BaseModifierType.check_untracked
    )
    directories: tuple[str, ...] = Field(
        min_length=1,
        description="Directories (relative to repo root) to check for untracked files.",
    )

    def modify(self, data: Iterable[FileData]) -> bool:
        untracked = self._untracked_files()
        if untracked:
            self._output("Untracked files found:\n" + "\n".join(untracked))
        return bool(untracked)

    def _git_root(self) -> str:
        return subprocess.run(
            ["git", "rev-parse", "--show-toplevel"],
            capture_output=True,
            text=True,
            check=True,
        ).stdout.strip()

    def _untracked_files(self) -> list[str]:
        result = subprocess.run(
            [
                "git",
                "ls-files",
                "--others",
                "--exclude-standard",
                "-z",
                "--",
                *self.directories,
            ],
            capture_output=True,
            text=True,
            check=True,
            cwd=self._git_root(),
        ).stdout
        return [f for f in result.split("\0") if f]
