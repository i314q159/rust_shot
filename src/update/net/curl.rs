use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::config::i18n::{strings, tr, tr1};
use crate::config::proxy::Proxy;

use super::*;

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

pub(crate) fn http_get(url: &str) -> Result<HttpResponse, String> {
    let temp = temp_path("get");
    let _guard = TempFile(temp.clone());

    let output = base(url, "20")
        .arg("-H")
        .arg("Accept: application/vnd.github+json, text/html")
        .arg("-H")
        .arg(format!("User-Agent: RustShot/{CURRENT}"))
        .arg("-H")
        .arg("X-GitHub-Api-Version: 2022-11-28")
        .arg("-o")
        .arg(&temp)
        .args(["-w", "%{http_code}\n%{url_effective}"])
        .output()
        .map_err(|e| tr1(strings::CANNOT_RUN_CURL, e))?;

    if !output.status.success() {
        return Err(curl_err(&output.stderr));
    }

    let meta = String::from_utf8_lossy(&output.stdout);
    let mut lines = meta.lines();
    let status = lines
        .next()
        .unwrap_or_default()
        .trim()
        .parse::<u32>()
        .unwrap_or(0);
    let final_url = lines.next().unwrap_or_default().trim().to_owned();

    if status != 200 {
        return Ok(HttpResponse {
            status,
            url: String::new(),
            body: String::new(),
        });
    }

    let len = std::fs::metadata(&temp).map(|m| m.len()).unwrap_or(0);
    if len > 1024 * 1024 {
        return Err(tr(strings::THE_GITHUB_RESPONSE_IS_TOO_LARGE).to_owned());
    }
    let bytes =
        std::fs::read(&temp).map_err(|e| tr1(strings::CANNOT_READ_THE_DOWNLOADED_FILE, e))?;
    let body = String::from_utf8(bytes)
        .map_err(|_| tr(strings::THE_GITHUB_RESPONSE_IS_NOT_UTF_8).to_owned())?;
    Ok(HttpResponse {
        status,
        url: final_url,
        body,
    })
}

pub fn download(url: &str, dest: &Path, mut progress: impl FnMut(u64, u64)) -> Result<(), String> {
    if let Some(dir) = dest.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| tr1(strings::CANNOT_CREATE_THE_DOWNLOAD_FOLDER, e))?;
    }

    let temp = temp_path("download");
    let _guard = TempFile(temp.clone());

    let output = base(url, "600")
        .arg("-H")
        .arg("Accept: application/octet-stream")
        .arg("-o")
        .arg(&temp)
        .args(["-w", "%{http_code}\n%{size_download}"])
        .output()
        .map_err(|e| tr1(strings::CANNOT_RUN_CURL, e))?;

    if !output.status.success() {
        return Err(curl_err(&output.stderr));
    }

    let meta = String::from_utf8_lossy(&output.stdout);
    let mut lines = meta.lines();
    let status = lines
        .next()
        .unwrap_or_default()
        .trim()
        .parse::<u32>()
        .unwrap_or(0);
    let size = lines
        .next()
        .unwrap_or_default()
        .trim()
        .parse::<u64>()
        .unwrap_or(0);

    if status != 200 {
        return Err(tr1(strings::THE_UPDATE_DOWNLOAD_FAILED_HTTP, status));
    }
    if size == 0 {
        return Err(tr(strings::THE_DOWNLOADED_FILE_IS_EMPTY).to_owned());
    }

    progress(0, size);
    std::fs::copy(&temp, dest).map_err(|e| tr1(strings::CANNOT_WRITE_THE_DOWNLOAD, e))?;
    progress(size, size);
    Ok(())
}

fn base(url: &str, timeout: &str) -> Command {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-sS",
        "-L",
        "--connect-timeout",
        "10",
        "--max-time",
        timeout,
    ]);
    let proxy = Proxy::current();
    match &proxy {
        Proxy::System => {}
        Proxy::Direct => {
            cmd.args(["--noproxy", "*"]);
        }
        Proxy::Manual { host, port } => {
            cmd.arg("--proxy").arg(format!("http://{host}:{port}"));
        }
    }
    crate::platform::util::log(&format!("curl: proxy={} url={url}", proxy.key()));
    cmd.arg(url);
    cmd
}

fn curl_err(stderr: &[u8]) -> String {
    let detail = String::from_utf8_lossy(stderr);
    let detail = detail.trim();
    if detail.is_empty() {
        tr(strings::CANNOT_REACH_GITHUB).to_owned()
    } else {
        tr1(strings::CURL_FAILED, detail)
    }
}

fn temp_path(tag: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "rustshot-{tag}-{}-{}.tmp",
        std::process::id(),
        TEMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ))
}

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
