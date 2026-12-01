use crate::config::i18n::strings;
use crate::config::i18n::tr;
#[cfg(windows)]
use crate::config::i18n::{tr1, tr3};
#[cfg(windows)]
use std::ffi::c_void;

#[cfg(windows)]
use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NAMED_PROXY,
    WINHTTP_ACCESS_TYPE_NO_PROXY, WinHttpCloseHandle, WinHttpOpen,
};
#[cfg(windows)]
use windows::core::PCWSTR;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Proxy {
    #[default]
    System,

    Direct,

    Manual {
        host: String,
        port: u16,
    },
}

impl Proxy {
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        if text.is_empty() {
            return Self::System;
        }
        let lower = text.to_ascii_lowercase();
        if lower == "direct" || lower == "none" || lower == "off" {
            return Self::Direct;
        }
        if let Ok(port) = text.parse::<u16>()
            && port > 0
        {
            return Self::Manual {
                host: "127.0.0.1".to_owned(),
                port,
            };
        }
        if let Some((host, port)) = text.rsplit_once(':') {
            let host = host.trim();
            if !host.is_empty()
                && let Ok(port) = port.trim().parse::<u16>()
                && port > 0
            {
                return Self::Manual {
                    host: host.to_owned(),
                    port,
                };
            }
        }
        Self::System
    }

    #[cfg(windows)]
    pub fn address(&self) -> Option<String> {
        match self {
            Self::Manual { host, port } => Some(format!("{host}:{port}")),
            _ => None,
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::System => tr(strings::SYSTEM_PROXY).to_owned(),
            Self::Direct => tr(strings::DIRECT_NO_PROXY).to_owned(),
            Self::Manual { host, port } => format!("{host}:{port}"),
        }
    }

    pub fn key(&self) -> String {
        match self {
            Self::System => "system".to_owned(),
            Self::Direct => "direct".to_owned(),
            Self::Manual { host, port } => format!("{host}:{port}"),
        }
    }

    pub fn current() -> Self {
        crate::config::Config::load().proxy
    }
}

#[cfg(windows)]
pub struct Session(pub *mut c_void);

#[cfg(windows)]
impl Drop for Session {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { WinHttpCloseHandle(self.0) };
        }
    }
}

#[cfg(windows)]
pub fn open(agent: &str) -> Result<Session, String> {
    open_with(&Proxy::current(), agent)
}

#[cfg(windows)]
pub fn open_with(proxy: &Proxy, agent: &str) -> Result<Session, String> {
    let access = match proxy {
        Proxy::System => WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        Proxy::Direct => WINHTTP_ACCESS_TYPE_NO_PROXY,
        Proxy::Manual { .. } => WINHTTP_ACCESS_TYPE_NAMED_PROXY,
    };
    let agent_w = crate::platform::util::wide(agent);
    let proxy_w = proxy.address().map(|a| crate::platform::util::wide(&a));
    let proxy_ptr = proxy_w
        .as_ref()
        .map(|w| PCWSTR(w.as_ptr()))
        .unwrap_or_else(PCWSTR::null);
    let raw = unsafe {
        WinHttpOpen(
            PCWSTR(agent_w.as_ptr()),
            access,
            proxy_ptr,
            PCWSTR::null(),
            0,
        )
    };
    crate::platform::util::log(&format!("net: proxy={}", proxy.key()));
    if raw.is_null() {
        return Err(tr3(
            strings::NET_ERROR,
            tr(strings::CANNOT_OPEN_A_NETWORK_SESSION),
            unsafe { windows::Win32::Foundation::GetLastError().0 },
            proxy.key(),
        ));
    }
    Ok(Session(raw))
}

#[cfg(windows)]
pub fn hint() -> String {
    tr1(strings::PROXY_2, Proxy::current().label())
}
