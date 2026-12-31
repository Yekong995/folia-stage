fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/folia-stage.ico");

        winresource::WindowsResource::new()
            .set_icon("assets/folia-stage.ico")
            .set("ProductName", "Folia Stage")
            .set("FileDescription", "Folia Stage")
            .set("CompanyName", "Yekong")
            .set("LegalCopyright", "Copyright © Yekong")
            .compile()
            .unwrap();
    }
}
