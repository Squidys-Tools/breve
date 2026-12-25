//! The `BREVE_*` switches (docs/operations/running.md), read once at startup. The rest of the app
//! asks [`get`] and never the environment, so a new switch is one field here and one row there.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use crate::frame::{Glass, Mode};
use model::player::Size;

/// A look for the arranging ring in clear glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrangeLook {
    Petals,
    Map,
}

/// The open notch's lens glass, as `BREVE_LENS` asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lens {
    /// As the *Live glass* setting says.
    Setting,
    Off,
    Snapshot,
    Live,
}

/// Whether the notch says where it is at launch, as `BREVE_WELCOME` asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Welcome {
    /// Only on a first launch, until it has been said once.
    FirstRun,
    /// Every launch, recording nothing.
    Forced,
    Never,
}

pub struct Config {
    /// `BREVE_LOG`: trace events to stderr, for the live checks.
    pub log: bool,
    /// `BREVE_GLASS=host|acrylic|tint|solid|clear`: force a fill. Any value also overrides the
    /// *Black notch* setting; an unknown one forces the default blur.
    pub glass: Option<Glass>,
    /// `BREVE_LENS=off|snapshot|live`: the open notch's lens glass, off, or forced to read the
    /// screen once or to follow it whatever the *Live glass* setting says. `off` also leaves the
    /// floating player without one.
    pub lens: Lens,
    /// What the island folds back to: `BREVE_IDLE=peek|open` keeps it down for the live checks,
    /// and without the mouse hook nothing could reveal it, so it peeks.
    pub rest: Mode,
    /// `BREVE_NO_HOOK`: no global mouse hook, to measure idle cost without hook traffic.
    pub no_hook: bool,
    /// `BREVE_NO_TRAY`: no notification-area icon.
    pub no_tray: bool,
    /// `BREVE_NO_MEDIA`: don't watch the system's media session (Now Playing).
    pub no_media: bool,
    /// `BREVE_NO_KEYS`: leave the volume keys to Windows, whatever the setting says.
    pub no_keys: bool,
    /// `BREVE_NO_LOCK_HUD`: no Caps Lock or Num Lock HUD, whatever the setting says.
    pub no_lock_hud: bool,
    /// `BREVE_NO_KITS`: no kits in the open notch, whatever the lineup says, so the live
    /// checks find the ledge where they expect it.
    pub no_kits: bool,
    /// `BREVE_NO_QUICK_CONVERT`: never register Quick convert's shortcut, whatever the setting says.
    pub no_quick_convert: bool,
    /// `BREVE_PLAYER=mini|player|expanded`: open the floating player at startup at this size,
    /// in the middle of the screen, leaving the saved one alone.
    pub player: Option<Size>,
    /// `BREVE_ARRANGE=map`: another look for the arranging ring in clear glass, to try.
    pub arrange: ArrangeLook,
    /// `BREVE_MAGNIFY=soft`: the magnifier's soft edge in place of its glass one, to compare.
    pub soft_magnifier: bool,
    /// `BREVE_DEMO`: open and fold on a timer, to watch the motion without a mouse.
    pub demo: bool,
    /// `BREVE_SLOW_MOTION`: the island's, the window switcher's and the arranging ring's
    /// springs run this many times slower, to record or judge the motion frame by frame. 1 is
    /// real time.
    pub slow_motion: f32,
    /// `BREVE_SEED=path;path`: files put on the ledge at startup.
    pub seed: Option<Vec<PathBuf>>,
    /// `BREVE_TRANSFORM=path;path`: open the Transform panel with these files at startup.
    pub transform: Option<Vec<PathBuf>>,
    /// `BREVE_CUTOUT=path;path`: remove these pictures' backgrounds at startup, as their
    /// right-click menu does, when the Remove background kit is on.
    pub cutout: Option<Vec<PathBuf>>,
    /// `BREVE_EXIT_AFTER_MS`: quit after this long.
    pub exit_after: Option<Duration>,
    /// `BREVE_STATE`: where the ledge is saved (the stash goes beside it); empty turns saving off.
    pub state: Option<OsString>,
    /// Where clipboard history is kept: `BREVE_CLIPBOARD` (empty: nowhere), else
    /// `%LOCALAPPDATA%\breve\clipboard`. A run with `BREVE_STATE` set is scripted and keeps
    /// none unless `BREVE_CLIPBOARD` says where, so a live check never writes the real history.
    pub clipboard: Option<PathBuf>,
    /// Where the launcher keeps its app list, icons, favorites, aliases and shortcuts:
    /// `BREVE_LAUNCHER`, else `%LOCALAPPDATA%\breve\launcher`, by the same rules.
    pub launcher: Option<PathBuf>,
    /// Where snippets are kept: `BREVE_SNIPPETS` (empty: nowhere), else
    /// `%LOCALAPPDATA%\breve\snippets.json`. As with the clipboard's, a run with `BREVE_STATE` set
    /// keeps none unless this says where.
    pub snippets: Option<PathBuf>,
    /// `BREVE_FAKE_DEVICE=slug[:power]`: show a headset connecting at startup, a catalog entry
    /// or a shape, with `80` or `L80,R75,C40` for its batteries.
    pub fake_device: Option<String>,
    /// `BREVE_FAKE_CAMERA=<image>`: the Camera kit shows this picture in place of a camera.
    pub fake_camera: Option<PathBuf>,
    /// `BREVE_REPLACES=<pid>`: set by an update's restart. This breve waits for that one to exit
    /// before it starts.
    pub replaces: Option<u32>,
    /// `BREVE_WELCOME=1|0`: say where the notch is at launch, every time, or never. Unset, only
    /// a first launch says it, and never an update's restart or a run with `BREVE_STATE` set,
    /// so a live check never meets it.
    pub welcome: Welcome,
    /// `BREVE_LOCK_PAM=<service>`: the PAM service the lock screen checks the password with, in
    /// place of `breve-lock` where the system has one and `login` where it doesn't.
    #[cfg(target_os = "linux")]
    pub lock_pam_service: Option<String>,
    /// `BREVE_X11`: run on X11 through XWayland even where Wayland could hang the island (Linux).
    #[cfg(target_os = "linux")]
    pub x11: bool,
}

