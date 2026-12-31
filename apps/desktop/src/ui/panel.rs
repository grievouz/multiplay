//! The panel of a player: its queue, or where the current video starts and ends.

use gpui::{Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, Window, div, prelude::*, px, rgb};
use multiplay_core::{Edge, Player, Trim, Video, format_time};

use super::{
    Area, Handle, Multiplay,
    theme::{Theme, curtain, hem, icon_button, rounded, text_button},
};

/// The ends of the trim bar, where a closed-up curtain still can be grabbed.
pub const TRIM_INSET: f32 = 14.;
const TRIM_FOLDS: usize = 5;
const ROW: f32 = 48.;

impl Multiplay {
    pub(super) fn panel(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        const GAP: f32 = 6.;
        let panel = self.panel?;
        let theme = self.theme();
        let player = self.library.player(panel.player_id)?.clone();
        let strip = self.area(Area::Strip(player.id));

        let (height, content) = if panel.trimming {
            (262., self.trim_view(&player, window, cx).into_any_element())
        } else {
            (190. + ROW * player.videos.len() as f32, self.queue_view(&player, theme, cx).into_any_element())
        };
        // Opens to the side with more room, and scrolls if that isn't enough.
        let window_height = window.viewport_size().height;
        let below = f32::from(window_height - strip.bottom()) - GAP - 8.;
        let above = f32::from(strip.top()) - self.edges(window).1 - GAP;
        let opens_down = below >= height || below >= above;
        let room = if opens_down { below } else { above };

        Some(
            div()
                .absolute()
                .left(strip.left())
                .w(strip.size.width)
                .map(|panel| {
                    if opens_down {
                        panel.top(strip.bottom() + px(GAP))
                    } else {
                        panel.bottom(window_height - strip.top() + px(GAP))
                    }
                })
                .max_h(px(room))
                .flex()
                .flex_col()
                .p(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(theme.line))
                .bg(rgb(theme.panel))
                .shadow_xl()
                .occlude()
                .child(content)
                .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // The player's own controls stay usable while its panel is open.
                    if !this.area(Area::Tile(player.id)).contains(&event.position) {
                        this.close_panel(window, cx);
                    }
                })),
        )
    }

    fn queue_view(&self, player: &Player, theme: Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = player.id;
        let current = self.deck.channel(id).map(|channel| channel.video_id());
        let rows: Vec<_> = player
            .videos
            .iter()
            .map(|video| queue_row(id, video, Some(video.id) == current, theme, cx).into_any_element())
            .collect();
        let choice = |name: &'static str, shuffle: bool, cx: &mut Context<Self>| {
            let chosen = player.shuffle == shuffle;
            text_button(name, name, if chosen { theme.ink } else { theme.dim }, theme)
                .rounded(px(8.))
                .when(chosen, |button| button.bg(rgb(theme.raise)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.library.set_shuffle(id, shuffle);
                    this.deck.queue_changed(id);
                    cx.notify();
                }))
        };

        div()
            .flex()
            .flex_col()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .h(px(36.))
                    .px(px(8.))
                    .rounded(px(6.))
                    .text_size(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .hover(move |style| style.bg(rgb(theme.raise)))
                    .child(self.player_name.clone()),
            )
            .child(div().id("queue").my_1().flex_initial().min_h_0().overflow_y_scroll().children(rows))
            .child(self.link_form(true, theme.raise, cx))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .mt_1()
                    .text_size(px(14.))
                    .child(choice("In order", false, cx))
                    .child(choice("Shuffle", true, cx))
                    .child(div().flex_1())
                    .child(text_button("remove-player", "Remove player", theme.dim, theme).on_click(
                        cx.listener(move |this, _, window, cx| {
                            this.close_panel(window, cx);
                            this.library.delete_player(id);
                            this.deck.remove_channel(id);
                        }),
                    )),
            )
    }

    fn trim_view(
        &mut self,
        player: &Player,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = self.theme();
        let id = player.id;
        let video = self.deck.current(&self.library, id);
        let title = video.as_ref().map(|video| video.title.clone()).unwrap_or_default();
        let editor = match video.as_ref().and_then(|video| Some((video.trim, video.duration_secs?))) {
            Some((trim, duration)) => {
                self.update_trim_fields(trim, duration, window, cx);
                self.trim_editor(id, trim, duration, cx).into_any_element()
            }
            None => {
                let loading = self.deck.channel(id).is_some_and(|channel| channel.is_loading());
                let text = if loading {
                    "Finding the video…"
                } else {
                    "This is a live stream, so there’s no start or end to set."
                };
                div().px_2().py_4().text_color(rgb(theme.dim)).child(text).into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        icon_button("back", "back", theme).on_click(
                            cx.listener(move |this, _, window, cx| this.show_queue(id, window, cx)),
                        ),
                    )
                    .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(title)),
            )
            .child(editor)
    }

    /// Curtains close over the parts of the video that won't play.
    fn trim_editor(
        &mut self,
        id: i64,
        trim: Trim,
        duration: u32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        const HEIGHT: f32 = 52.;
        let theme = self.theme();
        let position = self.deck.channel(id).map_or(0.0, |channel| channel.position());
        let area = self.area(Area::Trim);
        let track = (f32::from(area.size.width) - 2. * TRIM_INSET).max(0.);
        let place = |secs: f64| (secs / f64::from(duration)).clamp(0., 1.) as f32 * track;
        let start = place(trim.start.into());
        let end = place(trim.end.unwrap_or(duration).into());

        let bar = div()
            .relative()
            .h(px(HEIGHT))
            .mt_2()
            .mb(px(10.))
            .rounded(px(8.))
            .overflow_hidden()
            .bg(rgb(theme.lift))
            .cursor_ew_resize()
            .child(self.track(Area::Trim))
            .child(curtain(TRIM_FOLDS, true, theme).left_0().w(px(TRIM_INSET + start)).child(hem(4., theme)))
            .child(
                // Mirrored, so its bright edge is on the left.
                div()
                    .absolute()
                    .top_0()
                    .right_0()
                    .h_full()
                    .w(px(TRIM_INSET + track - end))
                    .flex()
                    .child(hem(4., theme))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .h_full()
                            .child(curtain(TRIM_FOLDS, true, theme).left_0().right_0()),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .top_0()
                    .h_full()
                    .w(px(2.))
                    .left(px(TRIM_INSET + place(position)))
                    .bg(rgb(theme.ink)),
            )
            .child(
                div().absolute().size_full().flex().items_center().justify_center().child(
                    div()
                        .px_2()
                        .py(px(2.))
                        .rounded(px(4.))
                        .bg(rgb(theme.lift))
                        .child(format_time(position as u32)),
                ),
            )
            .child(rounded(8., theme.panel))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    // Grabs the edge that is closer.
                    let x = f32::from(event.position.x - this.area(Area::Trim).origin.x) - TRIM_INSET;
                    let is_start = (x - start).abs() < (x - end).abs() || (start == end && x < start);
                    let edge = if is_start { Edge::Start } else { Edge::End };
                    this.grab(Handle::Trim(id, edge), event.position, window, cx);
                }),
            );

        let field = |label: &'static str, input| {
            div()
                .flex()
                .flex_1()
                .items_center()
                .h(px(40.))
                .pl_3()
                .pr_3()
                .gap_2()
                .rounded(px(8.))
                .bg(rgb(theme.raise))
                .child(div().text_size(px(14.)).text_color(rgb(theme.dim)).child(label))
                .child(input)
        };
        let mark = |label: &'static str, edge: Edge, cx: &mut Context<Self>| {
            text_button(label, label, theme.ink, theme)
                .flex_1()
                .justify_center()
                .rounded(px(8.))
                .bg(rgb(theme.lift))
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .hover(move |style| style.text_color(rgb(theme.hem)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.deck.mark_edge(&mut this.library, id, edge);
                    cx.notify();
                }))
        };
        div()
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .child(field("Start", self.trim_start.clone()))
                    .child(field("End", self.trim_end.clone())),
            )
            .child(
                div().flex().mt(px(10.)).gap(px(10.)).child(mark("Start here", Edge::Start, cx)).child(mark(
                    "End here",
                    Edge::End,
                    cx,
                )),
            )
            .child(
                div().flex().mt_1().text_size(px(14.)).child(
                    text_button("full-video", "Use full video", theme.dim, theme)
                        .when(trim.is_full(), |button| button.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.deck.set_trim(&mut this.library, id, Trim::default());
                            cx.notify();
                        })),
                ),
            )
    }
}

