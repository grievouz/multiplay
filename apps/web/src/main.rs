#![recursion_limit = "256"]

#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::Path;

    use multiplay::server::{db::Db, router};
    use tracing_subscriber::EnvFilter;

    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();

    let options = leptos::prelude::get_configuration(None)?.leptos_options;
    let address = options.site_addr;

    let database_url =
        std::env::var("DATABASE_URL").unwrap_or_else(|_| "sqlite://data/multiplay.db".to_owned());
    if let Some(folder) = database_url.strip_prefix("sqlite://").and_then(|path| Path::new(path).parent()) {
        std::fs::create_dir_all(folder)?;
    }
    let db = Db::open(&database_url).await?;

    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!("listening on http://{address}");
    axum::serve(listener, router(options, db.clone())).with_graceful_shutdown(shutdown()).await?;
    db.close().await;
    Ok(())
}

#[cfg(feature = "ssr")]
async fn shutdown() {
    use tokio::signal;

    let terminate = async {
        #[cfg(unix)]
        if let Ok(mut signal) = signal::unix::signal(signal::unix::SignalKind::terminate()) {
            signal.recv().await;
            return;
        }
        std::future::pending::<()>().await;
    };
    tokio::select! {
        _ = signal::ctrl_c() => {}
        () = terminate => {}
    }
}

/// The browser build uses the library only.
#[cfg(not(feature = "ssr"))]
fn main() {}