pub const REPLACES: &str = "BREVE_REPLACES";
/// An update's restart from before the app was Breve sets this instead; a topsy updating itself
/// into a Breve hands its pid over with it.
const LEGACY_REPLACES: &str = "TOPSY_REPLACES";

impl Config {
    fn parse(var: impl Fn(&str) -> Option<OsString>) -> Self {
        let text = |name| var(name).and_then(|v| v.into_string().ok());
        let no_hook = var("BREVE_NO_HOOK").is_some();
        let kept = |switch, name| match var(switch) {
            Some(path) => (!path.is_empty()).then(|| path.into()),
            None if var("BREVE_STATE").is_some() => None,
            None => crate::os::data_home(&var).map(|d| d.join("breve").join(name)),
        };
        Self {
            log: var("BREVE_LOG").is_some(),
            glass: text("BREVE_GLASS").map(|v| match v.as_str() {
                "host" => Glass::HostBlur,
                "acrylic" => Glass::Acrylic,
                "tint" => Glass::Tint,
                "solid" => Glass::Solid,
                "clear" => Glass::Clear,
                _ => Glass::Blur,
            }),
            lens: match text("BREVE_LENS").as_deref() {
                Some("off") => Lens::Off,
                Some("snapshot") => Lens::Snapshot,
                Some("live") => Lens::Live,
                _ => Lens::Setting,
            },
            rest: match text("BREVE_IDLE").as_deref() {
                Some("peek") => Mode::Peek,
                Some("open") => Mode::Open,
                _ if no_hook => Mode::Peek,
                _ => Mode::Hidden,
            },
            no_hook,
            no_tray: var("BREVE_NO_TRAY").is_some(),
            no_media: var("BREVE_NO_MEDIA").is_some(),
            no_keys: var("BREVE_NO_KEYS").is_some(),
            no_lock_hud: var("BREVE_NO_LOCK_HUD").is_some(),
            no_kits: var("BREVE_NO_KITS").is_some(),
            no_quick_convert: var("BREVE_NO_QUICK_CONVERT").is_some(),
            player: text("BREVE_PLAYER").and_then(|v| Size::parse(&v)),
            arrange: match text("BREVE_ARRANGE").as_deref() {
                Some("map") => ArrangeLook::Map,
                Some(_) | None => ArrangeLook::Petals,
            },
            soft_magnifier: text("BREVE_MAGNIFY").as_deref() == Some("soft"),
            demo: var("BREVE_DEMO").is_some(),
            slow_motion: text("BREVE_SLOW_MOTION")
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| v.is_finite())
                .map_or(1.0, |v| v.max(1.0)),
            #[cfg(target_os = "linux")]
            x11: var("BREVE_X11").is_some(),
            seed: var("BREVE_SEED").map(|s| std::env::split_paths(&s).collect()),
            transform: var("BREVE_TRANSFORM").map(|s| std::env::split_paths(&s).collect()),
            cutout: var("BREVE_CUTOUT").map(|s| std::env::split_paths(&s).collect()),
            exit_after: text("BREVE_EXIT_AFTER_MS")
                .and_then(|v| v.parse().ok())
                .map(Duration::from_millis),
            clipboard: kept("BREVE_CLIPBOARD", "clipboard"),
            launcher: kept("BREVE_LAUNCHER", "launcher"),
            snippets: kept("BREVE_SNIPPETS", "snippets.json"),
            state: var("BREVE_STATE"),
            fake_device: text("BREVE_FAKE_DEVICE").filter(|v| !v.is_empty()),
            fake_camera: var("BREVE_FAKE_CAMERA")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from),
            replaces: text(REPLACES)
                .or_else(|| text(LEGACY_REPLACES))
                .and_then(|v| v.parse().ok()),
            welcome: match text("BREVE_WELCOME").as_deref() {
                Some("1") => Welcome::Forced,
                Some("0") => Welcome::Never,
                _ if var("BREVE_STATE").is_some()
                    || var(REPLACES).is_some()
                    || var(LEGACY_REPLACES).is_some() =>
                {
                    Welcome::Never
                }
                _ => Welcome::FirstRun,
            },
            #[cfg(target_os = "linux")]
            lock_pam_service: text("BREVE_LOCK_PAM").filter(|v| !v.is_empty()),
        }
    }
}

