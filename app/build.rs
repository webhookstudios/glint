// Gives the Windows program its icon and file details. Nothing to do on other systems.
fn main() {
    println!("cargo:rerun-if-changed=../packaging/icons/glint.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../packaging/icons/glint.ico");
        res.set("ProductName", "Glint");
        res.set("FileDescription", "Glint");
        res.set("CompanyName", "webhookstudios");
        res.set("LegalCopyright", "webhookstudios. MIT.");
        if let Err(e) = res.compile() {
            println!("cargo:warning=No Windows icon: {e}");
        }
    }
}
