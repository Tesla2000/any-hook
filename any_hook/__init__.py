import sys

from any_hook.__main__ import Main
from any_hook._file_data import FileData
from any_hook._native import NATIVE_FLAGS, delegate_to_native


class _Main:
    def __call__(self) -> int:
        arguments = sys.argv[1:]
        if NATIVE_FLAGS.intersection(arguments):
            return delegate_to_native(arguments)
        return Main().cli_cmd()


main = _Main()
__all__ = ["main", "FileData"]
