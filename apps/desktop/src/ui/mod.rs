//! The window. It shows the library and passes what you do on to the deck.

mod header;
mod input;
mod panel;
#[cfg(feature = "script")]
mod script;
mod settings;
mod theme;
mod tile;

use std::{
    borrow::Cow,
    cell::Cell,
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, FontWeight, IntoElement, KeyBinding, KeyDownEvent, Menu,
    MenuItem, MouseButton, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, SharedString,
    TitlebarOptions, Window, WindowAppearance, WindowBounds, WindowOptions, actions, canvas, div, point,
    prelude::*, px, rgb, size,
};
use multiplay_core::{Edge, Trim, format_time, link::parse_link, parse_time};

use self::{
    input::{InputEvent, TextInput},
    theme::{DARK, LIGHT, Theme},
};
use crate::{
    deck::Deck,
    library::{Library, NewVideo, ThemeChoice},
    mixer,
    tools::{find_ffmpeg, find_yt_dlp},
    updater::newest,
};

actions!(multiplay, [Quit, NewMix]);

const ASPECT: f32 = 16. / 9.;
const PADDING: f32 = 16.;
const GAP: f32 = 16.;
const HEADER: f32 = 52.;
/// From this width on, the mixes move from the header to a sidebar.
const WIDE: f32 = 1200.;
/// Narrower, the name of the app wouldn't fit next to the window's buttons.
const MIN_SIDEBAR: f32 = 196.;
const MAX_SIDEBAR: f32 = 400.;
const STRIP: f32 = 46.;
const MASTER: f32 = 56.;
/// Between a video and its strip.
const SEAM: f32 = 2.;
/// Below this the strip gets too crowded, so the grid scrolls instead.
const MIN_TILE: f32 = 270.;

/// Something that can be dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Handle {
    Volume(i64),
    Master,
    Trim(i64, Edge),
    Sidebar,
}

/// A part of the window whose place has to be known later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Area {
    Volume(i64),
    Master,
    Trim,
    Tile(i64),
    Strip(i64),
    SettingsButton,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Panel {
    player_id: i64,
    trimming: bool,
}

/// A link field and what is going on with it.
struct LinkField {
    input: Entity<TextInput>,
    looking_up: Option<LookingUp>,
    problem: Option<SharedString>,
}

struct LookingUp {
    youtube_id: String,
    trim: Trim,
    /// Where the video goes once it is found. `None` stands for a new player.
    player_id: Option<i64>,
    mix_id: Option<i64>,
}

struct Multiplay {
    library: Library,
    deck: Deck,
    // Sound plays for as long as this exists.
    _speakers: Option<cpal::Stream>,
    notice: Option<SharedString>,
    updates: settings::Updates,
    settings_open: bool,
    system_is_light: bool,
    focus: FocusHandle,
    areas: HashMap<Area, Rc<Cell<Bounds<Pixels>>>>,
    dragging: Option<Handle>,
    panel: Option<Panel>,
    /// The open mix's name is being edited. The flag asks to confirm deleting it.
    renaming: Option<(i64, bool)>,
    add_field: LinkField,
    queue_field: LinkField,
    player_name: Entity<TextInput>,
    mix_name: Entity<TextInput>,
    trim_start: Entity<TextInput>,
    trim_end: Entity<TextInput>,
    saved_at: Instant,
    #[cfg(feature = "script")]
    script: script::Script,
}

/// `Library/Application Support/multiplay` in your home folder.
fn data_folder() -> PathBuf {
    std::env::var_os("MULTIPLAY_DATA").map_or_else(
        || {
            let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
            home.join("Library/Application Support/multiplay")
        },
        PathBuf::from,
    )
}

