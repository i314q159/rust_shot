fn main() {
    println!("cargo:rerun-if-changed=assets/icon/rustshot.ico");
    println!("cargo:rerun-if-changed=build.rs");

    // 注意：build.rs 本身永远运行在宿主平台上，不能用 #[cfg(windows)] 判断目标平台；
    // 交叉编译到 Linux 时宿主也可能是 Windows。
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/icon/rustshot.ico");
    res.set("FileDescription", "RustShot 截图工具");
    res.set("ProductName", "RustShot");
    res.set("OriginalFilename", "rust_shot.exe");
    res.set_language(0x0804);

    if let Err(e) = res.compile() {
        println!("cargo:warning=exe icon skipped: {e}");
    }
}
