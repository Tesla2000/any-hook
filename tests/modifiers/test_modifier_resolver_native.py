import pytest

from any_hook.files_modifiers._modifier_resolver import (
    default_modifier_resolver,
)
from any_hook.files_modifiers._modifier_type import NativeDetectorType
from any_hook.files_modifiers.native_detector import NativeDetector


class TestNativeResolution:
    @pytest.mark.parametrize("type_", NativeDetectorType)
    def test_resolves_to_native_detector(
        self, type_: NativeDetectorType
    ) -> None:
        modifier = default_modifier_resolver.resolve({"type": type_})
        assert isinstance(modifier, NativeDetector)
        assert modifier.type is type_

    def test_options_are_kept_for_the_binary(self) -> None:
        modifier = default_modifier_resolver.resolve(
            {
                "type": NativeDetectorType.forbidden_functions,
                "forbidden_functions": ("hasattr",),
                "excluded_paths": ("tests/*",),
            }
        )
        assert isinstance(modifier, NativeDetector)
        assert modifier.model_dump(
            mode="json", exclude={"outputs"}, exclude_unset=True
        ) == {
            "type": NativeDetectorType.forbidden_functions,
            "forbidden_functions": ["hasattr"],
            "excluded_paths": ["tests/*"],
        }
