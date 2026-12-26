//! Messages and service traits from `worktime.binpb`
//! (`npm run gen` in webui/ writes it from proto/).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=worktime.binpb");
    connectrpc_build::Config::new()
        .files(&["acta/worktime/v1/worktime.proto"])
        .descriptor_set("worktime.binpb")
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}
