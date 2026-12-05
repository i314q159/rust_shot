# GPUI 界面进度与待办

> 界面：GPUI 是唯一前端，egui 已于 2026-12-05 移除。
> 启动方式：`cargo run -- --panel`
> 打包方式：`.\build.ps1 -NoInstall` → `outputs\rust_shot.exe` / `outputs\RustShot-Setup-<版本>.exe`

## 已完成

### 移除 egui（2026-12-05）

- [x] 删除 `src/ui/`、`src/capture/overlay/` 与 egui 版 `app` 内部模块。
- [x] 托盘、工具/调色板、主题色抽成与前端无关的共享模块。
- [x] 移除 `eframe` / `egui` 依赖和 `gpui-ui` feature；`cargo run` 默认启动 GPUI。
- [x] 安装包、自更新与 release.yml 收敛为单一 `RustShot-Setup-<版本>.exe`。

### 主题（2026-12-05）

- [x] Windows 11 Fluent / Mica 风格替换早期的 Apple 液态玻璃：去掉极光壁纸与顶部柔光，改为 Mica 纯色底（亮 `#F3F3F3` / 暗 `#202020`），卡片接近不透明，8px 圆角、1px 中性边框、克制的阴影。
- [x] 调色板改为 Fluent 色值：强调色 `#0067C0` / `#60CDFF`，主按钮填充暗色用 `#0078D4` 保证白色文字对比度。
- [x] Tooltip、对话框、文字编辑框、覆盖层工具栏同步新样式；面板不再依赖 DirectComposition 下不稳定的系统亚克力（`Opaque`），DWM backdrop 切到 Mica。
- [x] 亮 / 暗主题实拍确认（`theme-light.png` / `theme-dark.png`），panel / capture / overlay / text 冒烟全部通过。

### 工程接入

- [x] 新增可选依赖 `gpui = 0.2.2` 与 feature `gpui-ui`；未启用时 egui 版本行为不变。（过渡方案，已随 egui 移除而删除）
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
- [x] 文字编辑框多行排版（2026-12-05）：显式换行 + 按编辑框宽度软折行（优先空格、连字符、CJK 断点，必要时硬折）；↑/↓ 按可视行移动并尽量保留列，Home/End 行内跳转，Ctrl+Home/End 全文首尾；光标画在真实字符位置，软折行处保留光标亲和方向。
- [x] 长文本滚动（2026-12-05）：编辑框最高 320px，输入或移动光标时自动滚到光标所在行，滚轮可手动滚动；编辑框最宽 220px，靠近选区右缘时收窄到剩余宽度。
- [x] 字素簇编辑（2026-12-05）：←/→/退格/Delete 以字素簇为单位（emoji 代理对、组合重音不拆开）；平台输入在 UTF-16 与字符下标间换算，IME 候选窗按光标所在行定位。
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

> 以下为 egui / GPUI 双版本时期的记录。2026-12-05 起只产出
> `RustShot-Setup-<版本>.exe`，`-Gpui` 与 `RustShot-GPUI-Setup-*` 已移除。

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
- [x] 文字编辑框软折行：长英文句子在 212px 宽编辑框内折成 6 行，截屏确认光标与文字位置（`text_wrap_editor2.png`）。
- [x] 长文本滚动：输入 14 行超长文本，编辑框保持 320px 高度并自动滚到末尾光标行；Enter 提交后导出 276KB PNG（`text_scroll_editor.png` / `RustShot_20261205_153219.png`）。
- [x] 方向键冒烟：输入 `abc` → Home → 插入 `X` → End → 插入 `Y`，截屏为 `XabcY` 并导出成功（`text_nav_editor.png`）；`↑/↓` 多行移动、列保留与软折行亲和由单元测试覆盖（`vertical_moves_*`，共 11 项测试通过）。
- [x] 文字框贴选区右缘：点击位置距右缘 200px 时编辑框自动收窄并折成 6 行，提交后按相同宽度排版（`text_edge_editor.png` / `text_edge_committed.png`）。
- [x] GPUI 冒烟套件（`tests/gpui/`，2026-12-05）：panel 3/3、capture 3/3、
  overlay 7/7（export / esc / rect / mosaic / text / align / move）、
  text 3/3（wrap / scroll / nav）、ime 1/1，全部 PASS。
