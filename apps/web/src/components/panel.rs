use leptos::{html, prelude::*};

use super::{icons, link_form::LinkForm};
use crate::{
    client::{
        deck::{Channel, Deck, Panel},
        library::Library,
    },
    model::{Edge, MAX_NAME_LEN, Trim, Video, format_time, parse_time},
};

/// The queue of a player, plus everything about it that rarely changes.
#[component]
pub fn QueuePanel(id: i64, channel: Channel) -> impl IntoView {
    let library = expect_context::<Library>();
    let videos = Memo::new(move |_| library.player(id).map(|player| player.videos).unwrap_or_default());
    let shuffle = Memo::new(move |_| library.player(id).is_some_and(|player| player.shuffle));
    let name = library.player_untracked(id).map(|player| player.name).unwrap_or_default();
    let add = Action::new_unsync(move |link: &String| library.add_video(id, link.clone()));

    view! {
        <div class="panel" role="group" aria-label="Queue">
            <input
                class="h-9 w-full flex-none rounded-md px-2 text-[1.0625rem] font-semibold text-ellipsis hover:bg-raise"
                aria-label="Player name"
                maxlength=MAX_NAME_LEN
                value=name
                on:change=move |event| library.rename_player(id, &event_target_value(&event))
                on:keydown=|event| {
                    if event.key() == "Enter" {
                        let _ = event_target::<web_sys::HtmlElement>(&event).blur();
                    }
                }
            />
            <ol class="my-1 min-h-0 flex-auto overflow-y-auto [scrollbar-width:thin]">
                <For each=move || videos.get() key=|video| video.id let(video)>
                    <QueueRow player_id=id video_id=video.id title=video.title videos channel />
                </For>
            </ol>
            <LinkForm placeholder="Queue another link" button="Queue" add class="bg-raise" />
            <div class="mt-1 flex h-9 flex-none items-center gap-3.5 px-2 text-sm text-dim">
                <button
                    class="choice"
                    aria-pressed=move || (!shuffle.get()).to_string()
                    on:click=move |_| library.set_shuffle(id, false)
                >
                    "In order"
                </button>
                <button
                    class="choice"
                    aria-pressed=move || shuffle.get().to_string()
                    on:click=move |_| library.set_shuffle(id, true)
                >
                    "Shuffle"
                </button>
                <button class="ml-auto h-full hover:text-ink" on:click=move |_| library.delete_player(id)>
                    "Remove player"
                </button>
            </div>
        </div>
    }
}

#[component]
fn QueueRow(
    player_id: i64,
    video_id: i64,
    title: String,
    videos: Memo<Vec<Video>>,
    channel: Channel,
) -> impl IntoView {
    let deck = expect_context::<Deck>();
    let is_current = Memo::new(move |_| channel.current().is_some_and(|video| video.id == video_id));
    let summary = move || {
        videos
            .with(|videos| videos.iter().find(|video| video.id == video_id).map(summary))
            .unwrap_or_default()
    };
    let trim = move |_| {
        if !is_current.get_untracked() {
            channel.select(video_id, true);
        }
        deck.panel.set(Some(Panel::Trim(player_id)));
    };

    view! {
        <li class="flex items-center rounded-md hover:bg-raise">
            <button
                class="min-w-0 flex-1 px-2 py-1.5 text-left leading-tight"
                class:text-dim=move || !is_current.get()
                class:font-semibold=is_current
                aria-current=move || is_current.get().then_some("true")
                on:click=move |_| channel.select(video_id, true)
            >
                <span class="block truncate">{title.clone()}</span>
                <span class="block truncate text-[0.8125rem] font-medium text-dim">{summary}</span>
            </button>
            <Show when=move || is_current.get()>
                <span class="px-1 text-[0.8125rem] text-hem" aria-hidden="true">
                    "now"
                </span>
            </Show>
            <button class="square-button" aria-label=format!("Trim {title}") title="Trim" on:click=trim>
                <icons::Scissors />
            </button>
            <button
                class="square-button"
                aria-label=format!("Remove {title}")
                title="Remove"
                on:click=move |_| channel.remove(video_id)
            >
                <icons::Close />
            </button>
        </li>
    }
}

fn summary(video: &Video) -> String {
    let Trim { start, end } = video.trim;
    let start_label = format_time(start);
    let length = match (end.or(video.duration_secs), video.duration_secs) {
        _ if video.trim.is_full() => video.duration_secs.map(format_time),
        (Some(end), _) => Some(format!("{start_label} to {}", format_time(end))),
        (None, _) => Some(format!("From {start_label}")),
    };
    match length {
        Some(length) => format!("{length}, volume {}", video.volume),
        None => format!("Volume {}", video.volume),
    }
}

