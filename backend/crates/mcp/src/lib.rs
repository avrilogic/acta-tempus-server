//! The MCP service for agents at `/mcp` (specs/013–015, docu/agent-bridge.md).
//! The protocol is written by hand: it is small, and today's clients see
//! exactly what the TypeScript SDK (`@modelcontextprotocol/server` 2.5) answered.

mod computer;
mod documents;
mod handler;
mod idempotency;
mod limits;
mod principal;
mod protocol;
mod schema;
mod server;
mod shape;
mod sign_in;
mod tools;

use acta_platform::App;
use axum::Router;
use axum::extract::DefaultBodyLimit;
use axum::routing::any;

pub use computer::prune;
pub use documents::{Store, Upload, Uploads};

/// `/mcp`, what hangs below it, and the way to a key for it. No cookie counts here,
/// so it must stand beside the routes with one, not behind their checks.
pub fn routes(app: &App, uploads: Uploads) -> Router {
    Router::new()
        .route("/mcp", any(handler::handle))
        .route("/mcp/computer/wait", any(computer::wait))
        .route("/mcp/computer/answer", any(computer::answer))
        .with_state(app.clone())
        .merge(
            Router::new()
                .route("/mcp/entries/{id}/documents", any(documents::handle))
                .layer(DefaultBodyLimit::max(uploads.max_body))
                .with_state((app.clone(), uploads)),
        )
        .merge(sign_in::routes(app))
}
