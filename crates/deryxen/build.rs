fn main() {
    println!("cargo:rerun-if-changed=assets/deryxen.manifest");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    println!("cargo:rerun-if-env-changed=DERYXEN_SKIP_RESOURCE");

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }
    if std::env::var("DERYXEN_SKIP_RESOURCE").is_ok() {
        return;
    }
    let native = std::env::var("HOST").ok() == std::env::var("TARGET").ok();
    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set_manifest_file("assets/deryxen.manifest");
    res.set("ProductName", "Deryxen");
    res.set(
        "FileDescription",
        "Deryxen - Dock, Memory Cleaner and Battery Monitor",
    );
    res.set("CompanyName", "Deryxen");
    res.set("LegalCopyright", "Copyright (c) 2026 Ayush. MIT License.");
    res.set("OriginalFilename", "Deryxen.exe");
    res.set("FileVersion", env!("CARGO_PKG_VERSION"));
    res.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    if let Err(err) = res.compile() {
        if native {
            // A native Windows build must always carry its icon and manifest.
            panic!("Failed to compile Windows resources: {err}");
        } else {
            println!("cargo:warning=Cross build: Windows resources were not embedded: {err}");
        }
    }
}
