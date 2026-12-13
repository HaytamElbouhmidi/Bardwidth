// Bardwidth 0.14.0 | Preserve the installed SPA layout on Ubuntu 22.04.
use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=tests/pod.c");
    println!("cargo:rerun-if-changed=compat/video_flags.c");
    println!("cargo:rustc-check-cfg=cfg(spa_video_has_flags)");

    let libs = system_deps::Config::new()
        .probe()
        .expect("Cannot find libspa");
    let libspa = libs.get_by_name("libspa").unwrap();

    cc::Build::new()
        .file("tests/pod.c")
        .flag("-Wno-missing-field-initializers")
        .includes(&libspa.include_paths)
        .compile("pod");

    // Compile against the same native headers as bindgen, without replacing them.
    let compiler = cc::Build::new().get_compiler();
    let mut command = compiler.to_command();
    for include in &libspa.include_paths {
        command.arg("-I").arg(include);
        let header = include.join("spa/param/video/raw.h");
        if header.is_file() {
            println!("cargo:rerun-if-changed={}", header.display());
        }
    }
    let object = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("video_flags_probe.o");
    let probe = command
        .args(["-Werror", "-c", "compat/video_flags.c", "-o"])
        .arg(object)
        .output()
        .expect("Cannot probe the installed SPA video layout");
    if probe.status.success() {
        println!("cargo:rustc-cfg=spa_video_has_flags");
    }
}
