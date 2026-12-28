fn main() {
    if std::env::var_os("CARGO_CFG_TARGET_OS").as_deref() == Some(std::ffi::OsStr::new("windows")) {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app-icon.ico");
        res.set("ProductName", "Agent Skill Palette");
        res.set("FileDescription", "Portable Windows command palette for installed AI agent skills");
        res.set("CompanyName", "Lê Long");
        res.set("LegalCopyright", "Copyright (c) 2026 Lê Long — PolyForm Noncommercial 1.0.0");
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource compile skipped: {e}");
        }
    }
    println!("cargo:rerun-if-changed=assets/app-icon.ico");
}
