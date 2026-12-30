# any-hook

[![PyPI version](https://badge.fury.io/py/any-hook.svg)](https://pypi.org/project/any-hook/)
[![Python 3.12+](https://img.shields.io/badge/python-3.12+-blue.svg)](https://www.python.org/downloads/)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://opensource.org/licenses/MIT)

A collection of customizable pre-commit hooks for Python code quality and transformation tasks.

## Description

`any-hook` is a flexible pre-commit hook framework that provides various code modifiers and validators for Python projects. It is a single native binary written in Rust: detectors read tree-sitter syntax trees, fixers rewrite the source text using ruff's Python parser, and every modifier is configured with JSON.

## Table of Contents

- [Installation](#installation)
- [Available Modifiers](#available-modifiers)
  - [agito](#agito)
  - [any-to-object](#any-to-object)
  - [arbitrary-types-allowed-check](#arbitrary-types-allowed-check)
  - [check-untracked](#check-untracked)
  - [class-var-without-default-check](#class-var-without-default-check)
  - [combine-with](#combine-with)
  - [field-validator-check](#field-validator-check)
  - [forbidden-functions](#forbidden-functions)
  - [generate-stubs](#generate-stubs)
  - [len-as-bool](#len-as-bool)
  - [local-imports](#local-imports)
  - [local-imports-to-top](#local-imports-to-top)
  - [model-validator-return-check](#model-validator-return-check)
  - [multiple-public-classes-check](#multiple-public-classes-check)
  - [absolute-private-import-check](#absolute-private-import-check)
  - [object-to-any](#object-to-any)
  - [open-to-path](#open-to-path)
  - [pydantic-config-to-model-config](#pydantic-config-to-model-config)
  - [pydantic-v1-to-v2](#pydantic-v1-to-v2)
  - [raise-annotation-check](#raise-annotation-check)
  - [remove-f-prefix](#remove-f-prefix)
  - [return-tuple-parens-drop](#return-tuple-parens-drop)
  - [static-method-class-reference](#static-method-class-reference)
  - [small-package-check](#small-package-check)
  - [str-enum-inheritance](#str-enum-inheritance)
  - [test-if-checker](#test-if-checker)
  - [too-many-public-methods-check](#too-many-public-methods-check)
  - [typing-to-builtin](#typing-to-builtin)
  - [utcnow-to-datetime-now](#utcnow-to-datetime-now)
  - [workflow-env-to-example](#workflow-env-to-example)
- [Documentation](#documentation)

## Documentation

For the command line reference and the configuration options of the modifiers, see the [full documentation](https://github.com/Tesla2000/any-hook/tree/main/docs).

To build the documentation locally:

```bash
pip install -e ".[docs]"
cd docs
make html
```

Then open `docs/_build/html/index.html` in your browser.

## Installation

```bash
pip install any-hook
```

For the generate-stubs modifier, install with the optional dependency (it provides `stubgen` and `autoimport`, which the modifier runs):

```bash
pip install any-hook[generate-stubs]
```

`any-hook` is a Rust program built by maturin, so installing it from source (which pre-commit does) needs a Rust toolchain, version 1.98 or newer. `any-hook --list-modifiers` prints the names of all modifiers.

## Checking files as they are edited

`any-hook --post-edit` reads a Claude Code `PostToolUse` payload from stdin and checks the edited file with the detectors configured for the `any-hook` hook in `.pre-commit-config.yaml`. It never modifies files, and exits with status 2 and the violations on stderr when there are any.

```json
{
  "matcher": "Edit|Write|MultiEdit",
  "hooks": [{"type": "command", "command": "uv run --no-sync any-hook --post-edit"}]
}
```

## Available Modifiers

All modifiers share the following common options:

| Option | Default | Description |
|---|---|---|
| `excluded_paths` | `[]` | Glob patterns for paths to skip (e.g. `"tests/*"`, `"*/migrations/*"`). Cannot be combined with `included_paths`. |
| `included_paths` | `[]` | Glob patterns for paths to include. When set, only matching files are processed. Cannot be combined with `excluded_paths`. |
| `excluded_lines` | `[]` | `"path_glob:line"` or `"path_glob:start-end"` entries for specific lines/ranges to exclude from checking (e.g. `"src/legacy.py:10-15"`), without needing an inline comment. |
| `ignore_pattern` | `#\s*ignore` | Regex matched against inline comments to suppress a violation. Detectors apply it to the lines of the reported code only. |

**Example:**
```json
{
  "type": "local-imports",
  "excluded_paths": ["tests/*", "scripts/*"]
}
```

```json
{
  "type": "forbidden-functions",
  "forbidden_functions": ["print"],
  "included_paths": ["src/*"],
  "ignore_pattern": "#\\s*noqa"
}
```

```json
{
  "type": "mark-any",
  "excluded_lines": ["src/legacy.py:10-15", "scripts/gen.py:42"]
}
```

### any-to-object

Transforms `Any` type hints to `object`.

**What it does:**
- Converts `Any` to `object` in type annotations
- Handles complex types: `list[Any]`, `dict[str, Any]`, `Union[Any, str]`, etc.
- Removes `from typing import Any` if it becomes unused (or removes just the alias from a multi-import)
- Leaves non-annotation uses of `Any` unchanged

**Example:**
```python
# Before
from typing import Any
def foo(x: Any) -> list[Any]:
    return [x]

# After
def foo(x: object) -> list[object]:
    return [x]
```

### mark-any

Detects and reports usages of `Any` in type annotations, without modifying files.

**What it does:**
- Scans for `Any` used as (or within) a type annotation, e.g. `list[Any]`, `dict[str, Any]`, `Union[Any, str]`
- Reports violations with file path and line number
- Leaves `typing.Any` attribute access and non-annotation uses of `Any` unflagged
- Respects `# ignore` comments to suppress specific warnings
- Returns non-zero exit code if violations are found

**Example:**
```python
# This will be flagged
def foo(x: Any) -> list[Any]:
    return [x]

# This will be ignored
def bar(x: Any) -> Any:  # ignore
    return x
```

### object-to-any

Transforms `object` type hints to `Any` for better type checking compatibility.

**What it does:**
- Converts `object` to `Any` in type annotations
- Handles complex types: `list[object]`, `dict[str, object]`, `Union[object, str]`, etc.
- Automatically adds `from typing import Any` if not present
- Leaves non-annotation uses of `object` unchanged (constructors, isinstance, base classes)

**Example:**
```python
# Before
def foo(x: object) -> list[object]:
    return [x]

# After
from typing import Any
def foo(x: Any) -> list[Any]:
    return [x]
```

### local-imports

Detects and reports local imports (imports inside functions or classes).

**What it does:**
- Scans for import statements inside function and class definitions
- Reports violations with file path and import statement
- Respects `# ignore` comments to suppress specific warnings
- Returns non-zero exit code if violations are found

**Example:**
```python
# This will be flagged
def foo():
    import os  # Local import detected
    return os.path

# This will be ignored
def bar():
    import sys  # ignore
    return sys.version
```

### local-imports-to-top

Moves local imports to module level.

**What it does:**
- Converts imports found inside functions or classes to top-level imports
- By default, only moves external and standard library imports
- Keeps project-local (src) imports in their local scopes by default
- Respects `# ignore` comments to suppress specific imports
- Deduplicates imports to avoid duplicating existing top-level imports

**Options:**
- `include_src_imports` (default: `false`) — if `true`, also move relative imports and project-local absolute imports to the top level

**Example — default behavior (external/builtin only):**
```python
# Before
def process():
    import json
    from typing import Dict
    from . import utils
    return json.dumps({})

# After
import json
from typing import Dict
def process():
    from . import utils
    return json.dumps({})
```

**Example — with include_src_imports=true:**
```python
# Before
def process():
    import json
    from . import utils
    return json.dumps({})

# After
import json
from . import utils
def process():
    return json.dumps({})
```

### static-method-class-reference

Detects `@staticmethod` methods that refer to the class they belong to by name.

**What it does:**
- Reports a `@staticmethod` (also `@builtins.staticmethod`) whose body mentions the name of its own class, for example `Slots.other(...)`, `Slots(...)` or `isinstance(x, Slots)`
- Such a method should be a `@classmethod` that uses `cls`
- References to other classes are accepted
- Attribute names (`obj.Slots`) and keyword names (`f(Slots=1)`) are not references
- Nested classes in the body are not inspected

**Example:**
```python
# Flagged
class Slots:
    @staticmethod
    def run(value):
        return Slots.other(value)

# OK
class Slots:
    @classmethod
    def run(cls, value):
        return cls.other(value)

# Suppressed
class Slots:
    @staticmethod  # ignore
    def run(value):
        return Slots.other(value)
```

**Configuration:**
```json
{"type": "static-method-class-reference"}
```

### str-enum-inheritance

Modernizes string enum definitions to use `StrEnum` (Python 3.11+).

**What it does:**
- Converts classes inheriting from both `str` and `Enum` to use `StrEnum`
- Optionally replaces string values with `auto()` when the value matches the member name in lowercase
- Automatically updates imports (`StrEnum`, `auto`), removing `Enum` if no longer needed

**Options:**
- `convert_to_auto` (default: `true`) — replace matching string values with `auto()`
- `convert_existing_str_enum` (default: `true`) — also apply `auto()` conversion to existing `StrEnum` classes

**Example:**
```python
# Before
from enum import Enum
class Status(str, Enum):
    ACTIVE = "active"
    INACTIVE = "inactive"

# After
from enum import StrEnum, auto
class Status(StrEnum):
    ACTIVE = auto()
    INACTIVE = auto()
```

### pydantic-config-to-model-config

Migrates Pydantic v1 config patterns to v2 `model_config: ClassVar[ConfigDict] = ConfigDict(...)`.

**What it does:**
- Converts inner `Config` classes to `model_config` assignments using `ConfigDict`
- Converts inline class keyword arguments (`class Foo(BaseModel, frozen=True)`) to `model_config`
- When both a `Config` class and inline kwargs are present, merges them into a single `ConfigDict` call
- When inline kwargs exist alongside an existing `model_config`, merges non-conflicting keys into the existing `ConfigDict`; raises an error if the same key is defined in both places
- Adds `ClassVar[ConfigDict]` type annotation to created or upgraded `model_config` assignments; preserves existing annotations
- Automatically adds `ConfigDict` and `ClassVar` imports if not present

**Options:**
- `config_class_name` (default: `"Config"`) — name of the nested config class to convert

**Example — nested Config class:**
```python
# Before
from pydantic import BaseModel
class User(BaseModel):
    name: str
    class Config:
        frozen = True
        extra = "forbid"

# After
from typing import ClassVar
from pydantic import BaseModel, ConfigDict
class User(BaseModel):
    name: str
    model_config: ClassVar[ConfigDict] = ConfigDict(frozen=True, extra="forbid")
```

**Example — inline class kwargs:**
```python
# Before
from pydantic import BaseModel
class User(BaseModel, frozen=True):
    name: str

# After
from typing import ClassVar
from pydantic import BaseModel, ConfigDict
class User(BaseModel):
    model_config: ClassVar[ConfigDict] = ConfigDict(frozen=True)
    name: str
```

**Limitations:**
- Only transforms classes that explicitly inherit from `BaseModel` (or its subclasses) defined within the same file. Classes inheriting from Pydantic models imported from other files are not transformed, as the modifier cannot verify their inheritance chain across file boundaries.

### check-untracked

Checks for untracked files in specified directories and signals the hook to fail if any are found.

**What it does:**
- Scans the git index for untracked (`??`) files under the configured directories
- Returns exit code 1 if any untracked files are found (prompting the user to explicitly stage them), 0 otherwise
- Does not stage any files — leaves the decision to the developer

**Options:**
- `directories` (required) — tuple of directory paths to check for untracked files

**Example:**
```json
{"type": "check-untracked", "directories": ["src/generated", "docs"]}
```

**Configuration:**
```yaml
- repo: local
  hooks:
    - id: any-hook
      args:
        - --modifiers
        - '[{"type": "check-untracked", "directories": ["src/generated"]}]'
```

### combine-with

Combines nested `with` and `async with` statements into a single multi-item context manager.

**What it does:**
- Merges consecutive nested `with` or `async with` blocks into a single statement with multiple context items
- Only merges when both nesting levels have the same type (both sync or both async)
- Preserves context item ordering and `as` clauses
- Leaves mixed sync/async nesting unchanged (a `with` wrapping `async with` or vice versa cannot be merged)

**Example:**
```python
# Before
with A:
    with B:
        body

# After
with A, B:
    body
```

**Async example:**
```python
# Before
async with A:
    async with B:
        body

# After
async with A, B:
    body
```

**Mixed sync/async (unchanged):**
```python
# Before — left as-is
with A:
    async with B:
        body
```

### generate-stubs

Generates type stub (`.pyi`) files for specified directories and post-processes them to produce accurate Pydantic model constructors.

**What it does:**
- Runs `stubgen` (from mypy) on the configured directories, writing stubs to `output_dir` (default: `out/`)
- Post-processes each generated stub to replace the generic `**data: Any` constructor on Pydantic models with a precise keyword-only `__init__` signature derived from the class fields
- Excludes `ClassVar` fields and private fields (names starting with `_`) from the generated `__init__`
- Detects Pydantic models by import (`BaseModel`, `BaseSettings`, `RootModel` from `pydantic` or `pydantic.v1`) and by inheritance from already-detected model classes
- Returns exit code 1 if any stub files were created or modified (prompting the user to stage and re-commit)

**Requirements:**
- `stubgen` (from mypy) and `autoimport` on `PATH` (install with `pip install any-hook[generate-stubs]`)

**Options:**
- `directories` (required) — source directories to pass to `stubgen`
- `output_dir` (default: `"out"`) — directory where stubs are written

**Example — source model:**
```python
from pydantic import BaseModel

class User(BaseModel):
    name: str
    age: int = 30
    model_config: ClassVar[ConfigDict] = ConfigDict(frozen=True)
    _cache: str  # private field
```

**Generated stub (after post-processing):**
```python
class User(BaseModel):
    name: str
    age: int = ...
    model_config: ClassVar[ConfigDict]
    _cache: str
    def __init__(self, *, name: str, age: int = ...) -> None: ...
```

**Configuration:**
```yaml
- repo: local
  hooks:
    - id: any-hook
      args:
        - --modifiers
        - '[{"type": "generate-stubs", "directories": ["src"], "output_dir": "stubs"}]'
      pass_filenames: false
```

### forbidden-functions

Detects calls to forbidden function names.

**What it does:**
- Reports any direct function calls matching the specified names
- Useful for banning `print`, `eval`, deprecated helpers, etc.
- Only detects simple calls (`func()`) — method calls (`obj.func()`) are not flagged

**Options:**
- `forbidden_functions` (required) — tuple of function names to ban

**Example:**
```python
# Flagged
print("debug info")
result = eval(user_input)

# Suppressed
print("temporary debug")  # ignore
```

**Configuration:**
```json
{"type": "forbidden-functions", "forbidden_functions": ["print", "eval"]}
```

### leaky-mapping-typing

Detects leaky `dict`/`Mapping`/`MutableMapping` type hints in function signatures.

**What it does:**
- Reports `dict[str, object]` and `dict[str, Any]` (and `Dict[str, ...]` equivalents) in parameter or return annotations, including aliased imports (`from typing import Any as A`)
- Reports `Mapping[...]` and `MutableMapping[...]` with any type arguments, bare or qualified (`typing.Mapping`, `collections.abc.MutableMapping`)
- Only checks function/method signature annotations — variable annotations are not flagged

**Example:**
```python
# Flagged
def get_user() -> dict[str, Any]: ...
def process(data: Mapping[str, int]) -> None: ...

# Allowed
def get_user() -> User: ...
def items() -> dict[str, int]: ...

# Suppressed
def legacy() -> dict[str, Any]: ...  # ignore
```

**Configuration:**
```json
{"type": "leaky-mapping-typing"}
```

### field-validator-check

Detects misused Pydantic `@field_validator` decorators.

**What it does:**
- Reports validators where `cls` is not used in the method body and the validated fields do not include `"*"`
- Suggests that such validators can likely be simplified

**Example:**
```python
# Flagged — cls unused and field is not "*"
@field_validator("name")
@classmethod
def validate_name(cls, v):
    return v.strip()

# OK — uses "*"
@field_validator("*")
@classmethod
def validate_all(cls, v):
    return cls._clean(v)
```

### model-validator-return-check

Detects Pydantic `@model_validator` methods that never return a value.

**What it does:**
- Reports `@model_validator(...)` methods (also `@pydantic.model_validator(...)`) whose body has no `return <value>` statement
- Also reports any bare `return` in such a method, even when other branches return a value
- Returns inside nested functions or classes are not counted

**Example:**
```python
# Flagged — implicitly returns None
@model_validator(mode="after")
def check(self):
    if self.a > self.b:
        raise ValueError("a > b")

# OK
@model_validator(mode="after")
def check(self):
    if self.a > self.b:
        raise ValueError("a > b")
    return self

# Suppressed
@model_validator(mode="after")  # ignore
def check(self):
    raise NotImplementedError
```

**Configuration:**
```json
{"type": "model-validator-return-check"}
```

### multiple-public-classes-check

Detects files that define more than one public top-level class.

**What it does:**
- Counts classes defined directly at module level
- A class is public if its name does not start with `_`, or if the sibling `__init__.py` exports it (via `from ... import` or `__all__`)
- Reports a file when it has two or more public classes

**Example:**
```python
# Flagged — two public classes
class First: ...
class Second: ...

# OK — private helper not exported
class Public: ...
class _Helper: ...

# Flagged — _Helper is exported from the package __init__.py
class Public: ...
class _Helper: ...
```

**Configuration:**
```json
{"type": "multiple-public-classes-check"}
```

### absolute-private-import-check

Detects imports of private elements from a private module, whether the import is absolute or relative.

**What it does:**
- Flags `from pkg._module import _name` and `from ._module import _name` where the module path ends in a private segment (`_module`) and an imported name is private (`_name`)
- Ignores dunder names, `import *`, bare `import` statements, `from . import _name`, and public names

**Example:**
```python
# Flagged — absolute import of a private name from a private module
from pkg._module import _name

# Flagged — relative import of a private name from a private module
from ._module import _name

# OK — private name imported from the package, not a private module
from . import _name

# OK — public name
from pkg._module import Public
```

**Configuration:**
```json
{"type": "absolute-private-import-check"}
```

### raise-annotation-check

Detects undocumented and unhandled exceptions.

**What it does:**
- Reports functions that `raise` an exception not listed in their `Annotated[T, ExcA, ExcB]` return type (including a function that raises but has no `Annotated` return at all)
- Reports calls to such Annotated functions — in the same file, or imported from a local module — that are neither wrapped in a matching `try/except` nor re-declared in the caller's own `Annotated` return
- Only checks one level deep: calls made directly in the caller's body, not calls made further down by the callee
- A bare `except Exception` (or another builtin superclass) counts as handling any builtin subclass of it
- Only detects simple calls like `func()`; method calls (`obj.func()`) are not resolved
- A bare `raise` inside a bare `except:` (or with no enclosing handler at all) can't be resolved to a specific exception type — this is a known limitation, so it's always flagged as a violation rather than silently skipped

**Options:**
- `source_roots` (default `(".",)`) — root directories used to resolve local module imports
- `extra_sys_path` (default `()`) — additional import search paths (e.g. a target project's virtualenv site-packages). The native binary can't see a Python environment, so installed packages are only found through `source_roots`, `extra_sys_path` and the `PYTHONPATH` entries

**Example:**
```python
# Flagged — raises ValueError but it's not declared
def parse(value: str) -> str:
    if not value:
        raise ValueError("empty")
    return value

# Flagged — call to parse() is not guarded and load() doesn't propagate it either
def parse(value: str) -> Annotated[str, ValueError]:
    if not value:
        raise ValueError("empty")
    return value

def load(value: str) -> str:
    return parse(value)

# OK — exception is declared and handled
def load(value: str) -> str:
    try:
        return parse(value)
    except ValueError:
        return ""
```

**Configuration:**
```json
{"type": "raise-annotation-check"}
```

### arbitrary-types-allowed-check

Detects `arbitrary_types_allowed=True` in Pydantic `model_config`.

**What it does:**
- Reports `model_config = ConfigDict(arbitrary_types_allowed=True)` (with or without a `ClassVar[ConfigDict]` annotation)
- Suggests using `InstanceOf` for the offending field types instead

**Example:**
```python
# Flagged
class Model(BaseModel):
    model_config = ConfigDict(arbitrary_types_allowed=True)

# OK
class Model(BaseModel):
    value: InstanceOf[SomeArbitraryType]
    model_config = ConfigDict()

# Suppressed
class Model(BaseModel):
    model_config = ConfigDict(arbitrary_types_allowed=True)  # ignore
```

**Known limitation:**
Only `model_config = ConfigDict(arbitrary_types_allowed=True)` is detected (with
or without a `ClassVar[ConfigDict]` annotation). The legacy
`class Config: arbitrary_types_allowed = True` form and
`model_config = {"arbitrary_types_allowed": True}` dict form are not flagged.
Use this hook together with [pydantic-config-to-model-config](#pydantic-config-to-model-config),
which normalizes both forms into `ConfigDict`, so this check can catch them
afterwards.

### utcnow-to-datetime-now

Migrates deprecated `datetime.utcnow()` to timezone-aware `datetime.now(UTC)`.

**What it does:**
- Converts `datetime.utcnow()` → `datetime.now(UTC)` (class-style import)
- Converts `datetime.datetime.utcnow()` → `datetime.datetime.now(datetime.UTC)` (module-style import)
- Converts bare `datetime.utcnow` references to `lambda: datetime.now(UTC)`
- Automatically adds `UTC` to the `datetime` import when needed

**Example:**
```python
# Before
from datetime import datetime
now = datetime.utcnow()
factory = datetime.utcnow

# After
from datetime import datetime, UTC
now = datetime.now(UTC)
factory = lambda: datetime.now(UTC)
```

### len-as-bool

Removes unnecessary `len()` calls in boolean contexts.

**What it does:**
- Simplifies `if len(x):` → `if x:`
- Simplifies `if not len(x):` → `if not x:`
- Simplifies `bool(len(x))` → `bool(x)`
- Also applies to `while` conditions

**Example:**
```python
# Before
if len(items):
    process(items)
while len(queue):
    queue.pop()

# After
if items:
    process(items)
while queue:
    queue.pop()
```

### small-package-check

Flags folders that contain nothing but Python files: at most one `.py` file besides `__init__.py`.

**Why:** a package made of `__init__.py` and a single module adds a level of depth for no benefit. Imports go through `pkg.module` when the module could sit directly in the parent package. The check prevents that redundant depth increase: move the lone module up one level and delete the folder.

**What it does:**
- Looks at the folders of the files passed to the hook
- Reports a folder when every entry in it is a `.py` file (`__init__.py` included) and at most `max_other_files` of them are not `__init__.py`
- Any subdirectory or non-Python file in the folder means it is not reported
- Returns exit code 1 if any folder is reported, 0 otherwise

**Options:**
- `max_other_files` (optional, default `1`) — largest number of `.py` files, other than `__init__.py`, a folder may contain and still be reported

**Example:**
```json
{"type": "small-package-check", "max_other_files": 1}
```

**Configuration:**
```yaml
- repo: https://github.com/Tesla2000/any-hook
  hooks:
    - id: any-hook
      args:
        - --modifiers
        - '[{"type": "small-package-check"}]'
```

### test-if-checker

Detects conditional logic in test functions that should be parametrized instead.

**What it does:**
- Identifies `if`/`elif`/`else` statements in test functions
- Detects inline if expressions (ternary operator) in test code
- Allows conditional logic in nested function definitions (test helpers/factories)
- Respects parametrization decorators and other configured ignore decorators
- Reports file path and line number in standard format

**Violations detected:**
- Top-level conditional statements in test functions
- Ternary (inline if) expressions in test code
- Nested if statements that can be parametrized

**Options:**
- `test_file_pattern` (default: `test_.*\.py$`) — regex to identify test files
- `test_function_pattern` (default: `^test_`) — regex to identify test functions
- `ignored_decorators` (default: `("pytest.mark.parametrize",)`) — decorators that suppress checks

**Examples:**
```python
# Violation — should use parametrize
def test_values():
    if value > 0:
        assert True
    else:
        assert False

# Allowed — parametrized test
@pytest.mark.parametrize("value", [1, 2, 3])
def test_with_params(value):
    assert value > 0

# Allowed — nested function (test helper)
def test_something():
    def validate(x):
        if x < 0:
            return False
        return True
    assert validate(10)

# Allowed — custom decorator
@pytest.mark.skip
def test_skipped():
    if condition:
        assert True
```

### too-many-public-methods-check

Detects classes that define more public methods than the project allows.

**What it does:**
- Counts the methods defined directly in each class, including nested classes counted separately
- A method is public if its name does not start with `_`, so private methods and dunders are not counted
- Properties (`property`, `cached_property`, and `.setter`/`.getter`/`.deleter`) are not counted
- `staticmethod` and `classmethod` methods are counted
- Reports the class line when the count is above `max_public_methods`

**Options:**
- `max_public_methods` (optional, default `2`) — largest number of public methods a class may have and still be accepted

**Example:**
```python
# Flagged — three public methods
class A:
    def a(self): ...
    def b(self): ...
    def c(self): ...

# OK — properties and private methods are not counted
class B:
    @property
    def a(self): ...
    def b(self): ...
    def c(self): ...
    def _d(self): ...
```

**Configuration:**
```json
{"type": "too-many-public-methods-check", "max_public_methods": 2}
```

### class-var-without-default-check

Detects `ClassVar` annotations in a class body that have no value. The type checker treats the name as defined, but the class has no such attribute at runtime, so `A.x` raises `AttributeError`.

**What it does:**
- Flags `x: ClassVar` and `x: ClassVar[...]` in a class body that has no assigned value
- A name assigned later in the same class body (`x = 1`) is accepted
- Protocol classes (`Protocol`, `Protocol[...]`, `typing.Protocol`) are skipped, since a Protocol declares a contract that concrete subclasses fill in
- Nested classes are checked on their own
- Reports the annotation line

**Example:**
```python
# Flagged — no value
class A:
    x: ClassVar[int]

# OK — has a value
class B:
    x: ClassVar[int] = 1

# OK — assigned later in the body
class C:
    x: ClassVar[int]
    x = 1

# OK — Protocol
class D(Protocol):
    x: ClassVar[int]

# Suppressed
class E:
    x: ClassVar[int]  # ignore
```

**Configuration:**
```json
{"type": "class-var-without-default-check"}
```

### typing-to-builtin

Modernizes type hints from `typing` module to builtin equivalents (Python 3.9+).

**What it does:**
- Converts `Dict` → `dict`, `List` → `list`, `Set` → `set`, `FrozenSet` → `frozenset`, `Tuple` → `tuple`, `Type` → `type`
- Only replaces names used in annotations
- Automatically removes now-unused `typing` imports

**Example:**
```python
# Before
from typing import Dict, List
def foo(x: Dict[str, List[int]]) -> None:
    pass

# After
def foo(x: dict[str, list[int]]) -> None:
    pass
```

### return-tuple-parens-drop

Removes redundant parentheses from single-line tuple return values.

**What it does:**
- Converts `return (a, b)` → `return a, b` for one-liner returns
- Leaves multi-line tuples unchanged
- Leaves empty tuples `return ()` and single non-tuple values `return (x)` unchanged

**Example:**
```python
# Before
def foo():
    return (x, y)

# After
def foo():
    return x, y
```

### remove-f-prefix

Removes the `f` prefix from f-strings that contain no placeholders.

**What it does:**
- Converts `f"text"` → `"text"` when the string has no `{...}` expressions
- Handles all quote styles: `f"..."`, `f'...'`, `f"""..."""`, `f'''...'''`
- Leaves f-strings with placeholders unchanged

**Example:**
```python
# Before
x = f"hello world"
msg = f"""no placeholders here"""

# After
x = "hello world"
msg = """no placeholders here"""
```

### open-to-path

Converts `with open()` context managers to `Path.read_text` / `write_text` / `read_bytes` / `write_bytes` calls.

**What it does:**
- Replaces single-body `with open(path) as f: content = f.read()` with `content = Path(path).read_text()`
- Handles all common modes: `"r"` / `"rt"` / default → `read_text`, `"rb"` → `read_bytes`, `"w"` / `"wt"` → `write_text`, `"wb"` → `write_bytes`
- Passes through compatible kwargs: `encoding`, `errors` (text modes); `newline` (write only)
- Supports multiple opens in one `with` statement when each body statement uses one handle
- Automatically adds `from pathlib import Path` if not present
- Skips if body has multiple statements per handle, unknown mode, or incompatible kwargs (`closefd`, etc.)

**Example:**
```python
# Before
with open("data.txt", encoding="utf-8") as f:
    content = f.read()

with open("out.txt", "w") as a, open("log.txt", "w") as b:
    a.write(result)
    b.write(summary)

# After
from pathlib import Path
content = Path("data.txt").read_text(encoding="utf-8")
Path("out.txt").write_text(result)
Path("log.txt").write_text(summary)
```

### agito

Named after the shikigami from *Jujutsu Kaisen* born when Sukuna, wielding Megumi's Ten Shadows Technique, sacrifices all other shikigami and fuses them into one overwhelming entity — all except the Divine General Mahoraga. Agito fuses the power of every modifier it holds, so a file is parsed once per parser and written at most once.

**What it does:**
- Runs the detectors and generators (such as `generate-stubs` and `workflow-env-to-example`) first, in configuration order, over the files as they were passed in. The first one that reports ends this part of the run: later detectors are not run
- Then runs every fixer, in configuration order, over each file and writes each changed file once, after all fixers succeed
- Flattens nested `agito` entries, keeping their path filters and ignore patterns
- With `--convert_to_agito false` every top-level modifier runs on its own, so every detector reports

**Options:**
- `modifiers` (required) — list of modifier configs to combine

**Example:**
```json
{
  "type": "agito",
  "modifiers": [
    {"type": "len-as-bool"},
    {"type": "typing-to-builtin"},
    {"type": "return-tuple-parens-drop"},
    {"type": "forbidden-functions", "forbidden_functions": ["print"]}
  ]
}
```

**Pre-commit shortcut:** set `convert_to_agito: true` (the default) on the CLI and pass modifiers normally — the runner wraps them in Agito automatically.

### pydantic-v1-to-v2

Migrates Pydantic v1 imports to v2 compatibility imports.

**What it does:**
- Transforms `from pydantic import ...` to `from pydantic.v1 import ...`
- Handles various import patterns (simple, from, aliases, star imports)
- Preserves code structure and formatting

**Example:**
```python
# Before
from pydantic import BaseModel

# After
from pydantic.v1 import BaseModel
```

### comment-detector

Detects inline and standalone comments matching user-specified regex patterns.

**What it does:**
- Checks every comment token of the file
- Reports a violation for any comment whose text matches at least one configured pattern
- Does not modify files

**Configuration:**
- `patterns`: required tuple of regex strings — any comment matching one is flagged

**Example:**
```json
{
  "type": "comment-detector",
  "patterns": ["TODO", "FIXME", "HACK"]
}
```

```python
x = 1  # TODO: fix this later  # flagged
y = 2  # just a note            # not flagged
```

### private-import-detector

Detects imports of private elements (names or modules starting with `_`) from outside their directory. Enforces the rule that private = directory-local: only siblings (files in the same directory) and the package's own `__init__.py` may import private members directly.

**What it does:**
- Flags `from pkg._mod import Foo` when the importing file is not in `pkg/`
- Flags `from pkg.mod import _name` when the importing file is not in `pkg/`
- Flags `import pkg._sub` when the importing file is not in `pkg/`
- Allows all relative imports (`from . import _x`, `from ._x import Y`)
- Allows imports suppressed with `# ignore`

**Configuration:**
- `source_roots`: tuple of source root directories used to derive package paths (default: `(".",)`)

**Example:**
```json
{
  "type": "private-import-detector",
  "source_roots": ["src"]
}
```

```python
# pkg/_internal.py contains _helper()
from pkg._internal import _helper   # flagged (outside pkg/)
from pkg._internal import _helper   # not flagged (inside pkg/)
from . import _internal              # not flagged (relative import)
```

### instance-of-pydantic-model-detector

Detects unneeded `InstanceOf[Model]` usages where `Model` is already a Pydantic `BaseModel` subclass.

**What it does:**
- Flags `InstanceOf[Model]`, aliased imports (`from pydantic import InstanceOf as IO`), and attribute access (`pydantic.InstanceOf[Model]`) when `Model` is a `BaseModel` subclass
- Resolves `Model` across files: classes defined in the same file, imported from other project files, or imported from installed packages found through `extra_sys_path` or `PYTHONPATH` (following the import chain; reaching `BaseModel` itself ends the search, so re-exports of `pydantic.BaseModel` need no files)
- Skips silently when `Model` cannot be resolved (e.g. genuinely external, non-Pydantic types) or is not a `BaseModel` subclass
- Allows usages suppressed with `# ignore`

**Configuration:**
- `source_roots`: tuple of source root directories used to resolve imported modules to files (default: `(".",)`)
- `extra_sys_path`: tuple of additional directories searched when resolving imports of installed packages, e.g. the linted project's `.venv/lib/python3.12/site-packages` — needed because the native binary can't see a Python environment (default: `()`; the `PYTHONPATH` entries are searched as well)

**Example:**
```json
{
  "type": "instance-of-pydantic-model-detector",
  "extra_sys_path": [".venv/lib/python3.12/site-packages"]
}
```

```python
from pydantic import BaseModel, InstanceOf

class Model(BaseModel):
    pass

class Container(BaseModel):
    model: InstanceOf[Model]  # flagged - InstanceOf is unneeded, Model is already a Pydantic model

class ExternalType:
    pass

class OtherContainer(BaseModel):
    value: InstanceOf[ExternalType]  # not flagged - ExternalType is not a Pydantic model
```

### workflow-env-to-example

Extracts environment variables from GitHub Actions workflow files and generates `.env.example`.

**What it does:**
- Parses GitHub Actions workflow YAML files
- Extracts environment variables from workflow, job, and step levels
- Filters out GitHub secrets and dynamic values
- Maintains existing `.env.example` entries
- Supports custom variable name exclusions

**Example:**
```yaml
# .github/workflows/test.yml
env:
  DATABASE_URL: postgresql://localhost/db
  API_KEY: ${{ secrets.API_KEY }}  # Filtered out
```

Generates `.env.example`:
```bash
DATABASE_URL=postgresql://localhost/db
```

## Usage

### Command Line

```bash
# Basic usage
any-hook file1.py file2.py --modifiers '[{"type": "object-to-any"}]'

# Multiple modifiers
any-hook src/*.py --modifiers '[
    {"type": "object-to-any"},
    {"type": "local-imports"}
]'

# Workflow env extraction
any-hook --modifiers '[{
    "type": "workflow-env-to-example",
    "workflow_paths": [".github/workflows/test.yml"],
    "output_path": ".env.example",
    "ignored_names": ["SECRET_KEY", "API_TOKEN"]
}]'
```

#### Modifiers from a JSON file

`--modifiers` also accepts the path of a JSON file. If the value is the path of an existing file, the JSON is read from that file. Otherwise the value is parsed as inline JSON. Relative paths are resolved against the working directory.

`--modifiers` can be repeated, and each value (file or inline JSON) is merged by concatenation: its entries are added in the order given on the command line. Entries are never replaced or deduplicated, so two entries with the same `type` both run.

`modifiers.json`:

```json
[
    {"type": "object-to-any"},
    {"type": "local-imports"}
]
```

```bash
any-hook --modifiers modifiers.json src/*.py
```

### Pre-commit Integration

Add to your `.pre-commit-config.yaml`:

```yaml
repos:
  - repo: https://github.com/Tesla2000/any-hook
    rev: v0.1.13  # Use the latest version
    hooks:
      - id: any-hook
        args:
          - --modifiers
          - |
            [
              {"type": "object-to-any"},
              {"type": "local-imports"}
            ]
```

### Configuration Examples

#### Check for Local Imports Only
```yaml
- id: any-hook
  args:
    - --modifiers
    - '[{"type": "local-imports"}]'
```

#### Transform object to Any
```yaml
- id: any-hook
  args:
    - --modifiers
    - '[{"type": "object-to-any"}]'
```

#### Migrate Pydantic v1 to v2
```yaml
- id: any-hook
  args:
    - --modifiers
    - '[{"type": "pydantic-v1-to-v2"}]'
```

#### Extract Workflow Environment Variables
```yaml
- id: any-hook
  args:
    - --modifiers
    - |
      [{
        "type": "workflow-env-to-example",
        "workflow_paths": [".github/workflows/ci.yml"],
        "output_path": ".env.example"
      }]
  pass_filenames: false
```

#### Combine Multiple Modifiers
```yaml
- id: any-hook
  args:
    - --modifiers
    - |
      [
        {"type": "object-to-any"},
        {"type": "local-imports"},
        {"type": "pydantic-v1-to-v2"}
      ]
```

## How It Works

1. **Configuration**: `--modifiers` is parsed and wrapped in one Agito (see [agito](#agito)); `--convert_to_agito false` keeps every modifier separate
2. **Parsing**: Files are read once, with line endings normalised to `\n`. Detectors use tree-sitter; fixers use ruff's parser, so a syntax error is reported before anything runs
3. **Detection and generation**: Detectors and generators run first and print `path:line: message` for each violation
4. **Fixing**: Fixers edit the source text and nothing is written until every fixer has succeeded; an error leaves all files untouched
5. **Exit Code**: `0` when nothing was reported or changed, `1` when a violation was reported or a file was modified, `2` for invalid configuration or an error

## Development

### Running Tests

```bash
# Lint and unit-test the Rust code
cargo clippy --manifest-path rust/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path rust/Cargo.toml

# Run the command line tests against the installed binary
uv run pytest

# Run specific modifier tests
uv run pytest tests/modifiers/test_multiple_public_classes_check.py
uv run pytest tests/modifiers/test_model_validator_return_check.py
```

### Project Structure

```
any-hook/
├── rust/
│   ├── Cargo.toml
│   └── src/
│       ├── cli.rs            # Command line entry point
│       ├── detectors/        # One file per detector (tree-sitter)
│       ├── fixing/           # Fixers and generators (ruff parser)
│       │   ├── fixers/
│       │   └── generators/
│       ├── modifiers/        # Agito planning and execution
│       └── post_edit.rs      # `--post-edit` mode
├── tests/                    # Command line tests that run the binary
├── docs/
├── pyproject.toml            # Builds the binary into a wheel with maturin
└── README.md
```

## Contributing

To add a detector, implement it in `rust/src/detectors/` and register it in `rust/src/detectors/mod.rs`. To add a fixer or a generator, implement it in `rust/src/fixing/fixers/` or `rust/src/fixing/generators/` and register it in the tables of `rust/src/modifiers/plan.rs`. Then add a test file in `tests/modifiers/` that runs it through `CliModifier` and a section with the modifier's name in this README (a test keeps the sections in sync with `any-hook --list-modifiers`).

## License

See LICENSE file for details.

## Author

Tesla2000 (fratajczak124@gmail.com)
