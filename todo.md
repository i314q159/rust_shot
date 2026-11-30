# TODO

整理于 2026-11-30。勾掉已完成的事项；新待办直接往下加。

## 缺陷

- [x] **按 F2 再按 F1，两次截图叠加，多次按 F1 也是一样**（2026-11-30）
  - 修法：`begin_capture`（`src/app/window.rs`）开头判断 `self.session.is_some()` 直接返回，覆盖层打开期间忽略截图热键和托盘截图菜单项。
  - 验证：`tests/capture/capture.py reentry` 通过（ignored=2 captures=1 overlays=1）；fmt / clippy / test 通过。

## 待验证

- [x] 提交 `ab936a0`（覆盖层改为 deferred viewport）时只跑了 fmt / clippy / test，Python 冒烟测试没有跑（2026-11-30 整套跑完）。
  - 顺带修了三处**冒烟测试自身**的过时断言，都是 `ab936a0` 改了行为但没跟上：
    - `tests/app/app.py` 仍按"窗口移到屏幕外"判断面板已隐藏，实际 `ab936a0` 改用 DWM cloak（窗口留在原位、`IsWindowVisible` 仍为真）。改判 `cloaked()`。
    - `tests/app/files.py`、`tests/capture/capture.py` 只等覆盖层窗口存在就拖拽；覆盖层先隐藏创建、首帧后才显示，拖早了选区尺寸会跑偏（500x400 变成 503x423、462x343 之类）。改用 `smoke_lib.wait_overlay()` 等真正可见。
  - 另修 `release.ps1` 两个真 bug：查不到标签时 `(& git tag --list $tag).Trim()` 对 `$null` 报错（发版路径本身会挂）；`Write-Step 'a' + 'b'` 只绑定第一个参数，dry-run 打印的版本号丢失。
  - 再修 `release.ps1` 一个更严重的 bug：Cargo.lock 的替换串用 `'$1' + $newVersion + '$2'`，`$1` 紧跟版本号会组成 `$10.1.11`，.NET 把它当成第 10 组（不存在）原样输出，把 `[[package]]` 整段写坏。改用 `${1}` / `${2}`。已在临时克隆 + 本地裸仓库里验证：发版提交现在正好 2 行，`cargo metadata --locked` 通过。

## 待整理

- [x] 测试依赖迁进 `pyproject.toml`（pillow>=11.0、pywinauto>=0.6.9），重新生成 `uv.lock`；`tests/README.md` 改为用 `uv run` 执行，不再引用已删除的 `tests/requirements.txt`。
