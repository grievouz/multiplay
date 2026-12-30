use leptos::prelude::*;
use leptos_meta::{MetaTags, Stylesheet, Title, provide_meta_context};
use leptos_router::{
    SsrMode,
    components::{ParentRoute, Route, Router, Routes},
    hooks::use_location,
    path,
};

use crate::{
    api::load_mixes,
    client::{deck::Deck, library::Library},
    components::{header::Header, icons, mix::MixView},
    model::Mix,
};

/// Runs before the first paint, so a saved light theme doesn't flash dark.
const RESTORE_THEME: &str = "try{if(localStorage.getItem('multiplay:theme')==='light')document.documentElement.dataset.theme='light'}catch{}";

pub fn shell(options: LeptosOptions) -> impl IntoView {
    view! {
        <!DOCTYPE html>
        <html lang="en">
            <head>
                <meta charset="utf-8" />
                <meta name="viewport" content="width=device-width, initial-scale=1" />
                <meta name="description" content="Play many YouTube videos at once and mix them together." />
                <link rel="icon" type="image/svg+xml" href="/favicon.svg" />
                <link
                    rel="preload"
                    href="/fonts/familjen-grotesk.woff2"
                    r#as="font"
                    r#type="font/woff2"
                    crossorigin="anonymous"
                />
                <script inner_html=RESTORE_THEME></script>
                <AutoReload options=options.clone() />
                <HydrationScripts options />
                <MetaTags />
            </head>
            <body>
                <App />
            </body>
        </html>
    }
}

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Stylesheet id="leptos" href="/pkg/multiplay.css" />
        <Title text="multiplay" />
        <Router>
            <Routes fallback=NotFound>
                // The page around a mix stays up when switching between them.
                <ParentRoute path=path!("") view=Workspace>
                    <Route path=path!("") view=|| () ssr=SsrMode::Async />
                    <Route path=path!("mix/:id") view=|| () ssr=SsrMode::Async />
                </ParentRoute>
            </Routes>
        </Router>
    }
}

#[component]
fn Workspace() -> impl IntoView {
    let mixes = Resource::new(|| (), |()| load_mixes());

    view! {
        <div class="flex min-h-dvh flex-col gap-4 px-4 pt-4">
            <Suspense>
                {move || Suspend::new(async move {
                    match mixes.await {
                        Ok(mixes) => view! { <Mixes mixes /> }.into_any(),
                        Err(error) => {
                            view! { <Message title="Your mixes didn’t load" text=error.to_string() status=500 /> }.into_any()
                        }
                    }
                })}
            </Suspense>
        </div>
    }
}

#[component]
fn Mixes(mixes: Vec<Mix>) -> impl IntoView {
    let library = Library::new(mixes);
    provide_context(library);
    provide_context(Deck::new(library));

    let pathname = use_location().pathname;
    // The outer option is `None` when the address names a mix that isn't there.
    let selected = Memo::new(move |_| {
        let tabs = library.tabs();
        pathname.with(|path| match path.strip_prefix("/mix/") {
            None => Some(tabs.first().map(|(id, _)| *id)),
            Some(id) => {
                let id = id.trim_end_matches('/').parse().ok()?;
                tabs.iter().any(|(other, _)| *other == id).then_some(Some(id))
            }
        })
    });
    let active = Memo::new(move |_| selected.get().flatten());

    view! {
        <Header active />
        // Keyed, so that every mix starts with a fresh page instead of taking over the last one's.
        <For each=move || selected.get() key=|id| *id let(id)>
            <MixView id />
        </For>
        <Show when=move || selected.get().is_none()>
            <Message
                title="That mix isn’t here"
                text="It was deleted, or it belongs to another browser.".to_owned()
                status=404
            />
        </Show>
        <Notice />
    }
}

/// Reports a problem from the background until it is dismissed.
#[component]
fn Notice() -> impl IntoView {
    let notice = expect_context::<Library>().notice;
    view! {
        <div role="status" class="fixed inset-x-4 bottom-24 z-20 flex justify-center">
            <Show when=move || notice.get().is_some()>
                <p class="flex items-center gap-2 rounded-lg border border-line bg-panel py-1 pr-1 pl-4 shadow-xl">
                    {move || notice.get()}
                    <button class="square-button" aria-label="Dismiss" on:click=move |_| notice.set(None)>
                        <icons::Close />
                    </button>
                </p>
            </Show>
        </div>
    }
}

#[component]
fn NotFound() -> impl IntoView {
    view! {
        <div class="flex min-h-dvh flex-col p-4">
            <Message title="There’s nothing here" text="Check the address, or go to your mixes.".to_owned() status=404 />
        </div>
    }
}

/// A page with nothing but a message, served with the given HTTP status.
#[component]
fn Message(title: &'static str, text: String, status: u16) -> impl IntoView {
    #[cfg(feature = "ssr")]
    if let Some(response) = use_context::<leptos_axum::ResponseOptions>() {
        response.set_status(axum::http::StatusCode::from_u16(status).unwrap_or_default());
    }
    #[cfg(not(feature = "ssr"))]
    let _ = status;

    view! {
        <main class="grid flex-1 place-content-center gap-2 text-center">
            <h1 class="text-3xl font-semibold tracking-tight">{title}</h1>
            <p class="text-dim">{text}</p>
            <a href="/" class="mt-3 font-semibold text-hem">
                "Go to your mixes"
            </a>
        </main>
    }
}
