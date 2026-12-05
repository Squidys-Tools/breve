//! Gives breve-setup.exe the app icon, a manifest, and the breve.exe it installs: the file named by
//! `BREVE_SETUP_PAYLOAD` (an absolute path), or nothing when it is unset, as in the gates.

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
/// administrator, and asks for one. breve installs for this user only.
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
    println!("cargo:rerun-if-env-changed=BREVE_SETUP_PAYLOAD");

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let payload = match std::env::var_os("BREVE_SETUP_PAYLOAD") {
        Some(path) => {
            let path = PathBuf::from(path);
            assert!(
                path.is_absolute(),
                "BREVE_SETUP_PAYLOAD must be an absolute path"
            );
            println!("cargo:rerun-if-changed={}", path.display());
            path
        }
        None => {
            let empty = out_dir.join("no-breve.exe");
            std::fs::write(&empty, []).expect("write an empty payload");
            empty
        }
    };
    println!("cargo:rustc-env=BREVE_PAYLOAD={}", payload.display());

    let mut res = res::icons();
    // Resource 1 is the manifest Windows reads when it starts the exe.
    res::resource(&mut res, RT_MANIFEST, 1, MANIFEST.as_bytes());
    res::version(&mut res, "Breve setup");
    res::link(&out_dir, "setup", &res);
}
