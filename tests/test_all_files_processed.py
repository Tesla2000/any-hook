from pathlib import Path

from libcst import parse_module

from any_hook import FileData
from any_hook.files_modifiers.output import RecordingOutput
from tests.modifiers._cli import CliDetector


def _make_file(name: str, code: str) -> FileData:
    return FileData(path=Path(name), content=code, module=parse_module(code))


class TestAllFilesProcessed:
    def test_all_files_checked_when_first_has_violation(self):
        violation_code = "hasattr(obj, 'x')\n"
        files = (
            _make_file("a.py", violation_code),
            _make_file("b.py", violation_code),
            _make_file("c.py", "x = 1\n"),
        )
        recorder = RecordingOutput()
        CliDetector(
            type="forbidden-functions",
            forbidden_functions=(hasattr.__name__,),
            outputs=(recorder,),
        ).modify(files)
        assert [message.split(":")[0] for message in recorder.messages] == [
            "a.py",
            "b.py",
        ]
