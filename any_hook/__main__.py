from __future__ import annotations

from pathlib import Path

import libcst
from pydantic import Field
from pydantic_settings import (
    BaseSettings,
    CliPositionalArg,
    SettingsConfigDict,
)

from any_hook._file_data import FileData
from any_hook._transaction import transaction
from any_hook.files_modifiers import AnyModifier, Modifier
from any_hook.files_modifiers.agito import Agito


class Main(BaseSettings):
    model_config = SettingsConfigDict(
        cli_parse_args=True,
    )
    paths: CliPositionalArg[list[Path]]
    modifiers: tuple[AnyModifier, ...] = Field(min_length=1)
    convert_to_agito: bool = True

    def cli_cmd(self) -> bool:
        with transaction(self.paths) as (paths, contents):
            files_data = tuple(
                map(
                    lambda path, content_: FileData(
                        path, content_, libcst.parse_module(content_)
                    ),
                    paths,
                    contents,
                )
            )
            modifiers: tuple[Modifier, ...] = (
                (Agito(modifiers=self.modifiers),)
                if self.convert_to_agito
                else self.modifiers
            )
            return any(list(map(lambda m: m.modify(files_data), modifiers)))


if __name__ == "__main__":  # pragma: no cover
    Main().cli_cmd()
