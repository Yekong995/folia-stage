use std::env;

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/folia-stage.ico");

        winresource::WindowsResource::new()
            .set_icon("assets/folia-stage.ico")
            .set("ProductName", "Folia Stage")
            .set("FileDescription", env!("CARGO_PKG_DESCRIPTION"))
            .set("CompanyName", env!("CARGO_PKG_AUTHORS"))
            .set("ProductVersion", env!("CARGO_PKG_VERSION"))
            .set("LegalCopyright", "Copyright © Yekong")
            .compile()
            .expect("Windows 资源编译失败");
    }
}