/// Sets where the current video starts and ends.
#[component]
pub fn TrimPanel(id: i64, channel: Channel) -> impl IntoView {
    let deck = expect_context::<Deck>();
    let title = Memo::new(move |_| channel.current().map(|video| video.title).unwrap_or_default());
    let duration = Memo::new(move |_| channel.current().and_then(|video| video.duration_secs));

    let back = NodeRef::<html::Button>::new();
    Effect::new(move |_| {
        if let Some(back) = back.get() {
            let _ = back.focus();
        }
    });

    view! {
        <div class="panel" role="group" aria-label="Trim">
            <div class="flex h-9 flex-none items-center gap-1 font-semibold">
                <button
                    node_ref=back
                    class="square-button"
                    aria-label="Back to the queue"
                    on:click=move |_| deck.panel.set(Some(Panel::Queue(id)))
                >
                    <icons::Back />
                </button>
                <span class="truncate">{title}</span>
            </div>
            {move || match duration.get() {
                Some(duration) => view! { <TrimEditor duration channel /> }.into_any(),
                None => {
                    view! {
                        <p class="px-2 py-4 text-dim">
                            {move || {
                                if channel.live.get() {
                                    "This is a live stream, so there’s no start or end to set."
                                } else {
                                    "Play the video for a moment to load its timeline."
                                }
                            }}
                        </p>
                    }
                        .into_any()
                }
            }}
        </div>
    }
}

#[component]
fn TrimEditor(duration: u32, channel: Channel) -> impl IntoView {
    let trim = Memo::new(move |_| channel.current().map(|video| video.trim).unwrap_or_default());
    let start = Signal::derive(move || trim.get().start);
    let end = Signal::derive(move || trim.get().end.unwrap_or(duration).min(duration));
    let share = move |secs: f64| (secs / f64::from(duration)).clamp(0.0, 1.0).to_string();

    view! {
        <div
            class="trim"
            style:--start=move || share(start.get().into())
            style:--end=move || share(end.get().into())
            style:--now=move || share(channel.position.get())
        >
            <div class="trim-start curtain"></div>
            <div class="trim-end curtain"></div>
            <div class="trim-now"></div>
            <output class="pointer-events-none absolute inset-0 grid place-items-center tabular-nums">
                <span class="rounded bg-lift px-2 py-0.5">
                    {move || format_time(channel.position.get() as u32)}
                </span>
            </output>
            <EdgeSlider label="Start" edge=Edge::Start value=start duration channel />
            <EdgeSlider label="End" edge=Edge::End value=end duration channel />
        </div>
        <div class="grid flex-none grid-cols-2 gap-2.5">
            <EdgeField label="Start" edge=Edge::Start value=start channel />
            <EdgeField label="End" edge=Edge::End value=end channel />
            <button class="soft-button" on:click=move |_| channel.mark_edge(Edge::Start)>
                "Start here"
            </button>
            <button class="soft-button" on:click=move |_| channel.mark_edge(Edge::End)>
                "End here"
            </button>
        </div>
        <button
            class="mt-1 h-9 flex-none self-start px-2 text-sm text-dim hover:text-ink disabled:opacity-50"
            disabled=move || trim.get().is_full()
            on:click=move |_| channel.clear_trim()
        >
            "Use full video"
        </button>
    }
}

#[component]
fn EdgeSlider(
    label: &'static str,
    edge: Edge,
    value: Signal<u32>,
    duration: u32,
    channel: Channel,
) -> impl IntoView {
    let apply = move |input: web_sys::HtmlInputElement, done: bool| {
        if let Ok(secs) = input.value().parse() {
            channel.move_edge(edge, secs, done);
        }
        // The edge may have stopped short of the pointer.
        input.set_value(&value.get_untracked().to_string());
    };
    view! {
        <input
            type="range"
            class="trim-input"
            min="0"
            max=duration
            aria-label=label
            aria-valuetext=move || format_time(value.get())
            prop:value=move || value.get().to_string()
            on:input=move |event| apply(event_target(&event), false)
            on:change=move |event| apply(event_target(&event), true)
        />
    }
}

#[component]
fn EdgeField(label: &'static str, edge: Edge, value: Signal<u32>, channel: Channel) -> impl IntoView {
    let change = move |event| {
        let input: web_sys::HtmlInputElement = event_target(&event);
        if let Some(secs) = parse_time(&input.value()) {
            channel.move_edge(edge, secs, true);
        }
        input.set_value(&format_time(value.get_untracked()));
    };
    view! {
        <label class="field flex h-10 items-center rounded-lg bg-raise pl-3 text-sm text-dim">
            {label}
            <input
                type="text"
                class="h-full w-0 flex-1 px-3 text-right text-[0.9375rem] text-ink tabular-nums outline-none"
                autocomplete="off"
                prop:value=move || format_time(value.get())
                on:change=change
            />
        </label>
    }
}