pub fn run() {
    gpui_platform::application().with_assets(theme::Icons).run(|cx: &mut App| {
        if let Err(error) = cx.text_system().add_fonts(theme::FONTS.map(Cow::Borrowed).to_vec()) {
            eprintln!("font: {error}");
        }
        input::bind_keys(cx);
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None), KeyBinding::new("cmd-n", NewMix, None)]);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.set_menus(vec![
            Menu::new("multiplay").items([MenuItem::action("Quit multiplay", Quit)]),
            Menu::new("File").items([MenuItem::action("New Mix", NewMix)]),
            Menu::new("Edit").items([
                MenuItem::action("Cut", input::Cut),
                MenuItem::action("Copy", input::Copy),
                MenuItem::action("Paste", input::Paste),
                MenuItem::action("Select All", input::SelectAll),
            ]),
        ]);
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, window_size(), cx))),
            window_min_size: Some(size(px(620.), px(480.))),
            // Our own header takes the place of the title bar. Only the buttons stay.
            titlebar: Some(TitlebarOptions {
                title: Some("multiplay".into()),
                appears_transparent: true,
                traffic_light_position: Some(point(px(PADDING + 1.), px(HEADER / 2. - 7.))),
            }),
            ..Default::default()
        };
        // Window managers leave this kind alone, so it keeps its size.
        #[cfg(feature = "script")]
        let options = WindowOptions { kind: gpui::WindowKind::PopUp, ..options };
        cx.open_window(options, |window, cx| cx.new(|cx| Multiplay::new(window, cx))).detach_and_log_err(cx);
        cx.activate(true);
    });
}

fn is_light(window: &Window) -> bool {
    matches!(window.appearance(), WindowAppearance::Light | WindowAppearance::VibrantLight)
}

fn window_size() -> gpui::Size<Pixels> {
    #[cfg(feature = "script")]
    if let Some((width, height)) = std::env::var("MULTIPLAY_SIZE").ok().and_then(|size| {
        let (width, height) = size.split_once('x')?;
        Some((width.parse().ok()?, height.parse().ok()?))
    }) {
        return size(px(width), px(height));
    }
    size(px(1080.), px(800.))
}

impl Multiplay {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut notice = None;
        let silent = std::env::args().any(|arg| arg == "--silent");
        let speakers = if silent {
            None
        } else {
            mixer::play_on_speakers().map_err(|error| eprintln!("sound: {error}")).ok()
        };
        let (speakers, mixer) = match speakers {
            Some((stream, mixer)) => (Some(stream), mixer),
            None => {
                if !silent {
                    notice = Some("No sound output was found, so multiplay stays silent.".into());
                }
                (None, mixer::play_silently())
            }
        };
        let ffmpeg = find_ffmpeg().unwrap_or_else(|problem| {
            notice = Some(problem.into());
            PathBuf::new()
        });
        let yt_dlp = newest(&settings::updates_folder(), find_yt_dlp());

        let library = Library::open(&data_folder().join("library.json"));
        let mut deck = Deck::new(ffmpeg, yt_dlp.as_ref().map(|installed| installed.program.clone()), mixer);
        deck.open_mix(&library);

        let mut field = |placeholder: &'static str| cx.new(|cx| TextInput::new(placeholder, window, cx));
        let (add, queue) = (field("Paste a YouTube link"), field("Queue another link"));
        let (player_name, mix_name) = (field("Name"), field("Name"));
        let (trim_start, trim_end) = (field("0:00"), field("0:00"));
        for input in [&trim_start, &trim_end] {
            input.update(cx, |input, _| input.center());
        }
        cx.subscribe_in(&add, window, |this, _, event, window, cx| {
            this.on_link_event(false, *event, window, cx)
        })
        .detach();
        cx.subscribe_in(&queue, window, |this, _, event, window, cx| {
            this.on_link_event(true, *event, window, cx)
        })
        .detach();
        for input in [&player_name, &mix_name, &trim_start, &trim_end] {
            cx.subscribe_in(input, window, |this, _, event, window, cx| match event {
                InputEvent::Submit => this.leave_fields(window, cx),
                InputEvent::Cancel => {
                    this.renaming = None;
                    this.panel = None;
                    window.focus(&this.focus, cx);
                    cx.notify();
                }
                InputEvent::Blur => this.save_fields(cx),
            })
            .detach();
        }