fn queue_row(
    player_id: i64,
    video: &Video,
    is_current: bool,
    theme: Theme,
    cx: &mut Context<Multiplay>,
) -> impl IntoElement + use<> {
    let id = video.id;
    let key = id as u64;
    div()
        .flex()
        .items_center()
        .h(px(ROW))
        .rounded(px(6.))
        .hover(move |style| style.bg(rgb(theme.raise)))
        .child(
            div()
                .id(("video", key))
                .flex_1()
                .min_w_0()
                .h_full()
                .px_2()
                .flex()
                .flex_col()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.deck.select(&this.library, player_id, id);
                    cx.notify();
                }))
                .child(
                    div()
                        .truncate()
                        .text_color(rgb(if is_current { theme.ink } else { theme.dim }))
                        .when(is_current, |title| title.font_weight(FontWeight::SEMIBOLD))
                        .child(video.title.clone()),
                )
                .child(div().truncate().text_size(px(13.)).text_color(rgb(theme.dim)).child(summary(video))),
        )
        .when(is_current, |row| {
            row.child(div().px_1().text_size(px(13.)).text_color(rgb(theme.hem)).child("now"))
        })
        .child(
            icon_button(("trim", key), "scissors", theme)
                .on_click(cx.listener(move |this, _, window, cx| this.show_trim(player_id, id, window, cx))),
        )
        .child(icon_button(("remove", key), "close", theme).on_click(cx.listener(move |this, _, _, cx| {
            this.deck.delete_video(&mut this.library, player_id, id);
            cx.notify();
        })))
}

fn summary(video: &Video) -> String {
    let start = format_time(video.trim.start);
    let length = match (video.trim.end.or(video.duration_secs), video.duration_secs) {
        (None, _) if video.trim.is_full() => return format!("Live, volume {}", video.volume),
        (_, Some(duration)) if video.trim.is_full() => format_time(duration),
        (Some(end), _) => format!("{start} to {}", format_time(end)),
        (None, None) => format!("From {start}"),
        _ => String::new(),
    };
    format!("{length}, volume {}", video.volume)
}
