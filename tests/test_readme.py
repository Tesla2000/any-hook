from pathlib import Path

from tests.modifiers._cli_modifier import CliModifier

_README = Path(__file__).parent.parent / "README.md"


class TestReadme:
    def test_all_modifiers_have_readme_section(self) -> None:
        headings = {
            line.lstrip("# ").strip()
            for line in _README.read_text().splitlines()
            if line.startswith("### ")
        }
        modifiers = CliModifier.run_cli(
            ("--list-modifiers",)
        ).stdout.splitlines()
        assert modifiers
        assert set(modifiers) <= headings
