# TODO

整理于 2026-11-30。勾掉已完成的事项；新待办直接往下加。

## 缺陷

- [ ] **按 F2 再按 F1，两次截图叠加，多次按 F1 也是一样**
  - 现象：全屏截图的覆盖层还开着时按 F1，画面叠在一起。
  - 原因（读代码得出，还没复现）：`begin_capture`（`src/app/window.rs`）不检查是否已有会话。旧覆盖层还在屏幕上就被截进了新画面，旧会话随后被直接覆盖。
  - 修法：覆盖层打开期间忽略截图热键和托盘的截图菜单项，也就是在 `begin_capture` 开头判断 `self.session.is_some()` 直接返回。

## 待验证

- [ ] 提交 `ab936a0`（覆盖层改为 deferred viewport）时只跑了 fmt / clippy / test，Python 冒烟测试没有跑。至少要跑 `tests\app\app.py`、`tests\app\files.py`、`tests\capture\capture.py`、`tests\capture\overlay.py`、`tests\platform\platform.py`；`tests\smoke_lib.py` 是公共库且改过，稳妥起见整套跑一遍。跑之前先 `cargo build --release`，期间机器要保持空闲。
- [ ] `release.ps1` 入库后还没试跑过，用 `.\release.ps1 -DryRun` 走一遍。

## 待整理

- [ ] 测试依赖没有地方声明：`tests/requirements.txt` 已删除，pillow、pywinauto 没有写进任何清单，`tests/README.md` 第 10、31 行还在引用它。迁进 `pyproject.toml`（现在还是 uv 模板，没有依赖）或恢复文件，并更新 `tests\README.md`。
- [ ] uv 生成的脚手架（`pyproject.toml`、`uv.lock`、`.python-version`、`src/rust_shot/__init__.py`）已入库，但 `pyproject.toml` 还是模板内容（描述是 "Add your description here"）。确认保留还是清理。
- [ ] `buld.ps1` 已入库，内容只有一行 `./installer/build.ps1`，文件名疑似拼错。确认保留还是删除。

## 环境

- [ ] PowerShell 里 `Microsoft.PowerShell.Security` 模块加载失败，`Set-ExecutionPolicy` 用不了，`.venv\Scripts\Activate.ps1` 也就没法激活。没修之前可以直接调用 `.venv\Scripts\python.exe` 跑测试，并确认里面装了 pillow 和 pywinauto。

## 较早的待办（原 `todo.txt`，已并入本文件）

- [ ] app常见多语言支持
- [ ] 安装文件常见多语言支持
