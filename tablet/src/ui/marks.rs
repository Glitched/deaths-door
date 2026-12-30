//! Marks scratched by hand: the pointing hand, the circle round a choice, the
//! strike through a dead name. The shapes are the projector page's.

use std::f32::consts::{PI, TAU};
use std::sync::LazyLock;

use gpui::{
    Bounds, IntoElement, PathBuilder, Pixels, Point, Styled, Window, canvas, fill, point, px, rgb,
    size,
};

use crate::qr::Code;

use super::theme::{FAINT, GOLD, GROUND, RED, WARNING, WHITE};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Move([f32; 2]),
    Line([f32; 2]),
    /// Two controls, then the end.
    Curve([[f32; 2]; 3]),
    Close,
}

/// Reads the path commands the design uses: M, L, H, V, C and Z.
fn parse(path: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut at = [0.; 2];
    let starts: Vec<usize> = path
        .char_indices()
        .filter(|(_, c)| c.is_ascii_alphabetic())
        .map(|(i, _)| i)
        .chain([path.len()])
        .collect();
    for ends in starts.windows(2) {
        let command = &path[ends[0]..ends[1]];
        // A minus also separates numbers.
        let numbers: Vec<f32> = command[1..]
            .replace('-', " -")
            .split([' ', ','])
            .filter(|n| !n.is_empty())
            .map(|n| n.parse().expect("the paths are our own"))
            .collect();
        match &command[..1] {
            "M" | "L" => {
                for (i, &to) in numbers.as_chunks().0.iter().enumerate() {
                    at = to;
                    pieces.push(if i == 0 && command.starts_with('M') {
                        Piece::Move(at)
                    } else {
                        Piece::Line(at)
                    });
                }
            }
            "H" => {
                at[0] = numbers[0];
                pieces.push(Piece::Line(at));
            }
            "V" => {
                at[1] = numbers[0];
                pieces.push(Piece::Line(at));
            }
            "C" => {
                for &[ax, ay, bx, by, x, y] in numbers.as_chunks().0 {
                    at = [x, y];
                    pieces.push(Piece::Curve([[ax, ay], [bx, by], at]));
                }
            }
            "Z" => pieces.push(Piece::Close),
            other => unreachable!("path command {other}"),
        }
    }
    pieces
}

fn trace(
    pieces: &[Piece],
    mut pen: PathBuilder,
    place: impl Fn([f32; 2]) -> Point<Pixels>,
    color: u32,
    window: &mut Window,
) {
    for piece in pieces {
        match *piece {
            Piece::Move(to) => pen.move_to(place(to)),
            Piece::Line(to) => pen.line_to(place(to)),
            Piece::Curve([a, b, to]) => pen.cubic_bezier_to(place(to), place(a), place(b)),
            Piece::Close => pen.close(),
        }
    }
    if let Ok(path) = pen.build() {
        window.paint_path(path, rgb(color));
    }
}

/// `at` in a `view`-sized drawing, stretched over `bounds`.
fn stretch(bounds: Bounds<Pixels>, view: [f32; 2]) -> impl Fn([f32; 2]) -> Point<Pixels> {
    move |at| {
        point(
            bounds.left() + bounds.size.width * (at[0] / view[0]),
            bounds.top() + bounds.size.height * (at[1] / view[1]),
        )
    }
}

/// One rem is 16 units of the design, whatever the window's size.
fn unit(window: &Window) -> f32 {
    f32::from(window.rem_size()) / 16.
}

static RING: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    parse(
        "M128 9C96 1 38 2 15 16C-6 31 14 50 58 55C104 60 152 50 156 31C159 14 120 4 70 5M30 8C8 16 0 34 20 45C46 59 112 58 142 44",
    )
});
static STRIKE: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    parse(
        "M0 9.5L22 6.8L47 8.2L74 5.2L100 6.4L73 7.6L48 10.8L21 9.2ZM9 12.5L55 11.4L88 8.8L56 12.9Z",
    )
});
static UNDERLINE: LazyLock<Vec<Piece>> =
    LazyLock::new(|| parse("M0 4L30 2.2L62 3.4L100 1L64 5.2L31 5.4Z"));
