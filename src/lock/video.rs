//! A video behind the lock screen: FFmpeg plays it, looped, and hands over each frame at the
//! size a screen wants it.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use smithay_client_toolkit::reexports::calloop::channel::SyncSender;
use tiny_skia::{IntSize, Pixmap};

use crate::transform::video::FFMPEG;

/// A frame wider than this is decoded at this and enlarged by the painter.
const WIDEST: u32 = 1920;

/// The FFmpeg to play with: the one breve downloaded, else one on the path. The lock screen
/// never downloads; `breve --lock-background video` does, before it ever matters.
pub(super) fn program() -> Option<PathBuf> {
    let downloaded = FFMPEG.program().ok().filter(|path| path.is_file());
    downloaded.or_else(|| {
        let paths = std::env::var_os("PATH")?;
        std::env::split_paths(&paths)
            .map(|dir| dir.join("ffmpeg"))
            .find(|candidate| candidate.is_file())
    })
}

/// How large a screen's frames are decoded, for a screen of `width` by `height` pixels.
pub(super) fn frame_size(width: u32, height: u32) -> (u32, u32) {
    let shrink = (WIDEST as f32 / width.max(1) as f32).min(1.0);
    // Even sides, which the video formats want.
    let even = |side: f32| ((side * shrink) as u32 & !1).max(2);
    (even(width as f32), even(height as f32))
}

/// What to play, and how.
pub(super) struct Clip<'a> {
    pub ffmpeg: &'a Path,
    pub video: &'a Path,
    /// Frames a second.
    pub rate: u32,
    /// How dark the video is made (0 to 255).
    pub veil: u8,
}

/// Plays the clip at `size`, covering it, and sends each frame as `(player, frame)` until the
/// returned flag is set or the lock screen goes away: the pipe closes and FFmpeg ends with it.
pub(super) fn play(
    clip: &Clip,
    player: usize,
    size: (u32, u32),
    frames: SyncSender<(usize, Pixmap)>,
) -> io::Result<Arc<AtomicBool>> {
    let (width, height) = size;
    let Clip { rate, veil, .. } = *clip;
    // Dimming in YUV, before the picture is scaled and widened to RGBA: a third of the work.
    let keep = 1.0 - f32::from(veil) / 255.0;
    let filter = format!(
        "fps={rate},lutyuv=y=val*{keep:.3}:u=(val-128)*{keep:.3}+128:v=(val-128)*{keep:.3}+128,\
         scale={width}:{height}:force_original_aspect_ratio=increase:flags=bilinear,\
         crop={width}:{height}"
    );
    let mut child = Command::new(clip.ffmpeg)
        .args([
            "-nostdin",
            "-loglevel",
            "error",
            "-re",
            "-stream_loop",
            "-1",
            "-i",
        ])
        .arg(clip.video)
        .args(["-an", "-sn", "-dn", "-vf", &filter])
        .args(["-pix_fmt", "rgba", "-f", "rawvideo", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut pipe = child
        .stdout
        .take()
        .ok_or_else(|| io::Error::other("no pipe from FFmpeg"))?;
    let bytes = width as usize * height as usize * 4;
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    std::thread::Builder::new()
        .name("breve-lock-video".into())
        .spawn(move || {
            let Some(side) = IntSize::from_wh(width, height) else {
                return;
            };
            while !stopped.load(Ordering::Relaxed) {
                let mut frame = vec![0u8; bytes];
                if pipe.read_exact(&mut frame).is_err() {
                    break;
                }
                // The video is opaque, so what FFmpeg wrote is already premultiplied.
                let Some(pixmap) = Pixmap::from_vec(frame, side) else {
                    break;
                };
                if frames.send((player, pixmap)).is_err() {
                    break;
                }
            }
            if let Err(err) = child.kill() {
                eprintln!("breve: could not stop FFmpeg: {err}");
            }
            if let Err(err) = child.wait() {
                eprintln!("breve: FFmpeg wasn't waited for: {err}");
            }
        })?;
    Ok(stop)
}

#[cfg(test)]
mod tests {
    use super::frame_size;

    #[test]
    fn frames_are_small_enough_and_even() {
        assert_eq!(frame_size(1920, 1080), (1920, 1080));
        assert_eq!(frame_size(3840, 2160), (1920, 1080));
        assert_eq!(frame_size(1366, 768), (1366, 768));
        assert_eq!(frame_size(801, 601), (800, 600));
    }
}
