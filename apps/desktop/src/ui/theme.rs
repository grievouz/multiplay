//! The look of the web app: a dark theatre with a velvet curtain, and the same
//! room by day.

use std::borrow::Cow;

use gpui::{
    AssetSource, Div, ElementId, FontWeight, IntoElement, MouseButton, Result, SharedString, Stateful, div,
    linear_color_stop, linear_gradient, prelude::*, px, relative, rgb, svg,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub stage: u32,
    pub raise: u32,
    pub lift: u32,
    pub panel: u32,
    pub line: u32,
    pub ink: u32,
    pub dim: u32,
    pub velvet: u32,
    pub fold: u32,
    pub hem: u32,
    pub paused_velvet: u32,
    pub paused_fold: u32,
}

pub const DARK: Theme = Theme {
    stage: 0x190e12,
    raise: 0x2b191f,
    lift: 0x3a232a,
    panel: 0x24151a,
    line: 0x472c34,
    ink: 0xfbeaea,
    dim: 0xc4a2a7,
    velvet: 0x93233b,
    fold: 0x751a2e,
    hem: 0xff8d98,
    paused_velvet: 0x5c3a42,
    paused_fold: 0x4b2f36,
};

pub const LIGHT: Theme = Theme {
    stage: 0xf5e9e9,
    raise: 0xe9d6d7,
    lift: 0xdfc6c8,
    panel: 0xfcf5f5,
    line: 0xd7bbbe,
    ink: 0x34101a,
    dim: 0x744851,
    velvet: 0xee9ea9,
    fold: 0xe48896,
    hem: 0xa5203c,
    paused_velvet: 0xc9adb1,
    paused_fold: 0xbb9da2,
};

pub const RADIUS: f32 = 10.;
const FOLDS: usize = 12;

/// One file per weight, because GPUI can't pick a weight from a variable font.
pub const FONTS: [&[u8]; 3] = [
    include_bytes!("../../fonts/FamiljenGrotesk-Medium.ttf"),
    include_bytes!("../../fonts/FamiljenGrotesk-SemiBold.ttf"),
    include_bytes!("../../fonts/FamiljenGrotesk-Bold.ttf"),
];

/// Line icons on a 24-pixel grid, the same as on the web.
pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, name: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let (solid, shape) = match name {
            "play" => (true, "M7 4.5v15l12-7.5z"),
            "pause" => (true, "M7 5h3v14H7zM14 5h3v14h-3z"),
            "restart" => (false, "M4 5v5h5M4.6 10A8 8 0 1 1 4 14"),
            "queue" => (false, "M4 7h16M4 12h16M4 17h10"),
            "plus" => (false, "M12 5v14M5 12h14"),
            "close" => (false, "M6.5 6.5l11 11M17.5 6.5l-11 11"),
            "back" => (false, "M14.5 5.5L8 12l6.5 6.5"),
            "scissors" => (
                false,
                "M8.6 6.5a2.6 2.6 0 1 1-5.2 0 2.6 2.6 0 0 1 5.2 0zM8.6 17.5a2.6 2.6 0 1 1-5.2 0 2.6 2.6 0 0 1 5.2 0zM8.3 8L20 17M8.3 16L20 7",
            ),
            "settings" => (
                false,
                "M4 7h9.4M18.6 7H20M4 17h1.4M10.6 17H20M18.6 7a2.6 2.6 0 1 1-5.2 0 2.6 2.6 0 0 1 5.2 0zM10.6 17a2.6 2.6 0 1 1-5.2 0 2.6 2.6 0 0 1 5.2 0z",
            ),
            _ => return Ok(None),
        };
        let (fill, width) = if solid { ("black", "1.5") } else { ("none", "2") };
        let icon = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="{fill}" stroke="black" stroke-width="{width}" stroke-linecap="round" stroke-linejoin="round"><path d="{shape}"/></svg>"#
        );
        Ok(Some(Cow::Owned(icon.into_bytes())))
    }

    fn list(&self, _: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn icon(name: &'static str, color: u32) -> impl IntoElement {
    svg().path(name).size(px(18.)).flex_none().text_color(rgb(color))
}

/// A curtain. The number of folds stays the same, so it bunches up as it opens.
pub fn curtain(folds: usize, moving: bool, theme: Theme) -> Div {
    let (velvet, fold) =
        if moving { (theme.velvet, theme.fold) } else { (theme.paused_velvet, theme.paused_fold) };
    let half = |from: u32, to: u32| {
        let gradient = linear_gradient(90., linear_color_stop(rgb(from), 0.), linear_color_stop(rgb(to), 1.));
        div().flex_1().h_full().bg(gradient)
    };
    div()
        .absolute()
        .top_0()
        .h_full()
        .flex()
        .children((0..folds).flat_map(move |_| [half(fold, velvet), half(velvet, fold)]))
}

/// The curtain that shows a volume.
pub fn volume_curtain(share: f32, moving: bool, theme: Theme) -> impl IntoElement {
    curtain(FOLDS, moving, theme).left_0().w(relative(share)).child(hem(3., theme))
}

/// The bright edge you pull a curtain by.
pub fn hem(width: f32, theme: Theme) -> impl IntoElement {
    div().flex_none().w(px(width)).h_full().bg(rgb(theme.hem))
}

/// Rounds the top corners of a video. GPUI can't clip to round corners, so this
/// lays a frame in the background's colour around it, whose inner corners are round.
pub fn rounded_top(theme: Theme) -> impl IntoElement {
    const FRAME: f32 = 8.;
    div()
        .absolute()
        .top(px(-FRAME))
        .left(px(-FRAME))
        .right(px(-FRAME))
        .bottom_0()
        .border_t(px(FRAME))
        .border_l(px(FRAME))
        .border_r(px(FRAME))
        .border_color(rgb(theme.stage))
        .rounded_t(px(RADIUS + FRAME))
}

/// The same for all four corners, on a background of this colour.
pub fn rounded(radius: f32, background: u32) -> impl IntoElement {
    const FRAME: f32 = 4.;
    div()
        .absolute()
        .top(px(-FRAME))
        .left(px(-FRAME))
        .right(px(-FRAME))
        .bottom(px(-FRAME))
        .border(px(FRAME))
        .border_color(rgb(background))
        .rounded(px(radius + FRAME))
}

/// A part of a strip that can be pressed.
pub fn strip_button(id: impl Into<ElementId>, width: f32, pressed: bool, theme: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .w(px(width))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .cursor_pointer()
        .bg(rgb(if pressed { theme.lift } else { theme.raise }))
        .hover(move |style| style.bg(rgb(theme.lift)))
}

/// A small icon button without a background of its own.
pub fn icon_button(id: impl Into<ElementId>, name: &'static str, theme: Theme) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .size(px(36.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(8.))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(theme.raise)))
        // Pressing it shouldn't move the window or take the focus from a field.
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(icon(name, theme.dim))
}

/// A button that is just its text.
pub fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    color: u32,
    theme: Theme,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(36.))
        .px(px(8.))
        .flex()
        .items_center()
        .cursor_pointer()
        .text_color(rgb(color))
        .hover(move |style| style.text_color(rgb(theme.ink)))
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .child(label.into())
}

pub fn heading(size: f32, text: &'static str) -> Div {
    div().text_size(px(size)).line_height(relative(1.15)).font_weight(FontWeight::SEMIBOLD).child(text)
}
