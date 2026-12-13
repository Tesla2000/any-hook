from collections.abc import Iterator
from contextlib import contextmanager
from pathlib import Path
from tempfile import TemporaryDirectory

from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData
from tests.modifiers._recording_output import RecordingOutput

__all__ = ["RecordingOutput", "TransformerTestCase"]


class TransformerTestCase:
    _project: Path | None = None

    def _modifier(self) -> CliModifier:
        raise NotImplementedError

    @contextmanager
    def _project_at(self, project: Path) -> Iterator[None]:
        self._project = project
        yield
        self._project = None

    def _transform(
        self, code: str, modifier: CliModifier | None = None
    ) -> str:
        with TemporaryDirectory() as directory:
            path = Path(directory) / "test.py"
            path.write_text(code)
            (modifier or self._modifier()).modify(
                [FileData(path=path, content=code)], project=self._project
            )
            return path.read_text()

    def _assert_transformation(self, original: str, expected: str) -> None:
        assert self._transform(original) == expected

    def _assert_no_transformation(self, code: str) -> None:
        self._assert_transformation(code, code)
