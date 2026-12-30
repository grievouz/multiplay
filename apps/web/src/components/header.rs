use leptos::{html, prelude::*, task::spawn_local, web_sys::KeyboardEvent};
use leptos_router::{NavigateOptions, components::A, hooks::use_navigate};

use super::icons;
use crate::{client::library::Library, model::MAX_NAME_LEN};

/// The mixes as tabs. Pressing the open one again lets you rename or delete it.
#[component]
pub fn Header(active: Memo<Option<i64>>) -> impl IntoView {
    let library = expect_context::<Library>();
    let navigate = use_navigate();

    let create = {
        let navigate = navigate.clone();
        move |_| {
            let navigate = navigate.clone();
            spawn_local(async move {
                match library.create_mix().await {
                    Ok(id) => navigate(&mix_path(id), NavigateOptions::default()),
                    Err(error) => library.report(&error),
                }
            });
        }
    };

    view! {
        <header class="flex flex-wrap items-center gap-x-5 gap-y-1.5 md:flex-nowrap">
            <A href="/" attr:class="flex-1 text-[1.3125rem] font-bold tracking-tight md:flex-none">
                "multiplay"
            </A>
            <nav
                aria-label="Mixes"
                class="order-last -mx-1 flex min-w-0 basis-full items-center gap-0.5 overflow-x-auto p-1 [scrollbar-width:none] md:order-none md:flex-1 md:basis-auto"
            >
                <For each=move || library.tabs() key=|tab| tab.clone() let((id, name))>
                    <Tab id name active />
                </For>
                <button class="square-button" aria-label="New mix" title="New mix" on:click=create>
                    <icons::Plus />
                </button>
            </nav>
            <ThemeToggle />
        </header>
    }
}

#[component]
fn Tab(id: i64, name: String, active: Memo<Option<i64>>) -> impl IntoView {
    let is_active = Memo::new(move |_| active.get() == Some(id));
    let editing = RwSignal::new(false);
    let name = StoredValue::new(name);

    view! {
        <Show
            when=move || is_active.get()
            fallback=move || {
                view! {
                    <A href=mix_path(id) attr:class="tab text-dim hover:text-ink">
                        {name.get_value()}
                    </A>
                }
            }
        >
            <Show
                when=move || editing.get()
                fallback=move || {
                    view! {
                        <button
                            class="tab bg-raise"
                            aria-current="page"
                            title="Rename or delete"
                            on:click=move |_| editing.set(true)
                        >
                            {name.get_value()}
                        </button>
                    }
                }
            >
                <TabEditor id name=name.get_value() editing />
            </Show>
        </Show>
    }
}

#[component]
fn TabEditor(id: i64, name: String, editing: RwSignal<bool>) -> impl IntoView {
    let library = expect_context::<Library>();
    let navigate = use_navigate();
    let input = NodeRef::<html::Input>::new();
    let confirming = RwSignal::new(false);

    Effect::new(move |_| {
        if let Some(input) = input.get() {
            let _ = input.focus();
            input.select();
        }
    });

    let original = name.clone();
    let finish = move |save: bool| {
        // Closing removes the field, which blurs it and would end up here again.
        if !editing.try_get_untracked().unwrap_or(false) {
            return;
        }
        editing.set(false);
        if let Some(name) = input.get_untracked().map(|input| input.value())
            && save
            && name != original
        {
            library.rename_mix(id, &name);
        }
    };
    let on_key = {
        let finish = finish.clone();
        move |event: KeyboardEvent| match event.key().as_str() {
            "Enter" => finish(true),
            "Escape" => finish(false),
            _ => {}
        }
    };
    let delete = move |_| {
        if confirming.get_untracked() {
            editing.set(false);
            library.delete_mix(id);
            navigate("/", NavigateOptions::default());
        } else {
            confirming.set(true);
        }
    };

    view! {
        <input
            node_ref=input
            class="h-9 w-40 flex-none rounded-lg bg-raise px-3"
            aria-label="Mix name"
            maxlength=MAX_NAME_LEN
            value=name
            on:keydown=on_key
            on:blur=move |_| finish(true)
        />
        // Keeps the focus in the field, so pressing the button doesn't close the editor first.
        <button
            class="h-9 flex-none rounded-lg px-2.5 font-semibold text-hem"
            on:mousedown=|event| event.prevent_default()
            on:click=delete
        >
            {move || if confirming.get() { "Delete for good?" } else { "Delete" }}
        </button>
    }
}

/// The theme lives on `<html>` and is restored by a script in the document
/// head, before anything is painted.
#[component]
fn ThemeToggle() -> impl IntoView {
    let toggle = |_| {
        let Some(root) = document().document_element() else { return };
        let theme =
            if root.get_attribute("data-theme").as_deref() == Some("light") { "dark" } else { "light" };
        let _ = root.set_attribute("data-theme", theme);
        if let Ok(Some(storage)) = window().local_storage() {
            let _ = storage.set_item("multiplay:theme", theme);
        }
    };
    view! {
        <button class="square-button" aria-label="Switch between dark and light" on:click=toggle>
            <span class="light:hidden">
                <icons::Sun />
            </span>
            <span class="hidden light:block">
                <icons::Moon />
            </span>
        </button>
    }
}

pub fn mix_path(id: i64) -> String {
    format!("/mix/{id}")
}
