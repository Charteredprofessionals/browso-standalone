fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "Browso")
            .set("FileDescription", "Browso Standalone Browser & Media Player")
            .set("ProductVersion", "1.0.0")
            .set("FileVersion", "1.0.0.0")
            .set("InternalName", "Browso.exe")
            .set("OriginalFilename", "Browso.exe");
        let ico = std::path::Path::new("../../assets/browso.ico");
        if ico.exists() {
            res.set_icon(ico.to_string_lossy().as_ref());
            println!("cargo:rerun-if-changed=../../assets/browso.ico");
        }
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource skipped: {e}");
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
