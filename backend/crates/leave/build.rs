//! Messages and service traits from `leave.binpb`
//! (`npm run gen` in webui/ writes it from proto/).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=leave.binpb");
    connectrpc_build::Config::new()
        .files(&["acta/leave/v1/holidays.proto", "acta/leave/v1/leave.proto"])
        .descriptor_set("leave.binpb")
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}
