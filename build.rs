fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/felulu.ico");

        let mut resources = winres::WindowsResource::new();
        resources.set_icon("assets/felulu.ico");
        resources
            .compile()
            .expect("failed to embed the Felulu Windows executable icon");
    }
}
