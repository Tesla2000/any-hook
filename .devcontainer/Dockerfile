FROM ghcr.io/astral-sh/uv:python3.12-bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
        git \
        curl \
        ca-certificates \
        build-essential \
        bubblewrap \
        socat \
        nodejs \
        npm \
        openssh-client \
        locales-all \
        pulseaudio-utils \
    && rm -rf /var/lib/apt/lists/*

RUN ["/bin/bash", "-c", "set -euo pipefail && \
    mkdir -p -m 755 /etc/apt/keyrings && \
    curl -fsSL https://cli.github.com/packages/githubcli-archive-keyring.gpg \
      -o /etc/apt/keyrings/githubcli-archive-keyring.gpg && \
    chmod go+r /etc/apt/keyrings/githubcli-archive-keyring.gpg && \
    echo \"deb [arch=$(dpkg --print-architecture) signed-by=/etc/apt/keyrings/githubcli-archive-keyring.gpg] https://cli.github.com/packages stable main\" \
      > /etc/apt/sources.list.d/github-cli.list && \
    apt-get update && apt-get install -y --no-install-recommends gh && \
    rm -rf /var/lib/apt/lists/*"]

RUN ["/bin/bash", "-c", "set -euo pipefail && \
    curl -fsSL https://github.com/junegunn/fzf/releases/download/v0.62.0/fzf-0.62.0-linux_amd64.tar.gz \
      | tar -xz -C /usr/local/bin && \
    chmod +x /usr/local/bin/fzf"]

ENV LANG=en_US.UTF-8
ENV LC_ALL=en_US.UTF-8

RUN npm install -g @anthropic-ai/claude-code

RUN groupadd --gid 1000 dev && useradd --uid 1000 --gid 1000 --shell /bin/bash --create-home dev

ENV UV_LINK_MODE=copy
ENV UV_PROJECT_ENVIRONMENT=/home/dev/.venvs/devcontainer-venv
ENV PATH="/home/dev/.venvs/devcontainer-venv/bin:${PATH}"
ENV PRE_COMMIT_HOME="/.jbdevcontainer/pre-commit"

RUN mkdir -p /.jbdevcontainer/pre-commit && chown -R dev:dev /.jbdevcontainer

WORKDIR /workspace
RUN chown dev:dev /workspace

USER dev

RUN mkdir -p /home/dev/.claude
RUN mkdir -p /home/dev/.config/rtk /home/dev/.config/gh && \
    chown -R dev:dev /home/dev/.config

# any-hook (pre-edit detectors) is not on PyPI, so build the latest GitHub release.
# It is a Rust binary: rustup provides the toolchain, uv installs the tool to ~/.local/bin.
ENV PATH="/home/dev/.cargo/bin:/home/dev/.local/bin:${PATH}"
# the base image points uv's tool bin at /usr/local/bin, which dev cannot write to
ENV UV_TOOL_BIN_DIR=/home/dev/.local/bin
RUN ["/bin/bash", "-c", "set -euo pipefail && \
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
      | sh -s -- -y --profile minimal --default-toolchain stable && \
    rustc --version"]
RUN uv tool install --python 3.12 \
      "git+https://github.com/Tesla2000/any-hook@v3.27.0" && \
    any-hook --help >/dev/null

# pre-edit check wrapper: the installed any-hook has no stdin mode, so the hook's
# executable setting points at this script (see hooks/configs/pre_tool_use_edit.json)
COPY --chown=dev:dev .devcontainer/any-hook-check-stdin /home/dev/.local/bin/any-hook-check-stdin

COPY --chown=dev:dev pyproject.toml uv.lock .pre-commit-config.yaml README.md ./
RUN uv sync --group dev --no-install-project
RUN git config --global user.email "build@example.com" && \
    git config --global user.name "Build" && \
    git init && git add -A && git commit -m init && \
    pre-commit run --all-files; rm -rf .git
