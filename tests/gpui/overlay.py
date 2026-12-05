"""GPUI 覆盖层冒烟：选区导出、矩形、马赛克、文字、坐标对齐、选区移动。

全部通过 PostMessage 驱动，不移动真实鼠标；脚本运行期间只占用目标窗口。
"""

import sys
import time
import tkinter as tk
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from PIL import Image

import lib

REGION = (300, 200, 800, 600)
SAVED = lib.SAVED


def open_overlay():
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--capture")
    hwnd = lib.wait_overlay(proc)
    return proc, hwnd


def export_size() -> bool:
    proc, hwnd = open_overlay()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("overlay export 500x400", False, "overlay did not open")
    lib.drag(hwnd, 300, 200, 800, 600)
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(SAVED)
    size = Image.open(png).size if png else None
    lib.stop(proc)
    return lib.report("overlay export 500x400", size == (500, 400), f"png={size}")


def escaped() -> bool:
    proc, hwnd = open_overlay()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("esc closes without png", False, "overlay did not open")
    lib.drag(hwnd, *REGION)
    lib.key(hwnd, "ESC")
    time.sleep(1.0)
    files = list(SAVED.glob("*.png"))
    lib.stop(proc)
    return lib.report("esc closes without png", not files, f"png={len(files)}")


def rect_annotation() -> bool:
    proc, hwnd = open_overlay()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("red rectangle reaches the export", False, "no overlay")
    lib.drag(hwnd, *REGION)
    lib.key(hwnd, "2")
    lib.drag(hwnd, 360, 260, 700, 500)
    lib.shot(lib.SHOTS / "overlay-rect.png", (300, 200, 800, 600))
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(SAVED)
    bbox = lib.red_bbox(Image.open(png)) if png else None
    lib.stop(proc)
    ok = bbox is not None and bbox[0] < 100 and bbox[1] < 100 and bbox[2] > 350
    return lib.report("red rectangle reaches the export", ok, f"png={bool(png)} red={bbox}")


