PydanticV1ToV2
==============

Type: ``pydantic-v1-to-v2``

Migrates ``pydantic.v1`` imports to direct ``pydantic`` imports, removing the v1 compatibility layer.

Configuration
-------------

This modifier has no additional configuration parameters beyond the common options described in :doc:`../cli`.

Usage Example
-------------

In your ``.pre-commit-config.yaml``:

.. code-block:: yaml

   repos:
     - repo: https://github.com/Tesla2000/any-hook
       rev: v0.1.16
       hooks:
         - id: pydantic-v1-to-v2

Related Modifiers
-----------------

* :doc:`pydantic_config_to_model_config` - Completes the Pydantic v1 to v2 migration by converting Config classes
