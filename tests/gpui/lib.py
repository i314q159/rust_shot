"""GPUI 冒烟的共用工具：合成窗口消息 + 截图 + 应用日志。

与 tests/ 下旧的 SendInput 脚本不同，这里全部用 PostMessage 向 GPUI
窗口投递鼠标 / 键盘消息，不占用真实鼠标键盘，测试机可以继续使用。
"""

import ctypes
import ctypes.wintypes as wintypes
import os
import shutil
import subprocess
import time
from pathlib import Path

from PIL import Image, ImageGrab

user32 = ctypes.windll.user32
dwmapi = ctypes.windll.dwmapi
dwmapi.DwmGetWindowAttribute.argtypes = [
    wintypes.HWND,
    wintypes.DWORD,
    ctypes.c_void_p,
    wintypes.DWORD,
]
dwmapi.DwmGetWindowAttribute.restype = ctypes.c_long

WM_MOUSEMOVE = 0x0200
WM_LBUTTONDOWN = 0x0201
WM_LBUTTONUP = 0x0202
WM_KEYDOWN = 0x0100
WM_CHAR = 0x0102
MK_LBUTTON = 0x0001

VK = {
    "ESC": (0x1B, 0x01),
    "ENTER": (0x0D, 0x1C),
    "1": (0x31, 0x02),
    "2": (0x32, 0x03),
    "3": (0x33, 0x04),
    "4": (0x34, 0x05),
    "5": (0x35, 0x06),
    "6": (0x36, 0x07),
    "7": (0x37, 0x08),
    "UP": (0x26, 0x48),
    "DOWN": (0x28, 0x50),
    "LEFT": (0x25, 0x4B),
    "RIGHT": (0x27, 0x4D),
    "HOME": (0x24, 0x47),
    "END": (0x23, 0x4F),
    "BACK": (0x08, 0x0E),
    "DELETE": (0x2E, 0x53),
}

ROOT = Path(os.environ["TEMP"]) / "rustshot-gpui"
APP_DIR = ROOT / "app"
SHOTS = ROOT / "shots"
SAVED = SHOTS / "saved"
LOCAL = ROOT / "localappdata"
LOG = LOCAL / "RustShot" / "rustshot.log"
REPO = Path(__file__).resolve().parents[2]
BUILT = REPO / "target" / "release" / "rust_shot.exe"


class RECT(ctypes.Structure):
    _fields_ = [
        ("left", wintypes.LONG),
        ("top", wintypes.LONG),
        ("right", wintypes.LONG),
        ("bottom", wintypes.LONG),
    ]


def default_config(save_dir: Path | None = None, **overrides) -> str:
    values = {
        "save_dir": f"'{save_dir or SAVED}'",
        "auto_save": "true",
        "theme": "'light'",
        "lang": "'zh'",
        "auto_update": "'notice'",
        "proxy": "'system'",
    }
    values.update(overrides)
    return "".join(f"{key} = {value}\n" for key, value in values.items())


def stage(config: str | None = None) -> Path:
    if not BUILT.exists():
        raise SystemExit(f"missing {BUILT}; run cargo build --release first")
    APP_DIR.mkdir(parents=True, exist_ok=True)
    SHOTS.mkdir(parents=True, exist_ok=True)
    shutil.rmtree(SAVED, ignore_errors=True)
    SAVED.mkdir(parents=True, exist_ok=True)
    exe = APP_DIR / "rust_shot.exe"
    shutil.copy2(BUILT, exe)
    (APP_DIR / "config.toml").write_text(
        config if config is not None else default_config(), encoding="utf-8"
    )
    return exe


def start(exe: Path, *flags: str) -> subprocess.Popen:
    LOCAL.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env["LOCALAPPDATA"] = str(LOCAL)
    return subprocess.Popen([str(exe), *flags], cwd=str(exe.parent), env=env)


def stop(proc: subprocess.Popen | None) -> None:
    if proc is None or proc.poll() is not None:
        return
    proc.terminate()
    try:
        proc.wait(timeout=4)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait(timeout=4)
    time.sleep(0.3)


def windows(pid: int | None = None) -> list[tuple[int, str, str, tuple[int, int, int, int]]]:
    found: list[tuple[int, str, str, tuple[int, int, int, int]]] = []
    proc_type = ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)

    def callback(hwnd, _):
        owner = wintypes.DWORD()
        user32.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if pid is not None and owner.value != pid:
            return True
        length = user32.GetWindowTextLengthW(hwnd)
        title = ctypes.create_unicode_buffer(length + 1)
        user32.GetWindowTextW(hwnd, title, length + 1)
        class_name = ctypes.create_unicode_buffer(256)
        user32.GetClassNameW(hwnd, class_name, 256)
        rect = RECT()
        user32.GetWindowRect(hwnd, ctypes.byref(rect))
        found.append(
            (
                hwnd,
                title.value,
                class_name.value,
                (rect.left, rect.top, rect.right, rect.bottom),
            )
        )
        return True

    user32.EnumWindows(proc_type(callback), 0)
    return found


def cloaked(hwnd: int) -> bool:
    state = ctypes.c_int(0)
    hresult = dwmapi.DwmGetWindowAttribute(
        hwnd, 14, ctypes.byref(state), ctypes.sizeof(state)
    )
    return hresult == 0 and state.value != 0


