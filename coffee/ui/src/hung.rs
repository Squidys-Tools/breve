//! What hangs from the screen's top edge: black where it meets it, giving way to glass, with a flare
//! either side and light along the bottom. The notch and every palette are one of these.

use breve_core::App;
use breve_core::layout::LINE;
use breve_core::settings::Setting;
use breve_core::sheet::Spread;
use coffee::*;
use model::notch::Notch;

/// How far down it is solid black, as a share of its height, and how dark the glass ends below that.
const BLACK_UNTIL: f32 = 0.45;
const GLASS: Color = rgba(0x00000070);
const FROSTED: Color = rgba(0x000000a6);
pub const RIM: Color = rgba(0xffffff38);
/// How much the glass blurs what is behind it.
const BLUR: f32 = 18.0;

#[derive(Clone, Copy)]
pub struct Hung {
    /// The width of the stage it hangs in the middle of.
    pub stage: f32,
    pub width: f32,
    pub height: f32,
    /// How far up through the edge it has slid.
    pub lift: f32,
    /// The height it is on its way to, which its black is measured on.
    pub reach: f32,
}

/// How far down a body on its way to `reach` is black.
pub fn black_until(reach: f32) -> f32 {
    (reach * BLACK_UNTIL).max(LINE).min(reach)
}

/// Fill a body `height` tall, on its way to `reach`, with breve's glass. The black is measured on the height it is
/// growing to, so the glass rises out of it rather than the black sliding down.
pub fn glazed(body: Node, app: &App, height: f32, reach: f32) -> Node {
    let solid = app.settings.is_on(Setting::Black);
    let glass = match (solid, app.settings.is_on(Setting::Frosted)) {
        (true, _) => Color::BLACK,
        (false, true) => FROSTED,
        (false, false) => GLASS,
    };
    let height = height.max(1.0);
    let black = black_until(reach);
    let risen = if reach > black {
        ((height - black) / (reach - black)).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let floor = Color::BLACK.alpha(1.0 - risen * (1.0 - glass.a));
    let fill = Gradient::linear(
        180.0,
        &[((black / height).min(1.0), Color::BLACK), (1.0, floor)],
    );
    body.when(!solid, |n| n.backdrop_blur(BLUR))
        .bg_gradient(fill)
}

impl Hung {
    /// A palette of this size, as far out as its sheet is.
    pub fn sheet(stage: f32, size: (f32, f32), sheet: Spread) -> Self {
        Self {
            stage,
            width: size.0,
            height: sheet.height,
            lift: sheet.lift,
            reach: size.1,
        }
    }

    fn shape(&self) -> Notch {
        Notch::new(self.width, self.height, true)
    }

    /// What of the window the body covers, `middle` being where it hangs from: its square part, and a strip for each
    /// row of pixels its round corners take in from the sides.
    pub fn held(&self, middle: f32) -> Vec<Rect> {
        let radius = self.shape().radius.ceil();
        let (left, bottom) = (middle - self.width / 2.0, self.height - self.lift);
        let square = Rect {
            x: left,
            y: 0.0,
            w: self.width,
            h: (bottom - radius).max(0.0),
        };
        let strips = (0..radius as u32).filter_map(|row| {
            let down = row as f32 + 0.5;
            let side = radius - (radius * radius - down * down).sqrt();
            let y = bottom - radius + row as f32;
            (y >= 0.0).then_some(Rect {
                x: left + side,
                y,
                w: self.width - 2.0 * side,
                h: 1.0,
            })
        });
        std::iter::once(square).chain(strips).collect()
    }

    /// The glass itself, which what it shows goes in.
    pub fn body(&self, app: &App) -> Node {
        let radius = self.shape().radius;
        let glass = stack()
            .absolute()
            .left((self.stage - self.width) / 2.0)
            .top(-self.lift)
            .w(self.width)
            .h(self.height)
            .corners(0, 0, radius, radius)
            .clip()
            .opaque();
        glazed(glass, app, self.height, self.reach)
    }

    /// The flares and the light, over the body.
    pub fn edges(&self, app: &App) -> Vec<Node> {
        let shape = self.shape();
        let lit = !app.settings.is_on(Setting::Black);
        self.ears(shape.ear)
            .into_iter()
            .chain(lit.then(|| self.rim(shape.radius)))
            .collect()
    }

    /// Softer than a circle, as a MacBook's are.
    fn ears(&self, ear: f32) -> [Node; 2] {
        let middle = self.stage / 2.0;
        [-1.0, 1.0].map(|side: f32| {
            let inner = middle + side * self.width / 2.0;
            canvas(move |c, b| {
                let edge = if side < 0.0 { b.x + b.w } else { b.x };
                let out = |x: f32, y: f32| pt(edge + side * x * ear, b.y + y * ear);
                let mut path = Path::new();
                path.move_to(out(1.0, 0.0))
                    .line_to(out(0.0, 0.0))
                    .line_to(out(0.0, 1.0))
                    .cubic_to(out(0.0, 0.5), out(0.5, 0.0), out(1.0, 0.0))
                    .close();
                c.fill(&path, Color::BLACK);
            })
            .absolute()
            .left(if side < 0.0 { inner - ear } else { inner })
            .top(-self.lift)
            .w(ear)
            .h(ear)
        })
    }

    /// The light fades out up the sides to where the body is black.
    fn rim(&self, radius: f32) -> Node {
        let from = black_until(self.reach).min(self.height);
        let tall = (self.height - from).max(radius).min(self.height);
        stack()
            .absolute()
            .left((self.stage - self.width) / 2.0)
            .top(self.height - tall - self.lift)
            .w(self.width)
            .h(tall)
            .passthrough()
            .clip()
            .fade_edges(tall, 0, 0, 0)
            .child(
                stack()
                    .absolute()
                    .bottom(0)
                    .w(self.width)
                    .h(self.height)
                    .corners(0, 0, radius, radius)
                    .border_l(1, RIM)
                    .border_r(1, RIM)
                    .border_b(1, RIM),
            )
    }
}
