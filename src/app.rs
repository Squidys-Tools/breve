//! The app's wiring: opening the island, and connecting the threads and the tray icon to it.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use gpui::{App, Application, Bounds, Context, Entity, point, prelude::*, px, size};

use crate::basket::Basket;
use crate::config::Lens;
use crate::frame::{Frame, Glass, PEEK, open_glass};
use crate::log::LogErr;
use crate::settings::Setting;
use crate::tray::{self, TrayEvent};
use crate::win32::inbox::Delivery;
use crate::win32::sendto;
use crate::{
    Island, Mode, activity, autostart, config, headset, install, log, look, screenshot, state,
    update, win32,
};
use model::edge::EdgeZone;
use model::jiggle::JiggleConfig;
use model::tray_cause::TrayCause;

impl Island {
    pub(crate) fn on_tray(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        log(&format!("tray {event:?} (mode {:?})", self.mode));
        match event {
            TrayEvent::Toggle if self.mode == Mode::Tray => self.fold(cx),
            TrayEvent::Toggle => self.open_tray(TrayCause::Opened, cx),
            TrayEvent::Show => self.open_tray(TrayCause::Shelf, cx),
            // Out of the island's update: a new window must not be made while it is leased.
            TrayEvent::Menu { at, previous } => {
                let droplets = self.droplets.menu();
                cx.defer(move |cx| tray::menu::open(cx, at, previous, droplets))
            }
            TrayEvent::Clipboard(previous) => {
                cx.defer(move |cx| crate::clipboard::palette::show(cx, previous))
            }
            TrayEvent::Setting(setting, on) => {
                self.on_setting(setting, on, cx);
                self.settings.reload();
                cx.notify();
            }
            TrayEvent::OpenSettings => self.open_tray(TrayCause::Settings, cx),
            TrayEvent::OpenStore => self.open_store(cx),
            TrayEvent::Droplet(at, action) => {
                self.update_droplets(cx, |droplets, _, cx| droplets.chosen(at, action, cx))
            }
            TrayEvent::ClearShelf => self.clear_shelf(cx),
            TrayEvent::ShowBasket => {
                if let Some(basket) = self.basket.clone() {
                    basket.update(cx, |basket, cx| basket.show(cx));
                }
            }
            TrayEvent::AddHeadset => headset::report::start(),
            TrayEvent::Player => self.update_media(cx, |media, _, cx| {
                media.toggle_floating(cx);
                None
            }),
            TrayEvent::Update => update::restart(cx),
            TrayEvent::Quit => cx.quit(),
        }
    }

    /// Files renamed on disk (by Transform or the basket): their chips follow, where they were.
    pub(crate) fn follow_renames(
        &mut self,
        renamed: &[(PathBuf, PathBuf)],
        cx: &mut Context<Self>,
    ) {
        let mut moved = false;
        for (from, to) in renamed {
            if self.shelf.rename(from, to.clone()) {
                if let Some(icon) = self.icons.remove(from) {
                    self.icons.insert(to.clone(), icon);
                }
                moved = true;
            }
        }
        if moved {
            self.shelf_changed(cx);
        }
    }

    /// A setting was switched, from the menu or the settings page, and is saved already.
    pub(crate) fn on_setting(&mut self, setting: Setting, on: bool, cx: &mut Context<Self>) {
        log(&format!("setting {setting:?} {on}"));
        match setting {
            Setting::Black => {
                self.frame.set_black(on, cx);
                cx.notify();
                if let Some(basket) = self.basket.clone() {
                    basket.update(cx, |basket, cx| basket.set_black(on, cx));
                }
                self.update_media(cx, |media, _, cx| {
                    media.set_black(on, cx);
                    None
                });
            }
            Setting::LiveGlass => self.frame.set_live_lens(on),
            // Switched off, what is on screen goes now; on, the droplets' countdowns come back.
            Setting::LiveActivities => {
                let (live, now) = (self.droplets.live(), Instant::now());
                self.update_activities(cx, |activities| {
                    (activities.sync_countdowns(live, now)).or(Some(activity::Effect::Changed(now)))
                })
            }
            Setting::Autostart
            | Setting::SendTo
            | Setting::Clipboard
            | Setting::Screenshots
            | Setting::VolumeHud
            | Setting::LockHud
            | Setting::Updates
            | Setting::QuickConvert => {}
        }
    }

