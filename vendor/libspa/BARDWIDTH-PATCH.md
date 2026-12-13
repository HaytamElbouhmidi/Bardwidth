# Bardwidth native SPA compatibility patch

Bardwidth patch version 0.14.0  
Haytam Elbouhmidi, Mechanical Engineer

## Upstream source

I retain libspa 0.10.1 and its MIT license. The crate archive came from [crates.io](https://crates.io/api/v1/crates/libspa/0.10.1/download).

- Crate SHA-256: `882f7427e7989dcc9d388b7f05c4630390a1d7696f9ffa469cd4a7a48f0b4c40`
- [Upstream repository](https://gitlab.freedesktop.org/pipewire/pipewire-rs)
- Upstream commit: `70b20f096ba1a9758101e254da605795a02a28c7`
- Path in that commit: `libspa`
- Unchanged LICENSE SHA-256: `c786d27ff72139f9c5dc2ff460c88fd59a6aed40be33c4d5e50bfaa2c1f43df6`

The copy retains the library sources, build script, manifests, README and LICENSE. `tests/pod.c` is retained because the upstream build script compiles it into a helper library. The separate upstream test target and examples are excluded. The application uses a Cargo path patch, while pipewire and libspa-sys remain at 0.10.1.

## Why this patch exists

Ubuntu 22.04 supplies PipeWire 0.3.48. Its native `spa_video_info_raw` has a signed 64-bit modifier and no flags field. Its `spa_meta_first` and `spa_meta_region_is_valid` are C macros, which do not appear as callable bindgen functions. Unmodified libspa 0.10.1 assumes later fields and inline functions and fails to compile against those headers.

This patch keeps the native headers, generated structure layout and matching runtime library. It does not substitute newer headers, hardcode byte offsets or raise the application's glibc baseline.

## Narrow changes

- `build.rs` compiles `compat/video_flags.c` against the pkg-config include paths used for native SPA. A successful probe enables `spa_video_has_flags`.
- `src/param/video/raw.rs` includes the flags initializer, getter, setter and Debug field only when that native capability exists. Unsupported flags have no setter on the older target. Modifier casts preserve the complete 64-bit pattern with either native signedness.
- `src/buffer/meta.rs` implements the exact native helper semantics with field access. A region is valid when both dimensions are nonzero. The first metadata item starts at `spa_meta.data`. Existing iterator bounds and other C shims are unchanged.
- The manifest omits the excluded standalone Rust test target. All upstream dependency versions and crate features are retained.

The application capture code, memory bounds, portal permission flow and frame handling are unchanged.

## Validation

Validation on the matching Ubuntu 22.04 PipeWire 0.3.48 headers and runtime passed full-target compilation, strict Clippy with `-D warnings`, both applicable native compatibility tests, and the complete application suite with 322 passed, 0 failed and 9 intentionally ignored external/runtime tests. Dynamic loader inspection confirmed the test binary resolves `libpipewire-0.3.so.0` from the extracted 0.3.48 runtime.

On the matching current PipeWire 1.4.2 headers and runtime, strict Clippy with `-D warnings` and all three native compatibility tests passed, including the flags getter/setter test that is unavailable on the older native structure. Targeted regressions cover high-bit and maximum-value modifier roundtrips, native flags capability and metadata iteration and region validity. Project formatting validation also passed.

The compatibility checks use matching Ubuntu 22.04 development and runtime packages at `0.3.48-1ubuntu3.2`, fetched from the official Ubuntu archive. A separate run uses the current local native headers and runtime. These checks establish compilation and bounded data handling. They do not substitute for a live compositor and desktop portal capture test.

The verification commands were `cargo check --locked --all-targets`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, and `cargo test --locked -p libspa --lib bardwidth_native -- --nocapture`, with pkg-config and the dynamic loader pointed at the matching native installation. The complete application suite was run on the 0.3.48 installation. The focused compatibility tests and strict compilation were repeated on 1.4.2. Source package hashes and exact counts are recorded in `BARDWIDTH-VALIDATION.json`.
