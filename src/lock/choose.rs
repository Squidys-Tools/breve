//! `breve --lock-background`: choosing what is behind the lock screen from the command line.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use model::lock_background::Background;

use super::background::{colours, photo};
use super::{look, video};
use crate::log::LogErr;
use crate::transform::video as tools;

const USAGE: &str = "usage: breve --lock-background cover
       breve --lock-background gradient|photo|video <file>";

/// `breve --lock-background ...`: checks the file, then saves the choice. The exit code.
pub(crate) fn run(args: &[String]) -> i32 {
    match choose(args) {
        Ok(message) => {
            println!("{message}");
            0
        }
        Err(message) => {
            eprintln!("breve: {message}");
            2
        }
    }
}

fn choose(args: &[String]) -> Result<String, String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let background = match words.as_slice() {
        ["cover"] => Background::Cover,
        [kind @ ("gradient" | "photo" | "video"), file] => {
            let path = std::path::absolute(file)
                .map_err(|err| format!("{file}: {err}"))?
                .to_string_lossy()
                .into_owned();
            check(kind, Path::new(&path))?;
            match *kind {
                "gradient" => Background::Gradient(path),
                "photo" => Background::Photo(path),
                _ => Background::Video(path),
            }
        }
        _ => return Err(USAGE.to_owned()),
    };
    look::set_background(&background).map_err(|err| format!("could not save the choice: {err}"))?;
    Ok(match background {
        Background::Cover => "the lock screen shows the player's cover".to_owned(),
        Background::Gradient(path) => format!("the lock screen has a gradient from {path}"),
        Background::Photo(path) => format!("the lock screen shows {path}"),
        Background::Video(path) => format!("the lock screen plays {path}"),
    })
}

/// Reads the file the way the lock screen will, so a bad one is found now and not at the lock.
fn check(kind: &str, path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("{} isn't a file", path.display()));
    }
    if kind == "video" {
        return ready_ffmpeg();
    }
    let image = photo(path).map_err(|err| format!("{}: {err}", path.display()))?;
    if kind == "gradient" {
        // Picking the colours is the part that can't fail; the preview is for the person.
        let [first, ..] = colours(&image);
        println!(
            "main colour: #{:02x}{:02x}{:02x}",
            first[0], first[1], first[2]
        );
    }
    Ok(())
}

/// Starts getting FFmpeg, if it isn't here, so it is there by the time a video is wanted.
pub(crate) fn fetch_ffmpeg() {
    if video::program().is_some() {
        return;
    }
    let fetching = std::thread::Builder::new()
        .name("breve-lock-ffmpeg".into())
        .spawn(|| {
            tools::prepare(&|_| {}, &AtomicBool::new(false)).log_err();
        });
    fetching.map(drop).log_err();
}

/// FFmpeg is downloaded here, once, so that locking never waits on the network.
fn ready_ffmpeg() -> Result<(), String> {
    if video::program().is_some() {
        return Ok(());
    }
    println!("downloading FFmpeg, once");
    tools::prepare(
        &|fraction| println!("  {:.0}%", fraction * 100.0),
        &AtomicBool::new(false),
    )
    .map_err(|err| format!("could not get FFmpeg: {err}"))?;
    if video::program().is_none() {
        return Err("FFmpeg is still missing".to_owned());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::choose;

    #[test]
    fn the_words_must_make_a_choice() {
        for words in [
            vec![],
            vec!["photo"],
            vec!["cover", "x"],
            vec!["slides", "x"],
        ] {
            let words: Vec<String> = words.into_iter().map(str::to_owned).collect();
            assert!(choose(&words).is_err(), "{words:?}");
        }
    }

    #[test]
    fn a_file_that_is_not_there_is_refused() {
        let words = ["video".to_owned(), "/no/such/file.mp4".to_owned()];
        assert!(choose(&words).unwrap_err().contains("isn't a file"));
    }
}
