from functools import partial
from pathlib import Path

from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

SmallPackageCheck = partial(CliModifier, type="small-package-check")
MESSAGE = "pkg: folder contains only python files"


class TestSmallPackageCheck:
    def test_marks_folder_when_only_init_present(self, tmp_path: Path):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(outputs=(recorder,))
        assert modifier.modify(
            self._make_folder("__init__.py"), project=tmp_path
        )
        assert recorder.messages == [MESSAGE]

    def test_marks_folder_when_single_python_file_present(
        self, tmp_path: Path
    ):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(outputs=(recorder,))
        assert modifier.modify(self._make_folder("mod.py"), project=tmp_path)
        assert recorder.messages == [MESSAGE]

    def test_marks_folder_when_init_and_one_python_file_present(
        self, tmp_path: Path
    ):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(outputs=(recorder,))
        assert modifier.modify(
            self._make_folder("__init__.py", "mod.py"), project=tmp_path
        )
        assert recorder.messages == [MESSAGE]

    def test_skips_folder_with_two_python_files(self, tmp_path: Path):
        assert not SmallPackageCheck().modify(
            self._make_folder("a.py", "b.py"), project=tmp_path
        )

    def test_skips_folder_with_non_python_file(self, tmp_path: Path):
        assert not SmallPackageCheck().modify(
            self._make_folder("mod.py", "data.txt"), project=tmp_path
        )

    def test_marks_folder_when_max_other_files_allows_two(
        self, tmp_path: Path
    ):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(max_other_files=2, outputs=(recorder,))
        assert modifier.modify(
            self._make_folder("a.py", "b.py"), project=tmp_path
        )
        assert recorder.messages == [MESSAGE]

    @staticmethod
    def _make_folder(*files: str) -> tuple[FileData, ...]:
        return tuple(
            FileData(path=Path("pkg") / file, content="") for file in files
        )
