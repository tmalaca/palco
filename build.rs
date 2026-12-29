// The Windows program carries its icon.
fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os == "windows" {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/windows/palco.ico");
        res.set("ProductName", "Palco");
        res.set("FileDescription", "Palco");
        if let Err(e) = res.compile() {
            println!("cargo:warning=no icon in the program: {e}");
        }
    }
    println!("cargo:rerun-if-changed=packaging/windows/palco.ico");
}
