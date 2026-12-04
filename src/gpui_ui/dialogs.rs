//! GPUI 版的三个浮动对话框：开源声明、网络代理、检查更新。
//!
//! egui 版用 `egui::Window`，这里改成主面板内的居中卡片，尺寸按 470px 宽的面板收敛。

use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Div, FontWeight, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Window,
    deferred, div, px, relative,
};

use crate::app::{APP_VERSION, Install, LICENSE_TEXT};
use crate::config::i18n::{strings, tr, tr1, tr2};
use crate::theme;
use crate::update::{self, Status as UpdateStatus};

use super::panel::{Dialog, Panel, ProxyField};
use super::theme as gui_theme;

impl Panel {
    pub(super) fn dialog_layer(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let dialog = self.dialog?;

        let card = match dialog {
            Dialog::License => self.license_card(cx),
            Dialog::Proxy => self.proxy_card(window, cx),
            Dialog::Update => self.update_card(cx),
        };

        Some(
            deferred(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(gpui::rgba(0x0000_0033))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                            this.dialog = None;
                            cx.notify();
                        }),
                    )
                    .child(
                        card.on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    ),
            )
            .with_priority(3)
            .into_any_element(),
        )
    }

    fn dialog_shell(&self, title: String, width: Pixels, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let hover = gui_theme::color(p.widget_hover);
        div()
            .w(width)
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(14.0))
            .rounded(px(10.0))
            .bg(gui_theme::color(p.card))
            .border_1()
            .border_color(gui_theme::color(p.line))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(
                        div()
                            .size(px(22.0))
                            .rounded(px(4.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(12.0))
                            .text_color(gui_theme::color(p.text_weak))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                                    this.dialog = None;
                                    cx.notify();
                                }),
                            )
                            .child("✕"),
                    ),
            )
    }

    fn license_card(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let hover = gui_theme::color(p.widget_hover);

        self.dialog_shell(tr(strings::LICENSE_MIT).to_owned(), px(430.0), cx)
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(gui_theme::color(p.text_weak))
                    .child(tr2(
                        strings::LICENSE_CREDIT,
                        APP_VERSION,
                        crate::app::APP_AUTHOR,
                    )),
            )
            .child(
                div()
                    .id("license-text")
                    .h(px(286.0))
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .track_scroll(&self.license_scroll)
                    .p(px(8.0))
                    .rounded(px(6.0))
                    .bg(gui_theme::color(p.hint))
                    .border_1()
                    .border_color(gui_theme::color(p.line))
                    .font_family(gui_theme::MONO)
                    .text_size(px(11.5))
                    .text_color(gui_theme::color(p.text))
                    .child(LICENSE_TEXT),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .h(px(24.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .bg(gui_theme::color(p.widget))
                            .border_1()
                            .border_color(gui_theme::color(p.line))
                            .text_size(px(12.0))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        LICENSE_TEXT.to_owned(),
                                    ));
                                    this.status =
                                        tr(strings::COPIED_TO_CLIPBOARD).to_owned();
                                    cx.notify();
                                }),
                            )
                            .child(tr(strings::COPY_FULL_TEXT)),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(gui_theme::color(p.text_faint))
                            .child(tr(strings::FULL_TEXT_LICENSE_MIT_MD)),
                    ),
            )
    }

    fn proxy_card(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();

        let mut card = self
            .dialog_shell(tr(strings::PROXY_3).to_owned(), px(360.0), cx)
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(gui_theme::color(p.text_faint))
                    .child(tr(strings::ONLY_USED_BY_THE_UPDATE_CHECK_AND_DOWNLOAD)),
            )
            .child(div().h(px(2.0)))
            .child(self.radio_row(
                0,
                tr(strings::SYSTEM_PROXY_FOLLOW_WINDOWS).to_owned(),
                cx,
            ))
            .child(self.radio_row(
                1,
                tr(strings::DIRECT_NO_PROXY_2).to_owned(),
                cx,
            ))
            .child(self.radio_row(
                2,
                tr(strings::MANUAL_ADDRESS).to_owned(),
                cx,
            ));

        if self.proxy_mode == 2 {
            card = card
                .child(
                    div()
                        .pl(px(22.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gui_theme::color(p.text_weak))
                                .child(tr(strings::PROXY_IP)),
                        )
                        .child(self.proxy_field(ProxyField::Host, px(110.0), window, cx))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(gui_theme::color(p.text_weak))
                                .child(tr(strings::PROXY_PORT)),
                        )
                        .child(self.proxy_field(ProxyField::Port, px(56.0), window, cx))
                        .child(
                            div()
                                .h(px(24.0))
                                .px(px(10.0))
                                .rounded(px(5.0))
                                .flex()
                                .items_center()
                                .text_size(px(12.0))
                                .cursor_pointer()
                                .bg(if self.manual_proxy().is_some() {
                                    gui_theme::color(p.accent)
                                } else {
                                    gui_theme::color(p.widget)
                                })
                                .text_color(if self.manual_proxy().is_some() {
                                    gpui::white()
                                } else {
                                    gui_theme::color(p.text_faint).into()
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                                        this.apply_proxy(2, cx);
                                    }),
                                )
                                .child(tr(strings::SAVE)),
                        ),
                )
                .child(
                    div()
                        .pl(px(22.0))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(gui_theme::color(p.text_faint))
                                .child(tr(
                                    strings::TYPE_IT_YOURSELF_ENTER_OR_SAVE_WRITES_CONFIG,
                                )),
                        )
                        .children(self.proxy_bad.then(|| {
                            div()
                                .text_size(px(10.5))
                                .text_color(gui_theme::color(p.warn))
                                .child(tr(strings::INVALID_ADDRESS))
                        })),
                );
        }

        card.child(div().h(px(4.0)))
            .child(div().h(px(1.0)).w_full().bg(gui_theme::color(p.line)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.0))
                            .text_color(gui_theme::color(p.text_weak))
                            .child(tr1(strings::NOW, self.proxy.label())),
                    )
                    .child(
                        div()
                            .h(px(24.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .bg(gui_theme::color(p.widget))
                            .border_1()
                            .border_color(gui_theme::color(p.line))
                            .text_size(px(12.0))
                            .cursor_pointer()
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                                    this.dialog = None;
                                    cx.notify();
                                }),
                            )
                            .child(tr(strings::CLOSE)),
                    ),
            )
    }

    fn radio_row(&self, mode: u8, label: String, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let selected = self.proxy_mode == mode;
        let hover = gui_theme::color(p.widget_hover);
        div()
            .h(px(22.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(7.0))
            .cursor_pointer()
            .rounded(px(4.0))
            .hover(move |s| s.bg(hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _window, cx| {
                    if this.proxy_mode != mode {
                        this.apply_proxy(mode, cx);
                    }
                }),
            )
            .child(
                div()
                    .size(px(14.0))
                    .rounded(px(7.0))
                    .border_1()
                    .border_color(if selected {
                        gui_theme::color(p.accent)
                    } else {
                        gui_theme::color(p.widget_stroke)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(selected.then(|| {
                        div()
                            .size(px(6.0))
                            .rounded(px(3.0))
                            .bg(gui_theme::color(p.accent))
                    })),
            )
            .child(div().text_size(px(12.0)).child(label))
            .into_any_element()
    }

    fn proxy_field(
        &self,
        field: ProxyField,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette();
        let handle = match field {
            ProxyField::Host => self.host_focus.clone(),
            ProxyField::Port => self.port_focus.clone(),
        };
        let focused = handle.is_focused(window);
        let value = match field {
            ProxyField::Host => self.proxy_host.clone(),
            ProxyField::Port => self.proxy_port.clone(),
        };
        let placeholder = match field {
            ProxyField::Host => "127.0.0.1",
            ProxyField::Port => "12334",
        };
        let empty = value.is_empty();

        div()
            .h(px(24.0))
            .w(width)
            .px(px(6.0))
            .rounded(px(5.0))
            .flex()
            .items_center()
            .bg(gui_theme::color(p.widget))
            .border_1()
            .border_color(if focused {
                gui_theme::color(p.accent)
            } else {
                gui_theme::color(p.line)
            })
            .text_size(px(12.0))
            .text_color(if empty {
                gui_theme::color(p.text_faint)
            } else {
                gui_theme::color(p.text)
            })
            .cursor_pointer()
            .track_focus(&handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_this, _: &MouseDownEvent, window, _cx| {
                    window.focus(&handle);
                }),
            )
            .on_key_down(
                cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    this.proxy_field_key(field, event, window, cx);
                }),
            )
            .truncate()
            .child(if empty { placeholder.to_owned() } else { value })
            .into_any_element()
    }

    fn proxy_field_key(
        &mut self,
        field: ProxyField,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        if keystroke.modifiers.control || keystroke.modifiers.alt || keystroke.modifiers.platform {
            return;
        }
        match keystroke.key.as_str() {
            "backspace" => match field {
                ProxyField::Host => {
                    self.proxy_host.pop();
                }
                ProxyField::Port => {
                    self.proxy_port.pop();
                }
            },
            "enter" => {
                if self.manual_proxy().is_some() {
                    self.apply_proxy(2, cx);
                    let handle = match field {
                        ProxyField::Host => self.port_focus.clone(),
                        ProxyField::Port => self.host_focus.clone(),
                    };
                    window.focus(&handle);
                }
                return;
            }
            "escape" => {
                self.dialog = None;
                cx.notify();
                return;
            }
            _ => {
                let Some(text) = &keystroke.key_char else {
                    return;
                };
                for ch in text.chars() {
                    let allowed = match field {
                        ProxyField::Host => {
                            ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == ':'
                        }
                        ProxyField::Port => ch.is_ascii_digit(),
                    };
                    if allowed {
                        match field {
                            ProxyField::Host => self.proxy_host.push(ch),
                            ProxyField::Port => self.proxy_port.push(ch),
                        }
                    }
                }
            }
        }
        self.proxy_bad = self.manual_proxy().is_none();
        cx.notify();
    }

    fn update_card(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let hover = gui_theme::color(p.widget_hover);
        let current = self.update.clone();
        let release_url = match &current {
            UpdateStatus::Newer(rel) => rel.url.clone(),
            _ => update::RELEASES_URL.to_owned(),
        };

        let mut card = self
            .dialog_shell(tr(strings::CHECK_FOR_UPDATES).to_owned(), px(430.0), cx)
            .child(
                div()
                    .text_size(px(11.0))
                    .text_color(gui_theme::color(p.text_faint))
                    .child(tr2(strings::UPDATE_CREDIT, APP_VERSION, update::REPO)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                            this.auto_update = if this.auto_update
                                == crate::update::AutoUpdate::Silent
                            {
                                crate::update::AutoUpdate::Notice
                            } else {
                                crate::update::AutoUpdate::Silent
                            };
                            this.persist();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .size(px(15.0))
                            .rounded(px(3.0))
                            .border_1()
                            .border_color(gui_theme::color(p.line))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(10.5))
                            .text_color(gpui::white())
                            .when(self.auto_update == crate::update::AutoUpdate::Silent, |d| {
                                d.bg(gui_theme::color(p.accent))
                                    .border_color(gui_theme::color(p.accent))
                                    .child("✓")
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .child(tr(strings::INSTALL_NEW_VERSIONS_SILENTLY_DO_NOT_ASK)),
                    ),
            )
            .child(div().h(px(2.0)));

        card = card.child(match &current {
            UpdateStatus::Idle => div()
                .text_size(px(12.5))
                .child(tr(strings::NOT_CHECKED_YET))
                .into_any_element(),
            UpdateStatus::Checking => div()
                .text_size(px(12.5))
                .text_color(gui_theme::color(p.text_weak))
                .child(tr(strings::CONNECTING_TO_GITHUB))
                .into_any_element(),
            UpdateStatus::Latest(version) => div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gui_theme::color(p.ok))
                        .child(tr1(strings::UP_TO_DATE_GITHUB_LATEST_V, version)),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(gui_theme::color(p.text_weak))
                        .child(tr(strings::NEW_RELEASES_CAN_BE_OPENED_FROM_HERE)),
                )
                .into_any_element(),
            UpdateStatus::Newer(rel) => {
                let mut meta = rel.name.clone();
                if !rel.published.is_empty() {
                    if !meta.trim().is_empty() {
                        meta.push_str(" · ");
                    }
                    meta.push_str(tr(strings::RELEASED));
                    meta.push_str(&rel.published);
                }
                let notes = if rel.notes.trim().is_empty() {
                    div()
                        .text_size(px(11.5))
                        .text_color(gui_theme::color(p.text_weak))
                        .child(tr(strings::THIS_RELEASE_HAS_NO_NOTES))
                        .into_any_element()
                } else {
                    div()
                        .id("release-notes")
                        .h(px(150.0))
                        .min_h(px(0.0))
                        .overflow_y_scroll()
                        .p(px(8.0))
                        .rounded(px(6.0))
                        .bg(gui_theme::color(p.hint))
                        .border_1()
                        .border_color(gui_theme::color(p.line))
                        .font_family(gui_theme::MONO)
                        .text_size(px(11.0))
                        .child(rel.notes.clone())
                        .into_any_element()
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(15.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gui_theme::color(p.ok))
                            .child(tr1(strings::NEW_VERSION_V, &rel.version)),
                    )
                    .children((!meta.trim().is_empty()).then(|| {
                        div()
                            .text_size(px(11.0))
                            .text_color(gui_theme::color(p.text_faint))
                            .child(meta)
                    }))
                    .child(notes)
                    .into_any_element()
            }
            UpdateStatus::Failed(err) => div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(gui_theme::color(p.warn))
                        .child(tr(strings::UPDATE_CHECK_FAILED_2)),
                )
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(gui_theme::color(p.text_weak))
                        .child(err.clone()),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(gui_theme::color(p.text_faint))
                        .child(tr(strings::YOU_CAN_ALSO_OPEN_THE_RELEASES_PAGE)),
                )
                .into_any_element(),
        });

        if matches!(current, UpdateStatus::Newer(_)) {
            card = card.child(self.install_status());
        }

        card.child(div().h(px(4.0)))
            .child(div().h(px(1.0)).w_full().bg(gui_theme::color(p.line)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .children(
                        matches!(current, UpdateStatus::Newer(_)).then(|| {
                            dialog_button(
                                if matches!(self.install, Install::Failed(_)) {
                                    tr(strings::RETRY_UPDATE)
                                } else {
                                    tr(strings::UPDATE_NOW)
                                },
                                true,
                                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                                    this.install = Install::Idle;
                                    this.start_install(cx);
                                }),
                            )
                        }),
                    )
                    .child(dialog_button(
                        tr(strings::CHECK_AGAIN),
                        false,
                        cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                            this.check_update(cx);
                        }),
                    ))
                    .child(dialog_button(
                        tr(strings::OPEN_RELEASES_PAGE),
                        false,
                        cx.listener(move |this, _: &MouseDownEvent, _window, cx| {
                            update::open_page(&release_url);
                            this.dialog = None;
                            cx.notify();
                        }),
                    ))
                    .child(div().flex_1())
                    .child(
                        div()
                            .h(px(26.0))
                            .px(px(10.0))
                            .rounded(px(6.0))
                            .flex()
                            .items_center()
                            .bg(gui_theme::color(p.widget))
                            .border_1()
                            .border_color(gui_theme::color(p.line))
                            .text_size(px(12.5))
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                                    this.dialog = None;
                                    cx.notify();
                                }),
                            )
                            .child(tr(strings::CLOSE)),
                    ),
            )
    }

    fn install_status(&self) -> AnyElement {
        let p = theme::palette();
        match &self.install {
            Install::Idle => div()
                .text_size(px(11.0))
                .text_color(gui_theme::color(p.text_faint))
                .child(tr(strings::DOWNLOAD_VERIFY_AND_INSTALL_SILENTLY_ONE_UAC))
                .into_any_element(),
            Install::Downloading { got, total } => {
                let pct = got
                    .saturating_mul(100)
                    .checked_div(*total)
                    .map(|p| p.min(100));
                let ratio = pct.map(|p| p as f32 / 100.0).unwrap_or(0.0);
                let text = match pct {
                    Some(p) => format!(
                        "{}  ({} / {})",
                        tr1(strings::DOWNLOADING_2, p),
                        update::human_size(*got),
                        update::human_size(*total)
                    ),
                    None => tr1(strings::DOWNLOADING, update::human_size(*got)),
                };
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(gui_theme::color(p.text_weak))
                            .child(text),
                    )
                    .child(
                        div()
                            .h(px(6.0))
                            .w_full()
                            .rounded(px(3.0))
                            .bg(gui_theme::color(p.widget))
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(ratio))
                                    .rounded(px(3.0))
                                    .bg(gui_theme::color(p.accent)),
                            ),
                    )
                    .into_any_element()
            }
            Install::Verifying => div()
                .text_size(px(12.0))
                .text_color(gui_theme::color(p.text_weak))
                .child(tr(strings::VERIFYING_SHA_256))
                .into_any_element(),
            Install::Launching => div()
                .text_size(px(12.0))
                .text_color(gui_theme::color(p.ok))
                .child(tr(strings::VERIFIED_INSTALLING_AND_RESTARTING))
                .into_any_element(),
            Install::Failed(err) => div()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(gui_theme::color(p.warn))
                        .child(tr(strings::UPDATE_FAILED_2)),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(gui_theme::color(p.text_weak))
                        .child(err.clone()),
                )
                .into_any_element(),
        }
    }
}

fn dialog_button(
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let p = theme::palette();
    let hover = gui_theme::color(p.widget_hover);
    div()
        .h(px(26.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .text_size(px(12.5))
        .cursor_pointer()
        .when(primary, |d| {
            d.bg(gui_theme::color(p.accent)).text_color(gpui::white())
        })
        .when(!primary, |d| {
            d.bg(gui_theme::color(p.widget))
                .border_1()
                .border_color(gui_theme::color(p.line))
                .hover(move |s| s.bg(hover))
        })
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label)
        .into_any_element()
}