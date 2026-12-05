"""GPUI 主面板冒烟：启动尺寸、关窗隐藏到托盘、--tray 静默启动。"""

import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from PIL import ImageGrab

import lib

WM_CLOSE = 0x0010


def panel_opens() -> bool:
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--panel")
    hwnd = lib.wait_panel(proc)
    if hwnd is None:
        lib.stop(proc)
        return lib.report("panel opens with title and size", False, "no panel")
    rect = next(r for h, _, c, r in lib.windows(proc.pid) if h == hwnd)
    width, height = rect[2] - rect[0], rect[3] - rect[1]
    ImageGrab.grab(bbox=rect).save(lib.SHOTS / "panel-open.png")
    title = next(t for h, t, _, _ in lib.windows(proc.pid) if h == hwnd)
    lib.stop(proc)
    ok = "RustShot" in title and 440 <= width <= 560 and 440 <= height <= 600
    return lib.report("panel opens with title and size", ok, f"{width}x{height} {title!r}")


def close_hides_to_tray() -> bool:
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--panel")
    hwnd = lib.wait_panel(proc)
    if hwnd is None:
        lib.stop(proc)
        return lib.report("close hides to tray", False, "no panel")
    lib.post(hwnd, WM_CLOSE)
    hidden = False
    deadline = time.time() + 6
    while time.time() < deadline:
        if lib.cloaked(hwnd):
            hidden = True
            break
        time.sleep(0.2)
    alive = proc.poll() is None
    lib.stop(proc)
    return lib.report("close hides to tray", hidden and alive, f"cloaked={hidden} alive={alive}")


def tray_start() -> bool:
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--tray")
    deadline = time.time() + 8
    panel = None
    while time.time() < deadline:
        for hwnd, title, class_name, rect in lib.windows(proc.pid):
            if class_name == "Zed::Window" and "RustShot" in title:
                panel = hwnd
                break
        if panel is not None:
            break
        time.sleep(0.2)
    hidden = False
    if panel is not None:
        deadline = time.time() + 5
        while time.time() < deadline:
            if lib.cloaked(panel):
                hidden = True
                break
            time.sleep(0.1)
    lib.stop(proc)
    return lib.report("tray start stays hidden", hidden, f"panel={panel is not None} cloaked={hidden}")


def main(argv: list[str]) -> int:
    cases = {"open": panel_opens, "close": close_hides_to_tray, "tray": tray_start}
    if not argv:
        print(" | ".join(cases))
        return lib.finish([panel_opens(), close_hides_to_tray(), tray_start()])
    return lib.finish([cases[argv[0]]()])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
