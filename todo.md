# GPUI 分支进度与待办

> 分支：`gpui`（基于 `main` 的 egui 版本，GPUI 入口默认关闭）
> 启动方式：`cargo run --features gpui-ui -- --gpui`
> 打包方式：`.\build.ps1 -Gpui -NoInstall` → `outputs\rust_shot_gpui.exe` / `outputs\RustShot-GPUI-Setup-<版本>.exe`
> 目标：用 GPUI 复刻 egui 版本已设计好的界面与全部操作，完全不影响原 egui 版本。

## 已完成

### 工程接入

- [x] 新增可选依赖 `gpui = 0.2.2` 与 feature `gpui-ui`；未启用时 egui 版本行为不变。
- [x] `src/main.rs` 增加 `--gpui` 启动分支，`src/gpui_ui/` 仅在 feature 下编译。
- [x] `build.rs` + `assets/windows.manifest`：嵌入 Common-Controls v6 与 PerMonitorV2，修复 GPUI（windows crate）调用 `TaskDialogIndirect` 时的 `STATUS_ENTRYPOINT_NOT_FOUND`。
- [x] `src/app/mod.rs` 的 `files` 模块改为 `pub(crate)`，供 GPUI 复用保存/剪贴板逻辑。

### 主面板（`src/gpui_ui/panel.rs`）

- [x] 470×460 无边框窗口、标题栏、整体布局与 egui 版本一致。
- [x] 区域截图 / 全屏截图按钮（F1 / F2）。
- [x] 保存目录显示、更改目录（原生对话框）、重置为默认。
- [x] “复制到剪贴板时保存 PNG”开关并持久化。
- [x] 截图快捷键说明、字体信息。
- [x] 主题菜单（浅色/深色/跟随系统）、语言菜单（中文/English）、帮助菜单。
- [x] 关于 / 许可证 / 代理设置 / 检查更新 对话框。
- [x] 隐藏到托盘、退出；启动即隐藏（`--tray` / 检查更新场景）与 DWM cloak 隐藏。
- [x] 截图前隐藏面板、DWM cloak、80ms 等画面消失后 BitBlt 抓屏；结束后 `activate_window()` 恢复面板。

### 覆盖层（`src/gpui_ui/overlay.rs`）

- [x] 全屏冻结画面、`RenderImage` 显示、缩放/DPI 换算。
- [x] 拖拽选区、点选悬停窗口、8 个控制点缩放、选区拖动、尺寸标签。
- [x] 选区外暗色遮罩（alpha 64 / 无选区 52）。
- [x] 工具栏：7 个工具、3 档线宽、6 色板、撤销、复制、保存、取消；选区靠下时工具栏自动放到上方。
- [x] 键盘：Esc 取消、Enter 复制、Ctrl+S 保存、Ctrl+Z 撤销、Ctrl+A 全选、Ctrl+C 复制、数字 1–7 切换工具。
- [x] 复制 / 保存复用 `crate::capture::shapes::render` 整图合成，保存走原生对话框，复制写系统剪贴板。
- [x] 截图后按原状态恢复面板。

### 标注

- [x] 矩形、箭头、画笔（采样点）、马赛克（9px 色块、15px 笔刷半径）、序号、文字。
- [x] 文字浮层编辑框：回车提交、Esc 取消、退格、Ctrl+V 粘贴、点击别处提交；空文字自动丢弃。
- [x] 撤销按钮与 Ctrl+Z。
- [x] 颜色/线宽切换（切换工具时自动提交正在编辑的文字）。
- [x] 选区内的实时预览：`shapes::render` 只渲染选区范围并作为图片叠加；正在输入的文字不参与合成。

### 托盘 / 热键 / 单实例（2026-12-04）

- [x] GPUI 主面板接入托盘图标与右键菜单（区域截图 / 全屏 / 显示面板 / 退出）。
- [x] 主面板/覆盖层共用 `app::worker`：全局热键 F1、F2、Ctrl+Alt+S、Ctrl+Alt+Q 生效。
- [x] GPUI 路径接入单实例互斥与命令行转发；`--panel` 转发后会自动取消托盘 cloak。
- [x] 关窗隐藏到托盘（DWM cloak），`--tray` / `--capture` / `--full` 启动时面板全程留在托盘，截图结束不回到前台。
- [x] `--check-update` 先隐藏面板，检查完成后自动恢复并显示更新对话框。
- [x] 更新对话框补齐“静默安装新版本”开关、Silent 模式下自动下载安装、安装完成释放互斥量并退出交给 helper。
- [x] `--apply-update` helper 重启时保留 `--gpui`。

### 覆盖层修正（2026-12-04）

