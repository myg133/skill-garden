#!/bin/bash
# Skill Garden CLI Installer
set -e

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
CLI_NAME="skillgarden"

install_system() {
    ln -sf "$SCRIPT_DIR/${CLI_NAME}" "/usr/local/bin/${CLI_NAME}"
    chmod +x "$SCRIPT_DIR/${CLI_NAME}"
}

install_user_local() {
    mkdir -p "$HOME/.local/bin"
    cp "$SCRIPT_DIR/${CLI_NAME}" "$HOME/.local/bin/${CLI_NAME}"
    chmod +x "$HOME/.local/bin/${CLI_NAME}"

    if [[ ":$PATH:" != *":$HOME/.local/bin:"* ]]; then
        echo 'export PATH="$HOME/.local/bin:$PATH"' >> "$HOME/.bashrc"
        echo "已添加 ~/.local/bin 到 PATH (~/.bashrc)"
    fi
}

if [ -w "/usr/local/bin" ]; then
    install_system
else
    install_user_local
fi

# 安装随包下发的 config.toml 到 ~/.skillgarden/config.toml。
# CLI 只从这个路径读 server / token，不装进来 whoami 就会报「未配置服务器地址」。
CONFIG_SRC="$SCRIPT_DIR/config.toml"
CONFIG_DIR="$HOME/.skillgarden"
CONFIG_DST="$CONFIG_DIR/config.toml"
if [ -f "$CONFIG_SRC" ]; then
    mkdir -p "$CONFIG_DIR"
    if [ -f "$CONFIG_DST" ]; then
        cp "$CONFIG_DST" "$CONFIG_DST.bak"
        echo "已备份原配置到 $CONFIG_DST.bak"
    fi
    cp "$CONFIG_SRC" "$CONFIG_DST"
    echo "配置已写入 $CONFIG_DST"
else
    echo "未找到 config.toml，稍后可用 'skillgarden login <server>' 配置" >&2
fi
