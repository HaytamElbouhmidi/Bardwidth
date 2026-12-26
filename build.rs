fn main() {
    println!("cargo:rerun-if-changed=Cargo.toml");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Use the application version from Cargo for both Windows version fields.
        winresource::WindowsResource::new()
            .set("ProductName", "Bardwidth")
            .set("FileDescription", "Bardwidth")
            .set("OriginalFilename", "Bardwidth.exe")
            .set("InternalName", "bardwidth")
            .compile_for("bardwidth")
            .expect("Could not embed the Windows product and version information");
    }
}
