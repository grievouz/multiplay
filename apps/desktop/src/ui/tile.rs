//! A video with its volume, and the invitation to add another one.

use gpui::{
    Context, FontWeight, IntoElement, MouseButton, SharedString, Window, div, prelude::*, px, rgb, surface,
};

use super::{
    ASPECT, Area, Handle, Multiplay, PADDING, SEAM, STRIP,
    theme::{RADIUS, heading, icon, rounded_top, strip_button, text_button, volume_curtain},
};

impl Multiplay {
    pub(super) fn tile(
        &mut self,
        id: i64,
        width: f32,
        _: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme();
        let name: SharedString =
            self.library.player(id).map(|player| player.name.clone()).unwrap_or_default().into();
        let count = self.library.player(id).map_or(0, |player| player.videos.len());
        let volume = self.deck.current(&self.library, id).map_or(0, |video| video.volume);
        let channel = self.deck.channel(id);
        let playing = channel.is_some_and(|channel| channel.is_playing());
        let loading = channel.is_some_and(|channel| channel.is_loading());
        let problem = channel.and_then(|channel| channel.problem.clone());
        let picture = channel
            .and_then(|channel| channel.frame())
            .map(|frame| surface(frame.0.clone()).absolute().size_full());
        let has_picture = picture.is_some();
        let is_open = self.panel.is_some_and(|panel| panel.player_id == id);
        let (tile_area, strip_area) = (self.track(Area::Tile(id)), self.track(Area::Strip(id)));

        let screen = div()
            .relative()
            .w_full()
            .h(px(width / ASPECT))
            .bg(rgb(0x000000))
            .children(picture)
            .when(loading, |screen| {
                let note = div()
                    .px_3()
                    .py_1()
                    .rounded(px(8.))
                    .bg(rgb(theme.raise))
                    .text_color(rgb(theme.dim))
                    .child(match (self.deck.needs_yt_dlp(), has_picture) {
                        (true, _) => "Getting yt-dlp first, just this once…",
                        (_, true) => "One moment…",
                        (_, false) => "Finding the video…",
                    });
                screen.child(div().absolute().size_full().flex().items_center().justify_center().child(note))
            })
            .children(problem.map(|problem| {
                div()
                    .absolute()
                    .size_full()
                    .p_6()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .bg(rgb(theme.raise))
                    .text_center()
                    .text_color(rgb(theme.dim))
                    .child(problem)
                    .child(
                        text_button(("retry", id as u64), "Try again", theme.hem, theme)
                            .font_weight(FontWeight::SEMIBOLD)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.deck.retry(&this.library, id);
                                cx.notify();
                            })),
                    )
            }))
            .child(rounded_top(theme));

        let fader = self.fader(Handle::Volume(id), Area::Volume(id), name, volume, playing, cx);
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .gap(px(SEAM))
            .child(tile_area)
            .child(screen)
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_none()
                    .h(px(STRIP))
                    .gap(px(SEAM))
                    .child(strip_area)
                    .child(
                        strip_button(("play", id as u64), STRIP, false, theme)
                            .rounded_bl(px(RADIUS))
                            .child(icon(if playing { "pause" } else { "play" }, theme.ink))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.deck.toggle(id);
                                cx.notify();
                            })),
                    )
                    .child(fader)
                    .child(
                        strip_button(("queue", id as u64), 58., is_open, theme)
                            .rounded_br(px(RADIUS))
                            .child(icon("queue", theme.ink))
                            .child(count.to_string())
                            .on_click(
                                cx.listener(move |this, _, window, cx| this.toggle_panel(id, window, cx)),
                            ),
                    ),
            )
    }

    /// A volume slider drawn as a curtain, with its name and value on top.
    pub(super) fn fader(
        &mut self,
        handle: Handle,
        area: Area,
        label: SharedString,
        value: u8,
        moving: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme();
        let area = self.track(area);
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .bg(rgb(theme.raise))
            .cursor_ew_resize()
            .child(area)
            .child(volume_curtain(f32::from(value) / 100., moving, theme))
            .child(
                div()
                    .absolute()
                    .size_full()
                    .px(px(14.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(label))
                    .child(div().flex_none().child(value.to_string())),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &gpui::MouseDownEvent, window, cx| {
                    this.grab(handle, event.position, window, cx);
                }),
            )
    }

    pub(super) fn link_form(
        &self,
        queue: bool,
        background: u32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme();
        let field = if queue { &self.queue_field } else { &self.add_field };
        let label = match (field.looking_up.is_some(), queue) {
            (true, _) => "Adding…",
            (false, true) => "Queue",
            (false, false) => "Add",
        };
        div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .h(px(STRIP))
                    .pl(px(14.))
                    .rounded(px(8.))
                    .bg(rgb(background))
                    .child(field.input.clone())
                    .child(
                        text_button(("add-link", usize::from(queue)), label, theme.hem, theme)
                            .h_full()
                            .px(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.on_link_event(queue, super::InputEvent::Submit, window, cx);
                            })),
                    ),
            )
            .children(
                field
                    .problem
                    .clone()
                    .map(|problem| div().text_size(px(14.)).text_color(rgb(theme.hem)).child(problem)),
            )
    }

    pub(super) fn add_tile(&self, width: f32, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme();
        div()
            .flex()
            .flex_none()
            .flex_col()
            .justify_between()
            .w(px(width))
            .min_h(px((width / ASPECT + SEAM + STRIP).min(210.)))
            .p(px(20.))
            .rounded(px(RADIUS))
            .bg(rgb(theme.raise))
            .child(heading(20., "Layer something else on top"))
            .child(
                div().flex().flex_col().gap(px(10.)).child(self.link_form(false, theme.stage, cx)).child(
                    div().text_size(px(14.)).text_color(rgb(theme.dim)).child("Or press ⌘V anywhere."),
                ),
            )
    }

    /// What a mix without players shows.
    pub(super) fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme();
        div().flex_1().flex().items_center().justify_center().px(px(PADDING)).pb(px(80.)).child(
            div()
                .flex()
                .flex_col()
                .gap(px(12.))
                .w(px(540.))
                .child(heading(36., "Start with one video,\nthen layer more on top").mb_4())
                .child(self.link_form(false, theme.raise, cx))
                .child(div().text_size(px(14.)).text_color(rgb(theme.dim)).child("Or press ⌘V anywhere.")),
        )
    }
}
