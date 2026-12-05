use std::path::Path;

use crate::config::i18n::{strings, tr1};

use super::net::http_get;
use super::*;

fn file_name(path: &str) -> &str {
    let path = path.trim().trim_start_matches('*');
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub fn checksum_for(sums: &str, name: &str) -> Option<String> {
    let wanted = file_name(name);
    for line in sums.lines() {
        let mut fields = line.splitn(2, char::is_whitespace);
        let Some(hash) = fields.next() else {
            continue;
        };
        let Some(file) = fields.next() else {
            continue;
        };
        // 发布产物可能是 `./RustShot-Setup-x.y.z.exe`、`dist/...`，
        // 或 `sha256sum -b` 的 `*RustShot-Setup-x.y.z.exe`；按文件名比较。
        if !file_name(file).eq_ignore_ascii_case(wanted) {
            continue;
        }
        let hash = hash.trim().to_ascii_lowercase();
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(hash);
        }
    }
    None
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| tr1(strings::CANNOT_READ_THE_DOWNLOADED_FILE, e))?;
    let mut hasher = crate::update::sha256::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        use std::io::Read;
        let n = file
            .read(&mut buf)
            .map_err(|e| tr1(strings::CANNOT_READ_THE_DOWNLOADED_FILE, e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finish_hex())
}

pub fn expected_sha(version: &str, asset: &str) -> Result<String, String> {
    let response = http_get(&asset_url(version, SUMS_NAME))?;
    if response.status != 200 {
        return Err(tr1(
            strings::COULD_NOT_FETCH_THE_CHECKSUM_LIST_HTTP,
            response.status,
        ));
    }
    checksum_for(&response.body, asset)
        .ok_or_else(|| tr1(strings::THE_CHECKSUM_LIST_DOES_NOT_MENTION, asset))
}

#[cfg(test)]
mod tests {
    use super::checksum_for;

    const HASH: &str = "106ca022e7da8f87f1da503e8538d9ad2f7f195e5a9e6a36fe28dcbf7b9fb47d";
    const ASSET: &str = "RustShot-Setup-0.2.0.exe";

    #[test]
    fn accepts_plain_sha256sum_lines() {
        let sums = format!("{HASH}  {ASSET}\n");
        assert_eq!(checksum_for(&sums, ASSET).as_deref(), Some(HASH));
    }

    #[test]
    fn accepts_relative_paths_binary_markers_and_crlf() {
        for line in [
            format!("{HASH}  ./{ASSET}\r\n"),
            format!("{HASH} *dist/{ASSET}\n"),
            format!("{HASH} .\\{ASSET}\n"),
        ] {
            assert_eq!(
                checksum_for(&line, ASSET).as_deref(),
                Some(HASH),
                "line: {line:?}"
            );
        }
    }

    #[test]
    fn ignores_other_assets_and_invalid_digests() {
        let sums = format!(
            "{HASH}  ./RustShot-Setup-0.2.1.exe\n\
             short  ./{ASSET}\n\
             {HASH}  ./{ASSET}.sha256\n"
        );
        assert_eq!(checksum_for(&sums, ASSET), None);
    }
}
