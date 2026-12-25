//! The stash's list: a tile per file, and the drop of clear glass that glides to the one pointed at.

use gpui::{
    ClickEvent, Context, Div, ElementId, Glass, MouseButton, MouseUpEvent, div, prelude::*, px,
    rgba,
};

use super::view::{ACCENT, HEADER, picture};
use super::{Grip, LIST, Stash};
use model::glide::{Glide, Place};
use model::spring::{Spring, SpringConfig};

const TILE: (f32, f32) = (64.0, 78.0);
const THUMB: f32 = 48.0;
const GAP: f32 = 6.0;
const SIDE: f32 = 10.0;
const CORNER: f32 = 12.0;
/// How far the highlight reaches past its tile, so that its bent rim is clear of the name, and the
/// room for it round the tiles, which clip what they scroll.
const REACH: f32 = 5.0;
/// The highlight's faint fill, under its tile.
const FACE: u32 = 0xffffff1f;

/// Hundredths of the highlight shown.
const FADE: SpringConfig = SpringConfig {
    stiffness: 700.0,
    damping: 53.0,
    mass: 1.0,
};
const FULL: f32 = 100.0;

/// The highlight of the tile pointed at.
pub(super) struct Lit {
    tile: Option<usize>,
    glide: Glide,
    shown: Spring,
}

impl Lit {
    pub(super) fn new() -> Self {
        Self {
            tile: None,
            glide: Glide::new(Place::default()),
            shown: Spring::new(0.0, FADE),
        }
    }

    pub(super) fn step(&mut self, dt: f32) -> bool {
        self.glide.step(dt) | self.shown.step(dt)
    }

    /// Glide to `tile`, or come up on it if there was none.
    fn point(&mut self, tile: Option<usize>) {
        self.tile = tile;
        self.shown.set_target(tile.map_or(0.0, |_| FULL));
        let Some(tile) = tile else {
            return;
        };
        if self.shown.value < 1.0 {
            self.glide = Glide::new(place(tile));
        }
        self.glide.to(place(tile));
    }

    fn drawn(&self) -> Option<Div> {
        let place = self.glide.place();
        (self.shown.value > 0.5).then(|| {
            div()
                .absolute()
                .left(px(place.left))
                .top(px(place.top))
                .w(px(place.width))
                .h(px(place.height))
                .opacity((self.shown.value / FULL).clamp(0.0, 1.0))
        })
    }
}

/// The highlight's place for `tile`, in rows filled from the left. The tiles start `REACH` in.
fn place(tile: usize) -> Place {
    let across = ((LIST.0 - 2.0 * SIDE + GAP) / (TILE.0 + GAP)) as usize;
    Place {
        left: (tile % across) as f32 * (TILE.0 + GAP),
        top: (tile / across) as f32 * (TILE.1 + GAP),
        width: TILE.0 + 2.0 * REACH,
        height: TILE.1 + 2.0 * REACH,
    }
}

impl Stash {
    /// Every file as a tile: drag one out, click to open it, right-click for its actions.
    pub(super) fn tiles(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let renaming = self.rename.as_ref().map(|r| r.path.clone());
        let tiles: Vec<_> = (self.files.items().iter().enumerate())
            .map(|(i, item)| {
                let lit = renaming.as_ref() == Some(&item.path);
                self.grip(
                    div().id(ElementId::NamedInteger("tile".into(), i as u64)),
                    Grip::Tile(i),
                    cx,
                )
                .w(px(TILE.0))
                .h(px(TILE.1))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.0))
                .pt(px(3.0))
                .rounded(px(CORNER))
                .cursor_pointer()
                .when(lit, |tile| tile.bg(rgba(ACCENT & 0xffffff00 | 0x55)))
                .child(picture(item, self.icons.get(&item.path), THUMB))
                .child(
                    div()
                        .w(px(TILE.0 - 6.0))
                        .text_xs()
                        .text_center()
                        .truncate()
                        .child(item.name()),
                )
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    if *over || this.lit.tile == Some(i) {
                        this.lit.point(over.then_some(i));
                        cx.notify();
                    }
                }))
                .on_click({
                    let item = item.clone();
                    move |_: &ClickEvent, _window, _cx| crate::island::chip::open(item.clone())
                })
                .on_mouse_up(
                    MouseButton::Right,
                    cx.listener(move |this, _: &MouseUpEvent, window, cx| {
                        cx.stop_propagation();
                        this.tile_menu(i, window, cx);
                    }),
                )
            })
            .collect();
        let glass = Glass::default().corner_radius(px(CORNER));
        div()
            .id("stash-tiles")
            .absolute()
            .top(px(HEADER - REACH))
            .left(px(SIDE - REACH))
            .right(px(SIDE - REACH))
            .p(px(REACH))
            .bottom(px(50.0))
            .overflow_y_scroll()
            .flex()
            .flex_row()
            .flex_wrap()
            .content_start()
            .gap(px(GAP))
            .children((self.lit.drawn()).map(|lit| lit.rounded(px(CORNER)).bg(rgba(FACE))))
            .children(tiles)
            .children((self.lit.drawn()).map(|lit| lit.child(glass)))
    }
}
