//! Messages and service traits from `agents.binpb`
//! (`npm run gen` in webui/ writes it from proto/).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=agents.binpb");
    connectrpc_build::Config::new()
        .files(&["acta/agents/v1/agents.proto"])
        .descriptor_set("agents.binpb")
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}
