from functools import partial
from pathlib import Path

from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

SmallPackageCheck = partial(CliModifier, type="small-package-check")


class TestSmallPackageCheck:
    def test_reports_package_with_only_init(self, tmp_path: Path):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(outputs=(recorder,))
        assert modifier.modify(self._package(), project=tmp_path)
        assert recorder.messages == [self._message(0)]

    def test_reports_package_with_init_and_one_other_file(
        self, tmp_path: Path
    ):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(outputs=(recorder,))
        assert modifier.modify(self._package("mod.py"), project=tmp_path)
        assert recorder.messages == [self._message(1)]

    def test_ignores_package_with_two_other_files(self, tmp_path: Path):
        assert not SmallPackageCheck().modify(
            self._package("a.py", "b.py"), project=tmp_path
        )

    def test_counts_only_python_files(self, tmp_path: Path):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(outputs=(recorder,))
        assert modifier.modify(
            self._package("a.py", "data.txt", "stub.pyi"), project=tmp_path
        )
        assert recorder.messages == [self._message(1)]

    def test_max_other_files_is_configurable(self, tmp_path: Path):
        recorder = RecordingOutput()
        modifier = SmallPackageCheck(max_other_files=2, outputs=(recorder,))
        assert modifier.modify(self._package("a.py", "b.py"), project=tmp_path)
        assert recorder.messages == [self._message(2)]

    @staticmethod
    def _package(*modules: str) -> tuple[FileData, ...]:
        init = FileData(path=Path("pkg") / "__init__.py", content="")
        others = tuple(
            FileData(path=Path("pkg") / module, content="")
            for module in modules
        )
        return (init, *others)

    @staticmethod
    def _message(count: int) -> str:
        return (
            f"pkg: package has {count} other .py file(s) "
            "besides __init__.py"
        )
