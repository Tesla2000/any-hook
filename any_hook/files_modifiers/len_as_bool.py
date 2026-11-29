import re
from typing import Literal, TypeGuard

from libcst import (
    Arg,
    BaseExpression,
    Call,
    If,
    Name,
    Not,
    UnaryOperation,
    While,
)

from any_hook._file_data import FileData
from any_hook.files_modifiers._ignore_aware_transformer import (
    IgnoreAwareTransformer,
)
from any_hook.files_modifiers._modifier_type import BaseModifierType
from any_hook.files_modifiers.separate_modifier import SeparateModifier


class _LenAsBoolTransformer(IgnoreAwareTransformer):
    def __init__(self, ignore_pattern: re.Pattern[str]) -> None:
        super().__init__(ignore_pattern)

    def visit_If(self, node: If) -> bool:
        self._push_compound_ignore(node)
        return True

    def leave_If(self, _: If, updated_node: If) -> If:
        ignored = self._pop_compound_ignore()
        if ignored:
            return updated_node
        new_test = self._simplify_len(updated_node.test)
        if new_test is updated_node.test:
            return updated_node
        return updated_node.with_changes(test=new_test)

    def visit_While(self, node: While) -> bool:
        self._push_compound_ignore(node)
        return True

    def leave_While(self, _: While, updated_node: While) -> While:
        ignored = self._pop_compound_ignore()
        if ignored:
            return updated_node
        new_test = self._simplify_len(updated_node.test)
        if new_test is updated_node.test:
            return updated_node
        return updated_node.with_changes(test=new_test)

    def leave_UnaryOperation(
        self, original_node: UnaryOperation, updated_node: UnaryOperation
    ) -> BaseExpression:
        if self._is_ignored(original_node):
            return updated_node
        if not isinstance(updated_node.operator, Not):
            return updated_node
        if not self._is_len_call(updated_node.expression):
            return updated_node
        len_call = updated_node.expression
        return updated_node.with_changes(expression=len_call.args[0].value)

    def leave_Call(
        self, original_node: Call, updated_node: Call
    ) -> BaseExpression:
        if self._is_ignored(original_node):
            return updated_node
        if not isinstance(updated_node.func, Name):
            return updated_node
        if updated_node.func.value != "bool":
            return updated_node
        if len(updated_node.args) != 1:
            return updated_node
        if not self._is_len_call(updated_node.args[0].value):
            return updated_node
        len_call = updated_node.args[0].value
        inner_arg = len_call.args[0].value
        return updated_node.with_changes(args=(Arg(value=inner_arg),))

    @staticmethod
    def _is_len_call(node: object) -> TypeGuard[Call]:
        return (
            isinstance(node, Call)
            and isinstance(node.func, Name)
            and node.func.value == "len"
            and len(node.args) == 1
        )

    def _simplify_len(self, node: BaseExpression) -> BaseExpression:
        if not self._is_len_call(node):
            return node
        return node.args[0].value


class LenAsBool(SeparateModifier[_LenAsBoolTransformer]):
    type: Literal[BaseModifierType.len_as_bool] = BaseModifierType.len_as_bool

    def create_transformer(
        self, ignore_pattern: re.Pattern[str]
    ) -> _LenAsBoolTransformer:
        return _LenAsBoolTransformer(ignore_pattern)

    def _modify_file(self, file_data: FileData) -> bool:
        if "len(" not in file_data.content:
            return False
        return super()._modify_file(file_data)
