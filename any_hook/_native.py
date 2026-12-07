import os
import shutil
import subprocess
import sysconfig
from collections.abc import Sequence
from pathlib import Path

EXECUTABLE_NAME = "any-hook-detectors"
EXECUTABLE_ENVIRONMENT_VARIABLE = "ANY_HOOK_DETECTORS"
NATIVE_FLAGS = frozenset({"--list-detectors", "--post-edit"})


class NativeDetectorError(RuntimeError):
    pass


def find_executable() -> Path:
    override = os.environ.get(EXECUTABLE_ENVIRONMENT_VARIABLE)
    if override:
        return Path(override)
    search_path = os.pathsep.join(
        (sysconfig.get_path("scripts"), os.environ.get("PATH", os.defpath))
    )
    found = shutil.which(EXECUTABLE_NAME, path=search_path)
    if found is None:
        raise NativeDetectorError(
            f"{EXECUTABLE_NAME} was not found. Install any-hook from a wheel "
            "or build it with `cargo install --path rust` (Rust is required "
            "when installing from source)."
        )
    return Path(found)


def run_native(
    arguments: Sequence[str],
    stdin: str | None = None,
    cwd: Path | None = None,
) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        (find_executable(), *arguments),
        input=stdin,
        capture_output=True,
        text=True,
        encoding="utf-8",
        cwd=cwd,
        check=False,
    )


def delegate_to_native(arguments: Sequence[str]) -> int:
    return subprocess.run(
        (find_executable(), *arguments), check=False
    ).returncode