def _quadrant_window() -> tk.Tk:
    root = tk.Tk()
    root.overrideredirect(True)
    root.geometry("600x400+100+100")
    root.attributes("-topmost", True)
    colors = ["#ff0000", "#00ff00", "#0000ff", "#ffff00"]
    for index, color in enumerate(colors):
        frame = tk.Frame(root, bg=color)
        frame.place(
            x=(index % 2) * 300,
            y=(index // 2) * 200,
            width=300,
            height=200,
        )
    root.update()
    return root


def mosaic() -> bool:
    root = _quadrant_window()
    try:
        proc, hwnd = open_overlay()
        if hwnd is None:
            lib.stop(proc)
            return lib.report("mosaic averages colors", False, "no overlay")
        root.update()
        lib.drag(hwnd, 150, 150, 550, 450)
        root.update()
        lib.key(hwnd, "6")
        lib.drag(hwnd, 300, 250, 300, 350)
        root.update()
        lib.key(hwnd, "ENTER")
        png = lib.wait_file(SAVED)
        lib.stop(proc)
    finally:
        root.destroy()
    if png is None:
        return lib.report("mosaic averages colors", False, "no png")
    image = Image.open(png).convert("RGB")
    red = image.getpixel((150, 80))
    mix = image.getpixel((150, 150))
    blue = image.getpixel((150, 180))
    ok = red[0] > 200 and red[1] < 40 and blue[2] > 200 and mix[0] > 50 and mix[2] > 100
    return lib.report("mosaic averages colors", ok, f"red={red} mix={mix} blue={blue}")


def text_annotation() -> bool:
    proc, hwnd = open_overlay()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("text tool commits and exports", False, "no overlay")
    lib.drag(hwnd, *REGION)
    lib.key(hwnd, "5")
    lib.click(hwnd, 360, 260, 0.5)
    lib.text(hwnd, "GPUI text smoke")
    time.sleep(0.3)
    lib.shot(lib.SHOTS / "overlay-text-editor.png", (330, 230, 630, 360))
    lib.key(hwnd, "ENTER", 0.4)
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(SAVED)
    # 文字从屏幕 (360,260) 开始，选区原点 (300,200)：导出里应在 (60,60) 附近。
    # 只裁文字可能落到的范围，避开桌面/工具栏里的红色像素。
    crop = Image.open(png).crop((40, 40, 400, 110)) if png else None
    bbox = lib.red_bbox(crop) if crop else None
    lib.stop(proc)
    ok = bbox is not None and bbox[0] < 60 and (bbox[2] - bbox[0]) > 80
    return lib.report("text tool commits and exports", ok, f"png={bool(png)} red={bbox}")


def selection_alignment() -> bool:
    """选区左上角必须精确对应导出图的 (0,0)：在屏幕 y=500 画一条红条，
    选区从 y=200 开始，导出里红条应落在 y=300..303。"""
    root = tk.Tk()
    root.overrideredirect(True)
    root.geometry("1920x1080+0+0")
    root.configure(bg="white")
    root.attributes("-topmost", True)
    canvas = tk.Canvas(root, width=1920, height=1080, bg="white", highlightthickness=0)
    canvas.place(x=0, y=0)
    canvas.create_rectangle(0, 500, 1920, 504, fill="red", outline="")
    root.update()
    time.sleep(1.0)
    try:
        proc, hwnd = open_overlay()
        if hwnd is None:
            lib.stop(proc)
            return lib.report("selection aligns with the export", False, "no overlay")
        lib.drag(hwnd, 300, 200, 800, 600)
        lib.key(hwnd, "ENTER")
        png = lib.wait_file(lib.SAVED)
        lib.stop(proc)
    finally:
        root.destroy()
    if png is None:
        return lib.report("selection aligns with the export", False, "no png")
    rows = lib.red_rows(Image.open(png), 250, 0, 400)
    ok = rows[:4] == [300, 301, 302, 303]
    return lib.report("selection aligns with the export", ok, f"red rows={rows[:6]}")


def moved_selection_keeps_shapes() -> bool:
    """标注固定在物理坐标：移动选区后，矩形在屏幕上原地不动。

    截图坐标以 (300,200) 为原点：矩形画在屏幕 (380,280)-(700,500)，对应
    截图 (80,80)-(400,300)。移动选区 +120px 后，取矩形右边缘和上边缘的
    采样点，仍应保持红色（左边缘可能被新选区裁掉）。"""
    proc, hwnd = open_overlay()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("shapes stay fixed when the selection moves", False, "no overlay")
    lib.drag(hwnd, *REGION)
    lib.key(hwnd, "2")
    lib.drag(hwnd, 380, 280, 700, 500)
    before = lib.shot(lib.SHOTS / "overlay-before-move.png", (300, 200, 900, 700))
    # 切回选择工具，从选区内部拖动整体 +120px。
    lib.key(hwnd, "1")
    lib.drag(hwnd, 350, 550, 470, 550)
    after = lib.shot(lib.SHOTS / "overlay-after-move.png", (300, 200, 900, 700))
    lib.key(hwnd, "ESC")
    lib.stop(proc)
    probes = [(400, 150), (400, 250), (200, 76)]
    kept = [lib.red_pixel_at(before, x, y) and lib.red_pixel_at(after, x, y) for x, y in probes]
    ok = all(kept)
    return lib.report(
        "shapes stay fixed when the selection moves",
        ok,
        f"probes={list(zip(probes, kept))}",
    )


def main(argv: list[str]) -> int:
    cases = {
        "export": export_size,
        "esc": escaped,
        "rect": rect_annotation,
        "mosaic": mosaic,
        "text": text_annotation,
        "align": selection_alignment,
        "move": moved_selection_keeps_shapes,
    }
    if not argv:
        print(" | ".join(cases))
        return lib.finish([case() for case in cases.values()])
    return lib.finish([cases[argv[0]]()])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
