import re
from functools import partial
from pathlib import Path
from textwrap import dedent

from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

StaticMethodClassReference = partial(
    CliModifier, type="static-method-class-reference"
)


class TestStaticMethodClassReference:
    def test_calling_sibling_by_class_name_is_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots.other(value)

                @staticmethod
                def other(value):
                    return value
        """).lstrip()
        assert self._check(code)

    def test_isinstance_of_own_class_is_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return isinstance(value, Slots)
        """).lstrip()
        assert self._check(code)

    def test_building_slots_example_is_violation(self):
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
        recorder = RecordingOutput()
        StaticMethodClassReference(outputs=(recorder,)).modify(
            [self._file_data(code)]
        )
        assert len(recorder.messages) == 1

    def test_classmethod_using_cls_no_violation(self):
        code = dedent("""
            class Slots:
                @classmethod
                def run(cls, value):
                    return cls.other(value)
        """).lstrip()
        assert not self._check(code)

    def test_static_method_without_class_name_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return value + 1
        """).lstrip()
        assert not self._check(code)

    def test_other_class_reference_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Other.helper(value) if isinstance(value, Other) else None
        """).lstrip()
        assert not self._check(code)

    def test_attribute_and_keyword_named_like_class_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return build(Slots=value.Slots)
        """).lstrip()
        assert not self._check(code)

    def test_nested_class_shadowing_no_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run():
                    class Inner:
                        x = Slots
                    return Inner
        """).lstrip()
        assert not self._check(code)

    def test_nested_class_method_belongs_to_nested_class(self):
        code = dedent("""
            class Outer:
                class Inner:
                    @staticmethod
                    def run():
                        return Outer.x
        """).lstrip()
        assert not self._check(code)

    def test_ignore_comment_suppresses_violation(self):
        code = dedent("""
            class Slots:
                @staticmethod  # ignore
                def run(value):
                    return Slots.other(value)
        """).lstrip()
        assert not self._check(code)

    def test_excluded_path_skipped(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots.other(value)
        """).lstrip()
        modifier = StaticMethodClassReference(excluded_paths=("test.py",))
        assert not modifier.modify([self._file_data(code)])

    def test_excluded_line_skipped(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots.other(value)
        """).lstrip()
        modifier = StaticMethodClassReference(excluded_lines=("test.py:2-3",))
        assert not modifier.modify([self._file_data(code)])

    def test_output_includes_line_number_and_names(self):
        code = dedent("""
            class Slots:
                @staticmethod
                def run(value):
                    return Slots.other(value)
        """).lstrip()
        recorder = RecordingOutput()
        StaticMethodClassReference(outputs=(recorder,)).modify(
            [self._file_data(code)]
        )
        assert re.match(
            r"test\.py:3: static method run references its class Slots",
            recorder.messages[0],
        )

    def _check(self, code: str) -> bool:
        return StaticMethodClassReference().modify([self._file_data(code)])

    @staticmethod
    def _file_data(code: str) -> FileData:
        return FileData(path=Path("test.py"), content=code)
