//! The Rust service of {{name}}.
//!
//! Routes live in `app()`, which a test drives with no socket. The adapters are
//! built once at start from the environment the deploy target derives from
//! `[adapters]` (`DATABASE_PATH`, `AI_BASE_URL`, `AI_MODEL`), so a contract
//! changed in `fiducial.toml` reaches this service without an edit here.

use std::sync::Arc;

use axum::{routing::get, Router};

mod adapters;

use adapters::Adapters;

async fn healthz() -> &'static str {
    "ok"
}

/// Every route. Add yours here; `Adapters` is the state each handler receives.
pub fn app(adapters: Arc<Adapters>) -> Router {
    Router::new()
        .route("/healthz", get(healthz))
        .with_state(adapters)
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let adapters = Arc::new(Adapters::from_env(&|k| std::env::var(k).ok()).await?);
    let port = std::env::var("PORT").unwrap_or_else(|_| "8080".into());
    let listener = tokio::net::TcpListener::bind(format!("0.0.0.0:{port}")).await?;
    println!("listening on {}", listener.local_addr()?);
    axum::serve(listener, app(adapters))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn healthz_answers() {
        let a = Arc::new(Adapters::from_env(&|_| None).await.unwrap());
        let r = app(a)
            .oneshot(Request::get("/healthz").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
    }
}
