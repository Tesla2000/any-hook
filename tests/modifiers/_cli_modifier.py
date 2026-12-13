import json
import os
import re
import shutil
import subprocess
import sysconfig
from collections.abc import Iterable, Mapping, Sequence
from pathlib import Path
from tempfile import TemporaryDirectory
from typing import ClassVar

from pydantic import BaseModel, ConfigDict

from tests.modifiers._file_data import FileData
from tests.modifiers._recording_output import RecordingOutput

_VIOLATIONS_EXIT_CODE = 1
_CLEAN_EXIT_CODE = 0
_MODIFIED_LINE = re.compile(r"^File .* was modified$")


class CliModifier(BaseModel):
    EXECUTABLE_NAME: ClassVar[str] = "any-hook"
    EXECUTABLE_ENVIRONMENT_VARIABLE: ClassVar[str] = "ANY_HOOK"

    model_config = ConfigDict(extra="allow")

    type: str
    outputs: tuple[RecordingOutput, ...] = ()

    @classmethod
    def executable(cls) -> Path:
        override = os.environ.get(cls.EXECUTABLE_ENVIRONMENT_VARIABLE)
        if override:
            return Path(override)
        found = shutil.which(
            cls.EXECUTABLE_NAME,
            path=os.pathsep.join(
                (sysconfig.get_path("scripts"), os.environ["PATH"])
            ),
        )
        assert found is not None, f"{cls.EXECUTABLE_NAME} is not installed"
        return Path(found)

    @classmethod
    def run_cli(
        cls,
        arguments: Sequence[str],
        cwd: Path | None = None,
        stdin: str | None = None,
        pythonpath: Path | None = None,
        environment: Mapping[str, str] | None = None,
    ) -> subprocess.CompletedProcess[str]:
        return subprocess.run(
            (cls.executable(), *arguments),
            input=stdin,
            capture_output=True,
            text=True,
            encoding="utf-8",
            cwd=cwd,
            env=cls._environment(pythonpath, environment),
            check=False,
        )

    @staticmethod
    def _environment(
        pythonpath: Path | None, environment: Mapping[str, str] | None
    ) -> Mapping[str, str] | None:
        if pythonpath is None and environment is None:
            return None
        return {
            **os.environ,
            **({} if pythonpath is None else {"PYTHONPATH": str(pythonpath)}),
            **(environment or {}),
        }

    def payload(self) -> Mapping[str, object]:
        return {
            "type": self.type,
            **{
                key: self._plain(value)
                for key, value in (self.model_extra or {}).items()
            },
        }

    def modify(
        self,
        data: Iterable[FileData],
        project: Path | None = None,
        environment: Mapping[str, str] | None = None,
    ) -> bool:
        files = tuple(data)
        if project is not None:
            for file in files:
                target = project / file.path
                target.parent.mkdir(parents=True, exist_ok=True)
                if not target.exists():
                    target.write_text(file.content)
            return self._run(
                tuple(file.path for file in files),
                project,
                project,
                environment,
            )
        virtual = [
            file
            for file in files
            if not file.path.is_absolute() and not file.path.exists()
        ]
        for file in files:
            if file not in virtual:
                file.path.parent.mkdir(parents=True, exist_ok=True)
                file.path.write_text(file.content)
        if not virtual:
            return self._run(tuple(file.path for file in files), None)
        with TemporaryDirectory() as directory:
            root = Path(directory)
            for file in virtual:
                (root / file.path).parent.mkdir(parents=True, exist_ok=True)
                (root / file.path).write_text(file.content)
            return self._run(tuple(file.path for file in files), root)

    def run_in(self, cwd: Path) -> bool:
        return self._run((), cwd)

    def _run(
        self,
        paths: Sequence[Path],
        cwd: Path | None,
        project: Path | None = None,
        environment: Mapping[str, str] | None = None,
    ) -> bool:
        completed = self.run_cli(
            (
                "--modifiers",
                json.dumps([self.payload()], default=str),
                *map(str, paths),
            ),
            cwd=cwd,
            pythonpath=project,
            environment=environment,
        )
        if completed.returncode not in (
            _CLEAN_EXIT_CODE,
            _VIOLATIONS_EXIT_CODE,
        ):
            raise subprocess.CalledProcessError(
                completed.returncode,
                self.type,
                completed.stdout,
                completed.stderr,
            )
        lines = completed.stdout.splitlines()
        for recorder in self.outputs:
            recorder.messages.extend(lines)
        detector_lines = [
            line for line in lines if not _MODIFIED_LINE.match(line)
        ]
        for recorder in self._nested_recorders():
            recorder.messages.extend(detector_lines)
        return completed.returncode == _VIOLATIONS_EXIT_CODE

    def _nested_recorders(self) -> Sequence[RecordingOutput]:
        nested = [
            modifier
            for value in (self.model_extra or {}).values()
            for modifier in self._modifiers_in(value)
        ]
        return [
            recorder
            for modifier in nested
            for recorder in (*modifier.outputs, *modifier._nested_recorders())
        ]

    @classmethod
    def _modifiers_in(cls, value: object) -> Sequence["CliModifier"]:
        if isinstance(value, CliModifier):
            return [value]
        if isinstance(value, (tuple, list)):
            return [
                modifier
                for item in value
                for modifier in cls._modifiers_in(item)
            ]
        return []

    @classmethod
    def _plain(cls, value: object) -> object:
        if isinstance(value, CliModifier):
            return value.payload()
        if isinstance(value, (tuple, list)):
            return [cls._plain(item) for item in value]
        return value