        // Playback has to go on while the window is hidden and nothing is drawn.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(40)).await;
                let alive = this.update(cx, |this, cx| {
                    if this.advance(cx) {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        #[cfg(feature = "script")]
        Self::start_script(window, cx);
        cx.observe_window_appearance(window, |this, window, cx| {
            this.system_is_light = is_light(window);
            cx.notify();
        })
        .detach();
        cx.on_app_quit(|this, _| {
            this.save();
            async {}
        })
        .detach();

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            library,
            deck,
            _speakers: speakers,
            notice,
            updates: settings::Updates::new(yt_dlp),
            settings_open: false,
            system_is_light: is_light(window),
            focus,
            areas: HashMap::new(),
            dragging: None,
            panel: None,
            renaming: None,
            add_field: LinkField { input: add, looking_up: None, problem: None },
            queue_field: LinkField { input: queue, looking_up: None, problem: None },
            player_name,
            mix_name,
            trim_start,
            trim_end,
            saved_at: Instant::now(),
            #[cfg(feature = "script")]
            script: script::Script::from_env(),
        }
    }

    fn theme(&self) -> Theme {
        let is_light = match self.library.settings.theme {
            ThemeChoice::System => self.system_is_light,
            ThemeChoice::Dark => false,
            ThemeChoice::Light => true,
        };
        if is_light { LIGHT } else { DARK }
    }

    fn save(&mut self) {
        if let Err(error) = self.library.save() {
            eprintln!("library: {error}");
            self.notice = Some("Your mixes couldn’t be saved. Is the disk full?".into());
        }
    }

    /// Moves everything along. Returns whether there is something new to see.
    fn advance(&mut self, cx: &mut Context<Self>) -> bool {
        let busy = self.deck.is_busy();
        self.deck.trimming = self.panel.filter(|panel| panel.trimming).map(|panel| panel.player_id);
        self.deck.tick(&mut self.library);
        self.take_answers(cx);
        let updated = self.follow_updates();
        // The player can be gone after its last video was removed.
        self.panel.take_if(|panel| self.library.player(panel.player_id).is_none());
        if self.saved_at.elapsed() > Duration::from_secs(1) && self.dragging.is_none() {
            self.saved_at = Instant::now();
            self.save();
        }
        busy || updated || self.deck.is_busy()
    }

    // Links

    fn link_field(&mut self, queue: bool) -> &mut LinkField {
        if queue { &mut self.queue_field } else { &mut self.add_field }
    }

    fn on_link_event(&mut self, queue: bool, event: InputEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            InputEvent::Submit => {
                let link = self.link_field(queue).input.read(cx).text().to_owned();
                self.add_link(queue, &link, cx);
            }
            InputEvent::Cancel if queue => self.close_panel(window, cx),
            InputEvent::Cancel => window.focus(&self.focus, cx),
            InputEvent::Blur => {}
        }
    }

    fn add_link(&mut self, queue: bool, link: &str, cx: &mut Context<Self>) {
        let player_id = self.panel.filter(|_| queue).map(|panel| panel.player_id);
        let mix_id = self.library.active().map(|mix| mix.id);
        if link.trim().is_empty() || self.link_field(queue).looking_up.is_some() {
            return;
        }
        let field = self.link_field(queue);
        match parse_link(link) {
            Some(link) => {
                field.problem = None;
                field.looking_up = Some(LookingUp {
                    youtube_id: link.youtube_id.clone(),
                    trim: link.trim,
                    player_id,
                    mix_id,
                });
                self.deck.look_up(&link.youtube_id);
            }
            None => field.problem = Some("That doesn’t look like a YouTube video link.".into()),
        }
        cx.notify();
    }

    fn take_answers(&mut self, cx: &mut Context<Self>) {
        for queue in [false, true] {
            let Some(id) = self.link_field(queue).looking_up.as_ref().map(|lookup| lookup.youtube_id.clone())
            else {
                continue;
            };
            let Some(answer) = self.deck.take_answer(&id) else { continue };
            let field = self.link_field(queue);
            let Some(lookup) = field.looking_up.take() else { continue };
            match answer {
                Ok(source) => {
                    let input = field.input.clone();
                    input.update(cx, |input, cx| input.set_text("", cx));
                    let video = NewVideo {
                        youtube_id: id,
                        title: source.title,
                        trim: lookup.trim,
                        duration_secs: source.duration,
                    };
                    self.add_video(lookup.player_id, lookup.mix_id, video);
                }
                Err(problem) => field.problem = Some(problem.into()),
            }
            cx.notify();
        }
    }

    fn add_video(&mut self, player_id: Option<i64>, mix_id: Option<i64>, video: NewVideo) {
        if let Some(player_id) = player_id {
            self.library.add_video(player_id, video);
            self.deck.queue_changed(player_id);
            return;
        }
        let player_id = self.library.add_player(mix_id, video);
        // Another mix may have been opened in the meantime.
        let on_screen =
            self.library.active().is_some_and(|mix| mix.players.iter().any(|player| player.id == player_id));
        if let Some(player) = self.library.player(player_id)
            && on_screen
        {
            self.deck.add_channel(player, true);
        }
    }

