#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable
)]
fn main() {
    println!("cargo:rerun-if-changed=assets/icon/foniq.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/icon/foniq.ico")
        .set("FileDescription", "FONIQ DAW")
        .set("ProductName", "FONIQ")
        .set("OriginalFilename", "foniq.exe");
    resource
        .compile()
        .expect("failed to embed the FONIQ Windows executable resources");
}
