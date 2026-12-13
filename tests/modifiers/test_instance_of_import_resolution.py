from collections.abc import Mapping
from functools import partial
from pathlib import Path
from textwrap import dedent
from types import MappingProxyType

import pytest

from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

InstanceOfPydanticModelDetector = partial(
    CliModifier, type="instance-of-pydantic-model-detector"
)

_MODEL = dedent("""
    from pydantic import BaseModel
    class Model(BaseModel):
        pass
""").lstrip()
_NO_FILES: Mapping[str, str] = MappingProxyType({})
_MODELS: Mapping[str, str] = MappingProxyType({"models.py": _MODEL})


class TestInstanceOfImportResolution:
    @pytest.mark.parametrize(
        ("files", "imports", "name"),
        (
            (_MODELS, "from models import Model", "Model"),
            (_MODELS, "from models import Model as M", "M"),
            (
                {
                    "base.py": dedent("""
                        from pydantic import BaseModel
                        class CommonBase(BaseModel):
                            pass
                    """).lstrip(),
                    "models.py": dedent("""
                        from base import CommonBase
                        class Model(CommonBase):
                            pass
                    """).lstrip(),
                },
                "from models import Model",
                "Model",
            ),
            (_NO_FILES, "from pydantic import BaseModel as X", "X"),
            (_MODELS, "import models", "models.Model"),
            (
                {
                    "pkg/__init__.py": "",
                    "pkg/sub/__init__.py": "",
                    "pkg/sub/models.py": _MODEL,
                },
                "from pkg.sub.models import Model",
                "Model",
            ),
            (_MODELS, "x = 1\nfrom models import Model", "Model"),
            (_MODELS, "from os import *\nfrom models import Model", "Model"),
            (
                _MODELS,
                "from os import path\nfrom models import Model",
                "Model",
            ),
            (
                {"models.py": f"class Other:\n    pass\n{_MODEL}"},
                "from models import Other, Model",
                "Model",
            ),
        ),
    )
    def test_resolves_pydantic_model(
        self,
        tmp_path: Path,
        files: Mapping[str, str],
        imports: str,
        name: str,
    ):
        self._write(tmp_path, files)
        assert self._detects(tmp_path, imports, name)

    @pytest.mark.parametrize(
        ("files", "imports", "name"),
        (
            ({"extra/models.py": _MODEL}, "from models import Model", "Model"),
            (_NO_FILES, "from sys import implementation as X", "X"),
            (
                {
                    "a.py": (
                        "from b import ClsB\nclass ClsA(ClsB):\n    pass\n"
                    ),
                    "b.py": (
                        "from a import ClsA\nclass ClsB(ClsA):\n    pass\n"
                    ),
                },
                "from a import ClsA",
                "ClsA",
            ),
            (_NO_FILES, "", "NotDefined"),
            (
                _NO_FILES,
                "class A:\n    pass\nclass Model(A, External):\n    pass",
                "Model",
            ),
            (_NO_FILES, "import models\nclass Foo(models):\n    pass", "Foo"),
            (_NO_FILES, "import os", "models.Model"),
            (_NO_FILES, "import missing_models", "missing_models.Model"),
            (_NO_FILES, "from missing_pkg.sub import Something", "Something"),
        ),
    )
    def test_does_not_report_unresolved_name(
        self,
        tmp_path: Path,
        files: Mapping[str, str],
        imports: str,
        name: str,
    ):
        self._write(tmp_path, files)
        assert not self._detects(tmp_path, imports, name)

    @pytest.mark.parametrize(
        ("files", "usage", "imports"),
        (
            (
                {"a/models.py": _MODEL},
                "a/b/usage.py",
                "from ..models import Model",
            ),
            (
                {"pkg/__init__.py": _MODEL},
                "pkg/usage.py",
                "from . import Model",
            ),
        ),
    )
    def test_resolves_relative_import(
        self,
        tmp_path: Path,
        files: Mapping[str, str],
        usage: str,
        imports: str,
    ):
        self._write(tmp_path, files)
        assert self._detects(tmp_path, imports, "Model", usage)

    def test_resolves_via_extra_sys_path(self, tmp_path: Path):
        self._write(tmp_path, {"extra/models.py": _MODEL})
        assert self._detects(
            tmp_path,
            "from models import Model",
            "Model",
            extra_sys_path=(str(tmp_path / "extra"),),
        )

    @staticmethod
    def _write(root: Path, files: Mapping[str, str]) -> None:
        for name, content in files.items():
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)

    @staticmethod
    def _detects(
        root: Path,
        imports: str,
        name: str,
        usage: str = "usage.py",
        extra_sys_path: tuple[str, ...] = (),
    ) -> bool:
        code = (
            f"from pydantic import InstanceOf\n{imports}\n"
            f"value: InstanceOf[{name}]\n"
        )
        file_data = FileData(path=root / usage, content=code)
        detector = InstanceOfPydanticModelDetector(
            source_roots=(str(root),), extra_sys_path=extra_sys_path
        )
        return detector.modify([file_data])
