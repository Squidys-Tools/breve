//! How breve updates itself on Linux: an AppImage or a bare binary swaps its own file, and a package
//! is installed by the package manager that installed breve, as root through `pkexec`, which puts up
//! the desktop's own password prompt.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use crate::exe;
use model::update::{APPIMAGE, Installed, LINUX, Package, Way};

const PKEXEC: &str = "/usr/bin/pkexec";
/// `pkexec`'s exit code for a password prompt the user closed.
const DISMISSED: i32 = 126;

pub fn way() -> Way {
    static WAY: OnceLock<Way> = OnceLock::new();
    *WAY.get_or_init(|| {
        if std::env::current_exe().is_ok_and(|exe| exe::appimage(&exe).is_some()) {
            Way::Swap(APPIMAGE)
        } else if !exe::path().is_ok_and(|exe| exe.starts_with("/usr/bin")) {
            Way::Swap(LINUX)
        } else {
            match package(Path::new("/")) {
                Some(package)
                    if Path::new(PKEXEC).exists()
                        && installer(package, Path::new("/")).is_some() =>
                {
                    Way::Package(package)
                }
                Some(_) | None => Way::Page,
            }
        }
    })
}

/// The format breve was installed from, by which package manager's records under `root` name it. A
/// package under another name (someone's `breve-git`) isn't ours to replace, nor is one layered onto
/// an image-based system, whose `/usr` no package manager writes to.
fn package(root: &Path) -> Option<Package> {
    if root.join("run/ostree-booted").exists() {
        return None;
    }
    if root.join("var/lib/dpkg/info/breve.list").exists() {
        return Some(Package::Deb);
    }
    // pacman keeps a folder per package, `<name>-<version>-<release>`. Ours is `breve-bin`, from the
    // release's page or from the AUR.
    let pacman = fs::read_dir(root.join("var/lib/pacman/local"));
    let ours = pacman.into_iter().flatten().flatten().any(|entry| {
        let name = entry.file_name();
        let version = name
            .to_str()
            .and_then(|name| name.strip_prefix("breve-bin-"));
        version.is_some_and(|version| version.starts_with(|first: char| first.is_ascii_digit()))
    });
    if ours {
        return Some(Package::Arch);
    }
    // rpm's records are a database only rpm reads.
    let mut rpm = Command::new("rpm");
    rpm.arg("--root").arg(root).args(["-q", "breve"]);
    rpm.stdout(Stdio::null()).stderr(Stdio::null());
    rpm.status()
        .is_ok_and(|status| status.success())
        .then_some(Package::Rpm)
}

/// The command that installs a local file of `package`'s format over the one installed, answering its
/// own questions; the file goes last. `None` if the system has none.
fn installer(package: Package, root: &Path) -> Option<&'static [&'static str]> {
    let commands: &[&[&str]] = match package {
        // It waits for the system's own background updates rather than fail at their lock.
        Package::Deb => &[&[
            "/usr/bin/apt-get",
            "install",
            "-y",
            "-o",
            "DPkg::Lock::Timeout=120",
        ]],
        Package::Rpm => &[
            &["/usr/bin/dnf", "install", "-y"],
            &[
                "/usr/bin/zypper",
                "--non-interactive",
                "install",
                "--allow-unsigned-rpm",
            ],
        ],
        Package::Arch => &[&["/usr/bin/pacman", "-U", "--noconfirm"]],
    };
    commands
        .iter()
        .find(|command| root.join(command[0].trim_start_matches('/')).exists())
        .copied()
}

pub fn install_package(package: Package, file: &Path) -> io::Result<Installed> {
    let command = installer(package, Path::new("/")).ok_or(io::ErrorKind::Unsupported)?;
    as_admin(Command::new(PKEXEC), command, &[file])
}

/// Put `new` where `exe` is, in a folder only root writes to. `install` removes the old file rather
/// than write into it, so the breve running from it isn't disturbed.
pub fn swap_as_admin(new: &Path, exe: &Path) -> io::Result<Installed> {
    let command = ["/usr/bin/install", "-m755", "--"];
    as_admin(Command::new(PKEXEC), &command, &[new, exe])
}

/// Run `command` on `files` through `pkexec`. Without its text prompt, which would wait unseen in the
/// terminal breve was started from when the desktop has no prompt of its own.
fn as_admin(mut pkexec: Command, command: &[&str], files: &[&Path]) -> io::Result<Installed> {
    let output = pkexec
        .arg("--disable-internal-agent")
        .args(command)
        .args(files)
        .stdin(Stdio::null())
        .output()?;
    if output.status.success() {
        return Ok(Installed::Yes);
    }
    if output.status.code() == Some(DISMISSED) {
        return Ok(Installed::Dismissed);
    }
    let said = [output.stdout, output.stderr].concat();
    Err(io::Error::other(format!(
        "{} {}: {}",
        command[0],
        output.status,
        String::from_utf8_lossy(&said).trim()
    )))
}

pub fn make_runnable(exe: &Path) -> io::Result<()> {
    fs::set_permissions(exe, fs::Permissions::from_mode(0o755))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// An empty system to put package records in, removed when dropped.
    struct Root(PathBuf);

    impl Root {
        fn new(tag: &str) -> Self {
            let name = format!("breve-update-{}-{tag}", std::process::id());
            let root = Self(std::env::temp_dir().join(name));
            fs::create_dir_all(&root.0).unwrap();
            root
        }

        fn with(self, file: &str) -> Self {
            let file = self.0.join(file);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, "").unwrap();
            self
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn the_format_is_the_one_whose_records_name_breve() {
        let found = |tag, file: &str| package(&Root::new(tag).with(file).0);
        assert_eq!(
            found("deb", "var/lib/dpkg/info/breve.list"),
            Some(Package::Deb)
        );
        let arch = "var/lib/pacman/local/breve-bin-0.1.1nightly.20261222.59-1/desc";
        assert_eq!(found("arch", arch), Some(Package::Arch));
        let another = "var/lib/pacman/local/breve-git-0.1.1-1/desc";
        assert_eq!(found("another", another), None);
        let image = Root::new("image").with("run/ostree-booted");
        let image = image.with("var/lib/dpkg/info/breve.list");
        assert_eq!(package(&image.0), None);
    }

    #[test]
    fn an_rpm_is_installed_by_what_the_system_has() {
        let tool = |root: &Root| installer(Package::Rpm, &root.0).map(|command| command[0]);
        assert_eq!(tool(&Root::new("bare")), None);
        let suse = Root::new("suse").with("usr/bin/zypper");
        assert_eq!(tool(&suse), Some("/usr/bin/zypper"));
        let fedora = Root::new("fedora").with("usr/bin/dnf");
        assert_eq!(tool(&fedora), Some("/usr/bin/dnf"));
    }

    #[test]
    fn a_closed_prompt_is_not_a_failed_install() {
        // `sh` in pkexec's place: it takes the flag as `$0` and exits as told.
        let exits = |code: &str| {
            let mut pkexec = Command::new("sh");
            pkexec.args(["-c", &format!("echo why >&2; exit {code}")]);
            as_admin(pkexec, &["/usr/bin/true"], &[Path::new("/file")])
        };
        assert_eq!(exits("0").unwrap(), Installed::Yes);
        assert_eq!(exits("126").unwrap(), Installed::Dismissed);
        let err = exits("127").unwrap_err().to_string();
        assert!(err.contains("why"), "{err}");
    }
}
