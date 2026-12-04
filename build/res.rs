//! Win32 resources for the build scripts of `topsy.exe` and `topsy-setup.exe`: written as a binary
//! `.res`, turned into an object by MinGW's `windres` and linked in. No `.rc` script, so no
//! preprocessor.

use std::path::Path;
use std::process::Command;

/// Resource id 1 is the icon Explorer shows for the exe, GPUI's windows load, and the tray icon
/// starts with; a release carries its light icon as 2 (`model::icon_choice`).
const ICON_SIZES: &[usize] = &[16, 20, 24, 32, 40, 48, 64, 256];
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

/// A `.res` holding the build's icons (`app_icon::resources`): a release's dark and light, or a
/// development build's blue one.
pub fn icons() -> Vec<u8> {
    println!("cargo:rerun-if-env-changed=TOPSY_RELEASE_VERSION");
    let release = std::env::var_os("TOPSY_RELEASE_VERSION").is_some();
    let mut out = Vec::new();
    resource(&mut out, 0, 0, &[]);
    for (group_id, style) in crate::app_icon::resources(release) {
        let mut group = vec![0, 0, 1, 0];
        group.extend_from_slice(&(ICON_SIZES.len() as u16).to_le_bytes());
        for (i, &size) in ICON_SIZES.iter().enumerate() {
            let image = dib(size, &crate::app_icon::app_icon(style, size));
            // Image ids share one namespace across groups.
            let id = group_id * 16 + i as u16;
            let side = if size >= 256 { 0 } else { size as u8 };
            group.extend_from_slice(&[side, side, 0, 0, 1, 0, 32, 0]);
            group.extend_from_slice(&(image.len() as u32).to_le_bytes());
            group.extend_from_slice(&id.to_le_bytes());
            resource(&mut out, RT_ICON, id, &image);
        }
        resource(&mut out, RT_GROUP_ICON, group_id, &group);
    }
    out
}

/// One `.res` entry with a numeric type and name, padded to a DWORD.
pub fn resource(out: &mut Vec<u8>, kind: u16, name: u16, data: &[u8]) {
    let header: [u32; 8] = [
        data.len() as u32,
        32,
        0xffff | (kind as u32) << 16,
        0xffff | (name as u32) << 16,
        0,
        // Moveable, pure, discardable; language neutral.
        0x1030,
        0,
        0,
    ];
    for word in header {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// An icon image as a DIB: a header with doubled height, the colour rows bottom-up, then an
/// all-clear AND mask (ignored when the colour has alpha, but its space is expected).
fn dib(size: usize, pixels: &[u8]) -> Vec<u8> {
    let mask_row = size.div_ceil(32) * 4;
    let mut out = Vec::new();
    for word in [40u32, size as u32, 2 * size as u32] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    out.extend_from_slice(&[1, 0, 32, 0]);
    let image_size = (size * size * 4 + mask_row * size) as u32;
    for word in [0u32, image_size, 0, 0, 0, 0] {
        out.extend_from_slice(&word.to_le_bytes());
    }
    for row in pixels.chunks(size * 4).rev() {
        out.extend_from_slice(row);
    }
    out.resize(out.len() + mask_row * size, 0);
    out
}

/// Write `res` as `<name>.res` in `out_dir`, turn it into an object and link it into every
/// target of the package, tests included, so a test can check a resource made it in.
pub fn link(out_dir: &Path, name: &str, res: &[u8]) {
    let file = out_dir.join(format!("{name}.res"));
    std::fs::write(&file, res).expect("write the .res");
    let obj = out_dir.join(format!("{name}-res.o"));
    let status = Command::new("windres")
        .args([
            "--input-format=res",
            "--output-format=coff",
            "--target=pe-x86-64",
        ])
        .arg("-i")
        .arg(&file)
        .arg("-o")
        .arg(&obj)
        .status();
    if !matches!(status, Ok(s) if s.success()) {
        panic!(
            "windres failed or is missing: it comes with MinGW-w64 gcc, which must be on PATH \
             (see docs/operations/building.md)"
        );
    }
    println!("cargo:rustc-link-arg={}", obj.display());
}
