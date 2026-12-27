//! Messages and service traits from `accounts.binpb`
//! (`npm run gen` in webui/ writes it from proto/).

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=accounts.binpb");
    connectrpc_build::Config::new()
        .files(&[
            "acta/accounts/v1/accounts.proto",
            "acta/accounts/v1/admin.proto",
            "acta/accounts/v1/invites.proto",
            "acta/accounts/v1/notifications.proto",
            "acta/accounts/v1/organization.proto",
            "acta/accounts/v1/people.proto",
            "acta/accounts/v1/profile.proto",
            "acta/accounts/v1/providers.proto",
            "acta/accounts/v1/session.proto",
        ])
        .descriptor_set("accounts.binpb")
        .include_file("_connectrpc.rs")
        .compile()?;
    Ok(())
}
