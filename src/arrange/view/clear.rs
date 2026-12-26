//! The veil's ring and pane where they are clear glass.

use gpui::{AnyElement, Context, div, prelude::*, px};

use super::{FULL, View};
use crate::arrange::liquid::Liquid;
use crate::arrange::paint::faded;
use gpui_glass::{A_FRAME_BEHIND, Bar, Outline};

/// Clear glass where the window would go: its corners, which the ring's glass shares, and the accent
/// in it.
const LIQUID_CORNER: f32 = 20.0;
const LIQUID_WASH: f32 = 0.1;

impl View {
    /// Put the glass, which one lens draws, behind the ring and the pane as they are this frame. It
    /// can't fade: the ring shrinks into its middle, and the pane goes at once.
    pub(super) fn glaze_liquid(&mut self, cx: &mut Context<Self>) {
        let (centre, _) = self.ring_at();
        let share = (self.ring.value / FULL).max(0.0);
        let (Some(backdrop), Some(liquid)) = (&self.backdrop, &mut self.liquid) else {
            return;
        };
        let scale = self.scale;
        let (petals, drop) = liquid.behind(share);
        self.drop = drop;
        let shape = |[left, top, right, bottom]: [f32; 4]| Outline {
            x: left * scale,
            y: top * scale,
            width: (right - left).max(0.0) * scale,
            height: (bottom - top).max(0.0) * scale,
            radius: LIQUID_CORNER * scale,
        };
        let pane = (self.edges.as_ref())
            .filter(|_| self.pane.target > 0.0)
            .map(|edges| shape(edges.sides()));
        let (x, y) = (f32::from(centre.x), f32::from(centre.y));
        let reach = Liquid::REACH * share;
        let ring = (share > 0.05).then(|| shape([x - reach, y - reach, x + reach, y + reach]));
        // With no ring here, the lens's panel is nowhere to be seen.
        let body = ring.unwrap_or(Outline {
            x: -1000.0,
            y: -1000.0,
            ..Outline::default()
        });
        let under = pane.unwrap_or_default();
        let handle = backdrop.shape();
        let petals = ring.map(|_| petals);
        // Setting them draws the window again.
        if petals != self.floated {
            self.floated.clone_from(&petals);
            handle.set_cut(petals.map(Into::into), cx);
        }
        let glazed = [body, under];
        if self.glazed == Some(glazed) {
            self.washed = under;
            return;
        }
        // The wash goes over the glass that is there, which can be the frame before's.
        self.washed = match self.glazed {
            Some([_, last]) if A_FRAME_BEHIND && last.width > 0.0 => last,
            Some(_) | None => under,
        };
        self.glazed = Some(glazed);
        let origin = (self.area.left, self.area.top);
        let size = (
            self.area.right - self.area.left,
            self.area.bottom - self.area.top,
        );
        let bar = Bar {
            outline: under,
            ..Bar::default()
        };
        cx.spawn(async move |_, _| handle.set(origin, size, scale, body, bar, true))
            .detach();
    }

    pub(super) fn liquid(&self, accent: u32, cx: &Context<Self>) -> Vec<AnyElement> {
        let Some(liquid) = &self.liquid else {
            return Vec::new();
        };
        let mut parts = Vec::new();
        let shown = (self.pane.value / FULL).clamp(0.0, 1.0);
        if shown > 0.0 && self.washed.width > 0.0 {
            let at = |physical: f32| px(physical / self.scale);
            let wash = div()
                .absolute()
                .left(at(self.washed.x))
                .top(at(self.washed.y))
                .w(at(self.washed.width))
                .h(at(self.washed.height))
                .rounded(px(LIQUID_CORNER))
                .bg(faded(accent, LIQUID_WASH * shown));
            parts.push(wash.into_any_element());
        }
        let share = (self.ring.value / FULL).max(0.0);
        if share > 0.05 {
            let (centre, _) = self.ring_at();
            let hold = self.hold.read(cx);
            parts.extend(liquid.content(hold, centre, share, self.drop.clone()));
        }
        parts
    }
}
