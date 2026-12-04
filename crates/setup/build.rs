//! Gives topsy-setup.exe the app icon, a manifest, and the topsy.exe it installs: the file named by
//! `TOPSY_SETUP_PAYLOAD` (an absolute path), or nothing when it is unset, as in the gates.

#![expect(
    clippy::expect_used,
    reason = "a build script reports failure by panicking"
)]

use std::path::PathBuf;

#[path = "../model/src/app_icon.rs"]
mod app_icon;
#[path = "../../build/res.rs"]
mod res;

const RT_MANIFEST: u16 = 24;
/// Without a manifest, Windows takes an exe named like an installer for one that needs an
/// administrator, and asks for one. topsy installs for this user only.
const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
</assembly>
"#;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../model/src/app_icon.rs");
    println!("cargo:rerun-if-changed=../../build/res.rs");
    println!("cargo:rerun-if-env-changed=TOPSY_SETUP_PAYLOAD");

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let payload = match std::env::var_os("TOPSY_SETUP_PAYLOAD") {
        Some(path) => {
            let path = PathBuf::from(path);
            assert!(
                path.is_absolute(),
                "TOPSY_SETUP_PAYLOAD must be an absolute path"
            );
            println!("cargo:rerun-if-changed={}", path.display());
            path
        }
        None => {
            let empty = out_dir.join("no-topsy.exe");
            std::fs::write(&empty, []).expect("write an empty payload");
            empty
        }
    };
    println!("cargo:rustc-env=TOPSY_PAYLOAD={}", payload.display());

    let mut res = res::icons();
    // Resource 1 is the manifest Windows reads when it starts the exe.
    res::resource(&mut res, RT_MANIFEST, 1, MANIFEST.as_bytes());
    res::version(&mut res, "Breve setup");
    res::link(&out_dir, "setup", &res);
}