- [x] 真机输入法：`SendInput` 输入拼音 `nihao`，组合文本与候选窗跟随光标，
  空格上屏“你好”并导出成功（`tests/gpui/ime.py`）。
- [x] 选区坐标对齐：屏幕 y=500 的红条在 (300,200)-(800,600) 导出图里落在
  y=300..303，逐像素精确。

## 待完成

### 已知问题

- [x] debug 构建下每次鼠标移动都对选区重新 `shapes::render`，大选区可能卡顿。
  - 选区移动 / 缩放走整屏合成缓存 `Preview::FullFrame`，拖动期间只裁切、不再
    调 `shapes::render`；只有标注内容变化才重建。
  - `[profile.dev.package.tiny-skia] opt-level = 3`：debug 下 600×500 预览
    16.2ms → 4.6ms，1920×1080 43.5ms → 18.8ms。
- [x] GPUI 成为唯一界面后，双安装包逻辑已移除；release.yml 只构建 / 上传
  `RustShot-Setup-<版本>.exe`，质量门也只跑默认 feature。

### 旧版操作对齐的剩余项

- [x] 选区移动/缩放时标注不跟随（与旧版一致：固定物理坐标）。
  - `tests/gpui/overlay.py move`：画矩形后把选区整体拖动 +120px，矩形右/上边缘
    采样点仍在原屏幕坐标；左边缘被新选区裁掉，符合预期。
- [x] 单屏 100% DPI 下的覆盖层/工具栏/文字尺寸回归。
  - `tests/gpui/capture.py size`：覆盖层客户区 1920×1080，origin (0,-3)。
  - `tests/gpui/overlay.py export/align`：导出 500×400 像素精确、屏幕坐标与
    导出坐标逐像素对齐。
  - [ ] 多显示器与 125% / 150% DPI 需要对应硬件，本机（单屏 1920×1080 @100%）
    无法覆盖；代码按 `monitor_scale` 换算，待有环境时补测。
- [x] 真机中文输入法确认：输入法组合文本与候选窗位置。
  - `tests/gpui/ime.py`：真机 `zh-Hans-CN`（微软拼音）`SendInput` 输入 `nihao`，
    截图差分确认组合行 + 候选行紧贴光标；空格选第一个候选，导出图里出现红色
    “你好”。见 `%TEMP%\rustshot-gpui\shots\ime-*.png`。
- [x] 对照 `assets/screenshot-overlay.png` 的正式视觉回归。
  - 与旧 asset 对比：信息架构一致（选区控制点、尺寸标签、底部工具栏、色板、
    图标 + 文字按钮）。旧图是 egui 时代截图，已用当前 GPUI UI 重新生成
    `assets/screenshot-overlay.png` / `assets/screenshot-panel.png`；
    视觉随后由 Apple 液态玻璃改为 Windows 11 Fluent 风格。
- [x] 把 GPUI 冒烟脚本整理进 `tests/gpui/`（panel / capture / overlay / text /
  ime + 共用 `lib.py`），`tests/README.md` 已改为当前套件说明。

## 备注

- GPUI 是唯一界面；`--gpui` 参数仍被接受但已无作用（兼容旧快捷方式）。
- GPUI 冒烟脚本已整理进 `tests/gpui/`，用 `PostMessage` 驱动；`tests/gpui/ime.py`
  是唯一使用 `SendInput` 的用例（真机输入法无法跨进程注入）。
- 用户机器上常驻安装版 `C:\Program Files\RustShot\rust_shot.exe`，测试只启动/
  结束复制到 `%TEMP%\rustshot-gpui\app\` 的 `target\release\rust_shot.exe` 副本。

- [x] ~~Apple 风格 UI 设计（极光壁纸 + 半透明玻璃卡片 + 圆角窗口 + macOS 交通灯）~~ → 已改为 Windows 11 Fluent / Mica 风格（2026-12-05）
- [x] 标题栏改用 Windows 风格的最小化 / 最大化 / 关闭按钮（不再用 macOS 交通灯）
- [x] 移除 README 中的截图与演示 GIF，文档改为纯文字说明
