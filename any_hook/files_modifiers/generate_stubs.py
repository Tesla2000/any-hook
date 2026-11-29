import subprocess
from collections.abc import Iterable
from pathlib import Path
from typing import TYPE_CHECKING, Literal, NamedTuple

import libcst as cst
from autoimport import fix_code
from libcst import CSTTransformer, CSTVisitor

if TYPE_CHECKING:
    from libcst import ImportAttribute
else:
    ImportAttribute = cst.Attribute
from pydantic import BaseModel, Field, RootModel
from pydantic_settings import BaseSettings

from any_hook._file_data import FileData
from any_hook.files_modifiers._base import Modifier
from any_hook.files_modifiers._modifier_type import GenerateStubsModifierType

_PYDANTIC_BASES = frozenset(
    {BaseModel.__name__, BaseSettings.__name__, RootModel.__name__}
)


class _ClassKey(NamedTuple):
    file: Path
    name: str


class _FieldEntry(NamedTuple):
    name: str
    annotation: cst.BaseExpression
    has_default: bool


class _StubCollector(CSTVisitor):
    """First-pass visitor: collects imports, class bases, and own fields per file."""

    def __init__(self, file: Path) -> None:
        super().__init__()
        self._file = file
        self._class_stack: list[str] = []
        self.pydantic_imports: set[str] = set()
        self.imports: dict[str, Path | None] = {}
        self.class_bases: dict[str, list[str]] = {}
        self.own_fields: dict[str, list[_FieldEntry]] = {}

    def visit_ImportFrom(self, node: cst.ImportFrom) -> bool:
        if isinstance(node.names, cst.ImportStar):
            return False
        is_pydantic = self._is_pydantic_module(node)
        resolved = self._resolve_import_py(node)
        for alias in node.names:
            original = alias.name.value
            local = (
                alias.asname.name.value
                if alias.asname
                and isinstance(alias.asname, cst.AsName)
                and isinstance(alias.asname.name, cst.Name)
                else original
            )
            self.imports[local] = resolved
            if is_pydantic:
                self.pydantic_imports.add(local)
        return False

    def visit_ClassDef(self, node: cst.ClassDef) -> bool:
        name = node.name.value
        self._class_stack.append(name)
        self.class_bases[name] = [
            self._get_name(arg.value)
            for arg in node.bases
            if self._get_name(arg.value)
        ]
        self.own_fields[name] = []
        return True

    def leave_ClassDef(self, node: cst.ClassDef) -> None:
        self._class_stack.pop()

    def visit_AnnAssign(self, node: cst.AnnAssign) -> bool:
        if not self._class_stack:
            return False
        if not isinstance(node.target, cst.Name):
            return False
        name = node.target.value
        if name.startswith("_") or self._is_classvar(node.annotation):
            return False
        annotation, has_default = _PydanticStubTransformer._unwrap_annotated(
            node.annotation.annotation, node.value
        )
        self.own_fields[self._class_stack[-1]].append(
            _FieldEntry(
                name=name, annotation=annotation, has_default=has_default
            )
        )
        return False

    @staticmethod
    def _get_name(node: cst.BaseExpression) -> str:
        if isinstance(node, cst.Name):
            return node.value
        if isinstance(node, cst.Attribute):
            return node.attr.value
        return ""

    @classmethod
    def _non_empty_module_to_str(
        cls, module: ImportAttribute | cst.Name
    ) -> str:
        if isinstance(module, cst.Name):
            return module.value
        return (
            f"{cls._non_empty_module_to_str(module.value)}.{module.attr.value}"
        )

    def _resolve_import_py(self, node: cst.ImportFrom) -> Path | None:
        dots = len(node.relative)
        module = node.module
        if module is None:
            base = self._file.parent
            for _ in range(dots - 1):
                base = base.parent
            candidate = base / "__init__.py"
        elif dots == 0:
            module_str = self._non_empty_module_to_str(module)
            candidate = Path(*module_str.split(".")).with_suffix(".py")
            if not candidate.exists():
                candidate = self._file.parent.joinpath(
                    *module_str.split(".")
                ).with_suffix(".py")
        else:
            base = self._file.parent
            for _ in range(dots - 1):
                base = base.parent
            module_str = self._non_empty_module_to_str(module)
            candidate = base.joinpath(*module_str.split(".")).with_suffix(
                ".py"
            )
        return candidate if candidate.exists() else None

    @classmethod
    def _is_pydantic_module(cls, node: cst.ImportFrom) -> bool:
        if node.module is None:
            return False
        if node.relative:
            return False
        return cls._is_pydantic_module_expr(node.module)

    @classmethod
    def _is_pydantic_module_expr(
        cls, module: ImportAttribute | cst.Name
    ) -> bool:
        if isinstance(module, cst.Name):
            return module.value == "pydantic"
        return cls._is_pydantic_module_expr(module.value)

    @staticmethod
    def _is_classvar(annotation: cst.Annotation) -> bool:
        ann = annotation.annotation
        if isinstance(ann, cst.Subscript) and isinstance(ann.value, cst.Name):
            return ann.value.value == "ClassVar"
        return isinstance(ann, cst.Name) and ann.value == "ClassVar"


