use crate::config::i18n::strings;
use crate::config::i18n::tr;

const ICON_32: &[u8] = include_bytes!("../../assets/tray/rustshot-32.png");

pub(crate) struct MenuHandles {
    pub(crate) region: muda::MenuItem,
    pub(crate) full: muda::MenuItem,
    pub(crate) panel: muda::MenuItem,
    pub(crate) quit: muda::MenuItem,
}

fn tray_icon() -> Option<tray_icon::Icon> {
    let img = image::load_from_memory_with_format(ICON_32, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    tray_icon::Icon::from_rgba(img.as_raw().clone(), img.width(), img.height()).ok()
}

pub(crate) fn build_tray() -> (Option<tray_icon::TrayIcon>, Option<MenuHandles>) {
    let menu = muda::Menu::new();
    let region = muda::MenuItem::new(tr(strings::REGION_CAPTURE), true, None);
    let full = muda::MenuItem::new(tr(strings::FULL_SCREEN), true, None);
    let panel = muda::MenuItem::new(tr(strings::SHOW_PANEL), true, None);
    let quit = muda::MenuItem::new(tr(strings::QUIT), true, None);
    for item in [&region, &full, &panel, &quit] {
        let _ = menu.append(item);
    }
    let tray = tray_icon::TrayIconBuilder::new()
        .with_tooltip(tr(strings::RUSTSHOT))
        .with_icon(match tray_icon() {
            Some(icon) => icon,
            None => return (None, None),
        })
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok();
    (
        tray,
        Some(MenuHandles {
            region,
            full,
            panel,
            quit,
        }),
    )
}