def wait_overlay(proc: subprocess.Popen, timeout: float = 10.0) -> int | None:
    """GPUI 覆盖层：Zed::Window、空标题、铺满屏幕且未被 DWM cloak。"""
    deadline = time.time() + timeout
    while time.time() < deadline:
        for hwnd, title, class_name, rect in windows(proc.pid):
            width = rect[2] - rect[0]
            height = rect[3] - rect[1]
            if (
                class_name == "Zed::Window"
                and title == ""
                and width >= 100
                and height >= 100
                and user32.IsWindowVisible(hwnd)
                and not cloaked(hwnd)
            ):
                time.sleep(0.25)
                return hwnd
        time.sleep(0.1)
    return None


def wait_panel(proc: subprocess.Popen, timeout: float = 10.0) -> int | None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        for hwnd, title, class_name, rect in windows(proc.pid):
            if (
                class_name == "Zed::Window"
                and "RustShot" in title
                and rect[2] - rect[0] > 200
            ):
                return hwnd
        time.sleep(0.1)
    return None


def post(hwnd: int, msg: int, wparam: int = 0, lparam: int = 0) -> None:
    user32.PostMessageW(hwnd, msg, wparam, lparam)


def lp(x: int, y: int) -> int:
    return (y << 16) | (x & 0xFFFF)


def move(hwnd: int, x: int, y: int, delay: float = 0.03) -> None:
    post(hwnd, WM_MOUSEMOVE, 0, lp(x, y))
    time.sleep(delay)


def down(hwnd: int, x: int, y: int, delay: float = 0.08) -> None:
    post(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, lp(x, y))
    time.sleep(delay)


def up(hwnd: int, x: int, y: int, delay: float = 0.08) -> None:
    post(hwnd, WM_LBUTTONUP, 0, lp(x, y))
    time.sleep(delay)


def click(hwnd: int, x: int, y: int, delay: float = 0.3) -> None:
    move(hwnd, x, y)
    down(hwnd, x, y)
    up(hwnd, x, y)
    time.sleep(delay)


def drag(
    hwnd: int,
    x1: int,
    y1: int,
    x2: int,
    y2: int,
    steps: int = 10,
    settle: float = 0.25,
) -> None:
    move(hwnd, x1, y1, 0.1)
    down(hwnd, x1, y1)
    for index in range(1, steps + 1):
        move(
            hwnd,
            x1 + (x2 - x1) * index // steps,
            y1 + (y2 - y1) * index // steps,
            0.03,
        )
    time.sleep(settle)
    up(hwnd, x2, y2)
    time.sleep(settle)


def key(hwnd: int, name: str, delay: float = 0.15) -> None:
    vk, scan = VK[name.upper()]
    post(hwnd, WM_KEYDOWN, vk, (scan << 16) | 1)
    time.sleep(delay)


def text(hwnd: int, value: str, delay: float = 0.03) -> None:
    for char in value:
        post(hwnd, WM_CHAR, ord(char), 0)
        time.sleep(delay)


def shot(path: Path, bbox: tuple[int, int, int, int] | None = None) -> Image.Image:
    image = ImageGrab.grab(bbox=bbox)
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path)
    print(f"shot -> {path} {image.width}x{image.height}")
    return image


def wait_file(folder: Path, pattern: str = "*.png", timeout: float = 10.0) -> Path | None:
    deadline = time.time() + timeout
    while time.time() < deadline:
        files = sorted(folder.glob(pattern))
        if files:
            return files[-1]
        time.sleep(0.1)
    return None


def log_tail(count: int = 10) -> list[str]:
    if not LOG.exists():
        return []
    return LOG.read_text(encoding="utf-8", errors="replace").splitlines()[-count:]


def red_bbox(image: Image.Image) -> tuple[int, int, int, int] | None:
    """红色的外接矩形（用于确认标注位置/是否落盘）。"""
    pixels = image.convert("RGB")
    width, height = pixels.size
    data = pixels.load()
    left = top = width
    right = bottom = -1
    for y in range(height):
        for x in range(width):
            r, g, b = data[x, y]
            if r > 180 and g < 120 and b < 120:
                left = min(left, x)
                top = min(top, y)
                right = max(right, x)
                bottom = max(bottom, y)
    if right < left or bottom < top:
        return None
    return left, top, right, bottom


def red_pixel_at(image: Image.Image, x: int, y: int) -> bool:
    r, g, b = image.convert("RGB").getpixel((x, y))
    return r > 180 and g < 120 and b < 120


def red_rows(image: Image.Image, x: int, start: int = 0, end: int | None = None) -> list[int]:
    pixels = image.convert("RGB")
    end = pixels.height if end is None else end
    return [y for y in range(start, end) if red_pixel_at(pixels, x, y)]


def report(name: str, ok: bool, detail: str = "") -> bool:
    suffix = f" ({detail})" if detail else ""
    print(f"{'PASS' if ok else 'FAIL'} {name}{suffix}")
    return ok


def finish(results: list[bool]) -> int:
    ok = all(results)
    print("PASS" if ok else "FAIL", f"{sum(results)}/{len(results)}")
    return 0 if ok else 1
