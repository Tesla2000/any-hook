from functools import partial
from pathlib import Path
from textwrap import dedent

from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

StaticMethodClassReference = partial(
    CliModifier, type="static-method-class-reference"
)

RUN_MESSAGE = (
    "test.py:3: static method run references its class Slots; "
    "use a classmethod with cls"
)


class TestStaticMethodClassReference:
    def test_calling_sibling_by_class_name_reports_method_and_class(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots.other(value)

                @staticmethod
                def other(value):
                    return value
        """).lstrip()
        assert self._messages(code) == [RUN_MESSAGE]

    def test_isinstance_of_own_class_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return isinstance(value, Slots)
        """).lstrip()
        assert self._messages(code) == []

    def test_construction_of_own_class_reports_method_and_class(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots(value)
        """).lstrip()
        assert self._messages(code) == [RUN_MESSAGE]

    def test_building_slots_reports_only_the_method_referencing_its_class(
        self,
    ):
        code = dedent("""
            class BuildingSlots(BaseModel):
                @staticmethod
                def place_finished_buildings(buildings, finished):
                    result = buildings
                    for building in finished:
                        result = BuildingSlots.place_building(result, building)
                    return result

                @staticmethod
                def find_slot_index(slots, building):
                    return next(
                        (i for i, s in enumerate(slots) if isinstance(s, Building)),
                        None,
                    )
        """).lstrip()
        assert self._messages(code) == [
            "test.py:3: static method place_finished_buildings references its "
            "class BuildingSlots; use a classmethod with cls"
        ]

    def test_classmethod_using_cls_no_violation(self):
        code = dedent("""
            class Slots:
                @classmethod
                def run(cls, value):
                    return cls.other(value)
        """).lstrip()
        assert self._messages(code) == []

    def test_static_method_without_class_name_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return value + 1
        """).lstrip()
        assert self._messages(code) == []

    def test_other_class_reference_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Other.helper(value) if isinstance(value, Other) else None
        """).lstrip()
        assert self._messages(code) == []

    def test_attribute_and_keyword_named_like_class_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return build(Slots=value.Slots)
        """).lstrip()
        assert self._messages(code) == []

    def test_nested_class_shadowing_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run():
                    class Inner:
                        x = Slots
                    return Inner
        """).lstrip()
        assert self._messages(code) == []

    def test_nested_class_method_belongs_to_nested_class(self):
        code = dedent("""
            class Outer:
                class Inner:
                    @staticmethod
                    def run():
                        return Outer.x
        """).lstrip()
        assert self._messages(code) == []

    def test_ignore_comment_suppresses_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod  # ignore
                def run(value):
                    return Slots.other(value)
        """).lstrip()
        assert self._messages(code) == []

    def test_excluded_path_skipped(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots.other(value)
        """).lstrip()
        assert self._messages(code, excluded_paths=("test.py",)) == []

    def test_excluded_line_skipped(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots.other(value)
        """).lstrip()
        assert self._messages(code, excluded_lines=("test.py:2-3",)) == []

    def _messages(self, code: str, **options: tuple[str, ...]) -> list[str]:
        recorder = RecordingOutput()
        StaticMethodClassReference(outputs=(recorder,), **options).modify(
            [self._file_data(code)]
        )
        return recorder.messages

    @staticmethod
    def _file_data(code: str) -> FileData:
        return FileData(path=Path("test.py"), content=code)
