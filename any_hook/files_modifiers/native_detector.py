import json
from collections.abc import Iterable, Sequence
from pathlib import Path

from pydantic import ConfigDict

from any_hook._file_data import FileData
from any_hook._native import NativeDetectorError, run_native
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._native_detector_type import NativeDetectorType

_VIOLATIONS_EXIT_CODE = 1
_CLEAN_EXIT_CODE = 0


class NativeDetector(Modifier):
    """Runs one of the detectors implemented by the native binary.

    The detector options (everything besides ``outputs``) are forwarded to the
    ``any-hook-detectors`` executable together with the content of the files,
    each line it prints is a violation and is passed to ``outputs``.
    """

    model_config = ConfigDict(extra="allow")

    type: NativeDetectorType

    def modify(self, data: Iterable[FileData]) -> bool:
        return self._run(tuple(data), None)

    def _run(self, files: Sequence[FileData], cwd: Path | None) -> bool:
        configuration = self.model_dump(
            mode="json", exclude={"outputs"}, exclude_unset=True
        )
        contents = [
            {"path": str(file_data.path), "content": file_data.content}
            for file_data in files
        ]
        completed = run_native(
            (
                "--modifiers",
                json.dumps([configuration]),
                "--contents-from-stdin",
            ),
            stdin=json.dumps(contents),
            cwd=cwd,
        )
        if completed.returncode not in (
            _CLEAN_EXIT_CODE,
            _VIOLATIONS_EXIT_CODE,
        ):
            raise NativeDetectorError(
                f"{self.type} failed with exit code {completed.returncode}: "
                f"{completed.stderr.strip()}"
            )
        for line in completed.stdout.split("\n")[:-1]:
            self._output(line)
        return completed.returncode == _VIOLATIONS_EXIT_CODE
