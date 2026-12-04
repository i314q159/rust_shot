# GPUI 分支进度与待办

> 分支：`gpui`（基于 `main` 的 egui 版本，GPUI 入口默认关闭）
> 启动方式：`cargo run --features gpui-ui -- --gpui`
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

### 已验证
- [x] 面板各项交互、主题切换、语言菜单、帮助/许可证/代理/更新对话框。
- [x] 区域选择、点选窗口、控制点、工具栏定位、Esc、Ctrl+A、暗色遮罩。
- [x] F2 全屏截图、保存对话框取消、复制到剪贴板。
- [x] 标注：矩形、箭头、画笔、序号、文字输入/提交，Ctrl+C 导出的 PNG 已确认包含全部标注。
- [x] 测试脚本：`%TEMP%\rustshot_gpui_verify\`（capture/click/drag/keys/shot/winrect 等 PowerShell 脚本）。

## 待完成

### 已知问题
- [ ] **实时预览颜色通道 R/B 颠倒**：导出 PNG 中标注为红色，预览中显示为蓝色（文字编辑框里的红色提交后变蓝）。导出路径正确，问题只在 `RenderImage` 预览的像素通道，需要确认 `image::Frame` 与 GPUI 纹理的通道约定并修正。
- [ ] 马赛克只在深色窗口区域验证过，效果不可见；需在彩色区域（壁纸）验证色块平均色与覆盖率。
- [ ] Ctrl+S 保存路径尚未完整回归（之前只测了保存对话框的取消）。
- [ ] debug 构建下每次鼠标移动都对选区重新 `shapes::render`，大选区可能卡顿；需要做节流/脏区域或 release 下确认。

### 与 egui 版本对齐的剩余操作
- [ ] 托盘图标与右键菜单（GPUI 主面板路径尚未接入托盘）。
- [ ] 全局热键：F1 区域、F2 全屏、Ctrl+Alt+Q 退出。
- [ ] 单实例 / 命令行 IPC（`worker`、`--tray`、`--capture-region` 等启动参数在 GPUI 路径的完整行为）。
- [ ] 启动时自动检查更新与“检查更新”完整流程（对话框已有，网络流程需在 GPUI 入口验证）。
- [ ] 覆盖层文字编辑细节：光标位置、长文本换行/滚动、点击编辑框外提交的边界情况。
- [ ] 选区移动/缩放时已绘制标注是否跟随（当前标注固定在物理坐标，需与 egui 行为核对）。
- [ ] 多显示器与不同 DPI 缩放下的覆盖层/工具栏/文字尺寸回归。
- [ ] 清理编译警告，跑一遍 `cargo clippy --features gpui-ui`。
- [ ] 最终对照 `assets/screenshot-overlay.png` 做一次视觉回归，并确认默认（无 feature）构建完全不受影响。

## 备注
- 未启用 `gpui-ui` 时，所有改动对 egui 版本无行为影响。
- 不要提交时混入测试脚本（脚本放在 `%TEMP%`，不在仓库内）。
- 用户机器上常驻安装版 `C:\Program Files\RustShot\rust_shot.exe`，测试时只启动/结束 `target\debug\rust_shot.exe` 实例。