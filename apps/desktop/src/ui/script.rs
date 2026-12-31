//! Plays back a list of actions, so the app can be tried without hands. Only
//! part of builds with the `script` feature. The file is named by
//! `MULTIPLAY_SCRIPT` and has one action per line:
//!
//! `wait 2.5`, `click 100 200`, `drag 100 200 300 200`, `type some text`,
//! `key cmd-a`, `clip text`, `shot file.png`, `quit`

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use gpui::{
    ClipboardItem, Context, Keystroke, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PlatformInput, Window, point, px,
};

use super::Multiplay;

pub struct Script {
    lines: VecDeque<String>,
    wait_until: Instant,
}

impl Script {
    pub fn from_env() -> Self {
        let file = std::env::var("MULTIPLAY_SCRIPT").ok().and_then(|file| std::fs::read_to_string(file).ok());
        let lines = file.unwrap_or_default().lines().map(str::to_owned).collect();
        Self { lines, wait_until: Instant::now() }
    }
}

impl Multiplay {
    /// Runs by the clock and draws by itself, because macOS doesn't draw
    /// windows while the screen is locked.
    pub(super) fn start_script(window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(40)).await;
                let step = this.update_in(cx, |this, window, cx| {
                    if !this.script.lines.is_empty() {
                        window.defer(cx, |window, cx| window.draw(cx).clear(cx));
                        this.run_script(window, cx);
                    }
                });
                if step.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn run_script(&mut self, window: &Window, cx: &mut Context<Self>) {
        if Instant::now() < self.script.wait_until {
            return;
        }
        let Some(line) = self.script.lines.pop_front() else { return };
        // GPUI wants keystrokes from constants. This only runs in tests.
        let line: &'static str = line.leak();
        // Give every action time to be drawn.
        self.script.wait_until = Instant::now() + Duration::from_millis(250);
        let (action, rest) = line.split_once(' ').unwrap_or((line, ""));
        let numbers: Vec<f32> = rest.split(' ').filter_map(|word| word.parse().ok()).collect();
        let at = |index: usize| point(px(numbers[index]), px(numbers[index + 1]));
        let down = |position| {
            let event =
                MouseDownEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() };
            PlatformInput::MouseDown(event)
        };
        let up = |position| {
            let event =
                MouseUpEvent { button: MouseButton::Left, position, click_count: 1, ..Default::default() };
            PlatformInput::MouseUp(event)
        };
        let moved = |position, pressed_button| {
            PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button, ..Default::default() })
        };
        let events = match action {
            "wait" => {
                self.script.wait_until = Instant::now() + Duration::from_secs_f32(numbers[0]);
                return;
            }
            "click" => vec![moved(at(0), None), down(at(0)), up(at(0))],
            "drag" => vec![moved(at(0), None), down(at(0)), moved(at(2), Some(MouseButton::Left)), up(at(2))],
            "clip" => {
                cx.write_to_clipboard(ClipboardItem::new_string(rest.to_owned()));
                return;
            }
            "shot" => {
                match window.render_to_image().and_then(|image| Ok(image.save(rest)?)) {
                    Ok(()) => println!("saved {rest}"),
                    Err(error) => println!("no picture: {error}"),
                }
                return;
            }
            "quit" => return cx.quit(),
            _ => Vec::new(),
        };
        let mut keys = Vec::new();
        if action == "key" {
            keys.extend(Keystroke::parse(rest).ok());
        } else if action == "type" {
            keys.extend(rest.chars().map(|c| Keystroke {
                key: c.to_string(),
                key_char: Some(c.to_string()),
                ..Default::default()
            }));
        }
        window.defer(cx, move |window, cx| {
            for event in events {
                window.dispatch_event(event, cx);
            }
            for key in keys {
                window.dispatch_keystroke(key, cx);
            }
        });
    }
}
