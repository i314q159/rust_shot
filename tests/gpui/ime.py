"""GPUI 真机中文输入法冒烟：组合文本、候选窗位置、上屏与导出。

这是**可选**用例：PostMessage 无法跨进程注入 IME 上下文，这里改用
`SendInput` 向当前前台窗口（覆盖层）发送真实按键，需要：

- 系统已安装并启用中文输入法（本机 `zh-Hans-CN`，键盘布局 0x804）；
- 运行期间不要切换前台窗口或手动打字，输入会进入覆盖层。

断言分三步：组合阶段截图与输入前做差，差异区域必须同时包含组合行和
候选行（候选窗跟着光标走）；空格选第一个候选；导出图里出现红色中文。
"""

import ctypes
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from PIL import Image, ImageChops

import lib

REGION = (300, 200, 800, 600)
EDITOR = (320, 220, 900, 480)
CARET = (360, 260)

ULONG_PTR = ctypes.c_size_t


class MOUSEINPUT(ctypes.Structure):
    _fields_ = [
        ("dx", ctypes.c_long),
        ("dy", ctypes.c_long),
        ("mouseData", ctypes.c_ulong),
        ("dwFlags", ctypes.c_ulong),
        ("time", ctypes.c_ulong),
        ("dwExtraInfo", ULONG_PTR),
    ]


class KEYBDINPUT(ctypes.Structure):
    _fields_ = [
        ("wVk", ctypes.c_ushort),
        ("wScan", ctypes.c_ushort),
        ("dwFlags", ctypes.c_ulong),
        ("time", ctypes.c_ulong),
        ("dwExtraInfo", ULONG_PTR),
    ]


class INPUT(ctypes.Structure):
    class _Input(ctypes.Union):
        _fields_ = [("mi", MOUSEINPUT), ("ki", KEYBDINPUT)]

    _anonymous_ = ("i",)
    _fields_ = [("type", ctypes.c_ulong), ("i", _Input)]


lib.user32.SendInput.argtypes = [ctypes.c_uint, ctypes.POINTER(INPUT), ctypes.c_int]
lib.user32.SendInput.restype = ctypes.c_uint

# 拼音 nihao 用到的字母（虚拟键码, 扫描码）。
VK = {
    "N": (0x4E, 0x31),
    "I": (0x49, 0x17),
    "H": (0x48, 0x23),
    "A": (0x41, 0x1E),
    "O": (0x4F, 0x18),
    "SPACE": (0x20, 0x39),
}


def send_key(name: str) -> None:
    vk, scan = VK[name]
    events = (INPUT * 2)(
        INPUT(type=1, ki=KEYBDINPUT(wVk=vk, wScan=scan)),
        INPUT(type=1, ki=KEYBDINPUT(wVk=vk, wScan=scan, dwFlags=2)),
    )
    lib.user32.SendInput(2, events, ctypes.sizeof(INPUT))


def open_editor():
    exe = lib.stage(lib.default_config())
    proc = lib.start(exe, "--capture")
    hwnd = lib.wait_overlay(proc)
    if hwnd is None:
        return proc, None
    lib.drag(hwnd, *REGION)
    lib.key(hwnd, "5")
    lib.click(hwnd, *CARET, 0.5)
    return proc, hwnd


def diff_rows(before: Image.Image, after: Image.Image) -> list[int]:
    diff = ImageChops.difference(before.convert("RGB"), after.convert("RGB"))
    data = diff.load()
    return [
        y
        for y in range(diff.height)
        if sum(1 for x in range(diff.width) if max(data[x, y]) > 40) >= 3
    ]


def compose_and_commit() -> bool:
    proc, hwnd = open_editor()
    if hwnd is None:
        lib.stop(proc)
        return lib.report("IME composition and commit", False, "no overlay")
    time.sleep(0.3)
    before = lib.shot(lib.SHOTS / "ime-before.png", EDITOR)
    for char in "nihao":
        send_key(char.upper())
        time.sleep(0.12)
    time.sleep(0.7)
    during = lib.shot(lib.SHOTS / "ime-composing.png", EDITOR)
    rows = diff_rows(before, during)
    # 组合行在光标处（约 y=40），候选行紧随其后；只出现组合行说明候选窗
    # 没有跟到光标，或输入法处于英文模式。
    composed = bool(rows) and rows[0] < 70 and rows[-1] > 85
    send_key("SPACE")
    time.sleep(0.7)
    lib.shot(lib.SHOTS / "ime-committed.png", EDITOR)
    lib.key(hwnd, "ENTER", 0.4)
    lib.key(hwnd, "ENTER")
    png = lib.wait_file(lib.SAVED)
    lib.stop(proc)
    if not composed:
        return lib.report(
            "IME composition and commit",
            False,
            f"rows={rows[:1]}..{rows[-1:] if rows else []} (IME 未激活?)",
        )
    # 中文“你好”落在光标右侧，导出裁剪区里应有成片的红色像素。
    # 只裁文字附近，避开桌面/编辑器里其它红色内容。
    crop = Image.open(png).crop((55, 60, 150, 95)) if png else None
    bbox = lib.red_bbox(crop) if crop else None
    ok = bbox is not None and 35 <= bbox[2] - bbox[0] <= 90 and bbox[1] < 30
    return lib.report(
        "IME composition and commit",
        ok,
        f"candidate rows={rows[0]}..{rows[-1]} text={bbox}",
    )


def main(argv: list[str]) -> int:
    cases = {"ime": compose_and_commit}
    if not argv:
        print(" | ".join(cases))
        return lib.finish([compose_and_commit()])
    return lib.finish([cases[argv[0]]()])


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