    /// ⌘V without a focused field.
    fn paste_link(&mut self, _: &input::Paste, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.add_link(false, &text, cx);
        }
    }

    // Mixes

    fn open_mix(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_fields(window, cx);
        self.library.open_mix(id);
        self.panel = None;
        self.renaming = None;
        self.add_field.problem = None;
        self.areas.clear();
        self.deck.open_mix(&self.library);
        cx.notify();
    }

    fn new_mix(&mut self, _: &NewMix, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.library.create_mix();
        self.open_mix(id, window, cx);
    }

    fn start_renaming(&mut self, id: i64, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.library.mixes().iter().find(|mix| mix.id == id).map(|mix| mix.name.clone());
        self.renaming = Some((id, false));
        self.mix_name.update(cx, |input, cx| {
            input.set_text(name.unwrap_or_default(), cx);
            input.focus_and_select(window, cx);
        });
        cx.notify();
    }

    /// Asks first, then deletes.
    fn delete_mix(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.renaming {
            Some((id, true)) => {
                self.renaming = None;
                self.library.delete_mix(id);
                let next = self.library.active().map_or(0, |mix| mix.id);
                self.open_mix(next, window, cx);
            }
            Some((id, false)) => self.renaming = Some((id, true)),
            None => {}
        }
        cx.notify();
    }

    // The panel below a player

    fn toggle_panel(&mut self, player_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        if self.panel.is_some_and(|panel| panel.player_id == player_id) {
            self.close_panel(window, cx);
        } else {
            self.show_queue(player_id, window, cx);
        }
    }

    fn show_queue(&mut self, player_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_fields(window, cx);
        self.panel = Some(Panel { player_id, trimming: false });
        self.queue_field.problem = None;
        let name = self.library.player(player_id).map(|player| player.name.clone()).unwrap_or_default();
        self.player_name.update(cx, |input, cx| input.set_text(name, cx));
        cx.notify();
    }

    fn show_trim(&mut self, player_id: i64, video_id: i64, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_fields(window, cx);
        if self.deck.channel(player_id).is_some_and(|channel| channel.video_id() != video_id) {
            self.deck.select(&self.library, player_id, video_id);
        }
        self.panel = Some(Panel { player_id, trimming: true });
        if let Some(video) = self.deck.current(&self.library, player_id) {
            self.update_trim_fields(video.trim, video.duration_secs.unwrap_or(0), window, cx);
        }
        cx.notify();
    }

    fn close_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_fields(window, cx);
        self.panel = None;
        cx.notify();
    }

    /// Saves what was typed and gives the keyboard back to the window.
    fn leave_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_fields(cx);
        window.focus(&self.focus, cx);
    }

    /// Takes over whatever is in the fields on screen. Doing it twice is harmless.
    fn save_fields(&mut self, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.renaming.take() {
            self.library.rename_mix(id, self.mix_name.read(cx).text());
        }
        match self.panel {
            Some(Panel { player_id, trimming: false }) => {
                self.library.rename_player(player_id, self.player_name.read(cx).text());
            }
            Some(Panel { player_id, trimming: true }) => {
                for (input, edge) in
                    [(self.trim_start.clone(), Edge::Start), (self.trim_end.clone(), Edge::End)]
                {
                    self.type_edge(player_id, edge, input.read(cx).text());
                }
            }
            None => {}
        }
        cx.notify();
    }

    fn type_edge(&mut self, player_id: i64, edge: Edge, text: &str) {
        let Some(video) = self.deck.current(&self.library, player_id) else { return };
        let Some(duration) = video.duration_secs else { return };
        let now = match edge {
            Edge::Start => video.trim.start,
            Edge::End => video.trim.end.unwrap_or(duration).min(duration),
        };
        if let Some(secs) = parse_time(text)
            && secs != now
        {
            self.deck.move_edge(&mut self.library, player_id, edge, secs, true);
        }
    }

    /// Shows the current edges in the fields, except in one that is being typed in.
    fn update_trim_fields(&mut self, trim: Trim, duration: u32, window: &Window, cx: &mut Context<Self>) {
        let end = trim.end.unwrap_or(duration).min(duration);
        for (input, secs) in [(&self.trim_start, trim.start), (&self.trim_end, end)] {
            input.update(cx, |input, cx| {
                if !input.is_focused(window) {
                    input.set_text(format_time(secs), cx);
                }
            });
        }
    }

    // Dragging

    /// Remembers where something is drawn. Put the returned element inside it.
    fn track(&mut self, area: Area) -> impl IntoElement + use<> {
        let bounds = self.areas.entry(area).or_default().clone();
        canvas(move |area, _, _| bounds.set(area), |_, (), _, _| {}).absolute().size_full()
    }

    fn area(&self, area: Area) -> Bounds<Pixels> {
        self.areas.get(&area).map(|bounds| bounds.get()).unwrap_or_default()
    }

    fn grab(&mut self, handle: Handle, pointer: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        // Whatever was being typed is done.
        self.leave_fields(window, cx);
        self.dragging = Some(handle);
        self.drag(pointer, cx);
    }

    fn drag(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        let share = |area: Bounds<Pixels>, inset: f32| {
            let width = f32::from(area.size.width) - 2. * inset;
            ((f32::from(pointer.x - area.origin.x) - inset) / width.max(1.)).clamp(0., 1.)
        };
        match self.dragging {
            Some(Handle::Master) => {
                self.library.settings.master = (share(self.area(Area::Master), 0.) * 100.).round() as u8;
            }
            Some(Handle::Volume(id)) => {
                let volume = (share(self.area(Area::Volume(id)), 0.) * 100.).round() as u8;
                self.deck.set_volume(&mut self.library, id, volume);
            }
            Some(Handle::Trim(id, edge)) => {
                let share = share(self.area(Area::Trim), panel::TRIM_INSET);
                self.move_edge(id, edge, share, false);
            }
            Some(Handle::Sidebar) => {
                self.library.settings.sidebar =
                    f32::from(pointer.x).clamp(MIN_SIDEBAR, MAX_SIDEBAR).round() as u16;
            }
            None => return,
        }
        cx.notify();
    }

    fn move_edge(&mut self, player_id: i64, edge: Edge, share: f32, done: bool) {
        let Some(video) = self.deck.current(&self.library, player_id) else { return };
        let secs = (share * video.duration_secs.unwrap_or(0) as f32).round() as u32;
        self.deck.move_edge(&mut self.library, player_id, edge, secs, done);
    }

    fn let_go(&mut self, pointer: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(Handle::Trim(id, edge)) = self.dragging {
            let area = self.area(Area::Trim);
            let width = f32::from(area.size.width) - 2. * panel::TRIM_INSET;
            let share =
                ((f32::from(pointer.x - area.origin.x) - panel::TRIM_INSET) / width.max(1.)).clamp(0., 1.);
            self.move_edge(id, edge, share, true);
        }
        self.dragging = None;
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Fields get their own keys.
        if !self.focus.is_focused(window) || event.keystroke.modifiers.modified() {
            return;
        }
        match event.keystroke.key.as_str() {
            "space" => self.deck.toggle_all(),
            "escape" => {
                self.settings_open = false;
                self.close_panel(window, cx);
            }
            _ => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn is_wide(&self, window: &Window) -> bool {
        f32::from(window.viewport_size().width) >= WIDE
    }

    fn sidebar_width(&self) -> f32 {
        f32::from(self.library.settings.sidebar).clamp(MIN_SIDEBAR, MAX_SIDEBAR)
    }

    /// Where the space for the videos begins: from the left and from the top.
    fn edges(&self, window: &Window) -> (f32, f32) {
        if self.is_wide(window) { (self.sidebar_width(), PADDING) } else { (0., HEADER) }
    }

    fn grid(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ids: Vec<i64> = self
            .library
            .active()
            .map(|mix| mix.players.iter().map(|player| player.id).collect())
            .unwrap_or_default();
        let window_size = window.viewport_size();
        let (left, top) = self.edges(window);
        let (columns, width) = fit(
            ids.len() + 1,
            f32::from(window_size.width) - left - 2. * PADDING,
            f32::from(window_size.height) - top - MASTER - 2. * PADDING,
        );
        let mut cells: Vec<gpui::AnyElement> =
            ids.iter().map(|&id| self.tile(id, width, window, cx).into_any_element()).collect();
        cells.push(self.add_tile(width, cx).into_any_element());

        let mut rows = Vec::new();
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            rows.push(div().flex().flex_none().gap(px(GAP)).children(cells.by_ref().take(columns)));
        }
        div()
            .id("grid")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .child(div().flex().flex_none().flex_col().gap(px(GAP)).children(rows))
    }

    fn notice(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let theme = self.theme();
        let text = self.notice.clone()?;
        Some(
            div()
                .absolute()
                .bottom(px(MASTER + 2. * PADDING))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .py_1()
                        .pl_4()
                        .pr_1()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(rgb(theme.line))
                        .bg(rgb(theme.panel))
                        .shadow_lg()
                        .child(text)
                        .child(theme::icon_button("dismiss", "close", theme).on_click(cx.listener(
                            |this, _, _, cx| {
                                this.notice = None;
                                cx.notify();
                            },
                        ))),
                ),
        )
    }
}

