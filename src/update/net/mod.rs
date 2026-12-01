#[cfg(target_os = "linux")]
mod curl;
#[cfg(windows)]
mod http;

use crate::config::i18n::{strings, tr, tr1, tr2};

use super::*;

#[cfg(target_os = "linux")]
pub(crate) use curl::http_get;
#[cfg(windows)]
pub use http::download;
#[cfg(windows)]
pub(crate) use http::http_get;

pub struct HttpResponse {
    pub status: u32,

    pub url: String,
    pub body: String,
}

pub fn open_page(url: &str) {
    crate::platform::util::open_url(url);
}

pub fn fetch_latest() -> Result<Release, String> {
    let api = fetch_from_api();
    if let Ok(rel) = &api {
        return Ok(rel.clone());
    }
    match fetch_from_page() {
        Ok(rel) => Ok(rel),
        Err(page_err) => {
            let api_err = api.unwrap_err();
            Err(tr2(
                strings::THE_RELEASES_PAGE_FAILED_TOO,
                api_err,
                page_err,
            ))
        }
    }
}

fn fetch_from_api() -> Result<Release, String> {
    let response = http_get(API_URL)?;
    match response.status {
        200 => parse_release(&response.body),
        403 | 429 => Err(tr(strings::GITHUB_RATE_LIMITED_THE_REQUEST).to_owned()),
        404 => Err(tr(strings::NO_RELEASES_FOUND).to_owned()),
        code => Err(tr1(strings::THE_GITHUB_API_RETURNED_HTTP, code)),
    }
}

fn fetch_from_page() -> Result<Release, String> {
    let response = http_get(RELEASES_URL)?;
    if response.status != 200 {
        return Err(tr1(
            strings::THE_RELEASES_PAGE_RETURNED_HTTP,
            response.status,
        ));
    }
    let tag = tag_from_release_url(&response.url)
        .ok_or_else(|| tr(strings::NO_VERSION_IN_THE_RELEASES_PAGE_URL).to_owned())?;
    let version =
        normalize_version(&tag).ok_or_else(|| tr1(strings::CANNOT_PARSE_VERSION, &tag))?;
    Ok(Release {
        version,
        tag,
        name: String::new(),
        url: response.url,
        published: String::new(),
        notes: String::new(),
    })
}
