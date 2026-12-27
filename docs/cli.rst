Command Line Reference
======================

``any-hook`` is a single native program. Every modifier is selected and configured with JSON.

Synopsis
--------

.. code-block:: bash

   any-hook --modifiers '<json or path>' [--convert_to_agito true|false] FILE...
   any-hook --list-modifiers
   any-hook --post-edit < payload.json

``--modifiers`` takes a JSON list of modifier configurations and can be repeated. Every entry has a
``type`` naming the modifier (see :doc:`modifiers/index` and ``any-hook --list-modifiers``) and the
options of that modifier. Files that do not end in ``.py`` are ignored.

If the value is the path of an existing file, the JSON is read from that file instead, for example
``any-hook --modifiers modifiers.json FILE...``. Relative paths are resolved against the working
directory. Any other value is parsed as inline JSON.

Multiple sources are merged by concatenation. Each ``--modifiers`` value, whether a file or inline
JSON, contributes its entries in the order given on the command line. Entries are never replaced or
deduplicated, so two entries with the same ``type`` both run.

Common options
--------------

``excluded_paths``
    Glob patterns of files to skip. Cannot be combined with ``included_paths``.

``included_paths``
    Glob patterns of files to process. Cannot be combined with ``excluded_paths``.

``excluded_lines``
    ``"path_glob:line"`` or ``"path_glob:start-end"`` entries for lines to leave alone.

``ignore_pattern``
    Regex matched against comments that suppress a finding. The default is ``#\s*ignore``.

``outputs``
    List of ``{"type": "stdout"}`` entries. Each one makes the modifier report once on standard
    output, so an empty list silences it. ``{"type": "recording"}`` entries swallow the report.

Agito
-----

By default every modifier is run through one ``agito``. Detectors and generators run first, in the
configured order, and the first one that reports ends this part of the run. Then every fixer runs
over each file and the changed files are written once, after all fixers have succeeded. Pass
``--convert_to_agito false`` to run each top-level modifier on its own, so that every detector reports.

Exit codes
----------

``0``
    Nothing was reported and no file changed.

``1``
    A violation was reported, a file was modified, or a file has a syntax error.

``2``
    The configuration is invalid or a modifier failed. No file is changed.

Checking edited files
---------------------

``--post-edit`` reads a Claude Code ``PostToolUse`` payload from standard input and checks the edited
file with the detectors configured for the ``any-hook`` hook in ``.pre-commit-config.yaml``. It never
modifies files. It prints violations to standard error and exits with ``2``; other failures exit with ``1``.