def _file_key(file: Path, output_dir: Path) -> Path:
    return (
        output_dir / file.with_suffix(".pyi") if file.suffix == ".py" else file
    )


def _build_registry(
    files: list[Path], output_dir: Path
) -> dict[_ClassKey, list[_FieldEntry]]:
    """Build a registry mapping every Pydantic class to its full combined field list."""
    file_infos: dict[Path, _StubCollector] = {}
    queue = list(files)
    seen_files: set[Path] = set()
    while queue:
        file = queue.pop(0)
        if file in seen_files or not file.exists():
            continue
        seen_files.add(file)
        key = _file_key(file, output_dir)
        collector = _StubCollector(file)
        cst.parse_module(file.read_text()).visit(collector)
        file_infos[key] = collector
        for imported in collector.imports.values():
            if imported and imported not in seen_files:
                queue.append(imported)

    pydantic_keys: set[_ClassKey] = set()
    for stub_file, info in file_infos.items():
        for class_name, bases in info.class_bases.items():
            for base in bases:
                if base in info.pydantic_imports or base in _PYDANTIC_BASES:
                    pydantic_keys.add(_ClassKey(stub_file, class_name))
                    break

    changed = True
    while changed:
        changed = False
        for stub_file, info in file_infos.items():
            for class_name, bases in info.class_bases.items():
                class_key = _ClassKey(stub_file, class_name)
                if class_key in pydantic_keys:
                    continue
                for base in bases:
                    if _ClassKey(stub_file, base) in pydantic_keys:
                        pydantic_keys.add(class_key)
                        changed = True
                        break
                    source = info.imports.get(base)
                    if (
                        source
                        and _ClassKey(_file_key(source, output_dir), base)
                        in pydantic_keys
                    ):
                        pydantic_keys.add(class_key)
                        changed = True
                        break

    registry: dict[_ClassKey, list[_FieldEntry]] = {}

    def resolve_fields(
        file: Path, class_name: str, seen: set[_ClassKey]
    ) -> list[_FieldEntry]:
        key = _ClassKey(file, class_name)
        if key in registry:
            return registry[key]
        if key in seen:
            return []
        seen.add(key)
        info = file_infos[file]
        parent_fields: list[_FieldEntry] = []
        for base in info.class_bases.get(class_name, []):
            if _ClassKey(file, base) in pydantic_keys:
                parent_fields.extend(resolve_fields(file, base, seen))
            else:
                source = info.imports.get(base)
                if source:
                    source_key = _file_key(source, output_dir)
                    if _ClassKey(source_key, base) in pydantic_keys:
                        parent_fields.extend(
                            resolve_fields(source_key, base, seen)
                        )
        result = parent_fields + info.own_fields.get(class_name, [])
        registry[key] = result
        seen.discard(key)
        return result

    for pydantic_key in pydantic_keys:
        resolve_fields(pydantic_key.file, pydantic_key.name, set())

    return registry


