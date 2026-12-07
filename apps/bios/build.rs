//! Bios's icon inside the Windows programs, `bios.exe` and `bios-cli.exe` (`bios-cli` builds with
//! this same file).
//!
//! A Windows program's icon is a resource in its .exe. The Start Menu entry install.ps1 makes, a
//! taskbar button and Explorer all read it from there, and a program without one shows Windows's
//! blank one there whatever icon its window sets for itself at run time. The `.ico` is put together
//! here from the icon pictures in `crates/bios-ui/assets/icon/`, which are drawn from the mark
//! (`bios_ui::mark::icon`), so there is no second copy of the icon to keep in step. A Mac build,
//! and any other that is not for Windows, does nothing here.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The sizes in the `.ico`, from a title bar's 16 pixels to the 256 Explorer shows for large
/// icons: what Windows looks for at every display scale. Each is its own `icon_<px>.png`.
const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];

fn main() -> ExitCode {
    let Some(manifest) = std::env::var_os("CARGO_MANIFEST_DIR").map(PathBuf::from) else {
        eprintln!("build.rs: cargo did not say where the package is (CARGO_MANIFEST_DIR)");
        return ExitCode::FAILURE;
    };
    // Both packages sit in `apps/`, so the pictures are at the same place from either.
    let pictures = manifest.join("../../crates/bios-ui/assets/icon");
    for px in SIZES {
        println!("cargo::rerun-if-changed={}", pictures.join(format!("icon_{px}.png")).display());
    }
    // The target decides, not `cfg!(windows)`: this script runs on the machine doing the build.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return ExitCode::SUCCESS;
    }
    match embed(&pictures) {
        Ok(()) => ExitCode::SUCCESS,
        // From a Mac or Linux a Windows target is usually only checked (`cargo check --target
        // x86_64-pc-windows-msvc`), which links nothing, and the resource compiler is usually not
        // there (`llvm-rc` for msvc, mingw-w64's `windres` for gnu; with it the icon goes in as on
        // Windows). Said, not fatal, so the check still runs. A build on Windows, which is where
        // every published copy is made, stops instead: a Bios without its icon is not shipped.
        Err(Problem::Compiler(why)) if !cfg!(windows) => {
            println!("cargo::warning=this Windows build of {} has no icon: {why}", package());
            ExitCode::SUCCESS
        }
        Err(Problem::Compiler(why) | Problem::Icon(why)) => {
            eprintln!("build.rs: could not give {} its icon: {why}", package());
            ExitCode::FAILURE
        }
    }
}

enum Problem {
    /// The `.ico` could not be put together: a picture is missing or is not what it should be.
    Icon(String),
    /// The resource compiler (`rc.exe` from the Windows SDK, or `windres` for the GNU target)
    /// could not be found or failed.
    Compiler(String),
}

fn package() -> String {
    std::env::var("CARGO_PKG_NAME").unwrap_or_else(|_| "bios".to_string())
}

fn embed(pictures: &Path) -> Result<(), Problem> {
    let out = std::env::var_os("OUT_DIR").map(PathBuf::from).ok_or_else(|| Problem::Icon("cargo did not give an OUT_DIR".to_string()))?;
    let ico = out.join("bios.ico");
    std::fs::write(&ico, ico_from(pictures).map_err(Problem::Icon)?).map_err(|e| Problem::Icon(format!("{}: {e}", ico.display())))?;
    let ico = ico.to_str().ok_or_else(|| Problem::Icon(format!("{} is not a path the resource compiler can be given", ico.display())))?;

    let name = package();
    let mut resource = winresource::WindowsResource::new();
    // Icon 1 is the program's own icon: the first in the file is what Windows shows for it.
    resource.set_icon(ico);
    // The name Task Manager and "Open with" show, which would otherwise be the package's.
    resource.set("ProductName", "Bios");
    resource.set("FileDescription", if name == "bios-cli" { "Bios command line" } else { "Bios" });
    // Linked into this package's one program only, not its tests and examples.
    resource.compile_for(&name).map_err(|e| {
        Problem::Compiler(format!(
            "the resource compiler did not run ({e}). It is rc.exe from the Windows SDK, which Visual Studio's C++ build \
             tools install, or windres for the GNU target; RC_PATH or WINDRES names one outright"
        ))
    })
}

/// A Windows icon file holding each of [`SIZES`], each picture stored as the PNG it already is,
/// which every Windows since Vista reads.
fn ico_from(pictures: &Path) -> Result<Vec<u8>, String> {
    let mut images = Vec::new();
    for px in SIZES {
        let path = pictures.join(format!("icon_{px}.png"));
        let png = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        match png_header(&png) {
            Some((width, height, 8, 6)) if (width, height) == (px, px) => images.push((px, png)),
            Some((width, height, depth, colour)) => {
                return Err(format!("{} is {width}×{height}, {depth}-bit colour type {colour}; an icon needs {px}×{px}, 8-bit RGBA", path.display()));
            }
            None => return Err(format!("{} is not a PNG", path.display())),
        }
    }
    let count = u16::try_from(images.len()).map_err(|_| "too many pictures for one icon".to_string())?;
    // ICONDIR, then one 16-byte ICONDIRENTRY per picture, then the pictures in the same order.
    let mut ico = Vec::new();
    ico.extend(0u16.to_le_bytes());
    ico.extend(1u16.to_le_bytes());
    ico.extend(count.to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (px, png) in &images {
        // A width or height of 256 is written as 0.
        let side = u8::try_from(*px).unwrap_or(0);
        ico.extend([side, side, 0, 0]);
        ico.extend(1u16.to_le_bytes());
        ico.extend(32u16.to_le_bytes());
        ico.extend(u32::try_from(png.len()).map_err(|_| "a picture too large for an icon".to_string())?.to_le_bytes());
        ico.extend(u32::try_from(offset).map_err(|_| "pictures too large for an icon".to_string())?.to_le_bytes());
        offset += png.len();
    }
    for (_, png) in images {
        ico.extend(png);
    }
    Ok(ico)
}

/// A PNG's width, height, bit depth and colour type, from its IHDR, which comes first.
fn png_header(png: &[u8]) -> Option<(u32, u32, u8, u8)> {
    if png.get(..8)? != b"\x89PNG\r\n\x1a\n" || png.get(12..16)? != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(png.get(16..20)?.try_into().ok()?);
    let height = u32::from_be_bytes(png.get(20..24)?.try_into().ok()?);
    Some((width, height, *png.get(24)?, *png.get(25)?))
}