static HORNS: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    parse("M1 0C0 7 3 12 8.5 12C14 12 17 7 16 0C14.5 4 12 6 8.5 6C5 6 2.5 4 1 0Z")
});
static CUFF: LazyLock<Vec<Piece>> = LazyLock::new(|| parse("M-100,-19H-82V21H-100Z"));
static HAND: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    parse(
        "M-78,-14C-68,-19 -58,-24 -47,-22C-40,-21 -34,-16 -28,-13L-5,-11C2,-10 2,1 -5,1L-33,3C-24,4 -24,12 -33,12C-27,13 -28,20 -37,20C-33,22 -36,27 -45,27C-58,28 -69,24 -78,18Z",
    )
});
static CREASES: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    parse("M-60,-5C-50,1 -42,-2 -31,-3M-34,3H-51M-34,12H-53M-38,20H-52M-91,-12V14")
});

static RAISED: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    parse(
        "M37 150C39 139 38 131 33 125C21 118 9 105 -2 82C8 90 17 96 25 101C28 102 30 99 29 94C27 81 21 68 15 54C11 44 6 34 -3 21C10 29 19 41 25 54C30 66 34 75 39 80C42 77 38 65 35 50C32 34 31 18 23 -2C37 11 43 30 44 48C45 61 47 74 50 78C53 74 53 61 55 46C57 29 61 14 60 -5C71 14 69 33 65 49C62 62 60 75 62 80C67 76 71 64 76 53C82 41 90 32 101 24C97 37 90 48 85 58C79 71 76 84 76 97C75 111 69 121 67 131C66 138 67 144 69 150Z",
    )
});
static KNUCKLES: LazyLock<Vec<Piece>> = LazyLock::new(|| {
    parse(
        "M17 60L26 54M34 47L44 45M55 43L66 45M75 55L85 58M8 97L15 90M40 92C41 101 42 108 44 116M51 90C51 99 52 107 52 115M62 92C62 101 61 108 60 116M44 128L48 144M58 128L57 142",
    )
});

static MINUS: LazyLock<Vec<Piece>> = LazyLock::new(|| parse("M3 17L33 16V19.5L3 20.5Z"));
static PLUS: LazyLock<Vec<Piece>> =
    LazyLock::new(|| parse("M3 17L33 16V19.5L3 20.5ZM16.5 3H19.5L20 33H16.8Z"));

/// A raised hand: a vote. Its shape is 108 by 156.
pub fn raised() -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        |bounds, _, window, _| {
            let place = |[x, y]: [f32; 2]| stretch(bounds, [108., 156.])([x + 4., y + 6.]);
            let thin = px(2.6 * f32::from(bounds.size.width) / 108.);
            trace(&RAISED, PathBuilder::fill(), place, GOLD, window);
            trace(&KNUCKLES, PathBuilder::stroke(thin), place, GROUND, window);
        },
    )
}

/// A code to scan, black on white, with the white border that readers need.
/// Its squares are whole pixels, so that no seams show between them.
pub fn code(code: Code) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            window.paint_quad(fill(bounds, rgb(0xffffff)));
            let pixel = 1. / window.scale_factor();
            let snap = |length: Pixels| px((f32::from(length) / pixel).floor() * pixel);
            let square = snap(bounds.size.width / (code.size + 8) as f32);
            let spare = (bounds.size.width - square * code.size as f32) / 2.;
            let corner = [bounds.left() + spare, bounds.top() + spare].map(snap);
            for y in 0..code.size {
                for x in (0..code.size).filter(|x| code.is_dark(*x, y)) {
                    let at = point(corner[0] + square * x as f32, corner[1] + square * y as f32);
                    let dark = Bounds::new(at, size(square, square));
                    window.paint_quad(fill(dark, rgb(0)));
                }
            }
        },
    )
}

/// A plus or a minus.
pub fn sign(plus: bool) -> impl IntoElement + Styled {
    filled(if plus { &PLUS } else { &MINUS }, [36., 36.], WHITE)
}

/// A count scratched on a wall, every fifth through the four before it. Up to
/// ten of them in 330 by 76.
pub fn tally(count: usize, color: u32) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let place = stretch(bounds, [330., 76.]);
            for i in 0..count {
                let left = (i / 5) as f32 * 150.;
                // Each a little different.
                let w = (i as f32 * 2.3).sin() * 3.;
                let corners: &[[f32; 2]] = if i % 5 < 4 {
                    let x = left + (i % 5) as f32 * 24.;
                    &[
                        [x + 20. + w, 6. + w],
                        [x + 25. + w, 5. + w],
                        [x + 23. - w, 70. + w],
                        [x + 20.5 - w, 71. - w],
                    ]
                } else {
                    &[
                        [0., 58.],
                        [58., 34.],
                        [116., 14.],
                        [117., 18.],
                        [60., 40.],
                        [2., 61.],
                    ]
                    .map(|[x, y]| [left + x, y])
                };
                let mut pen = PathBuilder::fill();
                pen.add_polygon(
                    &corners.iter().map(|at| place(*at)).collect::<Vec<_>>(),
                    true,
                );
                if let Ok(path) = pen.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        },
    )
}

