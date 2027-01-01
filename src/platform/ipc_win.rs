#![allow(unsafe_op_in_unsafe_fn)]

use std::sync::OnceLock;
use std::sync::atomic::AtomicIsize;

use windows::Win32::Foundation::{
    CloseHandle, GetLastError, HANDLE, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VK_F1, VK_F2, VK_Q, VK_S,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowW, GetMessageW, HWND_MESSAGE, MSG,
    PostMessageW, RegisterClassW, RegisterWindowMessageW, TranslateMessage, WINDOW_STYLE,
    WM_HOTKEY, WM_SETTINGCHANGE, WNDCLASSW, WS_POPUP,
};
use windows::core::PCWSTR;

use crate::app::worker::{CMD_CHECK_UPDATE, CMD_FULL, CMD_PANEL, CMD_REGION, WorkerEvent, emit};
use crate::platform::util::{log, wide};

const WORKER_CLASS: &str = "RustShotWorkerWnd";

const THEME_CLASS: &str = "RustShotThemeWnd";

static CMD_MSG: OnceLock<u32> = OnceLock::new();

pub fn start() {
    let (ready_tx, ready_rx) = std::sync::mpsc::channel::<isize>();
    std::thread::Builder::new()
        .name("rustshot-worker".into())
        .spawn(move || worker_thread(ready_tx))
        .expect("worker thread");
    let _ = ready_rx.recv();
}

pub fn forward_to_running(cmd: usize) -> bool {
    unsafe {
        let class = wide(WORKER_CLASS);
        let Ok(hwnd) = FindWindowW(PCWSTR(class.as_ptr()), None) else {
            return false;
        };
        PostMessageW(Some(hwnd), cmd_message(), WPARAM(cmd), LPARAM(0)).is_ok()
    }
}

fn cmd_message() -> u32 {
    *CMD_MSG.get_or_init(registration_message)
}

fn registration_message() -> u32 {
    let name = wide("RustShotCommand");
    let msg = unsafe { RegisterWindowMessageW(PCWSTR(name.as_ptr())) };
    if msg == 0 {
        log("RegisterWindowMessageW failed; commands to a running instance will not be delivered");
    }
    msg
}

fn worker_thread(ready: std::sync::mpsc::Sender<isize>) {
    unsafe {
        let hinst = match GetModuleHandleW(None) {
            Ok(h) => h,
            Err(_) => {
                let _ = ready.send(0);
                return;
            }
        };
        let class_name = wide(WORKER_CLASS);

        let wc = WNDCLASSW {
            lpfnWndProc: Some(worker_wndproc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = match CreateWindowExW(
            Default::default(),
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinst.into()),
            None,
        ) {
            Ok(h) => h,
            Err(_) => {
                let _ = ready.send(0);
                return;
            }
        };

        let theme_class = wide(THEME_CLASS);
        let theme_wc = WNDCLASSW {
            lpfnWndProc: Some(theme_wndproc),
            hInstance: hinst.into(),
            lpszClassName: PCWSTR(theme_class.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&theme_wc);
        let _theme_wnd = CreateWindowExW(
            Default::default(),
            PCWSTR(theme_class.as_ptr()),
            PCWSTR(theme_class.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinst.into()),
            None,
        );

        let _ = RegisterHotKey(Some(hwnd), 1, MOD_NOREPEAT, VK_F1.0 as u32);
        let _ = RegisterHotKey(Some(hwnd), 2, MOD_NOREPEAT, VK_F2.0 as u32);
        let _ = RegisterHotKey(
            Some(hwnd),
            4,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_S.0 as u32,
        );
        let _ = RegisterHotKey(
            Some(hwnd),
            5,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_Q.0 as u32,
        );

        let _ = ready.send(hwnd.0 as isize);

        let mut msg = MSG::default();
        loop {
            let r = GetMessageW(&mut msg, None, 0, 0);
            if r.0 == 0 || r.0 == -1 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        let _ = UnregisterHotKey(Some(hwnd), 1);
        let _ = UnregisterHotKey(Some(hwnd), 2);
        let _ = UnregisterHotKey(Some(hwnd), 4);
        let _ = UnregisterHotKey(Some(hwnd), 5);
    }
}

unsafe extern "system" fn worker_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_HOTKEY => {
            match wparam.0 {
                1 => emit(WorkerEvent::CaptureRegion),
                2 => emit(WorkerEvent::CaptureFullOverlay),
                4 => emit(WorkerEvent::CaptureRegion),
                5 => emit(WorkerEvent::Quit),
                _ => {}
            }
            LRESULT(0)
        }
        m if m == cmd_message() => {
            match wparam.0 {
                CMD_REGION => emit(WorkerEvent::CaptureRegion),
                CMD_FULL => emit(WorkerEvent::CaptureFull),
                CMD_PANEL => emit(WorkerEvent::ShowPanel),
                CMD_CHECK_UPDATE => emit(WorkerEvent::CheckUpdate),
                _ => {}
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn theme_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_SETTINGCHANGE {
        emit(WorkerEvent::ThemeChanged);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

static INSTANCE_MUTEX: AtomicIsize = AtomicIsize::new(0);

pub fn mutex_exists() -> bool {
    unsafe {
        use windows::Win32::Foundation::ERROR_ALREADY_EXISTS;
        use windows::Win32::System::Threading::CreateMutexW;
        let name = wide("Local\\RustShotSingleInstance");
        match CreateMutexW(None, false, PCWSTR(name.as_ptr())) {
            Ok(handle) => {
                let existed = GetLastError() == ERROR_ALREADY_EXISTS;
                let _ = CloseHandle(handle);
                existed
            }
            Err(_) => false,
        }
    }
}

pub fn release_instance() {
    let raw = INSTANCE_MUTEX.swap(0, std::sync::atomic::Ordering::SeqCst);
    if raw != 0 {
        unsafe {
            let _ = CloseHandle(HANDLE(raw as *mut std::ffi::c_void));
        }
    }
}

pub fn instance_exists() -> bool {
    unsafe {
        use windows::Win32::Foundation::ERROR_ALREADY_EXISTS;
        use windows::Win32::System::Threading::CreateMutexW;
        let name = wide("Local\\RustShotSingleInstance");
        match CreateMutexW(None, true, PCWSTR(name.as_ptr())) {
            Ok(handle) => {
                INSTANCE_MUTEX.store(handle.0 as isize, std::sync::atomic::Ordering::SeqCst);
                GetLastError() == ERROR_ALREADY_EXISTS
            }
            Err(e) => {
                log(&format!("single-instance mutex failed: {e}"));
                false
            }
        }
    }
}
