//! Where each system keeps what Cleaner may move: folders of caches and temporary files that
//! their apps fill again. The OS layer reads the roots from the environment; the rules are here.

use std::path::{Path, PathBuf};

use super::Category;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    Linux,
}

/// The folders the places hang from.
#[derive(Clone, Debug)]
pub struct Roots {
    pub home: PathBuf,
    /// Windows' `%LOCALAPPDATA%`; unused on Linux.
    pub local: PathBuf,
    /// Windows' `%TEMP%`; unused on Linux.
    pub temp: PathBuf,
}

/// A folder whose entries are places of their own, but for the ones named in `skip`. A `*` in the
/// path stands for every folder at that level (a browser's profiles). The folder itself stays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub category: Category,
    pub path: PathBuf,
    pub skip: Vec<&'static str>,
}

/// What Cleaner looks in on `system`.
pub fn targets(system: System, roots: &Roots) -> Vec<Target> {
    match system {
        System::Windows => windows(roots),
        System::Linux => linux(roots),
    }
}

fn target(category: Category, path: &Path, parts: &[&str]) -> Target {
    Target {
        category,
        path: parts
            .iter()
            .fold(path.to_path_buf(), |path, part| path.join(part)),
        skip: Vec::new(),
    }
}

fn windows(roots: &Roots) -> Vec<Target> {
    let local = |category, parts: &[&str]| target(category, &roots.local, parts);
    let mut targets = vec![
        target(Category::Temp, &roots.temp, &[]),
        local(Category::Temp, &["CrashDumps"]),
        local(
            Category::Temp,
            &["Microsoft", "Windows", "WER", "ReportArchive"],
        ),
        local(Category::Caches, &["Microsoft", "Windows", "INetCache"]),
        local(Category::Caches, &["D3DSCache"]),
        local(Category::Caches, &["NVIDIA", "DXCache"]),
        local(Category::Caches, &["NVIDIA", "GLCache"]),
        local(Category::Caches, &["AMD", "DxCache"]),
        local(Category::Developer, &["npm-cache"]),
        local(Category::Developer, &["pip", "Cache"]),
        local(Category::Developer, &["NuGet", "v3-cache"]),
        local(Category::Developer, &["Yarn", "Cache"]),
        local(Category::Developer, &["go-build"]),
        local(Category::Developer, &["uv", "cache"]),
        target(
            Category::Developer,
            &roots.home,
            &[".cargo", "registry", "cache"],
        ),
        target(Category::Developer, &roots.home, &[".gradle", "caches"]),
    ];
    for browser in [
        &["Google", "Chrome"][..],
        &["Microsoft", "Edge"],
        &["BraveSoftware", "Brave-Browser"],
        &["Vivaldi"],
    ] {
        for cache in ["Cache", "Code Cache", "GPUCache"] {
            let mut parts = browser.to_vec();
            parts.extend(["User Data", "*", cache]);
            targets.push(local(Category::Browsers, &parts));
        }
    }
    targets.push(local(
        Category::Browsers,
        &["Mozilla", "Firefox", "Profiles", "*", "cache2"],
    ));
    targets
}

/// Folders in `~/.cache` that belong to a category of their own, and so are not "App caches".
const BROWSER_CACHES: [&str; 8] = [
    "google-chrome",
    "chromium",
    "BraveSoftware",
    "microsoft-edge",
    "vivaldi",
    "opera",
    "mozilla",
    "falkon",
];
const DEVELOPER_CACHES: [&str; 4] = ["pip", "yarn", "go-build", "electron"];
/// Breve's own cache is never cleaned.
const SPARED: [&str; 1] = ["breve"];
/// JetBrains IDEs and Android Studio (under `Google`) keep Local History among their caches.
const LOCAL_HISTORY: [&str; 2] = ["JetBrains", "Google"];
fn linux(roots: &Roots) -> Vec<Target> {
    let cache = roots.home.join(".cache");
    let mut targets = vec![
        Target {
            category: Category::Caches,
            path: cache.clone(),
            skip: [
                &BROWSER_CACHES[..],
                &DEVELOPER_CACHES,
                &SPARED,
                &LOCAL_HISTORY,
            ]
            .concat(),
        },
        Target {
            skip: LOCAL_HISTORY.to_vec(),
            ..target(
                Category::Caches,
                &roots.home,
                &[".var", "app", "*", "cache"],
            )
        },
    ];
    for name in BROWSER_CACHES {
        targets.push(target(Category::Browsers, &cache, &[name]));
    }
    for name in DEVELOPER_CACHES {
        targets.push(target(Category::Developer, &cache, &[name]));
    }
    targets.extend([
        target(Category::Developer, &roots.home, &[".npm", "_cacache"]),
        target(
            Category::Developer,
            &roots.home,
            &[".cargo", "registry", "cache"],
        ),
        target(Category::Developer, &roots.home, &[".gradle", "caches"]),
    ]);
    targets
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roots() -> Roots {
        Roots {
            home: PathBuf::from("/home/ana"),
            local: PathBuf::from("/home/ana/AppData/Local"),
            temp: PathBuf::from("/home/ana/AppData/Local/Temp"),
        }
    }

    #[test]
    fn every_cache_folder_with_a_category_of_its_own_is_left_out_of_app_caches() {
        let roots = roots();
        let all = linux(&roots);
        let app_caches = &all[0];
        assert_eq!(app_caches.path, roots.home.join(".cache"));
        for target in &all[1..] {
            if target.path.parent() == Some(&roots.home.join(".cache")) {
                let name = target.path.file_name().and_then(|name| name.to_str());
                assert!(
                    name.is_some_and(|name| app_caches.skip.contains(&name)),
                    "{} would be cleaned twice",
                    target.path.display()
                );
            }
        }
        assert!(app_caches.skip.contains(&SPARED[0]));
    }

    #[test]
    fn ide_folders_holding_local_history_are_never_app_caches() {
        let roots = roots();
        let app_caches: Vec<Target> = (linux(&roots).into_iter())
            .filter(|target| target.category == Category::Caches)
            .collect();
        assert_eq!(app_caches.len(), 2, "~/.cache and Flatpak's");
        for target in app_caches {
            for name in LOCAL_HISTORY {
                assert!(target.skip.contains(&name), "{name} in {:?}", target.path);
            }
        }
    }

    #[test]
    fn every_target_is_deep_enough_to_be_removable_under_a_real_home() {
        for system in [System::Windows, System::Linux] {
            for target in targets(system, &roots()) {
                let folders = target.path.components().count();
                assert!(folders >= 4, "{} is too shallow", target.path.display());
            }
        }
    }

    #[test]
    fn browser_profiles_are_a_wildcard_and_nothing_else_is() {
        let windows = windows(&roots());
        let wild = windows
            .iter()
            .filter(|target| target.path.components().any(|part| part.as_os_str() == "*"))
            .count();
        assert_eq!(wild, 13);
        assert!(
            windows
                .iter()
                .filter(|target| target.category != Category::Browsers)
                .all(|target| !target.path.to_string_lossy().contains('*'))
        );
    }
}
