#!/usr/bin/env bash
# 按当前系统分发到对应的打包脚本。
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

case "$(uname -s)" in
    Linux)
        exec bash "$root/installer/debian/build.sh" "$@"
        ;;
    MINGW* | MSYS* | CYGWIN*)
        exec pwsh -NoProfile -File "$root/installer/windows/build.ps1" "$@"
        ;;
    *)
        echo "不支持的系统：$(uname -s)；Linux 请直接运行 installer/debian/build.sh" >&2
        exit 1
        ;;
esac
