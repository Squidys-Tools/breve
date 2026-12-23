//! The app's wiring: opening the island, and connecting the threads and the tray icon to it.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use gpui::{App, Bounds, Context, point, prelude::*, px, size};

pub(crate) use crate::forward::forward;
use crate::frame::{Frame, Glass, PEEK, open_glass, when_open};
use crate::log::LogErr;
use crate::os::{inbox::Delivery, sendto};
use crate::settings::Setting;
use crate::stash::Stash;
use crate::tray::{self, TrayEvent};
use crate::{
    Island, Mode, app_icon, autostart, command, config, glance, headset, install, log, look,
    migrate, os, state, update,
};

use model::{edge::EdgeZone, jiggle::JiggleConfig, open_cause::OpenCause, update::Check};

impl Island {
    pub(crate) fn on_tray(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        log(&format!("tray {event:?} (mode {:?})", self.mode));
        match event {
            TrayEvent::Toggle if self.mode == Mode::Open => self.fold(cx),
            TrayEvent::Toggle => self.open_tray(OpenCause::Opened, cx),
            TrayEvent::Show => self.open_tray(OpenCause::Ledge, cx),
            // Out of the island's update: a new window must not be made while it is leased.
            TrayEvent::Menu { at, previous } => {
                let kits = self.kits.menu();
                cx.defer(move |cx| tray::menu::open(cx, at, previous, kits))
            }
            TrayEvent::Clipboard(previous) => {
                cx.defer(move |cx| crate::clipboard::palette::show(cx, previous))
            }
            TrayEvent::Launcher(previous) => {
                cx.defer(move |cx| crate::launcher::palette::show(cx, previous))
            }
            TrayEvent::Setting(setting, on) => {
                self.on_setting(setting, on, cx);
                self.settings.reload();
                cx.notify();
            }
            TrayEvent::OpenSettings => self.open_tray(OpenCause::Settings, cx),
            TrayEvent::OpenStore => self.open_store(cx),
            TrayEvent::Kit(at, action) => {
                self.update_kits(cx, |kits, _, cx| kits.chosen(at, action, cx))
            }
            TrayEvent::ClearLedge => self.clear_ledge(cx),
            TrayEvent::ShowStash => {
                if let Some(stash) = self.stash.clone() {
                    stash.update(cx, |stash, cx| stash.show(cx));
                }
            }
            TrayEvent::Lock => {
                #[cfg(target_os = "linux")]
                crate::lock::start();
            }
            TrayEvent::AddHeadset => headset::report::start(),
            TrayEvent::Player => self.update_media(cx, |media, _, cx| {
                media.toggle_floating(cx);
                None
            }),
            TrayEvent::CheckUpdates => {
                if update::check_now() {
                    update::show(self, Check::Checking, cx);
                }
            }
            TrayEvent::Update => self.restart_into_update(cx),
            TrayEvent::Quit => cx.quit(),
        }
    }

    /// Files renamed on disk (by Transform or the stash): their chips follow, where they were.
    pub(crate) fn follow_renames(
        &mut self,
        renamed: &[(PathBuf, PathBuf)],
        cx: &mut Context<Self>,
    ) {
        let mut moved = false;
        for (from, to) in renamed {
            if self.ledge.rename(from, to.clone()) {
                if let Some(icon) = self.icons.remove(from) {
                    self.icons.insert(to.clone(), icon);
                }
                moved = true;
            }
        }
        if moved {
            self.ledge_changed(cx);
        }
    }

    /// A setting was switched, from the menu or the settings page, and is saved already.
    pub(crate) fn on_setting(&mut self, setting: Setting, on: bool, cx: &mut Context<Self>) {
        log(&format!("setting {setting:?} {on}"));
        match setting {
            // Frosted keeps each window's black as it is; either way every glass is drawn again.
            Setting::Black | Setting::Frosted => {
                let on = if setting == Setting::Black {
                    on
                } else {
                    self.frame.is_black()
                };
                self.frame.set_black(on, cx);
                cx.notify();
                if let Some(stash) = self.stash.clone() {
                    stash.update(cx, |stash, cx| stash.set_black(on, cx));
                }
                self.update_media(cx, |media, _, cx| {
                    media.set_black(on, cx);
                    None
                });
            }
            Setting::LiveGlass => self.frame.set_live_lens(on),
            // Switched off, what is on screen goes now; on, the kits' countdowns come back.
            Setting::Glance => {
                let (live, now) = (self.kits.live(), Instant::now());
                self.update_glances(cx, |glances| {
                    (glances.sync_countdowns(live, now)).or(Some(glance::Effect::Changed(now)))
                })
            }
            Setting::Clipboard => cx.defer(|cx| crate::launcher::shortcuts::arm(cx)),
            Setting::VolumeHud => self.update_hud(cx, |hud, _, cx| hud.listen(on, cx)),
            Setting::OpenOnHover
            | Setting::Autostart
            | Setting::SendTo
            | Setting::LockHud
            | Setting::Updates
            | Setting::QuickConvert
            | Setting::Snippets
            | Setting::Receive
            | Setting::LockScreen => {}
        }
    }

