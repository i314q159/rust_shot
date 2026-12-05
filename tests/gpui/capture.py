"""GPUI 截图冒烟：区域导出尺寸、剪贴板、全屏截图、Esc 丢弃。"""

import ctypes
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from PIL import Image, ImageGrab

import lib

REGION = (300, 200, 800, 600)


def clipboard_image():
    try:
        return ImageGrab.grabclipboard()
    except Exception:
        return None


def region_export() -> bool:
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--capture")
    hwnd = lib.wait_overlay(proc)
    if hwnd is None:
        lib.stop(proc)
        return lib.report("region export 500x400 + clipboard", False, "no overlay")
    lib.drag(hwnd, *REGION)
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(lib.SAVED)
    clip = clipboard_image()
    lib.stop(proc)
    size = Image.open(png).size if png else None
    clip_size = getattr(clip, "size", None)
    ok = size == (500, 400) and clip_size == (500, 400)
    return lib.report("region export 500x400 + clipboard", ok, f"png={size} clip={clip_size}")


def full_screen() -> bool:
    exe = lib.stage(lib.default_config())
    screen = ImageGrab.grab().size
    proc = lib.start(exe, "--full")
    png = lib.wait_file(lib.SAVED, timeout=15)
    clip = clipboard_image()
    time.sleep(1.0)
    lib.stop(proc)
    size = Image.open(png).size if png else None
    clip_size = getattr(clip, "size", None)
    ok = size == screen and clip_size == screen
    return lib.report("full screen capture", ok, f"png={size} clip={clip_size} screen={screen}")


def overlay_size() -> bool:
    """覆盖层客户区应正好是显示器大小（窗口外框带 DWM 阴影，不计入）。"""
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--capture")
    hwnd = lib.wait_overlay(proc)
    if hwnd is None:
        lib.stop(proc)
        return lib.report("overlay covers the monitor", False, "no overlay")
    client = lib.RECT()
    lib.user32.GetClientRect(hwnd, ctypes.byref(client))
    origin = lib.wintypes.POINT(0, 0)
    lib.user32.ClientToScreen(hwnd, ctypes.byref(origin))
    lib.stop(proc)
    screen = ImageGrab.grab().size
    size = (client.right - client.left, client.bottom - client.top)
    ok = size == screen and abs(origin.y) <= 4 and abs(origin.x) <= 4
    return lib.report(
        "overlay covers the monitor",
        ok,
        f"client={size} origin=({origin.x},{origin.y}) screen={screen}",
    )


def main(argv: list[str]) -> int:
    cases = {"region": region_export, "full": full_screen, "size": overlay_size}
    if not argv:
        print(" | ".join(cases))
        return lib.finish([region_export(), full_screen(), overlay_size()])
    return lib.finish([cases[argv[0]]()])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