- [x] **实时预览 R/B 颠倒已修复**：`render_image` 统一把 RGBA 转成 GPUI `RenderImage` 需要的 BGRA；截图确认预览中的红色矩形显示为红色。
- [x] 无选区时 Enter / Ctrl+C 导出整屏（与 egui 一致）。
- [x] 右键：文字编辑中提交文字，否则取消截图。
- [x] 文字编辑：字符级光标（←/→/Home/End/Delete）、Shift+Enter 换行、Ctrl+V 按光标插入、UTF-8 字符安全删除。
- [x] 文字选区：Shift+←/→/Home/End 扩选、Ctrl+A 全选、Ctrl+C/X 复制剪切、输入/退格替换选区；选区内蓝色高亮。
- [x] 编辑框内点击按横坐标定位光标（半角/全角近似字宽）。
- [x] 鼠标移到控制点/选区时显示缩放、移动、文本光标。
- [x] F2 按钮/菜单改为打开整屏覆盖层（与 egui 一致）；CLI `--full` 与 IPC `CMD_FULL` 仍是直接整屏复制。

### 构建 / 打包（2026-12-04）

- [x] `build.ps1 -Gpui -NoInstall` 可产出 `outputs\rust_shot_gpui.exe` 与 `outputs\RustShot-GPUI-Setup-0.1.12.exe`。
- [x] 修复 ISCC 输出名：`RustShot{#Suffix}-Setup-{version}`，GPUI 后缀才生成 `RustShot-GPUI-Setup-*`。
- [x] 默认 `build.ps1 -NoInstall` 仍产出 `RustShot-Setup-0.1.12.exe`。
- [x] `cargo build --release`（默认）与 `--features gpui-ui` 均通过。

### 已验证（合成窗口消息，不占用真实鼠标键盘）

- [x] 面板启动、单实例转发（第二个实例退出、首个实例取消 cloak）。
- [x] `--tray` 启动后窗口 cloak=1；转发 `--panel` 后 cloak=0。
- [x] WM_CLOSE 关窗后进程存活且 cloak=1。
- [x] WM_HOTKEY 4 打开区域覆盖层，WM_HOTKEY 5 退出进程。
- [x] `--full`：1920×1080 PNG 落盘 + 剪贴板提示。
- [x] 覆盖层合成鼠标拖出 500×400 选区，Enter 导出得到 500×400 PNG。
- [x] 覆盖层画红色矩形后截屏确认预览颜色正确、工具栏/选区/尺寸标签正常。
- [x] Ctrl+S 弹出原生“另存为”对话框，确认后落盘 500×400 PNG（`RustShot_20261204_212048.png`）。
- [x] 马赛克在彩色四象限窗口上验证：红块 `R=255 G=0 B=0`、红蓝分界块 `R=102 G=0 B=153`（平均色）、蓝块 `R=0 G=0 B=255`。
- [x] 文字光标编辑验证：输入 `abc`、左移、插入 `x`，截图显示 `abx▏c`，导出内容为 `abxc`。
- [x] `cargo clippy --features gpui-ui` 与默认 `cargo clippy` 均无警告。
- [x] `cargo fmt --check` 通过；`cargo test` 通过（0 failed）。
- [x] 默认（无 feature）与 `gpui-ui` 的 release 构建均通过。
- [x] 文字选区冒烟：输入 `abcd` → Home → Shift+→ ×2（高亮 `ab`）→ Ctrl+X（剪贴板 `ab`，剩 `cd`）→ 点击编辑框右侧定位末尾 → 输入 `x`（`cdx`）→ Ctrl+A/C（剪贴板 `cdx`）→ 导出成功。
- [x] `build.ps1 -Gpui -NoInstall` 端到端产出 `outputs\RustShot-GPUI-Setup-0.1.12.exe`（6.86 MB）。

## 待完成

### 已知问题

- [ ] debug 构建下每次鼠标移动都对选区重新 `shapes::render`，大选区可能卡顿；需要做节流/脏区域或 release 下确认。
- [x] GPUI 构建自更新改用 `RustShot-GPUI-Setup-<版本>.exe`（`cfg!(feature = "gpui-ui")`）；release.yml 同时构建/上传两个安装包，并把 `clippy --features gpui-ui` 加入质量门。

### 与 egui 版本对齐的剩余操作

- [ ] 覆盖层文字编辑细节：IME 输入法、代理对/组合字符、长文本换行/滚动。
- [ ] 选区移动/缩放时标注不跟随（已核对 egui 同样固定物理坐标，行为一致；补一次视觉确认即可）。
- [ ] 多显示器与不同 DPI 缩放下的覆盖层/工具栏/文字尺寸回归。
- [ ] 对照 `assets/screenshot-overlay.png` 的正式视觉回归。
- [ ] 把 GPUI 冒烟脚本整理进 `tests/`（当前脚本在 `%TEMP%\rustshot_gpui_loop\`）。

## 备注

- 未启用 `gpui-ui` 时，所有改动对 egui 版本无行为影响。
- 不要提交时混入测试脚本（脚本放在 `%TEMP%`，不在仓库内）。
- 用户机器上常驻安装版 `C:\Program Files\RustShot\rust_shot.exe`，测试时只启动/结束 `target\debug\rust_shot.exe` 实例。

- [x] apple 公司的ui设计，要有玻璃质感（极光壁纸 + 半透明玻璃卡片 + 圆角窗口 + macOS 交通灯）
