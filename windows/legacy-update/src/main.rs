//! Bardwidth v0.14.0 | Exercise the frozen v0.13 portable updater against a release ZIP.

#[path = "../../../src/update/package.rs"]
mod current;
#[path = "../package_v013.rs"]
mod package;

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let first = args
        .next()
        .ok_or("Pass the legacy Windows release ZIP path.")?;
    let full = first == "--full";
    let archive = if full {
        args.next()
            .ok_or("Pass the full Windows release ZIP path after --full.")?
    } else {
        first
    };
    if args.next().is_some() {
        return Err("Pass exactly one legacy Windows release ZIP path.".into());
    }
    let stage = tempfile::tempdir().map_err(|error| error.to_string())?;
    if full {
        let files = current::unpack(std::path::Path::new(&archive), stage.path())?;
        current::require_runtime(&files)?;
        println!(
            "The current updater verified {} full-package files.",
            files.len()
        );
    } else {
        let files = package::unpack(std::path::Path::new(&archive), stage.path())?;
        println!("The frozen v0.13 updater accepted {} files.", files.len());
    }
    Ok(())
}
