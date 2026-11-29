import re
from typing import Literal

from libcst import (
    Comma,
    Element,
    ParenthesizedWhitespace,
    Return,
    RightParen,
    Tuple,
)

from any_hook._file_data import FileData
from any_hook.files_modifiers._ignore_aware_transformer import (
    IgnoreAwareTransformer,
)
from any_hook.files_modifiers._modifier_type import BaseModifierType
from any_hook.files_modifiers.separate_modifier import SeparateModifier


class _ReturnTupleParensDropTransformer(IgnoreAwareTransformer):
    def __init__(self, ignore_pattern: re.Pattern[str]) -> None:
        super().__init__(ignore_pattern)

    def leave_Return(
        self, original_node: Return, updated_node: Return
    ) -> Return:
        if self._is_ignored(original_node):
            return updated_node
        value = updated_node.value
        if not isinstance(value, Tuple):
            return updated_node
        if not value.lpar:
            return updated_node
        if not value.elements:
            return updated_node
        if not self._is_single_line(value):
            return updated_node
        return updated_node.with_changes(
            value=value.with_changes(lpar=[], rpar=[])
        )

    @staticmethod
    def _is_single_line(node: Tuple) -> bool:

        if any(
            isinstance(paren.whitespace_after, ParenthesizedWhitespace)
            for paren in node.lpar
        ):
            return False
        for element in node.elements:
            if isinstance(element, Element) and isinstance(
                element.comma, Comma
            ):
                if isinstance(
                    element.comma.whitespace_after, ParenthesizedWhitespace
                ):
                    return False
        if any(
            isinstance(paren, RightParen)
            and isinstance(paren.whitespace_before, ParenthesizedWhitespace)
            for paren in node.rpar
        ):
            return False
        return True


class ReturnTupleParensDrop(
    SeparateModifier[_ReturnTupleParensDropTransformer]
):
    type: Literal[BaseModifierType.return_tuple_parens_drop] = (
        BaseModifierType.return_tuple_parens_drop
    )

    def create_transformer(
        self, ignore_pattern: re.Pattern[str]
    ) -> _ReturnTupleParensDropTransformer:
        return _ReturnTupleParensDropTransformer(ignore_pattern)

    def _modify_file(self, file_data: FileData) -> bool:
        if "return (" not in file_data.content:
            return False
        return super()._modify_file(file_data)
