fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        // Icon 1 is also the .exe icon in Explorer.
        res.set_icon_with_id("assets/icon-on.ico", "1");
        res.set_icon_with_id("assets/icon-off.ico", "2");
        res.set_manifest_file("assets/app.manifest");
        res.set("FileDescription", "EarSwap");
        res.set("ProductName", "EarSwap");
        res.compile().expect("failed to compile Windows resources");
    }
    println!("cargo:rerun-if-changed=assets");
}