class _PydanticStubTransformer(CSTTransformer):
    def __init__(
        self, stub_file: Path, registry: dict[_ClassKey, list[_FieldEntry]]
    ) -> None:
        super().__init__()
        self._stub_file = stub_file
        self._registry = registry
        self._class_stack: list[str] = []

    def visit_ClassDef(self, node: cst.ClassDef) -> bool:
        self._class_stack.append(node.name.value)
        return True

    def leave_ClassDef(
        self, _: cst.ClassDef, updated_node: cst.ClassDef
    ) -> cst.ClassDef:
        class_name = (
            self._class_stack.pop()
            if self._class_stack
            else updated_node.name.value
        )
        key = _ClassKey(self._stub_file, class_name)
        if key not in self._registry:
            return updated_node
        if not isinstance(updated_node.body, cst.IndentedBlock):
            return updated_node
        return self._inject_pydantic_init(updated_node, self._registry[key])

    @staticmethod
    def _inject_pydantic_init(
        node: cst.ClassDef,
        fields: list[_FieldEntry],
    ) -> cst.ClassDef:
        new_body = [
            statement
            for statement in node.body.body
            if not (
                isinstance(statement, cst.FunctionDef)
                and statement.name.value == "__init__"
            )
        ]
        new_body.append(_PydanticStubTransformer._build_init(fields))
        return node.with_changes(body=node.body.with_changes(body=new_body))

    @staticmethod
    def _build_init(fields: list[_FieldEntry]) -> cst.FunctionDef:
        self_param = cst.Param(name=cst.Name("self"))
        if not fields:
            params = cst.Parameters(params=[self_param])
        else:
            kwonly_params = [
                cst.Param(
                    name=cst.Name(name),
                    annotation=cst.Annotation(annotation=annotation),
                    default=cst.Ellipsis() if has_default else None,
                )
                for name, annotation, has_default in fields
            ]
            params = cst.Parameters(
                params=[self_param],
                star_arg=cst.ParamStar(),
                kwonly_params=kwonly_params,
            )
        return cst.FunctionDef(
            name=cst.Name("__init__"),
            params=params,
            returns=cst.Annotation(annotation=cst.Name("None")),
            body=cst.SimpleStatementSuite(
                body=[cst.Expr(value=cst.Ellipsis())]
            ),
            leading_lines=(),
        )

    @staticmethod
    def _unwrap_annotated(
        annotation: cst.BaseExpression, value: cst.BaseExpression | None
    ) -> tuple[cst.BaseExpression, bool]:
        if (
            isinstance(annotation, cst.Subscript)
            and isinstance(annotation.value, cst.Name)
            and annotation.value.value == "Annotated"
            and isinstance(annotation.slice, (list, tuple))
            and len(annotation.slice) >= 2
        ):
            inner = annotation.slice[0]
            field_arg = annotation.slice[1]
            if isinstance(inner, cst.SubscriptElement) and isinstance(
                inner.slice, cst.Index
            ):
                inner_type = inner.slice.value
            else:
                inner_type = annotation
            if isinstance(field_arg, cst.SubscriptElement) and isinstance(
                field_arg.slice, cst.Index
            ):
                field_expr = field_arg.slice.value
                if (
                    isinstance(field_expr, cst.Call)
                    and isinstance(field_expr.func, cst.Name)
                    and field_expr.func.value == "Field"
                ):
                    return inner_type, _PydanticStubTransformer._has_default(
                        field_expr
                    )
            return inner_type, _PydanticStubTransformer._has_default(value)
        return annotation, _PydanticStubTransformer._has_default(value)

    @staticmethod
    def _has_default(value: cst.BaseExpression | None) -> bool:
        if value is None:
            return False
        if not isinstance(value, cst.Call):
            return True
        if not (
            isinstance(value.func, cst.Name) and value.func.value == "Field"
        ):
            return True
        return any(
            arg.keyword is None
            or arg.keyword.value in ("default", "default_factory")
            for arg in value.args
        )


class GenerateStubs(Modifier):
    """Generates type stubs for files in specified directories with Pydantic post-processing.

    Runs stubgen (from mypy) on the subset of changed files that fall under the
    configured directories, then post-processes every stub in output_dir. A two-phase
    approach first builds a cross-file registry of Pydantic class fields (resolving
    imports between stub files), then injects precise keyword-only constructors.
    Inherited fields from parent models — including those defined in other stub files —
    are included in the child's constructor. ClassVar fields and private fields
    (names starting with '_') are excluded from all generated constructors.

    Examples:
        Configuration:
            >>> modifier = GenerateStubs(directories=(Path("src"),))
            >>> modifier = GenerateStubs(directories=(Path("src"),), output_dir=Path("stubs"))

    Note:
        Requires mypy to be installed (pip install any-hook[generate-stubs]).
        Returns True if any stub files were created or modified.
        Only processes files from FileData that are under one of the directories.
    """

    type: Literal[GenerateStubsModifierType.generate_stubs] = (
        GenerateStubsModifierType.generate_stubs
    )
    directories: tuple[Path, ...] = Field(
        min_length=1,
        description="Source directories; only FileData paths under these are stubbed.",
    )
    output_dir: Path = Field(
        default=Path("."),
        description="Output directory for generated stub files. Stub discovery is scoped to output_dir/directory for each configured directory, so '.' is safe as a default.",
    )

    def modify(self, data: Iterable[FileData]) -> bool:
        files_to_stub = [
            fd.path
            for fd in data
            if any(fd.path.is_relative_to(d) for d in self.directories)
        ]
        if not files_to_stub:
            return False
        before = self._snapshot_stubs()
        subprocess.run(
            [
                "stubgen",
                "-o",
                str(self.output_dir.absolute()),
                *map(str, files_to_stub),
            ],
            check=True,
        )
        stub_files = self._scoped_stub_files()
        registry = _build_registry(files_to_stub, self.output_dir.absolute())
        for stub_file in stub_files:
            self._post_process_stub(stub_file, registry)
        return self._snapshot_stubs() != before

    def _post_process_stub(
        self, stub_file: Path, registry: dict[_ClassKey, list[_FieldEntry]]
    ) -> None:
        content = stub_file.read_text()
        transformer = _PydanticStubTransformer(stub_file, registry)
        new_content = cst.parse_module(content).visit(transformer).code
        new_content = fix_code(new_content)
        if new_content == content:
            return
        stub_file.write_text(new_content)
        self._output(f"Stub {stub_file} was post-processed")

    def _scoped_stub_files(self) -> list[Path]:
        result: list[Path] = []
        for d in self.directories:
            scan_path = self.output_dir / d
            if scan_path.exists():
                result.extend(scan_path.rglob("*.pyi"))
        return result

    def _snapshot_stubs(self) -> dict[Path, str]:
        return {f: f.read_text() for f in self._scoped_stub_files()}
