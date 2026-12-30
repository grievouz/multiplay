use leptos::{html, prelude::*};

use super::{
    fader::Fader,
    icons,
    panel::{QueuePanel, TrimPanel},
};
use crate::client::{
    deck::{Channel, Deck, Panel},
    library::Library,
};

/// A video with its volume, and the queue behind it.
#[component]
pub fn PlayerTile(id: i64) -> impl IntoView {
    let library = expect_context::<Library>();
    let deck = expect_context::<Deck>();
    let player = library.player_untracked(id)?;
    let channel = Channel::new(deck, &player);

    let host = NodeRef::<html::Div>::new();
    Effect::new(move |mounted: Option<bool>| {
        let mounted = mounted.unwrap_or(false);
        if let Some(host) = host.get()
            && !mounted
        {
            channel.mount(host.into());
            return true;
        }
        mounted
    });

    let name = Memo::new(move |_| library.player(id).map(|player| player.name).unwrap_or_default());
    let count = Memo::new(move |_| library.player(id).map_or(0, |player| player.videos.len()));
    let volume = Memo::new(move |_| channel.current().map_or(0, |video| video.volume));
    let panel = Memo::new(move |_| deck.panel.get().filter(|panel| panel.player_id() == id));
    let is_open = Memo::new(move |_| panel.get().is_some());

    let with_current = move |action: fn(Library, i64, u8), volume: u8| {
        if let Some(video) = channel.current_untracked() {
            action(library, video.id, volume);
        }
    };

    Some(view! {
        <section
            class="relative min-w-0"
            class:is-paused=move || !channel.playing.get()
            data-player=id
            aria-label=name
        >
            // For the mouse only. The button below does the same for everybody else.
            <div
                class="relative aspect-video min-h-50 w-full cursor-pointer overflow-hidden rounded-t-[10px] bg-black"
                on:click=move |_| channel.toggle()
            >
                // Inert, so that YouTube doesn't notice the mouse and show its own controls.
                <div node_ref=host inert class="absolute inset-0"></div>
                <Show when=move || channel.problem.get().is_some()>
                    <p
                        role="alert"
                        class="absolute inset-0 grid place-items-center bg-raise p-6 text-center text-balance text-dim"
                    >
                        {move || channel.problem.get().map(|problem| problem.message())}
                    </p>
                </Show>
            </div>
            <div class="panel-anchor mt-0.5 flex h-11.5 gap-0.5">
                <button
                    class="strip-button w-11.5 rounded-bl-[10px]"
                    aria-label=move || {
                        let action = if channel.playing.get() { "Pause" } else { "Play" };
                        format!("{action} {}", name.get())
                    }
                    on:click=move |_| channel.toggle()
                >
                    <Show when=move || channel.playing.get() fallback=icons::Play>
                        <icons::Pause />
                    </Show>
                </button>
                <Fader
                    label=name
                    value=volume
                    on_input=move |volume| with_current(Library::preview_volume, volume)
                    on_commit=move |volume| with_current(Library::set_volume, volume)
                />
                <button
                    class="strip-button w-14.5 gap-1.5 rounded-br-[10px]"
                    aria-label=move || format!("Videos in {}: {}", name.get(), count.get())
                    aria-expanded=move || is_open.get().to_string()
                    data-panel-toggle=id
                    on:click=move |_| deck.panel.set((!is_open.get_untracked()).then_some(Panel::Queue(id)))
                >
                    <icons::Queue />
                    {count}
                </button>
            </div>
            {move || match panel.get() {
                None => ().into_any(),
                Some(Panel::Queue(_)) => view! { <QueuePanel id channel /> }.into_any(),
                Some(Panel::Trim(_)) => view! { <TrimPanel id channel /> }.into_any(),
            }}
        </section>
    })
}
