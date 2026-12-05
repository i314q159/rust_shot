use std::sync::{Arc, OnceLock};

pub struct LoadedFont {
    pub bytes: Arc<Vec<u8>>,
    pub index: u32,
}

static FONT: OnceLock<Option<LoadedFont>> = OnceLock::new();
static RASTER: OnceLock<Option<fontdue::Font>> = OnceLock::new();

const CANDIDATES: &[(&str, u32)] = &[
    ("C:\\Windows\\Fonts\\msyh.ttc", 0),
    ("C:\\Windows\\Fonts\\msyh.ttf", 0),
    ("C:\\Windows\\Fonts\\simhei.ttf", 0),
    ("C:\\Windows\\Fonts\\simsun.ttc", 0),
    ("C:\\Windows\\Fonts\\segoeui.ttf", 0),
];

fn probe(path: &str, index: u32) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() < 1024 {
        return None;
    }

    let settings = fontdue::FontSettings {
        collection_index: index,
        ..Default::default()
    };
    fontdue::Font::from_bytes(bytes.as_slice(), settings).ok()?;
    Some(bytes)
}

fn load() -> Option<LoadedFont> {
    for (path, index) in CANDIDATES {
        if let Some(bytes) = probe(path, *index) {
            return Some(LoadedFont {
                bytes: Arc::new(bytes),
                index: *index,
            });
        }
    }
    crate::platform::util::log("no usable CJK system font found, using system fallback");
    None
}

pub fn cjk() -> Option<&'static LoadedFont> {
    FONT.get_or_init(load).as_ref()
}

pub fn raster() -> Option<&'static fontdue::Font> {
    RASTER
        .get_or_init(|| {
            let f = cjk()?;
            let settings = fontdue::FontSettings {
                collection_index: f.index,
                scale: 40.0,
                ..Default::default()
            };
            fontdue::Font::from_bytes(f.bytes.as_slice(), settings).ok()
        })
        .as_ref()
}
