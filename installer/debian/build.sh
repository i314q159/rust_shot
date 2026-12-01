#!/usr/bin/env bash
# 构建 Debian 包：cargo build --release → cargo deb → outputs/*.deb
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)"
if [ -z "$version" ]; then
    echo "无法从 Cargo.toml 读取版本号" >&2
    exit 1
fi
echo "RustShot $version"

if ! command -v cargo-deb >/dev/null 2>&1; then
    echo "缺少 cargo-deb：请先运行 cargo install cargo-deb" >&2
    exit 1
fi
if ! command -v dpkg-deb >/dev/null 2>&1; then
    echo "缺少 dpkg-deb：请安装 dpkg-dev" >&2
    exit 1
fi

rm -f target/debian/rustshot_"${version}"*.deb
cargo deb

shopt -s nullglob
debs=(target/debian/rustshot_"${version}"*.deb)
if [ ${#debs[@]} -eq 0 ]; then
    echo "cargo deb 没有生成 .deb" >&2
    exit 1
fi

mkdir -p outputs
for deb in "${debs[@]}"; do
    cp -f "$deb" outputs/
    echo "deb: outputs/$(basename "$deb")"
done
