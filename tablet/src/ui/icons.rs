//! Character icons in the screen's own colours: bone for good, bright red for
//! evil. The files are large and painted in two blues and a dark red, so they
//! are tinted and scaled once, off the main thread, and kept.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use deaths_door::config::resource_dir;
use gpui::{AppContext, Context, ImageFrame, RenderImage};

use super::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Bone,
    /// Its own blue, where characters are chosen.
    Good,
    Evil,
    /// On a card, where nothing may tell the player which side it is.
    Card {
        evil: bool,
    },
}

/// How large it is drawn, in design units.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scale {
    Seat,
    Card,
}

impl Scale {
    /// Enough pixels for the tablet, which has 2.5 to a unit.
    fn pixels(self) -> u32 {
        match self {
            Self::Seat => 240,
            Self::Card => 591,
        }
    }
}

type Key = (String, Tone, Scale);

pub struct Icons {
    /// `None` while loading, and for good when there is no such file.
    ready: HashMap<Key, Option<Arc<RenderImage>>>,
    pub glow: Arc<RenderImage>,
}

impl Icons {
    pub fn new() -> Self {
        Self {
            ready: HashMap::new(),
            glow: Arc::new(glow()),
        }
    }

    /// The icon, or `None` until it is ready; the view is then drawn again.
    pub fn get(
        &mut self,
        file: &str,
        tone: Tone,
        scale: Scale,
        cx: &mut Context<App>,
    ) -> Option<Arc<RenderImage>> {
        let key = (file.to_string(), tone, scale);
        if let Some(ready) = self.ready.get(&key) {
            return ready.clone();
        }
        self.ready.insert(key.clone(), None);
        let path = resource_dir().join("static/icons").join(file);
        let load = cx.background_spawn(async move {
            let image = image::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok::<_, String>(tint(image, tone, scale.pixels()))
        });
        cx.spawn(async move |app, cx| {
            let image = match load.await {
                Ok(image) => image,
                Err(error) => {
                    eprintln!("deaths-door: can't show an icon: {error}");
                    return;
                }
            };
            let _ = app.update(cx, |app, cx| {
                app.icons.ready.insert(key, Some(Arc::new(image)));
                cx.notify();
            });
        })
        .detach();
        None
    }
}

fn tint(image: image::DynamicImage, tone: Tone, size: u32) -> RenderImage {
    let mut pixels = if image.width() > size {
        image
            .resize(size, size, image::imageops::FilterType::Lanczos3)
            .into_rgba8()
    } else {
        image.into_rgba8()
    };
    for pixel in pixels.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let [r, g, b] = recolor([r, g, b].map(|c| f32::from(c) / 255.), tone)
            .map(|c| (c.clamp(0., 1.) * 255.).round() as u8);
        // Stored blue first.
        pixel.0 = [b, g, r, a];
    }
    still(pixels.width(), pixels.height(), pixels.into_raw())
}

/// The same sums as the design's CSS filters.
fn recolor(color: [f32; 3], tone: Tone) -> [f32; 3] {
    let gray = |[r, g, b]: [f32; 3]| 0.2126 * r + 0.7152 * g + 0.0722 * b;
    match tone {
        Tone::Evil => {
            // The art of a good character is blue, and they may have turned.
            let [r, g, b] = color;
            let color = if b > r {
                [b, r.min(g), r.min(g)]
            } else {
                color
            };
            let bright = color.map(|c| (c * 1.7).min(1.));
            let gray = gray(bright);
            bright.map(|c| gray + (c - gray) * 1.2)
        }
        Tone::Good => color.map(|c| c * 1.15),
        Tone::Bone | Tone::Card { .. } => {
            let light = if tone == (Tone::Card { evil: true }) {
                4.4
            } else {
                1.75
            };
            let v = (gray(color) * light).min(1.);
            // 18% sepia.
            [1.351, 1.203, 0.937].map(|sepia| v * (0.82 + 0.18 * sepia))
        }
    }
}

/// Red light behind whoever is awake. A radial gradient, which GPUI can't draw.
fn glow() -> RenderImage {
    const SIZE: u32 = 320;
    let mut pixels = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let mut noise = 0x2545_f491_u32;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let from_middle = |at: u32| (at as f32 + 0.5) / SIZE as f32 * 2. - 1.;
            let r = from_middle(x).hypot(from_middle(y)).min(1.);
            let mix = |a: f32, b: f32, at: f32| a + (b - a) * at;
            // Colour and strength in the middle, half way, and at the edge.
            let (red, dark, strength) = if r < 0.5 {
                let at = r / 0.5;
                (mix(140., 90., at), mix(9., 3.5, at), mix(0.75, 0.35, at))
            } else {
                let at = (r - 0.5) / 0.5;
                (mix(90., 0., at), mix(3.5, 0., at), mix(0.35, 0., at))
            };
            // So dark a gradient shows its steps, so blur them with a little noise.
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let grain = (noise >> 24) as f32 / 255. - 0.5;
            let alpha = if r < 1. {
                strength * 255. + grain * 3.
            } else {
                0.
            };
            let dark = dark.round() as u8;
            pixels.extend([dark, dark, red.round() as u8, alpha.clamp(0., 255.) as u8]);
        }
    }
    still(SIZE, SIZE, pixels)
}

fn still(width: u32, height: u32, pixels: Vec<u8>) -> RenderImage {
    let frame = ImageFrame::from_bgra(width, height, pixels, Duration::ZERO)
        .expect("the buffer is as large as the image");
    RenderImage::from_frames([frame])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_hides_which_side_a_character_is_on() {
        for color in [[0.1, 0.4, 0.7], [0.6, 0.05, 0.05]] {
            for tone in [Tone::Bone, Tone::Card { evil: true }] {
                let [r, g, b] = recolor(color, tone);
                assert!(r >= g && g >= b && r - b < 0.12, "{r} {g} {b}");
            }
        }
        for color in [[0.6, 0.05, 0.05], [0.05, 0.3, 0.6]] {
            let [r, g, b] = recolor(color, Tone::Evil);
            assert!(r > 0.95 && g < 0.1 && b < 0.1);
        }
    }
}