pub fn get() -> &'static Config {
    static CONFIG: OnceLock<Config> = OnceLock::new();
    CONFIG.get_or_init(|| Config::parse(|name| std::env::var_os(name)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use model::test_paths::host;

    fn config(vars: &[(&str, &str)]) -> Config {
        Config::parse(|name| {
            vars.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| OsString::from(v))
        })
    }

    #[test]
    fn nothing_set_is_the_real_app() {
        let c = config(&[]);
        assert_eq!(c.rest, Mode::Hidden);
        assert_eq!(c.glass, None);
        assert!(!c.no_hook && !c.no_tray && !c.no_media && !c.no_keys && !c.demo && !c.log);
        assert!(!c.no_kits && config(&[("BREVE_NO_KITS", "1")]).no_kits);
        assert!(config(&[("BREVE_NO_MEDIA", "1")]).no_media);
        assert!(!c.no_quick_convert && config(&[("BREVE_NO_QUICK_CONVERT", "1")]).no_quick_convert);
        assert!(!c.no_lock_hud && config(&[("BREVE_NO_LOCK_HUD", "1")]).no_lock_hud);
        assert!(c.seed.is_none() && c.exit_after.is_none() && c.state.is_none());
        let slow = |v: &str| config(&[("BREVE_SLOW_MOTION", v)]).slow_motion;
        assert_eq!(
            (c.slow_motion, slow("4"), slow("0.5"), slow("x")),
            (1.0, 4.0, 1.0, 1.0)
        );
        assert!(
            c.transform.is_none()
                && c.cutout.is_none()
                && c.replaces.is_none()
                && c.fake_device.is_none()
        );
        assert!(c.player.is_none() && c.fake_camera.is_none());
        let fake = config(&[("BREVE_FAKE_DEVICE", "buds:L80,R75")]).fake_device;
        assert_eq!(fake.as_deref(), Some("buds:L80,R75"));
        assert_eq!(config(&[("BREVE_PLAYER", "mini")]).player, Some(Size::Mini));
        assert_eq!(config(&[("BREVE_PLAYER", "huge")]).player, None);
        assert_eq!(config(&[("BREVE_REPLACES", "4242")]).replaces, Some(4242));
        assert_eq!(config(&[("TOPSY_REPLACES", "4242")]).replaces, Some(4242));
        #[cfg(target_os = "linux")]
        assert_eq!(
            config(&[("BREVE_LOCK_PAM", "other")])
                .lock_pam_service
                .as_deref(),
            Some("other")
        );
        assert_eq!(c.lens, Lens::Setting);
        assert_eq!(config(&[("BREVE_LENS", "off")]).lens, Lens::Off);
        assert_eq!(config(&[("BREVE_LENS", "live")]).lens, Lens::Live);
        assert_eq!(config(&[("BREVE_LENS", "bogus")]).lens, Lens::Setting);
    }

    #[test]
    fn scripted_runs_keep_no_user_data_unless_told_where() {
        #[cfg(windows)]
        let (home, data) = (
            ("LOCALAPPDATA", r"C:\Users\me\AppData\Local"),
            r"C:\Users\me\AppData\Local",
        );
        #[cfg(not(windows))]
        let (home, data) = (("HOME", "/home/me"), "/home/me/.local/share");
        assert_eq!(
            config(&[home]).clipboard,
            Some(PathBuf::from(data).join("breve").join("clipboard"))
        );
        assert_eq!(config(&[home, ("BREVE_STATE", "")]).clipboard, None);
        let snippets = |vars: &[(&str, &str)]| config(vars).snippets;
        assert_eq!(
            snippets(&[home]),
            Some(PathBuf::from(data).join("breve").join("snippets.json"))
        );
        assert_eq!(snippets(&[home, ("BREVE_STATE", "")]), None);
        assert_eq!(
            snippets(&[("BREVE_STATE", "x"), ("BREVE_SNIPPETS", "s.json")]),
            Some("s.json".into())
        );
        assert_eq!(config(&[home, ("BREVE_CLIPBOARD", "")]).clipboard, None);
        assert_eq!(
            config(&[home, ("BREVE_STATE", "x"), ("BREVE_CLIPBOARD", r"C:\t")]).clipboard,
            Some(PathBuf::from(r"C:\t"))
        );
        assert_eq!(
            config(&[home]).launcher,
            Some(PathBuf::from(data).join("breve").join("launcher"))
        );
        assert_eq!(config(&[home, ("BREVE_STATE", "")]).launcher, None);
        assert_eq!(
            config(&[home, ("BREVE_STATE", "x"), ("BREVE_LAUNCHER", r"C:\t")]).launcher,
            Some(PathBuf::from(r"C:\t"))
        );
    }

    #[test]
    fn only_a_real_first_launch_says_where_the_notch_is() {
        assert_eq!(config(&[]).welcome, Welcome::FirstRun);
        assert_eq!(
            config(&[("BREVE_REPLACES", "4242")]).welcome,
            Welcome::Never
        );
        assert_eq!(config(&[("BREVE_STATE", "")]).welcome, Welcome::Never);
        assert_eq!(config(&[("BREVE_WELCOME", "0")]).welcome, Welcome::Never);
        let forced = config(&[("BREVE_STATE", "x"), ("BREVE_WELCOME", "1")]);
        assert_eq!(forced.welcome, Welcome::Forced);
    }

    #[test]
    fn without_the_hook_the_notch_rests_at_peek_unless_told_otherwise() {
        assert_eq!(config(&[("BREVE_NO_HOOK", "1")]).rest, Mode::Peek);
        assert_eq!(
            config(&[("BREVE_NO_HOOK", "1"), ("BREVE_IDLE", "open")]).rest,
            Mode::Open
        );
        assert_eq!(config(&[("BREVE_IDLE", "bogus")]).rest, Mode::Hidden);
    }

    #[test]
    fn any_glass_value_forces_a_fill() {
        assert_eq!(config(&[("BREVE_GLASS", "tint")]).glass, Some(Glass::Tint));
        assert_eq!(config(&[("BREVE_GLASS", "blur")]).glass, Some(Glass::Blur));
        assert_eq!(
            config(&[("BREVE_GLASS", "host")]).glass,
            Some(Glass::HostBlur)
        );
        assert_eq!(config(&[("BREVE_GLASS", "")]).glass, Some(Glass::Blur));
    }

    #[test]
    fn exit_after_ignores_junk_and_seed_splits_paths() {
        assert_eq!(
            config(&[("BREVE_EXIT_AFTER_MS", "250")]).exit_after,
            Some(Duration::from_millis(250))
        );
        assert_eq!(config(&[("BREVE_EXIT_AFTER_MS", "soon")]).exit_after, None);
        let (a, b) = (host(r"C:\a.txt"), host(r"C:\b"));
        let list = std::env::join_paths([&a, &b]).unwrap();
        let seed = config(&[("BREVE_SEED", list.to_str().unwrap())])
            .seed
            .unwrap();
        assert_eq!(seed, [a, b]);
    }
}
