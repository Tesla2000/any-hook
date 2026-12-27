#!/usr/bin/env bash
set -e

git config --global --add safe.directory /workspace

# gh authenticates via GH_TOKEN (from the project's .env) or a persisted `gh auth login`;
# pushes go over the forwarded SSH agent, so keep gh on the same protocol
gh config set git_protocol ssh

# trust GitHub's host key once so submodule fetches over SSH don't stop at the prompt
mkdir -p /home/dev/.ssh
ssh-keygen -F github.com >/dev/null 2>&1 || ssh-keyscan github.com >> /home/dev/.ssh/known_hosts 2>/dev/null || true
# shared agentic config (hooks, skills, agents, commands, rules) comes from submodules.
# .devcontainer is skipped: it is already checked out (this script lives in it), and /workspace
# is the host checkout, so updating it would move it off the branch being worked on
git -c submodule..devcontainer.update=none submodule update --init --recursive
# register the four plugin marketplaces and install the plugins into the user scope;
# the project settings.json (read-only in the container) already enables them
if command -v claude >/dev/null 2>&1; then
  for name in hooks skills agents commands; do
    claude plugin marketplace add "./.claude/shared/${name}" || true
    claude plugin install "agentic-${name}@agentic-${name}" || true
  done
fi
gh auth status >/dev/null 2>&1 || echo "WARNING: gh is not authenticated. Add GH_TOKEN to the project's .env or run 'gh auth login' in the container."

uv sync --group dev
echo 'source "$UV_PROJECT_ENVIRONMENT/bin/activate"' >> /home/dev/.bashrc
echo 'eval "$(fzf --bash)"' >> /home/dev/.bashrc
# pre-commit refuses to install while a local core.hooksPath is set; clear a stale one first
git config --local --unset-all core.hooksPath || true
uv run pre-commit install --hook-type pre-commit --hook-type pre-push
