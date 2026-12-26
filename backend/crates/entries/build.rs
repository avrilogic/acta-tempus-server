//! Messages and service traits from `entries.binpb`
//! (`npm run gen` in webui/ writes it from proto/).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=entries.binpb");
    connectrpc_build::Config::new()
        .files(&[
            "acta/entries/v1/entries.proto",
            "acta/entries/v1/master_data.proto",
            "acta/entries/v1/timer.proto",
        ])
        .descriptor_set("entries.binpb")
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}
