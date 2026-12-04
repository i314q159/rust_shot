fn main() {
    println!("cargo:rerun-if-changed=assets/icon/rustshot.ico");
    println!("cargo:rerun-if-changed=assets/windows.manifest");
    println!("cargo:rerun-if-changed=build.rs");

    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/icon/rustshot.ico");
    res.set("FileDescription", "RustShot 截图工具");
    res.set("ProductName", "RustShot");
    res.set("OriginalFilename", "rust_shot.exe");
    res.set_language(0x0804);

    if std::env::var_os("CARGO_FEATURE_GPUI_UI").is_some() {
        res.set_manifest_file("assets/windows.manifest");
    }

    if let Err(e) = res.compile() {
        println!("cargo:warning=exe icon skipped: {e}");
    }
}
