from pathlib import Path

from any_hook.files_modifiers._modifier_type import BaseModifierType

_README = Path(__file__).parent.parent / "README.md"


class TestReadme:
    def test_all_modifiers_have_readme_section(self):
        headings = {
            line.lstrip("# ").strip()
            for line in _README.read_text().splitlines()
            if line.startswith("### ")
        }
        for modifier_type in BaseModifierType:
            assert modifier_type.value in headings
