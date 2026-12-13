from pathlib import Path
from typing import NamedTuple


class FileData(NamedTuple):
    path: Path
    content: str
