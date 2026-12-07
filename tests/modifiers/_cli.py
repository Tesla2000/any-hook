from pathlib import Path
from typing import ClassVar

from any_hook._native import find_executable
from any_hook.files_modifiers.native_detector import NativeDetector


class CliDetector(NativeDetector):
    EXECUTABLE: ClassVar[Path] = find_executable()

    def run_in(self, cwd: Path) -> bool:
        return self._run((), cwd)
