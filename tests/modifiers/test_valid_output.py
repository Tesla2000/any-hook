from pathlib import Path

import pytest

from tests.modifiers._cli_modifier import CliModifier
from tests.modifiers._file_data import FileData

_CASES = (
    pytest.param(
        "any-to-object",
        "from typing import List, Any\nx: Any = 1\ny: List[int] = []\n",
        "from typing import List\nx: object = 1\ny: List[int] = []\n",
        id="any-to-object-trailing-import-comma",
    ),
    pytest.param(
        "object-to-any",
        "from __future__ import annotations\nx: object = 1\n",
        "from __future__ import annotations\nfrom typing import Any\nx: Any = 1\n",
        id="object-to-any-after-future-import",
    ),
    pytest.param(
        "open-to-path",
        'from __future__ import annotations\nwith open("f") as f:\n    data = f.read()\n',
        'from __future__ import annotations\nfrom pathlib import Path\ndata = Path("f").read_text()\n',
        id="open-to-path-after-future-import",
    ),
    pytest.param(
        "return-tuple-parens-drop",
        "def f():\n    return (\n        1,\n        2,\n    )\n",
        "def f():\n    return (\n        1,\n        2,\n    )\n",
        id="return-tuple-parens-drop-multi-line",
    ),
    pytest.param(
        "return-tuple-parens-drop",
        "def f():\n    return(1, 2)\n",
        "def f():\n    return 1, 2\n",
        id="return-tuple-parens-drop-glued-return",
    ),
    pytest.param(
        "len-as-bool",
        "if(len(x)):\n    pass\n",
        "if x:\n    pass\n",
        id="len-as-bool-glued-if",
    ),
    pytest.param(
        "len-as-bool",
        "y = not(len(x))\n",
        "y = not x\n",
        id="len-as-bool-glued-not",
    ),
    pytest.param(
        "utcnow-to-datetime-now",
        "from datetime import datetime\nx = a or datetime.utcnow\n",
        "from datetime import datetime, UTC\nx = a or (lambda: datetime.now(UTC))\n",
        id="utcnow-lambda-in-boolean-operation",
    ),
)


class TestValidOutput:
    @pytest.mark.parametrize(("modifier", "code", "expected"), _CASES)
    def test_output_is_valid_python(
        self, tmp_path: Path, modifier: str, code: str, expected: str
    ) -> None:
        path = tmp_path / "test.py"
        CliModifier(type=modifier).modify([FileData(path=path, content=code)])
        result = path.read_text()
        compile(result, str(path), "exec", dont_inherit=True)
        assert result == expected
