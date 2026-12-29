//! Choosing between hosting and connecting, and typing an address.

use gpui::{Context, IntoElement, div, prelude::*, px, rgb};

use super::{App, GOLD, MUTED, PANEL, WARNING, button};

const KEYS: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", ".", "0", ":"];

impl App {
    pub(super) fn render_start(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let choice = |id: &'static str, title: &'static str, about: &'static str| {
            button(id, title)
                .w(px(520.))
                .flex_col()
                .items_start()
                .py(px(22.))
                .text_size(px(28.))
                .child(div().text_size(px(18.)).text_color(rgb(MUTED)).child(about))
        };
        page()
            .child(
                div()
                    .text_size(px(52.))
                    .text_color(rgb(GOLD))
                    .child("Death's Door"),
            )
            .child(
                choice(
                    "host",
                    "Host on this tablet",
                    "Works without internet. The TV and phones connect to it.",
                )
                .on_click(cx.listener(|app, _, _, cx| app.host(cx))),
            )
            .child(
                choice(
                    "connect",
                    "Connect to a server",
                    "Use a game running on another computer.",
                )
                .on_click(cx.listener(|app, _, _, cx| app.enter_address(cx))),
            )
            .children(self.render_error())
    }

    pub(super) fn render_address(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let keys = KEYS.map(|key| {
            button(key, key)
                .w(px(110.))
                .h(px(76.))
                .text_size(px(30.))
                .on_click(cx.listener(move |app, _, _, cx| app.type_text(key, cx)))
        });
        let shown = if self.address.is_empty() {
            div().text_color(rgb(MUTED)).child("192.168.1.20")
        } else {
            div().child(self.address.clone())
        };
        page()
            .child(div().text_size(px(28.)).child("The server's address"))
            .child(
                div()
                    .w(px(362.))
                    .h(px(68.))
                    .px(px(20.))
                    .flex()
                    .items_center()
                    .rounded(px(14.))
                    .border_2()
                    .border_color(rgb(PANEL))
                    .text_size(px(26.))
                    .overflow_hidden()
                    .child(shown),
            )
            .child(
                div()
                    .w(px(362.))
                    .flex()
                    .flex_wrap()
                    .gap(px(16.))
                    .children(keys),
            )
            .child(
                div()
                    .flex()
                    .gap(px(16.))
                    .child(
                        button("back", "Back").on_click(cx.listener(|app, _, _, cx| app.back(cx))),
                    )
                    .child(
                        button("erase", "Delete")
                            .on_click(cx.listener(|app, _, _, cx| app.erase(cx))),
                    )
                    .child(
                        button("go", "Connect")
                            .text_color(rgb(GOLD))
                            .on_click(cx.listener(|app, _, _, cx| app.connect(cx))),
                    ),
            )
            .children(self.render_error())
    }

    fn render_error(&self) -> Option<impl IntoElement + use<>> {
        let error = self.error.clone()?;
        Some(div().text_color(rgb(WARNING)).child(error))
    }
}

fn page() -> gpui::Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(26.))
}
