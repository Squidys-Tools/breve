//! What a kit is to the rest of breve: the moments it hears and the surfaces it may fill
//! ([`Kit`]), its card and its stage, and the [`Effect`]s it may ask of the island.

use std::any::Any;
use std::path::PathBuf;

use gpui::{AnyElement, Context};

use super::PeekLine;
use crate::Island;
use crate::icons::Icon;
use model::glance::{Glance, Key};
use model::kit_options::Values;
use model::ledge::Item;
use model::media;

/// One kit. Every method has a default, so a kit implements only the moments and the
/// surfaces it uses. It is made once, when the island starts, whether it is on or off, and lives
/// as long as the island: switching it off must leave nothing of it running.
pub(crate) trait Kit: Any {
    /// The Kits page came on screen with it on, or it was switched on while the page shows.
    fn shown(&mut self, _cx: &mut Context<Island>) {}

    /// Switched on. One that is on at launch isn't told; it waits for `shown`.
    fn switched_on(&mut self, _cx: &mut Context<Island>) {}

    /// Breve started with it on: for one that must listen before the open notch first opens.
    fn launched(&mut self, _cx: &mut Context<Island>) {}

    /// Switched off: stop its threads, timers and listeners, and forget what they found.
    fn switched_off(&mut self, _cx: &mut Context<Island>) {}

    /// The media session changed, whether the kit is on or off. `visible`: the Kits page
    /// is on screen.
    fn media(&mut self, _event: &media::Event, _visible: bool, _cx: &mut Context<Island>) {}

    /// Its options were read, at launch, or changed on its pane in the Store.
    fn configure(&mut self, _values: &Values) {}

    /// Its card on the Kits page, if it has one.
    fn card(&self) -> Option<&dyn Card> {
        None
    }

    /// What it shows over the whole Kits page while it has something up there.
    fn stage(&self) -> Option<&dyn Stage> {
        None
    }

    /// Put its stage away: the Kits button was pressed over it.
    fn unstage(&mut self, _cx: &mut Context<Island>) -> Option<Effect> {
        None
    }

    /// A badge after the title of the player on Home, if it adds to what plays.
    fn badge(&self, _cx: &mut Context<Island>) -> Option<AnyElement> {
        None
    }

    /// A pane beside the player on Home while it has one open, as tall as the player.
    fn pane(&self) -> Option<Box<dyn Card + '_>> {
        None
    }

    /// Advance its own motion by `dt` seconds; true while it still moves.
    fn step(&mut self, _dt: f32) -> bool {
        false
    }

    /// Its line in the peek, if it has something to say at a glance.
    fn peek(&self, _cx: &mut Context<Island>) -> Option<PeekLine> {
        None
    }

    /// What it has running, as a glance's countdown: the notch keeps it while it lasts.
    fn live(&self) -> Option<Glance> {
        None
    }

    /// What it offers in the right-click menu of `items` on the ledge or in the stash.
    fn ledge_actions(&self, _items: &[Item]) -> Vec<LedgeAction> {
        Vec::new()
    }

    /// Its ledge action `action` was chosen for the files at `paths`.
    fn ledge_chosen(
        &mut self,
        _action: u8,
        _paths: Vec<PathBuf>,
        _cx: &mut Context<Island>,
    ) -> Option<Effect> {
        None
    }

    /// The lines it adds to the tray icon's menu while it is on, as things stand.
    fn menu(&self) -> Vec<MenuItem> {
        Vec::new()
    }

    /// Its menu line with `action` was chosen.
    fn chosen(&mut self, _action: u8, _cx: &mut Context<Island>) -> Option<Effect> {
        None
    }
}

/// A line a kit adds to the right-click menu of files on the ledge or in the stash.
pub(crate) struct LedgeAction {
    /// With `&` before its access key.
    pub(crate) label: &'static str,
    /// What the kit is told when it is chosen.
    pub(crate) action: u8,
}

/// A line a kit adds to the tray icon's menu.
pub(crate) struct MenuItem {
    /// With `&` before its access key, if it has one.
    pub(crate) label: &'static str,
    pub(crate) icon: Icon,
    /// What the kit is told when it is chosen.
    pub(crate) action: u8,
}

/// A kit's card on the Kits page: as tall as every card, as wide as it says.
pub(crate) trait Card {
    fn width(&self) -> f32;

    /// `visible`: the Kits page is on screen, so its redraws are worth booking.
    fn render(&self, visible: bool, cx: &mut Context<Island>) -> AnyElement;
}

/// What a kit shows in place of the Kits page, at a size of its own.
pub(crate) trait Stage {
    fn size(&self) -> (f32, f32);

    fn render(&self, cx: &mut Context<Island>) -> AnyElement;
}

/// What the island must do in turn for a change a kit made: the only ways a kit reaches
/// beyond itself.
pub(crate) enum Effect {
    /// A card took the left button: no chip is being pressed.
    Pressed,
    /// Show a passing glance.
    Glance(Key, Glance),
    /// Turn to the Kit Store on the settings page.
    OpenStore,
    /// Park these files on the ledge.
    Park(Vec<PathBuf>),
    /// Open the notch on the Kits page, or turn to it; its kits hear `shown` either way.
    ShowKits,
    /// The lineup changed, or the page went into or out of editing: the open notch springs to its
    /// new size.
    Refit,
}