    /// The displays changed: hang from the primary monitor again, at its scale, and reveal from
    /// the top row above it.
    pub(crate) fn follow_displays(&mut self, cx: &mut Context<Self>) {
        let Some((anchor, scale)) = os::displays::primary_top_center() else {
            return;
        };
        if self.frame.anchor == Some(anchor) && self.scale == scale {
            return;
        }
        log(&format!(
            "displays changed: hanging from {anchor:?} at {scale}"
        ));
        self.scale = scale;
        self.frame.hang_from(anchor, scale);
        os::set_edge(edge_zone(anchor, scale));
        cx.notify();
    }

    /// Paths sent from Explorer's Send to (or given on the command line): park them and open
    /// the open notch so they are seen to land.
    fn on_sent(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let added = self.add_paths(paths, cx);
        log(&format!("sent {added}"));
        self.open_tray(OpenCause::Dropped, cx);
    }

    fn on_delivery(&mut self, delivery: Delivery, cx: &mut Context<Self>) {
        log(&format!("inbox {delivery:?}"));
        match delivery {
            Delivery::Paths(paths) => self.on_sent(paths, cx),
            Delivery::Show => self.open_tray(OpenCause::Opened, cx),
            Delivery::Quit => cx.quit(),
            Delivery::Command(command) => command.apply(self, cx),
        }
    }
}

/// The top row above the notch hanging from `anchor`, which reveals it.
fn edge_zone((center_x, top): (i32, i32), scale: f32) -> EdgeZone {
    EdgeZone::centered(center_x, top, (PEEK.0 * scale).round() as i32)
}

