"""GPUI 文本编辑冒烟：软折行、长文本滚动、Home/End 导航。

注意：GPUI 的 WM_CHAR 会丢弃控制字符，合成消息无法输入换行、Shift+Enter
和真实输入法；换行/↑/↓/字素簇由单元测试覆盖（src/gpui_ui/overlay.rs）。
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from PIL import Image

import lib

REGION = (300, 200, 900, 700)


def open_editor():
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--capture")
    hwnd = lib.wait_overlay(proc)
    if hwnd is None:
        return proc, None
    lib.drag(hwnd, *REGION)
    lib.key(hwnd, "5")
    lib.click(hwnd, 360, 260, 0.5)
    return proc, hwnd


def wrap_editor() -> bool:
    proc, hwnd = open_editor()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("text editor wraps a long line", False, "no overlay")
    lib.text(hwnd, "The quick brown fox jumps over the lazy dog again and again")
    lib.shot(lib.SHOTS / "text-wrap-editor.png", (320, 220, 620, 480))
    lib.key(hwnd, "ENTER", 0.4)
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(lib.SAVED)
    lib.stop(proc)
    # 只看文字可能出现的上部区域，避开桌面和工具栏的红色像素。
    crop = Image.open(png).crop((40, 40, 560, 220)) if png else None
    bbox = lib.red_bbox(crop) if crop else None
    ok = bbox is not None and (bbox[3] - bbox[1]) > 45
    return lib.report("text editor wraps a long line", ok, f"red={bbox}")


def scroll_editor() -> bool:
    proc, hwnd = open_editor()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("long text scrolls to the caret", False, "no overlay")
    lib.text(hwnd, "row: the quick brown fox jumps over the lazy dog. " * 12, 0.006)
    lib.shot(lib.SHOTS / "text-scroll-editor.png", (320, 220, 620, 620))
    lib.key(hwnd, "ENTER", 0.4)
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(lib.SAVED)
    lib.stop(proc)
    image = Image.open(png).convert("RGB") if png else None
    size = image.size if image else None
    # 文字应填到编辑框底部：最下面一条文字行落在导出图下半部分。
    bottom = None
    if image:
        data = image.load()
        rows = [
            y
            for y in range(40, image.height - 5)
            if sum(1 for x in range(40, image.width - 5) if _red(data[x, y])) >= 3
        ]
        bottom = rows[-1] if rows else None
    ok = size == (600, 500) and bottom is not None and bottom > 430
    return lib.report("long text scrolls to the caret", ok, f"png={size} bottom={bottom}")


def _red(pixel) -> bool:
    r, g, b = pixel
    return r > 180 and g < 120 and b < 120


def caret_navigation() -> bool:
    proc, hwnd = open_editor()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("home/end move the caret", False, "no overlay")
    lib.text(hwnd, "abc")
    lib.key(hwnd, "HOME")
    lib.text(hwnd, "X")
    lib.key(hwnd, "END")
    lib.text(hwnd, "Y")
    lib.shot(lib.SHOTS / "text-nav-editor.png", (320, 220, 620, 400))
    lib.key(hwnd, "ENTER", 0.4)
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(lib.SAVED)
    lib.stop(proc)
    crop = Image.open(png).crop((40, 40, 400, 140)) if png else None
    bbox = lib.red_bbox(crop) if crop else None
    ok = bbox is not None and (bbox[2] - bbox[0]) > 50
    return lib.report("home/end move the caret", ok, f"red={bbox}")


def main(argv: list[str]) -> int:
    cases = {"wrap": wrap_editor, "scroll": scroll_editor, "nav": caret_navigation}
    if not argv:
        print(" | ".join(cases))
        return lib.finish([wrap_editor(), scroll_editor(), caret_navigation()])
    return lib.finish([cases[argv[0]]()])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
