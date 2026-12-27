fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=assets/branding/bardwidth.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Match the numeric Windows version fields while preserving historical builds.
        let version = match env!("CARGO_PKG_VERSION_MAJOR") {
            "0" | "1" => env!("CARGO_PKG_VERSION"),
            _ => concat!(env!("CARGO_PKG_VERSION"), ".0"),
        };
        winresource::WindowsResource::new()
            .set_icon("assets/branding/bardwidth.ico")
            .set("ProductName", "Bardwidth")
            .set("ProductVersion", version)
            .set("FileVersion", version)
            .set("FileDescription", "Bardwidth")
            .set("OriginalFilename", "Bardwidth.exe")
            .set("InternalName", "bardwidth")
            .compile_for("bardwidth")
            .expect("Could not embed the Windows product and version information");
    }
}
