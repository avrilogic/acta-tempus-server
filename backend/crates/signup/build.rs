//! Messages and service traits from `signup.binpb`
//! (`npm run gen` in webui/ writes it from proto/).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=signup.binpb");
    connectrpc_build::Config::new()
        .files(&["acta/signup/v1/signup.proto"])
        .descriptor_set("signup.binpb")
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}
