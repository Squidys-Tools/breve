//! Updating a nightly build: which published release is newer than the one running, and where
//! its exe and checksum are. Asking GitHub and swapping the exe are the app's.

use std::fmt;

use serde::Deserialize;

/// The exe an install runs.
pub const EXE: &str = "breve.exe";
/// The exe a nightly carries, and the checksums beside it (`.github/workflows/nightly.yml`).
pub const PORTABLE: &str = "breve-portable.exe";
/// The Linux binary a nightly carries beside it.
pub const LINUX: &str = "breve-linux-x86_64";
/// The packages made of it (`scripts/package-linux.sh`).
pub const APPIMAGE: &str = "breve-linux-x86_64.AppImage";
pub const DEB: &str = "breve-linux-x86_64.deb";
pub const RPM: &str = "breve-linux-x86_64.rpm";
pub const ARCH: &str = "breve-linux-x86_64.pkg.tar.zst";
pub const SUMS: &str = "SHA256SUMS";
/// The signature of [`signed`] (`scripts/sign-release.sh`).
pub const SIGNATURE: &str = "SHA256SUMS.sig";

/// How a breve gets a newer one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// By swapping its own file for this one of the release's.
    Swap(&'static str),
    /// By having the package manager that installed it install the release's package over it.
    Package(Package),
    /// By hand, from the release's page: nothing here can install it.
    Page,
}

/// The package formats a release carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Package {
    Deb,
    Rpm,
    Arch,
}

impl Way {
    /// Whether breve installs the update itself, rather than send the user to its page.
    pub fn installs(self) -> bool {
        match self {
            Way::Swap(_) | Way::Package(_) => true,
            Way::Page => false,
        }
    }

    /// The release's file to download, if breve is to install it.
    pub fn asset(self) -> Option<&'static str> {
        match self {
            Way::Swap(file) => Some(file),
            Way::Package(Package::Deb) => Some(DEB),
            Way::Package(Package::Rpm) => Some(RPM),
            Way::Package(Package::Arch) => Some(ARCH),
            Way::Page => None,
        }
    }

    /// The folder downloads wait in. An AppImage, a bare binary and a package can't take each
    /// other's place, so each has its own.
    pub fn folder(self) -> &'static str {
        match self {
            Way::Swap(APPIMAGE) => "update-appimage",
            Way::Swap(_) | Way::Page => "update",
            Way::Package(_) => "update-package",
        }
    }

    /// What a downloaded copy's name ends in. apt and dnf tell a file from a package's name by it.
    fn extension(self) -> &'static str {
        match self {
            Way::Swap(_) | Way::Page => ".exe",
            Way::Package(Package::Deb) => ".deb",
            Way::Package(Package::Rpm) => ".rpm",
            Way::Package(Package::Arch) => ".pkg.tar.zst",
        }
    }
}

/// Where a check or an install the user asked for stands, while it has no update to offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Checking,
    UpToDate,
    Failed,
    /// A package manager is installing the update, which can ask for a password and take a while.
    Installing,
    InstallFailed,
}

/// What came of an install that didn't fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installed {
    Yes,
    /// The user closed the password prompt.
    Dismissed,
}

/// A nightly's version, `0.1.1-nightly.20261121.12`, ordered as nightlies come out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Nightly {
    base: (u32, u32, u32),
    date: u32,
    run: u32,
}

impl Nightly {
    /// A version or its tag (`v` first); `None` for anything that isn't a nightly.
    pub fn parse(version: &str) -> Option<Self> {
        let version = version.strip_prefix('v').unwrap_or(version);
        let (base, rest) = version.split_once("-nightly.")?;
        let (date, run) = rest.split_once('.')?;
        let mut parts = base.split('.').map(|part| part.parse().ok());
        let base = (parts.next()??, parts.next()??, parts.next()??);
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            base,
            date: date.parse().ok()?,
            run: run.parse().ok()?,
        })
    }

    /// Where a downloaded copy is kept until it is installed.
    pub fn file_name(self, way: Way) -> String {
        format!("breve-{self}{}", way.extension())
    }

    pub fn from_file_name(name: &str, way: Way) -> Option<Self> {
        Self::parse(name.strip_prefix("breve-")?.strip_suffix(way.extension())?)
    }

    /// Short enough for the HUD: `0.1.1 #12`.
    pub fn short(self) -> String {
        let (major, minor, patch) = self.base;
        format!("{major}.{minor}.{patch} #{}", self.run)
    }
}

impl fmt::Display for Nightly {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (major, minor, patch) = self.base;
        write!(
            f,
            "{major}.{minor}.{patch}-nightly.{}.{}",
            self.date, self.run
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub url: String,
    pub size: u64,
}

/// A newer nightly, with what to download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub version: Nightly,
    pub exe: Asset,
    pub sums: Asset,
    pub signature: Asset,
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<ReleaseAsset>,
}

#[derive(Deserialize)]
struct ReleaseAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// The newest published nightly in GitHub's release list newer than `current`, if one carries
/// `exe`, the checksums and their signature.
pub fn newest(releases: &[u8], current: Nightly, exe: &str) -> Option<Offer> {
    let releases: Vec<Release> = serde_json::from_slice(releases).ok()?;
    releases
        .into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let version = Nightly::parse(&release.tag_name).filter(|v| *v > current)?;
            let asset = |name: &str| {
                let found = release.assets.iter().find(|asset| asset.name == name)?;
                Some(Asset {
                    url: found.browser_download_url.clone(),
                    size: found.size,
                })
            };
            Some(Offer {
                version,
                exe: asset(exe)?,
                sums: asset(SUMS)?,
                signature: asset(SIGNATURE)?,
            })
        })
        .max_by_key(|offer| offer.version)
}