/// A short stroke for each that is needed: gold once there, red when it is one
/// too many.
pub fn strokes(have: usize, need: usize) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let unit = unit(window);
            for i in 0..have.max(need) {
                let color = match (i >= need, i < have) {
                    (true, _) => WARNING,
                    (_, true) => GOLD,
                    _ => 0x4d3d3a,
                };
                let lean = [4_f32, -3., 6., -5., 3.][i % 5].to_radians().sin() * 10.;
                let x = 1.5 + i as f32 * 10.;
                let at = |x: f32, y: f32| bounds.origin + point(px(x * unit), px(y * unit));
                let mut pen = PathBuilder::stroke(px(3. * unit));
                pen.move_to(at(x + lean, 0.));
                pen.line_to(at(x - lean, 20.));
                if let Ok(path) = pen.build() {
                    window.paint_path(path, rgb(color));
                }
            }
        },
    )
}

/// An oval round the middle of the circle, in design units.
#[derive(Clone, Copy, Debug)]
pub struct Oval {
    pub centre: [f32; 2],
    pub radius: [f32; 2],
}

impl Oval {
    /// How far the edge is from the centre at `angle`, clockwise from the right.
    pub fn reach(&self, angle: f32) -> f32 {
        let (sin, cos) = angle.sin_cos();
        1. / (cos / self.radius[0]).hypot(sin / self.radius[1])
    }

    /// Its thin outline, with the part from `from` through `turn` scratched
    /// over it. Fills its parent.
    pub fn draw(self, from: f32, turn: f32) -> impl IntoElement + Styled {
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let unit = unit(window);
                let at = |angle: f32, out: f32| {
                    let (sin, cos) = angle.sin_cos();
                    let reach = self.reach(angle) + out;
                    let x = self.centre[0] + cos * reach;
                    let y = self.centre[1] + sin * reach;
                    point(bounds.left() + px(x * unit), bounds.top() + px(y * unit))
                };
                let mut fill = |points: Vec<Point<Pixels>>, mut pen: PathBuilder, color| {
                    for (i, at) in points.into_iter().enumerate() {
                        if i == 0 {
                            pen.move_to(at);
                        } else {
                            pen.line_to(at);
                        }
                    }
                    pen.close();
                    if let Ok(path) = pen.build() {
                        window.paint_path(path, rgb(color));
                    }
                };
                let round = (0..180).map(|i| at(TAU * i as f32 / 180., 0.));
                let thin = PathBuilder::stroke(px(1.5 * unit));
                fill(round.collect(), thin, FAINT);
                if turn <= 0. {
                    return;
                }
                let turn = turn.min(TAU);
                let steps = ((turn / TAU * 180.).ceil() as usize).max(2);
                let step = |i: usize| from + turn * i as f32 / steps as f32;
                // The width wanders, so it looks scratched rather than drawn.
                let wide = |i: usize, least: f32, rate: f32, shift: f32| match i {
                    0 => 0.,
                    _ => least + 1.4 * (i as f32 * rate + shift).sin(),
                };
                let outside = (0..=steps).map(|i| at(step(i), wide(i, 1.7, 0.41, 0.)));
                let inside = (0..=steps).rev();
                let inside = inside.map(|i| at(step(i), -wide(i, 1.5, 0.29, 1.)));
                fill(outside.chain(inside).collect(), PathBuilder::fill(), RED);
            },
        )
    }
}

/// The circle round a chosen name. Fills whatever it is placed over.
pub fn ring(color: u32) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let pen = PathBuilder::stroke(px(2.5 * unit(window)));
            trace(&RING, pen, stretch(bounds, [160., 60.]), color, window);
        },
    )
}

/// The scratch through a dead player's name.
pub fn strike() -> impl IntoElement + Styled {
    filled(&STRIKE, [100., 16.], RED)
}

pub fn underline(color: u32) -> impl IntoElement + Styled {
    filled(&UNDERLINE, [100., 8.], color)
}

