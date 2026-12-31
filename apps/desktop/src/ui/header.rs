//! The mixes, in a bar at the top or a sidebar in wide windows, and the bar at
//! the bottom, which controls everything at once.

use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, Stateful, Window, div,
    prelude::*, px, rgb,
};

use super::{
    Area, HEADER, Handle, MASTER, Multiplay, NewMix, PADDING, SEAM,
    theme::{RADIUS, Theme, icon, icon_button, strip_button, text_button},
};
use crate::library::SIDEBAR_WIDTH;

/// Room for the window's close, minimize and zoom buttons.
const WINDOW_BUTTONS: f32 = 86.;

impl Multiplay {
    /// Drag it to move the window, double-click it to do what macOS is set to do.
    pub(super) fn header(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // The window's own buttons go away in full screen.
        let left = if window.is_fullscreen() { PADDING } else { WINDOW_BUTTONS };
        let new_mix = icon_button("new-mix", "plus", self.theme())
            .on_click(cx.listener(|this, _, window, cx| this.new_mix(&NewMix, window, cx)));
        window_handle("header")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(14.))
            .h(px(HEADER))
            .pl(px(left))
            .pr(px(PADDING - 8.))
            .child(wordmark())
            .child(
                div()
                    .id("mixes")
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(2.))
                    .overflow_x_scroll()
                    .children(self.mixes(false, cx))
                    .child(new_mix),
            )
            .child(self.settings_button(cx))
    }

    /// Takes the place of the header when the window is wide.
    pub(super) fn sidebar(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme();
        let left = if window.is_fullscreen() { PADDING + 4. } else { WINDOW_BUTTONS };
        let new_mix = div()
            .id("new-mix")
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(36.))
            .px(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .text_color(rgb(theme.dim))
            .hover(move |style| style.text_color(rgb(theme.ink)))
            .child(icon("plus", theme.dim))
            .child("New mix")
            .on_click(cx.listener(|this, _, window, cx| this.new_mix(&NewMix, window, cx)));
        div()
            .flex()
            .flex_none()
            .flex_col()
            .w(px(self.sidebar_width()))
            .h_full()
            .bg(rgb(theme.panel))
            .child(
                window_handle("header")
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(HEADER))
                    .pl(px(left))
                    .child(wordmark()),
            )
            .child(
                div()
                    .id("mixes")
                    .flex()
                    .flex_1()
                    .flex_col()
                    .min_h_0()
                    .gap(px(2.))
                    .px(px(PADDING - 4.))
                    .pt_1()
                    .overflow_y_scroll()
                    .children(self.mixes(true, cx))
                    .child(new_mix),
            )
            .child(div().flex().flex_none().p(px(PADDING - 4.)).child(self.settings_button(cx)))
    }

    /// Drag it to resize the sidebar, double-click it to go back to the usual width.
    pub(super) fn sidebar_edge(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const REACH: f32 = 5.;
        let theme = self.theme();
        let is_dragged = self.dragging == Some(Handle::Sidebar);
        div()
            .id("sidebar-edge")
            .group("sidebar-edge")
            .absolute()
            .top_0()
            .left(px(self.sidebar_width() - REACH))
            .w(px(2. * REACH))
            .h_full()
            .flex()
            .justify_center()
            .cursor_col_resize()
            .child(
                div()
                    .w(px(2.))
                    .h_full()
                    .when(is_dragged, |line| line.bg(rgb(theme.hem)))
                    .group_hover("sidebar-edge", move |line| line.bg(rgb(theme.hem))),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    if event.click_count == 2 {
                        this.library.settings.sidebar = SIDEBAR_WIDTH;
                        cx.notify();
                    } else {
                        this.grab(Handle::Sidebar, event.position, window, cx);
                    }
                }),
            )
    }

    /// The mixes, as tabs or as rows. Pressing the open one again lets you
    /// rename or delete it.
    fn mixes(&self, rows: bool, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme();
        let active = self.library.active().map(|mix| mix.id);
        let mixes = self.library.mixes().iter();
        mixes
            .map(|mix| match self.renaming {
                Some((id, confirm)) if id == mix.id => {
                    self.mix_editor(rows, confirm, theme, cx).into_any_element()
                }
                _ => {
                    let (id, is_active) = (mix.id, Some(mix.id) == active);
                    div()
                        .id(("mix", id as u64))
                        .flex_none()
                        .when(!rows, |tab| tab.max_w(px(240.)))
                        .h(px(36.))
                        .px_3()
                        .flex()
                        .items_center()
                        .rounded(px(8.))
                        .cursor_pointer()
                        .when(is_active, |tab| tab.bg(rgb(theme.raise)))
                        .when(!is_active, |tab| {
                            tab.text_color(rgb(theme.dim))
                                .hover(move |style| style.text_color(rgb(theme.ink)))
                        })
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if is_active {
                                this.start_renaming(id, window, cx);
                            } else {
                                this.open_mix(id, window, cx);
                            }
                        }))
                        .child(div().min_w_0().truncate().child(mix.name.clone()))
                        .into_any_element()
                }
            })
            .collect()
    }

    fn mix_editor(
        &self,
        rows: bool,
        confirm: bool,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let label = if confirm { "Delete for good?" } else { "Delete" };
        div()
            .flex()
            .flex_none()
            .map(|editor| if rows { editor.flex_col().items_start() } else { editor.items_center() })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .map(|field| if rows { field.w_full() } else { field.w(px(170.)) })
                    .h(px(36.))
                    // The border takes up two pixels, and the text shouldn't move.
                    .px(px(10.))
                    .rounded(px(8.))
                    .border_2()
                    .border_color(rgb(theme.hem))
                    .bg(rgb(theme.raise))
                    .child(self.mix_name.clone()),
            )
            .child(
                text_button("delete-mix", label, theme.hem, theme)
                    .when(rows, |button| button.px_3())
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(|this, _, window, cx| this.delete_mix(window, cx))),
            )
    }

    pub(super) fn master(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme();
        let playing = self.deck.any_playing();
        let settings = self.library.settings;
        let fader =
            self.fader(Handle::Master, Area::Master, "Everything".into(), settings.master, playing, cx);
        div().flex_none().p(px(PADDING)).child(
            div()
                .flex()
                .h(px(MASTER))
                .gap(px(SEAM))
                .child(
                    strip_button("play-all", MASTER, false, theme)
                        .rounded_l(px(RADIUS))
                        .bg(rgb(theme.hem))
                        .hover(move |style| style.bg(rgb(theme.hem)))
                        .child(icon(if playing { "pause" } else { "play" }, theme.stage))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.deck.toggle_all();
                            cx.notify();
                        })),
                )
                .child(fader)
                .child(
                    strip_button("even-loudness", 156., settings.even_loudness, theme)
                        .text_color(rgb(if settings.even_loudness { theme.ink } else { theme.dim }))
                        .child(if settings.even_loudness {
                            "Even loudness: on"
                        } else {
                            "Even loudness: off"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.library.settings.even_loudness = !this.library.settings.even_loudness;
                            cx.notify();
                        })),
                )
                .child(
                    strip_button("restart-all", MASTER, false, theme)
                        .rounded_r(px(RADIUS))
                        .child(icon("restart", theme.ink))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.deck.restart_all(&this.library);
                            cx.notify();
                        })),
                ),
        )
    }
}

fn wordmark() -> impl IntoElement {
    div().flex_none().text_size(px(21.)).font_weight(FontWeight::BOLD).child("multiplay")
}

/// A part of the window that moves it when dragged, like a title bar.
pub fn window_handle(id: &'static str) -> Stateful<Div> {
    div().id(id).on_mouse_down(MouseButton::Left, |event, window, _| {
        if event.click_count == 2 {
            window.titlebar_double_click();
        } else {
            window.start_window_move();
        }
    })
}
