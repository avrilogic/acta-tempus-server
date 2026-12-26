//! Messages and service traits from `files.binpb`
//! (`npm run gen` in webui/ writes it from proto/).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=files.binpb");
    connectrpc_build::Config::new()
        .files(&["acta/files/v1/files.proto"])
        .descriptor_set("files.binpb")
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}