/// Marks evil without relying on colour.
pub fn horns(color: u32) -> impl IntoElement + Styled {
    filled(&HORNS, [17., 12.], color)
}

fn filled(pieces: &'static LazyLock<Vec<Piece>>, view: [f32; 2], color: u32) -> gpui::Canvas<()> {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            trace(
                pieces,
                PathBuilder::fill(),
                stretch(bounds, view),
                color,
                window,
            );
        },
    )
}

/// Where the hand points from and to, around a centre in design units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointing {
    /// Clockwise from the right, in radians.
    pub angle: f32,
    /// How far from the centre the fingertip is.
    pub reach: f32,
    pub size: f32,
}

impl Pointing {
    /// The way there from `from`, the short way round. `at` runs from 0 to 1.
    pub fn between(from: Self, to: Self, at: f32) -> Self {
        let turn = (to.angle - from.angle + PI).rem_euclid(TAU) - PI;
        let mix = |a: f32, b: f32| a + (b - a) * at;
        Self {
            angle: from.angle + turn * at,
            reach: mix(from.reach, to.reach),
            size: mix(from.size, to.size),
        }
    }
}

/// The hand, pointing out from `centre`. Fills its parent.
pub fn hand(centre: [f32; 2], pointing: Pointing) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let unit = unit(window);
            let (sin, cos) = pointing.angle.sin_cos();
            // Kept thumb-side up when it points left.
            let flip = if cos < 0. { -1. } else { 1. };
            let place = move |[x, y]: [f32; 2]| {
                let along = pointing.reach + x * pointing.size;
                let across = y * pointing.size * flip;
                point(
                    bounds.left() + px((centre[0] + along * cos - across * sin) * unit),
                    bounds.top() + px((centre[1] + along * sin + across * cos) * unit),
                )
            };
            let width = |w: f32| px(w * pointing.size * unit);
            // A black edge keeps it apart from what it overlaps.
            trace(&CUFF, PathBuilder::stroke(width(6.)), place, GROUND, window);
            trace(&CUFF, PathBuilder::fill(), place, RED, window);
            trace(&HAND, PathBuilder::stroke(width(8.)), place, GROUND, window);
            trace(&HAND, PathBuilder::fill(), place, RED, window);
            trace(
                &CREASES,
                PathBuilder::stroke(width(2.6)),
                place,
                GROUND,
                window,
            );
        },
    )
}

/// How far a hold has got, from the top and clockwise. Fills its parent.
pub fn dial(progress: f32, width: f32, color: u32) -> impl IntoElement + Styled {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let width = width * unit(window);
            let centre = bounds.center();
            let radius = (f32::from(bounds.size.width) - width) / 2.;
            let steps = (96. * progress.clamp(0., 1.)).ceil() as usize;
            if steps == 0 {
                return;
            }
            let mut pen = PathBuilder::stroke(px(width));
            for step in 0..=steps {
                let angle = TAU * progress.clamp(0., 1.) * step as f32 / steps as f32 - PI / 2.;
                let at = centre + point(px(radius * angle.cos()), px(radius * angle.sin()));
                if step == 0 {
                    pen.move_to(at);
                } else {
                    pen.line_to(at);
                }
            }
            if let Ok(path) = pen.build() {
                window.paint_path(path, rgb(color));
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_read() {
        assert_eq!(
            parse("M-1,2H3V-4L5 6 7 8C1 2 3 4 5 6Z"),
            [
                Piece::Move([-1., 2.]),
                Piece::Line([3., 2.]),
                Piece::Line([3., -4.]),
                Piece::Line([5., 6.]),
                Piece::Line([7., 8.]),
                Piece::Curve([[1., 2.], [3., 4.], [5., 6.]]),
                Piece::Close,
            ]
        );
        for path in [
            &RING, &STRIKE, &UNDERLINE, &HORNS, &CUFF, &HAND, &CREASES, &RAISED, &KNUCKLES, &PLUS,
            &MINUS,
        ] {
            assert!(!path.is_empty());
        }
    }

    #[test]
    fn the_hand_turns_the_short_way() {
        let at = |angle| Pointing {
            angle,
            reach: 1.,
            size: 1.,
        };
        let half = Pointing::between(at(3.), at(-3.), 0.5).angle;
        assert!((half - PI).abs() < 0.001, "{half}");
        let end = Pointing::between(at(1.), at(2.), 1.).angle;
        assert!((end - 2.).abs() < 0.001, "{end}");
    }
}
