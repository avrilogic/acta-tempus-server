//! Who answers at a port of this computer.

use std::time::Duration;

use serde_json::Value;

/// On one computer who is there answers at once; who is not may take seconds to
/// refuse (Windows asks again).
const CONNECT: Duration = Duration::from_millis(500);
const ANSWER: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answers {
    Nobody,
    ActaTempus,
    AnotherProgram,
}

/// Asks both addresses of `localhost`: a program may have only one of them, and
/// the browser takes the one that answers.
pub async fn who_answers(port: u16) -> Answers {
    let found = tokio::join!(ask("127.0.0.1", port), ask("[::1]", port));
    match found {
        (Answers::Nobody, other) | (other, Answers::Nobody) => other,
        (Answers::ActaTempus, Answers::ActaTempus) => Answers::ActaTempus,
        _ => Answers::AnotherProgram,
    }
}

async fn ask(host: &str, port: u16) -> Answers {
    let client = reqwest::Client::builder().connect_timeout(CONNECT).timeout(ANSWER).no_proxy().build();
    let Ok(client) = client else { return Answers::Nobody };
    match client.get(format!("http://{host}:{port}/readyz")).send().await {
        Ok(answer) => match answer.json::<Value>().await {
            Ok(state) if state["db"].is_string() || state["status"] == "draining" => Answers::ActaTempus,
            _ => Answers::AnotherProgram,
        },
        Err(e) if e.is_connect() => Answers::Nobody,
        Err(_) => Answers::AnotherProgram,
    }
}
