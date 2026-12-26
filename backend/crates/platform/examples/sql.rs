//! One statement on the SQLite file of the browser tests (webui/e2e/db.ts): with
//! the words and the collations of the program, which no other client has. Not
//! part of the program.
//!
//! `sql <sqlite address> <statement> <values as JSON>` prints the rows as JSON.
#![allow(clippy::unwrap_used, reason = "test code: a panic is the failed test")]

use acta_platform::db::sqlite;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [url, statement, values] = arguments.as_slice() else { panic!("sql <address> <statement> <values>") };
    let values: Vec<serde_json::Value> = serde_json::from_str(values).unwrap();
    let rows = sqlite::rows(url, statement, &values).await.unwrap();
    println!("{}", serde_json::to_string(&rows).unwrap());
}
