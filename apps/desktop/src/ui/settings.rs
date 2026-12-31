//! The settings: the theme, and how yt-dlp is kept current.

use std::{
    sync::mpsc::Receiver,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gpui::{Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, Window, div, prelude::*, px, rgb};

use super::{
    Area, HEADER, Multiplay, PADDING, data_folder,
    theme::{curtain, heading, hem, icon_button, text_button},
};
use crate::library::ThemeChoice;
use crate::updater::{Installed, Progress, clean_up, update};

const DAY: u64 = 24 * 60 * 60;
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

/// What is known about the installed yt-dlp and its update.
pub struct Updates {
    pub installed: Option<Installed>,
    running: Option<Receiver<Progress>>,
    latest: Option<Progress>,
    failed_at: Option<Instant>,
}

impl Updates {
    pub fn new(installed: Option<Installed>) -> Self {
        if let Some(installed) = installed.as_ref().filter(|installed| installed.version.is_some()) {
            clean_up(&updates_folder(), installed);
        }
        Self { installed, running: None, latest: None, failed_at: None }
    }
}

pub fn updates_folder() -> std::path::PathBuf {
    data_folder().join("yt-dlp")
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

impl Multiplay {
    pub(super) fn update_yt_dlp(&mut self) {
        if self.updates.running.is_none() {
            let version = self.updates.installed.as_ref().and_then(|installed| installed.version.clone());
            self.updates.running = Some(update(version, updates_folder()));
        }
    }

    /// Starts the daily check and takes in how a running update is going.
    /// Returns whether there is something new to see.
    pub(super) fn follow_updates(&mut self) -> bool {
        let is_due = now().saturating_sub(self.library.settings.yt_dlp_checked) > DAY;
        let failed_lately = self.updates.failed_at.is_some_and(|failed_at| failed_at.elapsed() < RETRY_AFTER);
        // Without any yt-dlp nothing works, so that doesn't wait for a day or a switch.
        let is_missing = self.updates.installed.is_none() && !failed_lately;
        let is_wanted = self.library.settings.update_yt_dlp && is_due && !failed_lately;
        if is_missing || is_wanted || self.deck.needs_yt_dlp() {
            self.update_yt_dlp();
        }

        let Some(progress) = self.updates.running.as_ref().and_then(|running| running.try_recv().ok()) else {
            return false;
        };
        match &progress {
            Progress::Checking | Progress::Downloading(_) => {}
            Progress::UpToDate | Progress::Updated(_) => {
                self.updates.running = None;
                self.updates.failed_at = None;
                self.library.settings.yt_dlp_checked = now();
                if let Progress::Updated(installed) = &progress {
                    self.deck.use_yt_dlp(installed.program.clone());
                    self.updates.installed = Some(installed.clone());
                }
            }
            Progress::Failed(_) => {
                self.updates.running = None;
                self.updates.failed_at = Some(Instant::now());
                self.deck.give_up_waiting();
            }
        }
        self.updates.latest = Some(progress);
        true
    }

    fn update_status(&self) -> String {
        let checked = || match self.library.settings.yt_dlp_checked {
            0 => "Not checked yet".to_owned(),
            at => format!("Up to date, checked {}", ago(now().saturating_sub(at))),
        };
        match &self.updates.latest {
            Some(Progress::Checking) => "Checking…".into(),
            Some(Progress::Downloading(version)) => format!("Getting {version}…"),
            Some(Progress::Failed(problem)) => (*problem).into(),
            Some(Progress::Updated(_) | Progress::UpToDate) | None => checked(),
        }
    }

    pub(super) fn settings_button(&mut self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let theme = self.theme();
        let is_open = self.settings_open;
        let area = self.track(Area::SettingsButton);
        icon_button("settings", "settings", theme)
            .relative()
            .child(area)
            .when(is_open, |button| button.bg(rgb(theme.raise)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_panel(window, cx);
                this.settings_open = !this.settings_open;
            }))
    }

    pub(super) fn settings(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !self.settings_open {
            return None;
        }
        let theme = self.theme();
        let button = self.area(Area::SettingsButton);
        let size = window.viewport_size();
        let is_on = self.library.settings.update_yt_dlp;
        let version = self.updates.installed.as_ref().and_then(|installed| installed.version.clone());
        let title = version.map_or_else(|| "yt-dlp".to_owned(), |version| format!("yt-dlp {version}"));
        let explanation = if is_on {
            "yt-dlp finds the videos on YouTube. multiplay looks for a new version once a day."
        } else {
            "yt-dlp finds the videos on YouTube. If they stop loading, press “Check now”."
        };

        let chosen = self.library.settings.theme;
        let choice = |label: &'static str, choice: ThemeChoice, cx: &mut Context<Self>| {
            let is_chosen = chosen == choice;
            text_button(label, label, if is_chosen { theme.ink } else { theme.dim }, theme)
                .px(px(10.))
                .h(px(32.))
                .rounded(px(7.))
                .when(is_chosen, |button| button.bg(rgb(theme.lift)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.library.settings.theme = choice;
                    cx.notify();
                }))
        };
        let themes = div()
            .flex()
            .items_center()
            .justify_between()
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Theme"))
            .child(
                div()
                    .flex()
                    .p(px(2.))
                    .rounded(px(9.))
                    .bg(rgb(theme.raise))
                    .child(choice("System", ThemeChoice::System, cx))
                    .child(choice("Dark", ThemeChoice::Dark, cx))
                    .child(choice("Light", ThemeChoice::Light, cx)),
            );

        let status = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(div().text_size(px(14.)).text_color(rgb(theme.dim)).child(self.update_status())),
            )
            .child(
                text_button("check-now", "Check now", theme.hem, theme)
                    .font_weight(FontWeight::SEMIBOLD)
                    .when(self.updates.running.is_some(), |button| button.opacity(0.5))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_yt_dlp();
                        cx.notify();
                    })),
            );
        let toggle = div()
            .id("update-by-itself")
            .flex()
            .items_center()
            .justify_between()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.library.settings.update_yt_dlp = !this.library.settings.update_yt_dlp;
                cx.notify();
            }))
            .child(div().font_weight(FontWeight::SEMIBOLD).child("Update by itself"))
            .child(
                // A little curtain: drawn is on, pushed aside is off.
                div()
                    .relative()
                    .w(px(44.))
                    .h(px(26.))
                    .overflow_hidden()
                    .bg(rgb(theme.lift))
                    .child(
                        curtain(4, is_on, theme)
                            .left_0()
                            .w(px(if is_on { 44. } else { 12. }))
                            .child(hem(4., theme)),
                    )
                    .child(super::theme::rounded(7., theme.panel)),
            );

        Some(
            div()
                .absolute()
                .w(px(340.))
                .map(|settings| {
                    // Below the button in the header, above it in the sidebar.
                    if button.top() < px(HEADER) {
                        settings.top(px(HEADER)).right(px(PADDING))
                    } else {
                        settings.bottom(size.height - button.top() + px(6.)).left(px(PADDING - 4.))
                    }
                })
                .flex()
                .flex_col()
                .gap_3()
                .p_4()
                .rounded(px(10.))
                .border_1()
                .border_color(rgb(theme.line))
                .bg(rgb(theme.panel))
                .shadow_xl()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(heading(17., "Settings"))
                .child(themes)
                .child(div().h(px(1.)).bg(rgb(theme.line)))
                .child(status)
                .child(toggle)
                .child(div().text_size(px(14.)).text_color(rgb(theme.dim)).child(explanation))
                .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    // The button closes it by itself.
                    if !this.area(Area::SettingsButton).contains(&event.position) {
                        this.settings_open = false;
                        cx.notify();
                    }
                })),
        )
    }
}

fn ago(secs: u64) -> String {
    match secs {
        0..120 => "just now".into(),
        120..7200 => format!("{} min ago", secs / 60),
        7200..172_800 => format!("{} hours ago", secs / 3600),
        _ => format!("{} days ago", secs / DAY),
    }
}
