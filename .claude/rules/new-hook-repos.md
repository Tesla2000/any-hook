# Adding a new hook

## Rules

- Before any change for a new hook, ask the user where it runs: pre-edit (PreToolUse on Write/Edit, blocks the edit) or stop only (Stop hook, blocks the stop). Do not infer it from the hook's name or purpose. Use AskUserQuestion. Pre-edit and stop can both be wanted.
- Repos and their roles:
  - any-hook (`Tesla2000/any-hook`, worktree `/home/dev/worktrees/any-hook/<name>`): a single-file detector in Rust.
  - any-hook-config (`Tesla2000/any-hook-config`, worktree `/home/dev/worktrees/any-hook-config/<name>`): enables a detector by default in `modifiers.json`.
  - agentic-hooks (`Tesla2000/agentic-hooks`, submodule `.claude/shared/hooks`, worktree `/home/dev/worktrees/agentic-hooks/<name>`): Python pre-edit and stop hooks, and the any-hook pin used by pre-edit.
  - workspace (`/workspace`): the `.claude/shared/hooks` submodule pointer, and any-hook args in `.pre-commit-config.yaml` if this repo should run the detector.
- Pre-edit via an any-hook detector: add the detector in any-hook (Rust file, `REGISTRY` and `pub mod` in `rust/src/detectors/mod.rs`, README section and TOC entry, Rust and Python tests). Release any-hook. Add the entry to any-hook-config `modifiers.json`. In agentic-hooks, bump the any-hook `rev` in `.pre-commit-config.yaml` to that release and add the entry to its `args`. `pre_edit_detectors_hook` picks it up from there. Then bump the workspace submodule pointer.
- Pre-edit via a Python hook: add the class under `agentic_hooks/hooks/` with tests, register it in `hooks/configs/pre_tool_use_edit.json`, and document it in `README.md`. Then bump the workspace submodule pointer.
- Stop hook: add a `StopCheckpoint` subclass under `agentic_hooks/hooks/stop_*`. Implement the abstract classmethods `_get_identifier()` and `_get_title()`, each returning `str`, and `_run` returning `self._block(...)` or `self._pass_gate(...)`. Add a `STOP_*` member to `HookType` in `agentic_hooks/hooks/_hook_type.py` and a `case` in `agentic_hooks/hooks/factory/_factory.py` that returns `<Class>.model_validate(config)`. Register it in `hooks/configs/stop.json` in a `parallel_runner_hook` list, document it in `README.md`, and bump the workspace submodule pointer. It needs no any-hook change.
- Order: any-hook PR, merged, then released; then any-hook-config PR, merged after that release; then the agentic-hooks PR with the pin bump, config and docs; then the workspace submodule bump. Never open a PR that depends on a release that doesn't exist yet.
- Before opening PRs: run pre-commit in each worktree. A new any-hook detector can fail on existing code in agentic-hooks; fix the code or ask the user first. Do not exclude files without asking. Run the full test suite, including the 100% coverage gate in agentic-hooks. Check CI with `gh pr checks <n> -R <repo>` and report any failure with its log.