/// What a release's signature covers: the version it was made for, then its checksums. Without
/// the version, an old release's files could be published again as a newer one.
pub fn signed(version: Nightly, sums: &[u8]) -> Vec<u8> {
    [format!("breve {version}\n").as_bytes(), sums].concat()
}

/// `file`'s hash in a `sha256sum` listing (`<hex>  name`, or `<hex> *name` in binary mode).
pub fn sha256_of(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(' ')?;
        let name = name.trim_start().trim_start_matches('*');
        let hex = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        (name == file && hex).then(|| hash.to_ascii_lowercase())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nightly(version: &str) -> Nightly {
        Nightly::parse(version).expect("a nightly")
    }

    #[test]
    fn nightlies_order_by_base_then_date_then_run() {
        assert!(nightly("0.1.1-nightly.20261121.3") > nightly("0.1.1-nightly.20261120.9"));
        assert!(nightly("0.1.1-nightly.20261121.10") > nightly("0.1.1-nightly.20261121.9"));
        assert!(nightly("0.2.0-nightly.20261101.1") > nightly("0.1.9-nightly.20261130.50"));
        assert_eq!(
            nightly("v0.1.1-nightly.20261121.3"),
            nightly("0.1.1-nightly.20261121.3")
        );
        for not in [
            "0.1.0",
            "0.1-nightly.20261121.3",
            "0.1.1-preview.20261121.3",
            "v0.1.1-nightly.x.3",
            "",
        ] {
            assert_eq!(Nightly::parse(not), None, "{not}");
        }
    }

    #[test]
    fn a_nightly_round_trips_through_its_file_name() {
        let version = nightly("0.1.1-nightly.20261121.12");
        let exe = Way::Swap(PORTABLE);
        for (way, name) in [
            (exe, "breve-0.1.1-nightly.20261121.12.exe"),
            (
                Way::Package(Package::Deb),
                "breve-0.1.1-nightly.20261121.12.deb",
            ),
            (
                Way::Package(Package::Arch),
                "breve-0.1.1-nightly.20261121.12.pkg.tar.zst",
            ),
        ] {
            assert_eq!(version.file_name(way), name);
            assert_eq!(Nightly::from_file_name(name, way), Some(version));
        }
        assert_eq!(
            Nightly::from_file_name("breve-0.1.1-nightly.20261121.12.exe.part", exe),
            None
        );
        assert_eq!(version.short(), "0.1.1 #12");
    }

    fn release(tag: &str, draft: bool, assets: &[&str]) -> String {
        let assets: Vec<String> = assets
            .iter()
            .map(|name| {
                format!(
                    r#"{{"name":"{name}","size":7,"browser_download_url":"https://github.com/o/r/releases/download/{tag}/{name}"}}"#
                )
            })
            .collect();
        format!(
            r#"{{"tag_name":"{tag}","draft":{draft},"prerelease":true,"assets":[{}]}}"#,
            assets.join(",")
        )
    }

    #[test]
    fn the_newest_complete_published_nightly_is_offered() {
        let all = [PORTABLE, SUMS, SIGNATURE];
        let list = format!(
            "[{},{},{},{},{},{},{}]",
            release("v0.1.1-nightly.20261121.14", true, &all),
            release("v0.1.1-nightly.20261121.13", false, &[PORTABLE]),
            release("v0.1.1-nightly.20261121.15", false, &[EXE, SUMS, SIGNATURE]),
            release("v0.1.1-nightly.20261121.16", false, &[PORTABLE, SUMS]),
            release("v0.1.1-nightly.20261121.12", false, &all),
            release("v1.0.0", false, &all),
            release("v0.1.1-nightly.20261120.9", false, &all),
        );
        let offer = newest(
            list.as_bytes(),
            nightly("0.1.1-nightly.20261120.9"),
            PORTABLE,
        )
        .expect("an offer");
        assert_eq!(offer.version, nightly("0.1.1-nightly.20261121.12"));
        assert_eq!(
            offer.exe,
            Asset {
                url:
                    "https://github.com/o/r/releases/download/v0.1.1-nightly.20261121.12/breve-portable.exe"
                        .into(),
                size: 7
            }
        );
        assert!(offer.sums.url.ends_with("/SHA256SUMS"));
        assert!(offer.signature.url.ends_with("/SHA256SUMS.sig"));
        assert_eq!(
            newest(
                list.as_bytes(),
                nightly("0.1.1-nightly.20261121.12"),
                PORTABLE
            ),
            None
        );
        assert_eq!(
            newest(list.as_bytes(), nightly("0.1.1-nightly.20261120.9"), LINUX),
            None,
            "a nightly without this platform's binary is no update"
        );
        assert_eq!(
            newest(
                b"{\"message\":\"rate limited\"}",
                nightly("0.1.1-nightly.20261121.12"),
                PORTABLE
            ),
            None
        );
    }

    #[test]
    fn the_exe_hash_is_read_from_either_sha256sum_mode() {
        let hash = "73CB3858A687A8494CA3323053016282F3DAD39D42CF62CA4E79DDA2AAC7D9AC";
        let lower = hash.to_ascii_lowercase();
        assert_eq!(
            sha256_of(&format!("{hash}  breve-portable.exe\n"), PORTABLE),
            Some(lower.clone())
        );
        assert_eq!(
            sha256_of(&format!("{hash} *breve-portable.exe\r\n"), PORTABLE),
            Some(lower)
        );
        assert_eq!(sha256_of(&format!("{hash}  breve.exe\n"), PORTABLE), None);
        assert_eq!(sha256_of("abc  breve-portable.exe\n", PORTABLE), None);
    }
}
