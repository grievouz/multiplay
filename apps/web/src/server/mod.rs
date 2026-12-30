//! Everything that only exists on the server.

pub mod db;
pub mod session;
pub mod youtube;

use axum::{Router, extract::Request, middleware};
use axum_extra::extract::CookieJar;
use leptos::prelude::*;
use leptos_axum::{LeptosRoutes, file_and_error_handler, generate_route_list};
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

use crate::app::{App, shell};

pub fn router(options: LeptosOptions, db: db::Db) -> Router {
    let secure_cookies = options.env == Env::PROD;
    let identify = middleware::from_fn(move |jar: CookieJar, request: Request, next: middleware::Next| {
        session::identify(secure_cookies, jar, request, next)
    });
    let page = {
        let options = options.clone();
        move || shell(options.clone())
    };

    Router::new()
        .leptos_routes_with_context(
            &options,
            generate_route_list(App),
            move || provide_context(db.clone()),
            page,
        )
        .layer(identify)
        .fallback(file_and_error_handler(shell))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(options)
}
