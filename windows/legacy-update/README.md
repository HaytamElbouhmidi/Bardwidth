# Legacy Windows update gate

Version 0.14.0 by Haytam Elbouhmidi, Mechanical Engineer.

`package_v013.rs` is an unchanged snapshot of `src/update/package.rs` from commit `a8e1e5783a181fa56f92f16f1c0a8c7c4d2fb350`, the published v0.13.0 updater implementation. Keep this fixture frozen. Its limits and accepted paths describe what existing users can actually install.

This small runner stages a ZIP with that exact parser and never executes the extracted files. The release workflow checks `Bardwidth-Windows-x64.zip` with it before publishing. The separate `Bardwidth-Windows-x64-full.zip` uses the v0.14 parser because it contains the music runtime and upstream notices.

```sh
cargo run --locked --manifest-path windows/legacy-update/Cargo.toml -- path/to/Bardwidth-Windows-x64.zip
cargo run --locked --manifest-path windows/legacy-update/Cargo.toml -- --full path/to/Bardwidth-Windows-x64-full.zip
```
