ObjectToAny
===========

Type: ``object-to-any``

Converts all uses of ``object`` in type annotations to ``Any`` for better type checking compatibility.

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
         - id: object-to-any
