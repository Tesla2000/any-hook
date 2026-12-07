from enum import StrEnum


class NativeDetectorType(StrEnum):
    absolute_private_import_check = "absolute-private-import-check"
    arbitrary_types_allowed_check = "arbitrary-types-allowed-check"
    check_untracked = "check-untracked"
    comment_detector = "comment-detector"
    field_validator_check = "field-validator-check"
    forbidden_functions = "forbidden-functions"
    instance_of_pydantic_model_detector = "instance-of-pydantic-model-detector"
    leaky_mapping_typing = "leaky-mapping-typing"
    local_imports = "local-imports"
    mark_any = "mark-any"
    model_validator_return_check = "model-validator-return-check"
    multiple_public_classes_check = "multiple-public-classes-check"
    private_import_detector = "private-import-detector"
    raise_annotation_check = "raise-annotation-check"
    test_if_checker = "test-if-checker"
