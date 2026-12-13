import json
import os
import stat
import sys
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import ClassVar, Self

from pydantic import BaseModel, ConfigDict

_SCRIPT = """#!{interpreter}
import json
import os
import sys
from pathlib import Path

arguments = sys.argv[1:]
position = arguments.index("-o")
output = Path(arguments[position + 1])
state = Path(os.environ["{state_variable}"])
with (state / "{calls_file}").open("a") as handle:
    handle.write(json.dumps(arguments) + "\\n")
stubs_file = state / "{stubs_file}"
stubs = json.loads(stubs_file.read_text()) if stubs_file.exists() else {{}}
for name, content in stubs.items():
    target = output / name
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(content)
"""


class FakeStubgen(BaseModel):
    STATE_VARIABLE: ClassVar[str] = "FAKE_STUBGEN_STATE"
    CALLS_FILE: ClassVar[str] = "calls.jsonl"
    STUBS_FILE: ClassVar[str] = "stubs.json"
    EXECUTABLE_NAME: ClassVar[str] = "stubgen"

    model_config = ConfigDict(frozen=True)

    directory: Path

    @classmethod
    def install(cls, directory: Path) -> Self:
        (directory / "bin").mkdir(parents=True)
        (directory / "state").mkdir()
        executable = directory / "bin" / cls.EXECUTABLE_NAME
        executable.write_text(
            _SCRIPT.format(
                interpreter=sys.executable,
                state_variable=cls.STATE_VARIABLE,
                calls_file=cls.CALLS_FILE,
                stubs_file=cls.STUBS_FILE,
            )
        )
        executable.chmod(executable.stat().st_mode | stat.S_IXUSR)
        return cls(directory=directory)

    def write_stubs(self, stubs: Mapping[str, str]) -> None:
        (self.directory / "state" / self.STUBS_FILE).write_text(
            json.dumps(stubs)
        )

    def calls(self) -> Sequence[Sequence[str]]:
        calls_file = self.directory / "state" / self.CALLS_FILE
        return [
            json.loads(line)
            for line in (
                calls_file.read_text().splitlines()
                if calls_file.exists()
                else ()
            )
        ]

    def environment(self) -> Mapping[str, str]:
        return {
            "PATH": os.pathsep.join(
                (str(self.directory / "bin"), os.environ["PATH"])
            ),
            self.STATE_VARIABLE: str(self.directory / "state"),
        }
