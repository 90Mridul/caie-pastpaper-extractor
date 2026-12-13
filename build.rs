fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    println!("cargo:rerun-if-changed=assets/paper-desk.ico");

    let mut resource = winres::WindowsResource::new();
    resource
        .set_icon("assets/paper-desk.ico")
        .set("FileDescription", "CAIE Paper Desk")
        .set("ProductName", "CAIE Paper Desk");
    resource
        .compile()
        .expect("failed to embed the CAIE Paper Desk Windows icon");
}