impl Render for Multiplay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.advance(cx);
        if self.deck.is_busy() {
            window.request_animation_frame();
        }

        let theme = self.theme();
        let fields = [
            &self.add_field.input,
            &self.queue_field.input,
            &self.player_name,
            &self.mix_name,
            &self.trim_start,
            &self.trim_end,
        ];
        for input in fields {
            input.update(cx, |input, _| input.set_colors(rgb(theme.dim).into(), rgb(theme.hem).into()));
        }

        let is_empty = self.library.active().is_none_or(|mix| mix.players.is_empty());
        let content = if is_empty {
            self.welcome(cx).into_any_element()
        } else {
            self.grid(window, cx).into_any_element()
        };
        let master = (!is_empty).then(|| self.master(cx).into_any_element());
        let panel = self.panel(window, cx).map(IntoElement::into_any_element);

        let videos = div().flex().flex_1().flex_col().min_w_0().min_h_0();
        let body = if self.is_wide(window) {
            // The gap above the videos moves the window too.
            let gap = header::window_handle("gap").flex_none().h(px(PADDING));
            let sidebar = self.sidebar(window, cx).into_any_element();
            let edge = self.sidebar_edge(cx).into_any_element();
            let videos = videos.child(gap).child(content).children(master);
            div().flex().size_full().child(sidebar).child(videos).child(edge)
        } else {
            let header = self.header(window, cx).into_any_element();
            div().flex().flex_col().size_full().child(header).child(videos.child(content).children(master))
        };
        let settings = self.settings(window, cx).map(IntoElement::into_any_element);

        div()
            .size_full()
            .relative()
            .bg(rgb(theme.stage))
            .text_color(rgb(theme.ink))
            .font_family("Familjen Grotesk")
            .font_weight(FontWeight::MEDIUM)
            .text_size(px(15.))
            .key_context("Multiplay")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::paste_link))
            .on_action(cx.listener(Self::new_mix))
            .on_key_down(cx.listener(Self::on_key))
            .child(body)
            .children(panel)
            .children(settings)
            .children(self.notice(cx))
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| this.drag(event.position, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| this.let_go(event.position, cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| this.let_go(event.position, cx)),
            )
    }
}

