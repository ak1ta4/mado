//! Embeds `assets/akita-shell.ico` and Windows executable metadata into `akita-shell.exe`.

fn main() {
    println!("cargo:rerun-if-changed=assets/akita-shell.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/akita-shell.ico");
        res.set("ProductName", "Akita Shell");
        res.set("FileDescription", "Akita Shell — Native Windows 11 Desktop Shell");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource failed to embed icon: {err}");
        }
    }
}
