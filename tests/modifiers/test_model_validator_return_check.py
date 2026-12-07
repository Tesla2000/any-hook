import re
from functools import partial
from pathlib import Path
from textwrap import dedent

from libcst import parse_module

from any_hook import FileData
from tests.modifiers._base import RecordingOutput
from tests.modifiers._cli import CliDetector

ModelValidatorReturnCheck = partial(
    CliDetector, type="model-validator-return-check"
)


class TestModelValidatorReturnCheck:
    def test_no_return_is_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    if self.a > self.b:
                        raise ValueError("a > b")
        """).lstrip()
        assert self._check(code)

    def test_return_self_no_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    return self
        """).lstrip()
        assert not self._check(code)

    def test_return_inside_branch_no_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="before")
                @classmethod
                def check(cls, data):
                    if data:
                        return data
                    raise ValueError("empty")
        """).lstrip()
        assert not self._check(code)

    def test_bare_return_is_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    if self.a:
                        return
                    self.b = 1
        """).lstrip()
        assert self._check(code)

    def test_bare_return_alongside_value_return_is_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    if self.a:
                        return
                    self.b = 1
                    return self
        """).lstrip()
        assert self._check(code)

    def test_return_only_in_nested_function_is_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    def helper():
                        return self
                    helper()
        """).lstrip()
        assert self._check(code)

    def test_return_only_in_nested_class_is_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    class Helper:
                        def get(self):
                            return 1
                    Helper()
        """).lstrip()
        assert self._check(code)

    def test_attribute_decorator_is_checked(self):
        code = dedent("""
            class Model(BaseModel):
                @pydantic.model_validator(mode="after")
                def check(self):
                    pass
        """).lstrip()
        assert self._check(code)

    def test_called_callable_decorator_not_checked(self):
        code = dedent("""
            from pydantic import model_validator
            class Model(BaseModel):
                @get_validator()(mode="after")
                def check(self):
                    pass
        """).lstrip()
        assert not self._check(code)

    def test_bare_model_validator_decorator_not_checked(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator
                def check(self):
                    pass
        """).lstrip()
        assert not self._check(code)

    def test_other_decorator_not_checked(self):
        code = dedent("""
            from pydantic import model_validator
            class Model(BaseModel):
                @field_validator("name")
                def check(cls, v):
                    pass
        """).lstrip()
        assert not self._check(code)

    def test_model_validator_not_in_content_skipped(self):
        code = "x: int = 1\n"
        assert not self._check(code)

    def test_ignore_comment_suppresses_violation(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")  # ignore
                def check(self):
                    pass
        """).lstrip()
        assert not self._check(code)

    def test_excluded_path_skipped(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    pass
        """).lstrip()
        modifier = ModelValidatorReturnCheck(excluded_paths=("test.py",))
        assert not modifier.modify([self._file_data(code)])

    def test_excluded_line_skipped(self):
        code = dedent("""
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    pass
        """).lstrip()
        modifier = ModelValidatorReturnCheck(excluded_lines=("test.py:2-3",))
        assert not modifier.modify([self._file_data(code)])

    def test_output_includes_line_number_and_name(self):
        code = dedent("""
            from pydantic import model_validator
            class Model(BaseModel):
                @model_validator(mode="after")
                def check(self):
                    pass
        """).lstrip()
        recorder = RecordingOutput()
        ModelValidatorReturnCheck(outputs=(recorder,)).modify(
            [self._file_data(code)]
        )
        assert re.match(
            r"test\.py:\d+: model_validator check ", recorder.messages[0]
        )

    def _check(self, code: str) -> bool:
        return ModelValidatorReturnCheck().modify([self._file_data(code)])

    @staticmethod
    def _file_data(code: str) -> FileData:
        return FileData(
            path=Path("test.py"), content=code, module=parse_module(code)
        )