pub fn run() {
    if install::uninstall_if_asked() || install::install_if_asked() {
        return;
    }
    let config = config::get();
    match std::env::args_os().nth(1) {
        Some(arg) if arg == "--add-headset" => return headset::report::run(),
        Some(arg) if arg == "--check-selection" => return os::explorer::check(),
        #[cfg(target_os = "linux")]
        Some(arg) if arg == "--lock" => std::process::exit(crate::lock::run()),
        #[cfg(target_os = "linux")]
        Some(arg) if arg == "--lock-background" => {
            let words: Vec<String> = std::env::args().skip(2).collect();
            std::process::exit(crate::lock::choose_background(&words))
        }
        #[cfg(not(target_os = "linux"))]
        Some(arg) if arg == "--lock" || arg == "--lock-background" => {
            return eprintln!("breve: the lock screen is Linux only");
        }
        Some(arg) if arg == "--do" => std::process::exit(command::run(std::env::args_os().skip(2))),
        Some(_) | None => {}
    }
    // An update's restart: the breve it replaces lets go of the hooks, the tray icon and the
    // ledge's file first. After `--lock`, which inherits the variable and must never wait.
    if let Some(pid) = config.replaces {
        os::process::wait_for_exit(pid);
    }
    // A topsy install's settings, state and place move to Breve before anything reads them.
    if !migrate::run() {
        return;
    }
    look::load_material();
    // Explorer's Send to starts breve with the selected paths: a breve already running takes
    // them, and this one is done.
    let sent: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter_map(|arg| std::path::absolute(arg).ok())
        .collect();
    if !sent.is_empty() && os::inbox::hand_off(&sent) {
        return;
    }
    // Started again from Start or a launcher: the island already up is shown instead.
    if sent.is_empty() && os::inbox::show() {
        return;
    }
    if update::install_downloaded() {
        return;
    }
    // Up before GPUI, so a second Send to during startup is buffered rather than missed.
    let inbox = os::inbox::spawn();
    // The ledge comes back before the window opens, without touching the disk for its files
    // (a dead share would stall launch); `settle_restored` checks them in the background.
    let (persistence, saved_stash) = state::start(config.state.as_deref());
    log(&format!(
        "restored {} (stash {})",
        persistence.ledge.len(),
        saved_stash.ledge.len()
    ));
    let app = gpui_platform::application().with_assets(crate::icons::Assets);
    #[cfg(target_os = "linux")]
    let app = os::x11::windowing(app, config.x11);
    app.run(move |cx: &mut App| {
        os::attach(cx);
        let display = cx.primary_display();
        let display_bounds = display
            .as_ref()
            .map(|d| d.bounds())
            .unwrap_or_else(|| Bounds::new(point(px(0.0), px(0.0)), size(px(1920.0), px(1080.0))));
        // The window is the notch, top-centre of the primary display. It opens at the peek's
        // size and settles into its resting state on the first frame.
        let origin = point(
            display_bounds.origin.x + (display_bounds.size.width - px(PEEK.0)) / 2.0,
            display_bounds.origin.y,
        );
        let bounds = Bounds::new(origin, size(px(PEEK.0), px(PEEK.1)));

        let previous_foreground = os::foreground_window();
        let glass = config.glass.unwrap_or(Glass::Blur);
        // A forced glass (the live checks) wins over the setting.
        let black = config.glass.is_none() && look::is_black();
        // Refused drags report here, so an open notch or stash opened for a payload the island can't
        // take (the hook can't tell text from files) folds it away.
        let (refuse_tx, refuse_rx) = async_channel::bounded(4);
        let opening = open_glass(
            cx,
            bounds,
            glass,
            black,
            true,
            Some(refuse_tx),
            previous_foreground,
            {
                move |hwnd, glass, backdrop, window, cx| {
                    let scale = window.scale_factor();
                    let backdrop = match (backdrop, hwnd) {
                        (Some(backdrop), Some(hwnd)) => match look::lens() {
                            Some(live) => Some(backdrop.with_lens(hwnd, live, cx)),
                            None => Some(backdrop),
                        },
                        (backdrop, _) => backdrop,
                    };
                    let frame = Frame::new(hwnd, scale, glass, black, backdrop);
                    cx.new(move |cx| {
                        // A scale change reaches only the windows on that monitor, as a resize.
                        cx.observe_window_bounds(window, |island: &mut Island, window, cx| {
                            if window.scale_factor() != island.scale {
                                island.follow_displays(cx);
                            }
                        })
                        .detach();
                        Island::new(hwnd, scale, frame, persistence)
                    })
                }
            },
        );
        when_open(cx, opening, move |window, cx| {
            // Without its window the island can't exist; there is nothing to run.
            let Some(island) = window
                .log_err()
                .and_then(|window| window.entity(cx).log_err())
            else {
                return cx.quit();
            };

            // The stash gets its window now, empty and click-through until a jiggle: made later,
            // its creation would take the foreground from the app being dragged out of.
            let (stash_refuse_tx, stash_refuse_rx) = async_channel::bounded(4);
            let tiny = Bounds::new(display_bounds.origin, size(px(1.0), px(1.0)));
            let weak = island.downgrade();
            let opening = open_glass(
                cx,
                tiny,
                glass,
                black,
                false,
                Some(stash_refuse_tx),
                previous_foreground,
                {
                    move |hwnd, glass, backdrop, window, cx| {
                        let scale = window.scale_factor();
                        let frame = Frame::new(hwnd, scale, glass, black, backdrop).floating();
                        cx.new(|cx| {
                            // Moved by its handle: float from where it was put.
                            cx.observe_window_bounds(window, |stash: &mut Stash, _, cx| {
                                stash.follow_window(cx)
                            })
                            .detach();
                            // Renaming is the one time it holds the keyboard; a click away ends it.
                            cx.observe_window_activation(
                                window,
                                |stash: &mut Stash, window, cx| {
                                    if !window.is_window_active() {
                                        stash.deactivated(window, cx);
                                    }
                                },
                            )
                            .detach();
                            Stash::new(hwnd, scale, frame, weak, saved_stash, cx)
                        })
                    }
                },
            );
            when_open(cx, opening, move |stash, cx| {
                let Some(stash) = stash.and_then(|window| window.entity(cx)).log_err() else {
                    return cx.quit();
                };
                island.update(cx, |island, _| island.stash = Some(stash.clone()));
                crate::launcher::commands::set_island(cx, &island);
                crate::launcher::start(cx);
                forward(cx, &stash, stash_refuse_rx, Stash::on_drop_event);

                // The restored count reaches the tray icon's menu before the first ledge change.
                island.update(cx, |island, cx| {
                    tray::set_ledge_count(island.ledge.len());
                    // An open notch it rests in (`BREVE_IDLE=open`) starts as one just opened, at its size.
                    if island.mode == Mode::Open {
                        island.opened(cx);
                    }
                    island.fit_tray();
                    island.settle_restored(cx);
                });
                stash.update(cx, |stash, cx| stash.settle_restored(cx));

                // However the app ends, the writer threads land the queued ledge and stash saves first,
                // and a zip, extraction or file coming in is cancelled and cleaned up.
                {
                    let island = island.clone();
                    cx.on_app_quit(move |cx| {
                        crate::archive::job::stop_all();
                        crate::localsend::receive::stop();
                        let stash = island.update(cx, |island, _| {
                            if let Some(writer) = island.writer.take() {
                                writer.drain();
                            }
                            island.stash.clone()
                        });
                        if let Some(stash) = stash {
                            stash.update(cx, |stash, _| stash.drain_writer());
                        }
                        async {}
                    })
                    .detach();
                }

                // The wrapped drop target reports refusals while an external drag runs.
                forward(cx, &island, refuse_rx, Island::on_drop_event);

                // Lets a drag out be tested without first dragging in.
                if let Some(paths) = config.seed.clone() {
                    island.update(cx, |island, cx| {
                        let added = island.add_paths(paths, cx);
                        log(&format!("seeded {added}"));
                    });
                }

                forward(cx, &island, inbox, Island::on_delivery);
                if !sent.is_empty() {
                    island.update(cx, |island, cx| island.on_sent(sent, cx));
                }

                if !config.no_tray {
                    if let Ok(exe) = crate::exe::path() {
                        // Only a nightly adopts a stale entry, so a scratch build (often in %TEMP%)
                        // never becomes what Windows starts at sign-in.
                        if update::STAMP.is_some() {
                            autostart::refresh(&exe);
                            sendto::refresh(&exe);
                        }
                        install::register(&exe);
                        app_icon::show();
                    }
                    forward(cx, &island, tray::spawn(), Island::on_tray);
                    // However the app ends, don't leave a dead icon in the notification area.
                    cx.on_app_quit(|_| {
                        tray::remove();
                        async {}
                    })
                    .detach();
                }

                forward(cx, &island, os::escape::presses(), |island, (), cx| {
                    island.fold(cx)
                });
                crate::now_playing::start(cx, &island, glass, black, previous_foreground);
                crate::hud::start(cx, &island);
                glance::start(cx, &island);
                island.update(cx, |island, cx| {
                    island.update_kits(cx, |kits, _, cx| {
                        kits.launched(cx);
                        None
                    });
                });
                update::start(cx, &island);
                crate::quick_convert::start(cx, &island);
                crate::localsend::receive::start(cx, &island);
                #[cfg(target_os = "linux")]
                crate::lock::listen_if_enabled();
                forward(cx, &island, os::hotkey::heard(), |island, heard, cx| {
                    island.update_settings(cx, |state, cx| state.heard(heard, cx));
                });
                crate::welcome::start(cx, &island);
                if let Some(files) = config.transform.clone() {
                    crate::transform::open(cx, &island, files);
                }
                if let Some(files) = config.cutout.clone() {
                    island.update(cx, |island, cx| {
                        crate::kits::cutout::open(island, files, cx)
                    });
                }
                if let Some(events) = crate::clipboard::start(config.clipboard.clone()) {
                    crate::clipboard::palette::listen(cx, events);
                }

                // Real input: the global mouse hook reports jiggles, the top edge and button releases.
                let events = if config.no_hook {
                    async_channel::bounded(1).1
                } else {
                    let island = island.read(cx);
                    let zone = (island.frame.anchor).map(|anchor| edge_zone(anchor, island.scale));
                    os::spawn_mouse_hook(JiggleConfig::default(), zone)
                };
                forward(cx, &island, os::displays::changes(), |island, (), cx| {
                    island.follow_displays(cx)
                });
                // Both hear the hook: the island the top edge, the stash the jiggle.
                let (island_hook, stash_hook) = (island.clone(), stash.clone());
                cx.spawn(async move |cx| {
                    while let Ok(event) = events.recv().await {
                        island_hook.update(cx, |island, cx| island.on_hook(event, cx));
                        stash_hook.update(cx, |stash, cx| stash.on_hook(event, cx));
                    }
                })
                .detach();

                if config.demo {
                    let demo_island = island.clone();
                    cx.spawn(async move |cx| {
                        for open in [true, false].into_iter().cycle() {
                            cx.background_executor()
                                .timer(Duration::from_millis(2500))
                                .await;
                            demo_island.update(cx, |island, cx| {
                                let mode = if open { Mode::Open } else { island.rest };
                                island.set_mode(mode, cx)
                            });
                        }
                    })
                    .detach();
                }

                if let Some(after) = config.exit_after {
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(after).await;
                        cx.update(|cx| cx.quit());
                    })
                    .detach();
                }
            });
        });
    });
}
