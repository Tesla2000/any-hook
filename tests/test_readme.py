import subprocess
from pathlib import Path

from any_hook.files_modifiers._modifier_type import BaseModifierType
from tests.modifiers._cli import CliDetector

_README = Path(__file__).parent.parent / "README.md"


class TestReadme:
    def test_all_modifiers_have_readme_section(self):
        headings = {
            line.lstrip("# ").strip()
            for line in _README.read_text().splitlines()
            if line.startswith("### ")
        }
        detectors = subprocess.run(
            (CliDetector.EXECUTABLE, "--list-detectors"),
            capture_output=True,
            text=True,
            check=True,
        ).stdout.splitlines()
        assert detectors
        assert {*BaseModifierType, *detectors} <= headings
