# tests

RustShot 的 Python 冒烟测试。合成输入驱动真实进程，截图取证，读应用日志断言。

```
tests/
├── gpui/              当前 GPUI 界面的冒烟套件（推荐）
│   ├── lib.py         启动 / 窗口查找 / PostMessage 输入 / 截图断言
│   ├── panel.py       主面板：启动尺寸、关窗隐藏到托盘、--tray
│   ├── capture.py     区域 / 全屏截图、剪贴板、覆盖层客户区尺寸
│   ├── overlay.py     选区导出、Esc、矩形、马赛克、文字、对齐、移动选区
│   ├── text.py        文字编辑框软折行、长文本滚动、Home/End
│   └── ime.py         真机中文输入法（组合文本、候选窗、上屏导出）
├── probe.py           旧版（egui）合成输入与截图原语
├── smoke_lib.py       旧版共用工具
├── checks.py          旧版逐场景人工校验
├── app/ capture/ config/ platform/ theme/ update/ ui/   旧版套件
```

## 当前套件（`tests/gpui`）

```powershell
cargo build --release
uv run python tests\gpui\panel.py
uv run python tests\gpui\capture.py
uv run python tests\gpui\overlay.py
uv run python tests\gpui\text.py
```

不带参数跑该脚本的全部用例；带参数只跑单个，例如
`uv run python tests\gpui\overlay.py mosaic`。

退出码 0 全通过，1 有失败；每个用例打印 `PASS` / `FAIL`。

### 工作方式

- 启动前把 `target\release\rust_shot.exe` 复制到 `%TEMP%\rustshot-gpui\app\`，
  每次以干净的 `config.toml` 与 `LOCALAPPDATA` 启动，截图落在
  `%TEMP%\rustshot-gpui\shots\`。
- 只操作这个副本，结束时只结束它自己的 PID，不会影响托盘里正常运行的实例。
- 鼠标 / 键盘用 `PostMessage` 投递 `WM_MOUSEMOVE` / `WM_LBUTTONDOWN` /
  `WM_KEYDOWN` / `WM_CHAR`，不占用真实鼠标键盘。
- 覆盖层按 `Zed::Window` + 空标题 + 非 DWM cloak 定位；面板按标题里的
  `RustShot` 定位。窗口客户区用 `GetClientRect` + `ClientToScreen` 量
  （`GetWindowRect` 含 DWM 阴影）。

### 已知限制

- `WM_CHAR` 会丢掉控制字符，换行、Shift+Enter 和方向键组合无法合成分输入；
  换行 / ↑↓ / 字素簇 / 输入法排版由 `src/gpui_ui/overlay.rs` 的单元测试覆盖。
- `tests/gpui/ime.py` 依赖真机中文输入法（本机 `zh-Hans-CN`，布局 0x804），
  且必须用 `SendInput` 发真实按键：PostMessage 无法跨进程注入 IME 上下文。
  运行期间不要切换前台窗口；它会验证组合文本、候选窗跟随光标、上屏导出。
- 多显示器与 125% / 150% DPI 需要在对应显示器上手动跑一次（本机为单屏
  1920×1080 @100%）。

## 旧版套件（egui 时代）

`tests/app`、`tests/capture`、`tests/ui` 等脚本按 egui 版窗口标题与日志断言，
其中 `src/ui`、`src/capture/overlay` 已在 2026-12-05 删除，界面相关的用例
不再适用；`config`、`platform`、`update` 里不依赖界面的部分仍可参考。

⚠️ 旧版 `smoke_lib.stop_apps()` 会执行 `taskkill /F /IM rust_shot.exe`，
会连托盘里正常运行的安装版一起结束。当前套件不调用它。

## 依赖

依赖声明在项目根目录的 `pyproject.toml`，由 [uv](https://docs.astral.sh/uv/)
管理；锁文件 `uv.lock` 入库，Python 版本由 `.python-version` 固定（3.14）。
`uv run` 会在需要时自动创建 `.venv` 并按 `uv.lock` 同步依赖。

| 包 | 用途 |
| --- | --- |
| `pillow` | 截屏（`ImageGrab`）、剪贴板取证、像素断言 |
| `pywinauto` | 旧版套件定位托盘按钮（当前套件未使用） |

鼠标键盘输入只用 `ctypes` 调 `user32`。