/// The number of columns that makes `count` tiles largest, and how wide they are then.
fn fit(count: usize, width: f32, height: f32) -> (usize, f32) {
    let most = ((width + GAP) / (MIN_TILE + GAP)).floor().max(1.) as usize;
    (1..=count.clamp(1, most))
        .map(|columns| {
            let rows = count.div_ceil(columns) as f32;
            let across = (width - (columns - 1) as f32 * GAP) / columns as f32;
            let down = ((height - (rows - 1.) * GAP) / rows - STRIP - SEAM) * ASPECT;
            (columns, across.min(down.max(MIN_TILE)))
        })
        // Of equally good ones, the fewest columns, which fills the rows better,
        // unless they are so small that it has to scroll anyway.
        .reduce(|best, next| {
            let better = next.1 > best.1 + 0.5 || (best.1 <= MIN_TILE && next.1 >= best.1);
            if better { next } else { best }
        })
        .unwrap_or((1, width))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_fill_the_window_without_leaving_it() {
        let cases = [
            (1, 968., 660., 1),
            (4, 968., 660., 2),
            (4, 2400., 500., 4),
            (3, 500., 1500., 1),
            (4, 838., 394., 2),
        ];
        for (count, width, height, columns) in cases {
            let (found, tile) = fit(count, width, height);
            assert_eq!(found, columns, "{count} in {width}x{height}");
            assert!(tile * found as f32 + GAP * (found - 1) as f32 <= width + 0.1);
        }
    }

    #[test]
    fn many_tiles_stay_usable() {
        let (columns, tile) = fit(20, 1048., 600.);
        assert_eq!(columns, 3);
        assert!((MIN_TILE..340.).contains(&tile), "{tile}");
    }
}