    /// A screenshot was saved: park it and open the tray, as for Send to.
    fn on_screenshot(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        log(&format!("screenshot {}", path.display()));
        self.on_sent(vec![path], cx);
    }

    /// The displays changed: hang from the primary monitor again, at its scale, and reveal from
    /// the top row above it.
    pub(crate) fn follow_displays(&mut self, cx: &mut Context<Self>) {
        let Some((anchor, scale)) = win32::displays::primary_top_center() else {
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
        win32::set_edge(edge_zone(anchor, scale));
        cx.notify();
    }

    /// Paths sent from Explorer's Send to (or given on the command line): park them and open
    /// the tray so they are seen to land.
    fn on_sent(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let added = self.add_paths(paths, cx);
        log(&format!("sent {added}"));
        self.open_tray(TrayCause::Dropped, cx);
    }

    fn on_delivery(&mut self, delivery: Delivery, cx: &mut Context<Self>) {
        log(&format!("inbox {delivery:?}"));
        match delivery {
            Delivery::Paths(paths) => self.on_sent(paths, cx),
            Delivery::Show => self.open_tray(TrayCause::Opened, cx),
            Delivery::Quit => cx.quit(),
        }
    }
}

/// The top row above the notch hanging from `anchor`, which reveals it.
fn edge_zone((center_x, top): (i32, i32), scale: f32) -> EdgeZone {
    EdgeZone::centered(center_x, top, (PEEK.0 * scale).round() as i32)
}

/// Hand each event from a thread's channel to a view (the island, the basket), on the UI
/// thread, until either side goes away.
pub(crate) fn forward<V: 'static, E: 'static>(
    cx: &mut App,
    island: &Entity<V>,
    events: async_channel::Receiver<E>,
    handle: fn(&mut V, E, &mut Context<V>),
) {
    let island = island.clone();
    cx.spawn(async move |cx| {
        while let Ok(event) = events.recv().await {
            if island
                .update(cx, |island, cx| handle(island, event, cx))
                .is_err()
            {
                break;
            }
        }
    })
    .detach();
}

pub fn run() {
    if install::uninstall_if_asked() || install::install_if_asked() {
        return;
    }
    let config = config::get();
    // An update's restart: the topsy it replaces lets go of the hooks, the tray icon and the
    // shelf's file first.
    if let Some(pid) = config.replaces {
        win32::process::wait_for_exit(pid);
    }
    match std::env::args_os().nth(1) {
        Some(arg) if arg == "--add-headset" => return headset::report::run(),
        Some(arg) if arg == "--check-selection" => return win32::explorer::check(),
        Some(_) | None => {}
    }
    // Explorer's Send to starts topsy with the selected paths: a topsy already running takes
    // them, and this one is done.
    let sent: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter_map(|arg| std::path::absolute(arg).ok())
        .collect();
    if !sent.is_empty() && win32::inbox::hand_off(sent.clone()) {
        return;
    }
    // Started again from Start or a launcher: the island already up is shown instead.
    if sent.is_empty() && win32::inbox::show() {
        return;
    }
    if update::install_downloaded() {
        return;
    }
    // Up before GPUI, so a second Send to during startup is buffered rather than missed.
    let inbox = win32::inbox::spawn();
    // The shelf comes back before the window opens, without touching the disk for its files
    // (a dead share would stall launch); `settle_restored` checks them in the background.
    let (persistence, saved_basket) = state::start(config.state.as_deref());
    log(&format!(
        "restored {} (basket {})",
        persistence.shelf.len(),
        saved_basket.shelf.len()
    ));
    let parked = (persistence.writer.is_some()).then(|| {
        (persistence.shelf.items().iter())
            .chain(saved_basket.shelf.items())
            .map(|item| item.path.clone())
            .collect()
    });
    // Beside the clipboard's folder; no watcher, no screenshots.
    let screenshots = (config.clipboard.as_deref())
        .and_then(Path::parent)
        .map(|dir| screenshot::start(dir.join("screenshots"), parked));
    let app = Application::new().with_assets(crate::icons::Assets);
    app.run(move |cx: &mut App| {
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

        let previous_foreground = win32::foreground_window();
        let glass = config.glass.unwrap_or(Glass::Blur);
        // A forced glass (the live checks) wins over the setting.
        let black = config.glass.is_none() && look::is_black();
        // Refused drags report here, so a tray or basket opened for a payload the island can't
        // take (the hook can't tell text from files) folds it away.
        let (refuse_tx, refuse_rx) = async_channel::bounded(4);
        let window = open_glass(
            cx,
            bounds,
            glass,
            black,
            Some(refuse_tx),
            previous_foreground,
            {
                move |hwnd, glass, backdrop, window, cx| {
                    let scale = window.scale_factor();
                    let backdrop = match (backdrop, hwnd) {
                        (Some(backdrop), Some(hwnd)) if config.lens != Lens::Off => {
                            let live = match config.lens {
                                Lens::Snapshot => false,
                                Lens::Live => true,
                                Lens::Setting | Lens::Off => look::is_live_lens(),
                            };
                            Some(backdrop.with_lens(hwnd, live, cx))
                        }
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
        // Without its window the island can't exist; there is nothing to run.
        let Some(island) = window
            .log_err()
            .and_then(|window| window.entity(cx).log_err())
        else {
            return cx.quit();
        };

        // The basket gets its window now, empty and click-through until a jiggle: made later,
        // its creation would take the foreground from the app being dragged out of.
        let (basket_refuse_tx, basket_refuse_rx) = async_channel::bounded(4);
        let tiny = Bounds::new(display_bounds.origin, size(px(1.0), px(1.0)));
        let weak = island.downgrade();
        let basket = open_glass(
            cx,
            tiny,
            glass,
            black,
            Some(basket_refuse_tx),
            previous_foreground,
            {
                move |hwnd, glass, backdrop, window, cx| {
                    let scale = window.scale_factor();
                    let frame = Frame::new(hwnd, scale, glass, black, backdrop).floating();
                    cx.new(|cx| {
                        // Moved by its handle: float from where it was put.
                        cx.observe_window_bounds(window, |basket: &mut Basket, _, cx| {
                            basket.follow_window(cx)
                        })
                        .detach();
                        // Renaming is the one time it holds the keyboard; a click away ends it.
                        cx.observe_window_activation(window, |basket: &mut Basket, window, cx| {
                            if !window.is_window_active() {
                                basket.deactivated(window, cx);
                            }
                        })
                        .detach();
                        Basket::new(hwnd, scale, frame, weak, saved_basket, cx)
                    })
                }
            },
        )
        .and_then(|window| window.entity(cx));
        let Some(basket) = basket.log_err() else {
            return cx.quit();
        };
        island.update(cx, |island, _| island.basket = Some(basket.clone()));
        forward(cx, &basket, basket_refuse_rx, Basket::on_drop_event);

        // The restored count reaches the tray icon's menu before the first shelf change.
        island.update(cx, |island, cx| {
            tray::set_shelf_count(island.shelf.len());
            // A tray it rests in (`TOPSY_IDLE=tray`) starts as one just opened, at its size.
            if island.mode == Mode::Tray {
                island.opened(cx);
            }
            island.fit_tray();
            island.settle_restored(cx);
        });
        basket.update(cx, |basket, cx| basket.settle_restored(cx));

        // However the app ends, the writer threads land the queued shelf and basket saves first,
        // and a zip or extraction underway is cancelled and cleaned up.
        {
            let island = island.clone();
            cx.on_app_quit(move |cx| {
                crate::archive::job::stop_all();
                let basket = island.update(cx, |island, _| {
                    if let Some(writer) = island.writer.take() {
                        writer.drain();
                    }
                    island.basket.clone()
                });
                if let Some(basket) = basket {
                    basket.update(cx, |basket, _| basket.drain_writer());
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
            if let Ok(exe) = std::env::current_exe() {
                // Only a nightly adopts a stale entry, so a scratch build (often in %TEMP%)
                // never becomes what Windows starts at sign-in.
                if update::STAMP.is_some() {
                    autostart::refresh(&exe);
                    sendto::refresh(&exe);
                }
                install::register(&exe);
            }
            forward(cx, &island, tray::spawn(), Island::on_tray);
            // However the app ends, don't leave a dead icon in the notification area.
            cx.on_app_quit(|_| {
                tray::remove();
                async {}
            })
            .detach();
        }

        forward(cx, &island, win32::escape::presses(), |island, (), cx| {
            island.fold(cx)
        });
        crate::now_playing::start(cx, &island, glass, black, previous_foreground);
        crate::hud::start(cx, &island);
        activity::start(cx, &island);
        island.update(cx, |island, cx| {
            island.update_droplets(cx, |droplets, _, cx| {
                droplets.launched(cx);
                None
            });
        });
        update::start(cx, &island);
        crate::quick_convert::start(cx, &island);
        forward(cx, &island, win32::hotkey::heard(), |island, heard, cx| {
            island.update_settings(cx, |state, _| state.heard(heard));
        });
        crate::welcome::start(cx, &island);
        if let Some(files) = config.transform.clone() {
            crate::transform::open(cx, &island, files);
        }
        let (shots, saved) = match screenshots {
            Some((shots, saved)) => (shots, Some(saved)),
            None => (async_channel::bounded(1).0, None),
        };
        if let Some(events) = crate::clipboard::start(config.clipboard.clone(), shots) {
            crate::clipboard::palette::listen(cx, events);
        }
        if let Some(saved) = saved {
            forward(cx, &island, saved, Island::on_screenshot);
        }

        // Real input: the global mouse hook reports jiggles, the top edge and button releases.
        let events = if config.no_hook {
            async_channel::bounded(1).1
        } else {
            let island = island.read(cx);
            let zone = (island.frame.anchor).map(|anchor| edge_zone(anchor, island.scale));
            win32::spawn_mouse_hook(JiggleConfig::default(), zone)
        };
        forward(cx, &island, win32::displays::changes(), |island, (), cx| {
            island.follow_displays(cx)
        });
        // Both hear the hook: the island the top edge, the basket the jiggle.
        let (island_hook, basket_hook) = (island.clone(), basket.clone());
        cx.spawn(async move |cx| {
            while let Ok(event) = events.recv().await {
                let heard = island_hook.update(cx, |island, cx| island.on_hook(event, cx));
                let basket = basket_hook.update(cx, |basket, cx| basket.on_hook(event, cx));
                if heard.is_err() || basket.is_err() {
                    break;
                }
            }
        })
        .detach();

        if config.demo {
            let demo_island = island.clone();
            cx.spawn(async move |cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(2500))
                        .await;
                    if demo_island
                        .update(cx, |i, cx| i.set_mode(Mode::Tray, cx))
                        .is_err()
                    {
                        break;
                    }
                    cx.background_executor()
                        .timer(Duration::from_millis(2500))
                        .await;
                    if demo_island
                        .update(cx, |i, cx| i.set_mode(i.rest, cx))
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }

        if let Some(after) = config.exit_after {
            cx.spawn(async move |cx| {
                cx.background_executor().timer(after).await;
                cx.update(|cx| cx.quit()).ok();
            })
            .detach();
        }
    });
}
