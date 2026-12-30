use leptos::{html, prelude::*, web_sys::SubmitEvent};

use crate::api::ApiResult;

/// A field for a YouTube link. It empties itself once the link was added.
#[component]
pub fn LinkForm(
    placeholder: &'static str,
    button: &'static str,
    add: Action<String, ApiResult>,
    #[prop(into)] class: Signal<&'static str>,
) -> impl IntoView {
    // Read from the page instead of a signal, so that a link pasted before the
    // page became interactive counts too.
    let input = NodeRef::<html::Input>::new();
    let error = move || add.value().with(|result| result.as_ref()?.as_ref().err().map(ToString::to_string));

    Effect::new(move |_| {
        if add.value().with(|result| matches!(result, Some(Ok(()))))
            && let Some(input) = input.get_untracked()
        {
            input.set_value("");
        }
    });

    let submit = move |event: SubmitEvent| {
        event.prevent_default();
        let link = input.get_untracked().map(|input| input.value()).unwrap_or_default();
        if !link.trim().is_empty() && !add.pending().get_untracked() {
            add.dispatch(link);
        }
    };

    view! {
        <form class="flex flex-col gap-2" on:submit=submit>
            <div class=move || format!("field flex h-11.5 overflow-hidden rounded-lg {}", class.get())>
                <input
                    type="text"
                    inputmode="url"
                    autocomplete="off"
                    class="min-w-0 flex-1 px-3.5 outline-none placeholder:text-dim"
                    placeholder=placeholder
                    aria-label=placeholder
                    node_ref=input
                />
                <button class="px-4 font-semibold text-hem disabled:opacity-60" disabled=add.pending()>
                    {move || if add.pending().get() { "Adding…" } else { button }}
                </button>
            </div>
            <p role="alert" class="text-sm text-hem empty:hidden">{error}</p>
        </form>
    }
}
