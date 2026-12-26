//! The MCP service for agents at `/mcp` (specs/013–015, docu/agent-bridge.md).
//! The protocol is written by hand: it is small, and today's clients see
//! exactly what the TypeScript SDK (`@modelcontextprotocol/server` 2.5) answered.

mod documents;
mod handler;
mod idempotency;
mod limits;
mod principal;
mod protocol;
mod schema;
mod server;
mod shape;
mod tools;

use acta_platform::App;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::any;

pub use documents::{Store, Upload, Uploads};

/// `/mcp` and what hangs below it. It signs in with keys, so it must stand
/// beside the routes with a cookie, not behind their checks.
pub fn routes(app: &App, uploads: Uploads) -> Router {
    Router::new().route("/mcp", any(handler::handle)).with_state(app.clone()).merge(
        Router::new()
            .route("/mcp/entries/{id}/documents", any(documents::handle))
            .layer(DefaultBodyLimit::max(uploads.max_body))
            .with_state((app.clone(), uploads)),
    )
}
