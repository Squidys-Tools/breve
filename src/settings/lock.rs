//! The settings page's Lock section: the lock screen's switch and what is behind it (Linux).
//! Elsewhere the section doesn't exist and these are empty.

#[cfg(not(target_os = "linux"))]
pub(crate) use elsewhere::pick_file;
#[cfg(target_os = "linux")]
pub(crate) use on_linux::pick_file;

#[cfg(not(target_os = "linux"))]
pub(super) use elsewhere::{HEIGHT, LockPage};
#[cfg(target_os = "linux")]
pub(super) use on_linux::{HEIGHT, LockPage};

#[cfg(target_os = "linux")]
mod on_linux {
    use std::path::Path;

    use gpui::{Context, Div, PathPromptOptions, div, prelude::*};
    use model::lock_background::{Background, Dim, FRAME_RATES, Kind, PAUSES};

    use crate::Island;
    use crate::lock::{self, Look};
    use crate::settings::Setting;
    use crate::settings::controls::{button, pressable, row, segments};
    use crate::settings::page::{Effect, State};

    /// Room for its six rows.
    pub(in crate::settings) const HEIGHT: f32 = 320.0;

    #[derive(Default)]
    pub(in crate::settings) struct LockPage {
        look: Look,
        /// The kind someone asked for while no file of it was chosen: the file dialog's answer
        /// is made into it.
        wanted: Option<Kind>,
    }

    impl State {
        pub(in crate::settings) fn reload_lock(&mut self) {
            self.lock.look = lock::saved_look();
        }

        pub(in crate::settings) fn lock_page(&self, cx: &mut Context<Island>) -> Div {
            let look = &self.lock.look;
            let kinds = Kind::ALL.map(|kind| (kind, kind.label().into()));
            let kind = segments(
                "lock-kind",
                kinds,
                look.background.kind(),
                cx,
                State::choose_kind,
            );
            let file = match &look.background {
                Background::Cover => "The player's cover, blurred".to_owned(),
                Background::Gradient(path) | Background::Photo(path) | Background::Video(path) => {
                    Path::new(path)
                        .file_name()
                        .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned())
                }
            };
            let choose = pressable(button("lock-file", "Choose…", false), cx, |state| {
                state.ask_file()
            });
            let dims = Dim::ALL.map(|dim| (dim, dim.label().into()));
            let dim = segments("lock-dim", dims, look.dim, cx, State::choose_dim);
            let mut rows = vec![
                self.switch_row(Setting::LockScreen, cx),
                row("Background", "What the clock sits over", kind),
                row("Picture or video", file, choose),
                row("Dimming", "Keeps the words readable", dim),
            ];
            if look.background.kind() == Kind::Video {
                let rates = FRAME_RATES.map(|rate| (rate, format!("{rate}").into()));
                let rate = segments("lock-rate", rates, look.rate, cx, State::choose_rate);
                let pauses = PAUSES.map(|minutes| (minutes, pause_label(minutes).into()));
                let pause = segments("lock-pause", pauses, look.pause, cx, State::choose_pause);
                rows.push(row(
                    "Frames a second",
                    "Fewer is lighter on the battery",
                    rate,
                ));
                rows.push(row(
                    "Hold still after",
                    "Until a key or the mouse moves",
                    pause,
                ));
            }
            div().flex().flex_col().children(rows)
        }

        fn choose_kind(&mut self, kind: Kind) -> Option<Effect> {
            let look = &self.lock.look;
            let background =
                Background::of_kind(kind, look.picture.as_deref(), look.video.as_deref());
            match background {
                Some(background) => self.set_background(background),
                None => {
                    self.lock.wanted = Some(kind);
                    Some(Effect::PickFile)
                }
            }
        }

        fn ask_file(&mut self) -> Option<Effect> {
            self.lock.wanted = None;
            Some(Effect::PickFile)
        }

        /// The file dialog's answer: `None` for no file.
        pub(in crate::settings) fn chose_file(&mut self, path: Option<&Path>) -> Option<Effect> {
            let wanted = self.lock.wanted.take();
            let path = path?.to_str()?;
            let background = self.lock.look.background.choosing(path, wanted);
            if background.kind() == Kind::Video {
                lock::fetch_ffmpeg();
            }
            self.set_background(background)
        }

        fn set_background(&mut self, background: Background) -> Option<Effect> {
            if let Err(err) = lock::set_background(&background) {
                eprintln!("breve: could not change the lock screen's background: {err}");
                return None;
            }
            self.reload_lock();
            Some(Effect::Redraw)
        }

        fn choose_dim(&mut self, dim: Dim) -> Option<Effect> {
            self.save_lock(lock::set_dim(dim), "dimming")
        }

        fn choose_rate(&mut self, rate: u32) -> Option<Effect> {
            self.save_lock(lock::set_rate(rate), "frame rate")
        }

        fn choose_pause(&mut self, minutes: u32) -> Option<Effect> {
            self.save_lock(lock::set_pause(minutes), "pause")
        }

        fn save_lock(&mut self, saved: std::io::Result<()>, what: &str) -> Option<Effect> {
            if let Err(err) = saved {
                eprintln!("breve: could not change the lock screen's {what}: {err}");
                return None;
            }
            self.reload_lock();
            Some(Effect::Redraw)
        }
    }

    fn pause_label(minutes: u32) -> String {
        match minutes {
            0 => "Never".to_owned(),
            minutes => format!("{minutes} min"),
        }
    }

    /// Asks for a picture or a video, in the system's dialog, and makes the background of it.
    pub(crate) fn pick_file(cx: &mut Context<Island>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose".into()),
        });
        cx.spawn(async move |this, cx| {
            let chosen = match answer.await {
                Ok(Ok(paths)) => paths.and_then(|paths| paths.into_iter().next()),
                Ok(Err(err)) => {
                    eprintln!("breve: the file dialog failed: {err}");
                    None
                }
                Err(_) => None,
            };
            this.update(cx, |island, cx| {
                island.update_settings(cx, |state, _| state.chose_file(chosen.as_deref()));
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(not(target_os = "linux"))]
mod elsewhere {
    use gpui::{Context, Div, div};

    use crate::Island;
    use crate::settings::page::State;

    pub(in crate::settings) const HEIGHT: f32 = 0.0;

    #[derive(Default)]
    pub(in crate::settings) struct LockPage;

    impl State {
        pub(in crate::settings) fn reload_lock(&mut self) {}

        pub(in crate::settings) fn lock_page(&self, _: &mut Context<Island>) -> Div {
            div()
        }
    }
}
