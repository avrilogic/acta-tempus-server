// `sqlx::migrate!` reads the folders at compile time: build anew when one changes.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
    println!("cargo:rerun-if-changed=migrations-sqlite");
}
