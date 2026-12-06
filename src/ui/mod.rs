pub(crate) mod dialogs;
pub(crate) mod panel;
pub(crate) mod tray;

const ICON_32: &[u8] = include_bytes!("../../assets/tray/rustshot-32.png");
const ICON_64: &[u8] = include_bytes!("../../assets/tray/rustshot-64.png");
const ICON_256: &[u8] = include_bytes!("../../assets/tray/rustshot-256.png");

pub(crate) fn app_icon(size: u32) -> egui::IconData {
    let bytes = match size {
        0..=32 => ICON_32,
        33..=64 => ICON_64,
        _ => ICON_256,
    };
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .expect("embedded icon is a valid PNG")
        .to_rgba8();
    egui::IconData {
        rgba: img.as_raw().clone(),
        width: img.width(),
        height: img.height(),
    }
}
