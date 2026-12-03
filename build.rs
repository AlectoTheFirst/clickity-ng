fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/clickity-icon.ico");
        winres::WindowsResource::new()
            .set_icon("assets/clickity-icon.ico")
            .compile()
            .expect("failed to embed Clickity's Windows application icon");
    }
}
