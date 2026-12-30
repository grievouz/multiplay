//! Requests pages the way a browser would, without a network.
#![cfg(feature = "ssr")]
#![allow(clippy::unwrap_used)]

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
};
use leptos::prelude::LeptosOptions;
use multiplay::{
    model::Trim,
    server::{db::Db, router, session::Visitor, youtube::NewVideo},
};
use tower::ServiceExt;

struct Site {
    router: Router,
    visitor: Visitor,
    mix_id: i64,
    // Deletes the database when the test is over.
    _folder: Folder,
}

struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn site() -> Site {
    let folder = std::env::temp_dir().join(format!("multiplay-{}", Visitor::new().as_str()));
    std::fs::create_dir_all(&folder).unwrap();
    let db = Db::open(&format!("sqlite://{}/test.db", folder.display())).await.unwrap();

    let visitor = Visitor::new();
    let video =
        NewVideo { youtube_id: "jfKfPfyJRdk".into(), title: "Soft rain".into(), trim: Trim::default() };
    let mix = db.start_mix(&visitor, "Rainy night".into(), &video).await.unwrap();
    db.add_player(&visitor, mix.id, &video).await.unwrap();

    let options = LeptosOptions::builder().output_name("multiplay").build();
    Site { router: router(options, db), visitor, mix_id: mix.id, _folder: Folder(folder) }
}

async fn get(router: Router, path: &str, visitor: Option<&Visitor>) -> (StatusCode, String) {
    let mut request = Request::get(path);
    if let Some(visitor) = visitor {
        request = request.header(header::COOKIE, format!("multiplay_visitor={}", visitor.as_str()));
    }
    let response = router.oneshot(request.body(Body::empty()).unwrap()).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn a_mix_is_shown_to_its_owner_only() {
    let site = site().await;
    let path = format!("/mix/{}", site.mix_id);

    let (status, page) = get(site.router.clone(), &path, Some(&site.visitor)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Soft rain"));

    let (status, page) = get(site.router.clone(), &path, Some(&Visitor::new())).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!page.contains("Soft rain"));

    let (status, page) = get(site.router.clone(), "/", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(page.contains("Start with one video"));
}

/// A page can be rendered on one thread and dropped on another, which is fatal
/// for browser-only values that end up in it.
#[tokio::test]
async fn pages_survive_moving_between_threads() {
    let site = site().await;
    let cookie = format!("multiplay_visitor={}", site.visitor.as_str());
    for _ in 0..20 {
        let request = Request::get("/").header(header::COOKIE, &cookie).body(Body::empty()).unwrap();
        let response = site.router.clone().oneshot(request).await.unwrap();
        let elsewhere = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().build().unwrap();
            runtime.block_on(to_bytes(response.into_body(), usize::MAX)).unwrap().len()
        });
        assert!(elsewhere.join().unwrap() > 0);
    }
}
