use leptos::prelude::*;

/// A volume slider drawn as a curtain, with its name and value on top.
#[component]
pub fn Fader(
    #[prop(into)] label: Signal<String>,
    #[prop(into)] value: Signal<u8>,
    /// Called continuously while dragging.
    on_input: impl Fn(u8) + 'static,
    /// Called once the slider is let go.
    on_commit: impl Fn(u8) + 'static,
) -> impl IntoView {
    let parse = |value: String| value.parse::<u8>().unwrap_or_default().min(100);
    view! {
        <div class="fader" style:--volume=move || value.get().to_string()>
            <div class="fader-curtain curtain"></div>
            <div class="pointer-events-none absolute inset-0 flex items-center justify-between gap-2.5 px-3.5">
                <span class="truncate font-semibold">{label}</span>
                <span class="tabular-nums">{value}</span>
            </div>
            <input
                type="range"
                min="0"
                max="100"
                class="fader-input"
                aria-label=move || format!("{} volume", label.get())
                value=value.get_untracked().to_string()
                prop:value=move || value.get().to_string()
                on:input=move |event| on_input(parse(event_target_value(&event)))
                on:change=move |event| on_commit(parse(event_target_value(&event)))
            />
        </div>
    }
}
