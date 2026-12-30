use leptos::{ev, prelude::*};
use wasm_bindgen::JsCast;

use super::{fader::Fader, icons, link_form::LinkForm, player::PlayerTile};
use crate::client::{
    deck::{Deck, Panel},
    library::Library,
};

/// All players of a mix, or an invitation to add the first one.
#[component]
pub fn MixView(
    /// `None` for somebody who has no mixes yet. Adding a video creates one.
    id: Option<i64>,
) -> impl IntoView {
    let library = expect_context::<Library>();
    let deck = expect_context::<Deck>();
    let players = Memo::new(move |_| id.map(|id| library.player_ids(id)).unwrap_or_default());
    let is_empty = Memo::new(move |_| players.with(Vec::is_empty));

    deck.panel.set(None);
    close_panel_from_outside(deck);

    view! {
        <main class=move || {
            if is_empty.get() {
                "grid flex-1"
            } else {
                "grid flex-1 content-start gap-4 md:grid-cols-2 xl:grid-cols-3 min-[112rem]:grid-cols-4"
            }
        }>
            <For each=move || players.get() key=|id| *id let(id)>
                <PlayerTile id />
            </For>
            <AddPlayer mix_id=id is_empty />
        </main>
        <Show when=move || !is_empty.get()>
            <MasterStrip />
        </Show>
    }
}

#[component]
fn AddPlayer(mix_id: Option<i64>, is_empty: Memo<bool>) -> impl IntoView {
    let library = expect_context::<Library>();
    let deck = expect_context::<Deck>();

    let add = Action::new_unsync(move |link: &String| {
        let link = link.clone();
        async move {
            let id = library.add_player(mix_id, link).await?;
            deck.autoplay.set_value(id);
            Ok(())
        }
    });

    // Pasting a link works anywhere, unless a text field has the focus.
    let paste = window_event_listener(ev::paste, move |event| {
        let in_field = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|element| element.matches("input:not([type=range])").unwrap_or(false));
        let text = event.clipboard_data().and_then(|data| data.get_data("text").ok()).unwrap_or_default();
        if !in_field && text.contains("youtu") && !add.pending().get_untracked() {
            event.prevent_default();
            add.dispatch(text);
        }
    });
    on_cleanup(move || paste.remove());

    view! {
        <section class=move || {
            if is_empty.get() {
                "m-auto flex w-full max-w-xl flex-col gap-3 pb-[10vh]"
            } else {
                "flex min-h-48 flex-col gap-3 rounded-[10px] bg-raise p-5"
            }
        }>
            {move || {
                if is_empty.get() {
                    view! {
                        <h2 class="mb-4 text-4xl leading-[1.1] font-semibold tracking-tight text-balance">
                            "Start with one video, then layer more on top"
                        </h2>
                    }
                } else {
                    view! {
                        <h2 class="mb-auto text-xl leading-tight font-semibold tracking-tight">
                            "Layer something else on top"
                        </h2>
                    }
                }
            }}
            <LinkForm
                placeholder="Paste a YouTube link"
                button="Add"
                add
                class=Signal::derive(move || if is_empty.get() { "bg-raise" } else { "bg-stage" })
            />
            <p class="text-sm text-dim">"You can also paste anywhere on the page."</p>
        </section>
    }
}

/// Controls everything at once. Stays in reach at the bottom of the window.
#[component]
fn MasterStrip() -> impl IntoView {
    let deck = expect_context::<Deck>();
    let playing = Memo::new(move |_| deck.any_playing());

    view! {
        <footer class="sticky bottom-0 -mx-4 bg-stage px-4 py-4" class:is-paused=move || !playing.get()>
            <div class="flex h-14 gap-0.5">
                <button
                    class="grid w-14 flex-none place-items-center rounded-l-[10px] bg-hem text-stage"
                    aria-label=move || if playing.get() { "Pause everything" } else { "Play everything" }
                    on:click=move |_| deck.toggle_all()
                >
                    <Show when=move || playing.get() fallback=icons::Play>
                        <icons::Pause />
                    </Show>
                </button>
                <Fader
                    label="Everything".to_owned()
                    value=deck.master
                    on_input=move |volume| deck.master.set(volume)
                    on_commit=move |_| deck.save_master()
                />
                <button
                    class="strip-button w-14 rounded-r-[10px]"
                    aria-label="Restart everything"
                    title="Restart everything"
                    on:click=move |_| deck.restart_all()
                >
                    <icons::Restart />
                </button>
            </div>
        </footer>
    }
}

/// Closes the open panel on Escape, or on a click that isn't on its player.
fn close_panel_from_outside(deck: Deck) {
    let toggle_of = |panel: Panel| format!("[data-panel-toggle='{}']", panel.player_id());
    let click = window_event_listener(ev::pointerdown, move |event| {
        let Some(panel) = deck.panel.get_untracked() else { return };
        let tile = format!("[data-player='{}']", panel.player_id());
        let inside = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
            .and_then(|element| element.closest(&tile).ok().flatten())
            .is_some();
        if !inside {
            deck.panel.set(None);
        }
    });
    let key = window_event_listener(ev::keydown, move |event| {
        if event.key() == "Escape"
            && let Some(panel) = deck.panel.get_untracked()
        {
            deck.panel.set(None);
            let toggle = document().query_selector(&toggle_of(panel)).ok().flatten();
            if let Some(toggle) = toggle.and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok()) {
                let _ = toggle.focus();
            }
        }
    });
    on_cleanup(move || {
        click.remove();
        key.remove();
    });
}
