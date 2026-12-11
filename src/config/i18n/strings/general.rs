use super::Text;

pub const RUSTSHOT: Text = Text {
    zh: "RustShot 截图",
    en: "RustShot",
};

pub const RUSTSHOT_SCREENSHOT: Text = Text {
    zh: "RustShot 截图工具",
    en: "RustShot Screenshot",
};

pub const QUIT: Text = Text {
    zh: "退出",
    en: "Quit",
};

pub const SHOW_PANEL: Text = Text {
    zh: "显示主面板",
    en: "Show panel",
};

pub const HIDE_TO_TRAY: Text = Text {
    zh: "隐藏到托盘",
    en: "Hide to tray",
};

pub const CAPTURE: Text = Text {
    zh: "截图",
    en: "Capture",
};

pub const CANCEL: Text = Text {
    zh: "取消",
    en: "Cancel",
};

pub const SAVE: Text = Text {
    zh: "保存",
    en: "Save",
};

pub const COPY: Text = Text {
    zh: "复制",
    en: "Copy",
};

pub const UNDO: Text = Text {
    zh: "撤销",
    en: "Undo",
};

pub const CLOSE: Text = Text {
    zh: "关闭",
    en: "Close",
};

pub const OPEN: Text = Text {
    zh: "打开",
    en: "Open",
};

pub const CHANGE: Text = Text {
    zh: "更改",
    en: "Change",
};

pub const RESET: Text = Text {
    zh: "重置",
    en: "Reset",
};

pub const HELP: Text = Text {
    zh: "帮助",
    en: "Help",
};

pub const CANCELLED: Text = Text {
    zh: "已取消",
    en: "Cancelled",
};

pub const SAVED: Text = Text {
    zh: "，已保存 {}",
    en: ", saved {}",
};

pub const SAVED_2: Text = Text {
    zh: "已保存 {}",
    en: "Saved {}",
};

pub const PNG_IMAGE: Text = Text {
    zh: "PNG 图片",
    en: "PNG image",
};

pub const FOLLOW_SYSTEM: Text = Text {
    zh: "跟随系统",
    en: "Follow system",
};

pub const FOLLOW_SYSTEM_NOW: Text = Text {
    zh: "跟随系统（当前{}）",
    en: "Follow system (now {})",
};

pub const SYSTEM_DEFAULT: Text = Text {
    zh: "系统默认",
    en: "system default",
};

pub const LIGHT: Text = Text {
    zh: "浅色",
    en: "Light",
};

pub const DARK: Text = Text {
    zh: "深色",
    en: "Dark",
};

pub const LIGHT_2: Text = Text {
    zh: "浅色",
    en: "light",
};

pub const DARK_2: Text = Text {
    zh: "深色",
    en: "dark",
};

pub const START_WITH_WINDOWS: Text = Text {
    zh: "开机自动启动（常驻托盘）",
    en: "Start with Windows (tray only)",
};

pub const START_WITH_WINDOWS_HINT: Text = Text {
    zh: "登录 Windows 后自动在托盘运行，不弹出主面板。",
    en: "Run in the tray after you sign in to Windows; the panel is not shown.",
};

pub const AUTOSTART_ON: Text = Text {
    zh: "已开启开机启动，登录后常驻托盘",
    en: "Autostart is on; RustShot will sit in the tray after sign-in",
};

pub const AUTOSTART_OFF: Text = Text {
    zh: "已关闭开机启动",
    en: "Autostart is off",
};

pub const AUTOSTART_FAILED: Text = Text {
    zh: "修改开机启动失败，请检查系统权限",
    en: "Could not change the autostart setting; check system permissions",
};

pub const AUTOSTART_NEEDS_ADMIN: Text = Text {
    zh: "旧版开机启动项在系统级注册表里，需要管理员权限才能移除",
    en: "A legacy machine-wide autostart entry remains; administrator rights are needed to remove it",
};
