//! Embeds `assets/mado.ico` and Windows executable metadata into `mado.exe`.

fn main() {
    println!("cargo:rerun-if-changed=assets/mado.ico");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/mado.ico");
        res.set("ProductName", "Mado");
        res.set("FileDescription", "Mado");
        res.set("OriginalFilename", "mado.exe");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource failed to embed icon: {err}");
        }
    }
}
