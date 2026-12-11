//! The Bios mark, ported from the web's `landing/BiosMark.tsx` (whole file): a real base pair
//! drawn in droplets. Two purines (A, G) are the big dots and two pyrimidines (C, T) the small
//! ones, each pair flowing together like two water droplets, tilted 30°.
//!
//! The web draws it as SVG with a "gooey" filter: each pair is blurred (`feGaussianBlur`
//! stdDeviation 5) and its alpha pushed through `20a - 8` (`feColorMatrix`), which fuses the two
//! circles of a pair into one droplet. egui has no filters, so the same arithmetic is done here
//! once per size, on the CPU, into a texture.

use egui::{Color32, ColorImage, Painter, Pos2, Rect, TextureHandle, TextureOptions, pos2, vec2};

use crate::theme;

/// How many samples per output pixel, each way, before the picture is averaged down.
const SUPERSAMPLE: usize = 4;
/// `feGaussianBlur stdDeviation="5"`, in the mark's 100-unit box.
const BLUR: f32 = 5.0;
/// The goo's `20a - 8`: a gain of 20 about the alpha where it gives one half.
const GOO_GAIN: f32 = 20.0;
const GOO_MIDDLE: f32 = 0.425;
/// How wide the goo's edge comes out at a gain of 20, in units of the 100-unit box: where a pair
/// crosses alpha 0.425 the blurred alpha changes by about 0.08 a unit, and the edge is 0.05 of
/// alpha wide.
const GOO_EDGE: f32 = 0.64;

/// One circle of the mark, in the 100-unit box before the group's 30° turn.
struct Dot {
    cx: f32,
    cy: f32,
    r: f32,
    color: Color32,
}

/// The two pairs, as BiosMark.tsx draws them: A–T on top, G–C below (the top pair turned 180°).
fn pairs() -> [[Dot; 2]; 2] {
    [
        [
            Dot { cx: 40.0, cy: 30.0, r: 20.0, color: theme::TOKENS.color.sana_green },
            Dot { cx: 67.0, cy: 30.0, r: 15.0, color: theme::TOKENS.color.sana_orange },
        ],
        [
            Dot { cx: 58.0, cy: 70.0, r: 20.0, color: theme::TOKENS.color.sana_magenta },
            Dot { cx: 35.0, cy: 70.0, r: 15.0, color: theme::TOKENS.color.sana_blue },
        ],
    ]
}

/// `rotate(30 50 50)`, as SVG turns a point: clockwise on screen.
fn turned(x: f32, y: f32) -> (f32, f32) {
    let (sin, cos) = 30f32.to_radians().sin_cos();
    let (dx, dy) = (x - 50.0, y - 50.0);
    (50.0 + dx * cos - dy * sin, 50.0 + dx * sin + dy * cos)
}

fn to_linear(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// A square of premultiplied linear RGBA samples.
struct Layer {
    side: usize,
    px: Vec<[f32; 4]>,
}

impl Layer {
    fn new(side: usize) -> Self {
        Layer { side, px: vec![[0.0; 4]; side * side] }
    }

    /// Paints a circle over what is there, with its edge anti-aliased by distance.
    fn circle(&mut self, dot: &Dot, scale: f32) {
        let (cx, cy) = turned(dot.cx, dot.cy);
        let (cx, cy, r) = (cx * scale, cy * scale, dot.r * scale);
        let color = [to_linear(dot.color.r()), to_linear(dot.color.g()), to_linear(dot.color.b())];
        for y in 0..self.side {
            for x in 0..self.side {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
                let cover = (r - d + 0.5).clamp(0.0, 1.0);
                if cover > 0.0
                    && let Some(p) = self.px.get_mut(y * self.side + x)
                {
                    for (channel, value) in p.iter_mut().zip([color[0], color[1], color[2], 1.0]) {
                        *channel = value * cover + *channel * (1.0 - cover);
                    }
                }
            }
        }
    }

    /// A separable Gaussian blur of `sigma` samples, on every channel.
    fn blur(&mut self, sigma: f32) {
        let reach = (sigma * 3.0).ceil() as isize;
        let kernel: Vec<f32> = (-reach..=reach).map(|i| (-(i as f32).powi(2) / (2.0 * sigma * sigma)).exp()).collect();
        let total: f32 = kernel.iter().sum();
        let kernel: Vec<f32> = kernel.iter().map(|k| k / total).collect();
        let side = self.side as isize;
        for horizontal in [true, false] {
            let from = self.px.clone();
            for y in 0..side {
                for x in 0..side {
                    let mut sum = [0.0f32; 4];
                    for (k, weight) in kernel.iter().enumerate() {
                        let offset = k as isize - reach;
                        let (sx, sy) = if horizontal { (x + offset, y) } else { (x, y + offset) };
                        if (0..side).contains(&sx)
                            && (0..side).contains(&sy)
                            && let Some(p) = from.get((sy * side + sx) as usize)
                        {
                            for (s, v) in sum.iter_mut().zip(p) {
                                *s += v * weight;
                            }
                        }
                    }
                    if let Some(p) = self.px.get_mut((y * side + x) as usize) {
                        *p = sum;
                    }
                }
            }
        }
    }

    /// `feColorMatrix` with `0 0 0 20 -8` on alpha: the colour stays, the alpha is pushed hard
    /// either way so the blurred pair has a crisp outline again. `gain` is the matrix's 20,
    /// steepened about the same middle (alpha 0.425) for a mark large enough that 20 would leave a
    /// soft edge several pixels wide; the outline stays where it was.
    fn goo(&mut self, gain: f32) {
        for p in &mut self.px {
            let alpha = p[3];
            let kept = (gain * (alpha - GOO_MIDDLE) + 0.5).clamp(0.0, 1.0);
            let k = if alpha > 1e-6 { kept / alpha } else { 0.0 };
            *p = [p[0] * k, p[1] * k, p[2] * k, kept];
        }
    }

    /// This layer `side` samples across, each sample read bilinearly from where it falls. Only
    /// used on a blurred layer, which holds nothing finer than the grid it was blurred on.
    fn stretched(self, side: usize) -> Layer {
        if side == self.side || self.side == 0 {
            return self;
        }
        let from = self.side as f32 / side as f32;
        let last = self.side - 1;
        let at = |x: usize, y: usize| self.px.get(y.min(last) * self.side + x.min(last)).copied().unwrap_or([0.0; 4]);
        let mut out = Layer::new(side);
        for y in 0..side {
            let fy = ((y as f32 + 0.5) * from - 0.5).max(0.0);
            let (y0, ty) = (fy.floor() as usize, fy.fract());
            for x in 0..side {
                let fx = ((x as f32 + 0.5) * from - 0.5).max(0.0);
                let (x0, tx) = (fx.floor() as usize, fx.fract());
                let (a, b, c, d) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                if let Some(p) = out.px.get_mut(y * side + x) {
                    for (i, v) in p.iter_mut().enumerate() {
                        let top = a[i] + (b[i] - a[i]) * tx;
                        let bottom = c[i] + (d[i] - c[i]) * tx;
                        *v = top + (bottom - top) * ty;
                    }
                }
            }
        }
        out
    }

    /// Lays `top` over this layer with its corner at (`left`, `upper`), premultiplied.
    fn under(&mut self, top: &Layer, left: isize, upper: isize) {
        for ty in 0..top.side {
            for tx in 0..top.side {
                let (x, y) = (left + tx as isize, upper + ty as isize);
                let side = self.side as isize;
                if !(0..side).contains(&x) || !(0..side).contains(&y) {
                    continue;
                }
                if let (Some(o), Some(l)) = (self.px.get_mut((y * side + x) as usize), top.px.get(ty * top.side + tx)) {
                    let under = 1.0 - l[3];
                    for (oc, lc) in o.iter_mut().zip(l) {
                        *oc = lc + *oc * under;
                    }
                }
            }
        }
    }

    /// Paints a rounded square of `size` samples with corners of `radius`, centred, over what
    /// is there; its edge is anti-aliased by distance.
    fn rounded_square(&mut self, size: f32, radius: f32, color: [f32; 4]) {
        let (c, half) = (self.side as f32 / 2.0, size / 2.0 - radius);
        for y in 0..self.side {
            for x in 0..self.side {
                let qx = (x as f32 + 0.5 - c).abs() - half;
                let qy = (y as f32 + 0.5 - c).abs() - half;
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
                let cover = (0.5 - outside).clamp(0.0, 1.0) * color[3];
                if cover > 0.0
                    && let Some(p) = self.px.get_mut(y * self.side + x)
                {
                    for (channel, value) in p.iter_mut().zip([color[0], color[1], color[2], 1.0]) {
                        *channel = value * cover + *channel * (1.0 - cover);
                    }
                }
            }
        }
    }

    /// The layer averaged down by `by` each way into straight sRGB pixels.
    fn image(&self, by: usize) -> ColorImage {
        let by = by.max(1);
        let px = self.side / by;
        let n = (by * by) as f32;
        let mut pixels = Vec::with_capacity(px * px);
        for y in 0..px {
            for x in 0..px {
                let mut sum = [0.0f32; 4];
                for sy in 0..by {
                    for sx in 0..by {
                        if let Some(p) = self.px.get((y * by + sy) * self.side + x * by + sx) {
                            for (s, v) in sum.iter_mut().zip(p) {
                                *s += v / n;
                            }
                        }
                    }
                }
                let a = sum[3];
                let straight = |c: f32| if a > 1e-6 { to_srgb(c / a) } else { 0.0 };
                let byte = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
                pixels.push(Color32::from_rgba_premultiplied(
                    byte(straight(sum[0]) * a),
                    byte(straight(sum[1]) * a),
                    byte(straight(sum[2]) * a),
                    byte(a),
                ));
            }
        }
        ColorImage::new([px, px], pixels)
    }
}

/// The mark's two droplets over a square `side` samples across its 100-unit box. Each pair is
/// blurred on a grid at most `field` samples across and stretched to `side` before the goo, so a
/// large mark costs no more to blur than a small one; with `field >= side` it is the exact filter.
/// `crisp` keeps the edge about one sample wide however large the mark is; without it the edge
/// is the web's, which is that already at the sizes the window draws the mark.
fn droplets(side: usize, field: usize, crisp: bool) -> Layer {
    let grid = field.clamp(1, side.max(1));
    let scale = grid as f32 / 100.0;
    let mut out = Layer::new(side);
    for pair in pairs() {
        let mut layer = Layer::new(grid);
        for dot in &pair {
            layer.circle(dot, scale);
        }
        layer.blur(BLUR * scale);
        let mut layer = layer.stretched(side);
        let samples_per_unit = side as f32 / 100.0;
        layer.goo(if crisp { GOO_GAIN * (GOO_EDGE * samples_per_unit).max(1.0) } else { GOO_GAIN });
        // The second pair over the first.
        out.under(&layer, 0, 0);
    }
    out
}

/// The mark as `px` × `px` pixels.
pub fn picture(px: usize) -> ColorImage {
    let px = px.clamp(4, 512);
    let side = px * SUPERSAMPLE;
    droplets(side, side, false).image(SUPERSAMPLE)
}

/// The app icon's tile, as a share of the canvas: the 824-of-1024 rounded square of the macOS
/// icon grid, with its 185-of-1024 corners.
const ICON_TILE: f32 = 824.0 / 1024.0;
const ICON_CORNER: f32 = 185.0 / 1024.0;
/// How wide the mark's droplets reach, as a share of the tile.
const ICON_MARK: f32 = 0.62;
/// Where the droplets reach inside the mark's 100-unit box (left, top, right, bottom), measured
/// from `picture`: the icon centres and sizes the mark by this box, not by the unit box.
const MARK_INK: [f32; 4] = [12.0, 7.25, 89.75, 91.75];
/// The blur grid for the icon's droplets and shadow.
const ICON_FIELD: usize = 320;

/// The sizes the icon is kept at, in `assets/icon/icon_<px>.png`: every size a macOS `.iconset`
/// asks for, from the 16-point icon to the 512-point one at twice the density, and the 24 and 48
/// a Windows `.ico` adds (`apps/bios/build.rs`).
pub const ICON_SIZES: [usize; 9] = [16, 24, 32, 48, 64, 128, 256, 512, 1024];

/// The icon the window hands the system, for the Dock, the taskbar and its title bar.
pub const ICON_PNG: &[u8] = include_bytes!("../assets/icon/icon_512.png");

/// The app icon as `px` × `px` pixels: the mark on a paper-coloured rounded square, laid out on
/// the macOS icon grid, with a faint shadow under the tile. The bundle's icon files and the
/// window's icon are both made from this.
pub fn icon(px: usize) -> ColorImage {
    let px = px.clamp(16, 1024);
    let by = match px {
        0..=64 => 4,
        65..=256 => 2,
        _ => 1,
    };
    let side = px * by;
    let s = side as f32;
    let mut canvas = Layer::new(side);

    // The shadow: the tile in black, a little lower, blurred.
    let grid = side.min(ICON_FIELD);
    let g = grid as f32;
    let mut shadow = Layer::new(grid);
    shadow.rounded_square(ICON_TILE * g, ICON_CORNER * g, [0.0, 0.0, 0.0, 0.22]);
    shadow.blur(0.012 * g);
    canvas.under(&shadow.stretched(side), 0, (0.010 * s).round() as isize);

    let paper = theme::TOKENS.color.icon_paper;
    canvas.rounded_square(ICON_TILE * s, ICON_CORNER * s, [to_linear(paper.r()), to_linear(paper.g()), to_linear(paper.b()), 1.0]);

    let [left, top, right, bottom] = MARK_INK;
    let reach = (right - left).max(bottom - top).max(1.0);
    let box_side = (ICON_MARK * ICON_TILE * s * 100.0 / reach).round().max(1.0);
    let unit = box_side / 100.0;
    let x = s / 2.0 - (left + right) / 2.0 * unit;
    let y = s / 2.0 - (top + bottom) / 2.0 * unit;
    canvas.under(&droplets(box_side as usize, ICON_FIELD, true), x.round() as isize, y.round() as isize);
    canvas.image(by)
}

/// Paints the mark `size` points across, centred on `center`.
pub fn paint(painter: &Painter, center: Pos2, size: f32) {
    let ctx = painter.ctx();
    let px = (size * ctx.pixels_per_point()).round().max(4.0) as usize;
    let id = egui::Id::unique(("bios-mark", px));
    let texture = ctx.data(|d| d.get_temp::<TextureHandle>(id)).unwrap_or_else(|| {
        let handle = ctx.load_texture(format!("bios-mark-{px}"), picture(px), TextureOptions::LINEAR);
        ctx.data_mut(|d| d.insert_temp(id, handle.clone()));
        handle
    });
    let rect = Rect::from_center_size(center, vec2(size, size));
    painter.image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::{ICON_SIZES, icon, picture};
    use std::path::PathBuf;

    fn icon_file(px: usize) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("icon").join(format!("icon_{px}.png"))
    }

    fn read_png(path: &PathBuf) -> (usize, Vec<u8>) {
        let file = std::fs::File::open(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().unwrap_or_else(|e| panic!("{e}"));
        let mut bytes = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut bytes).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((info.color_type, info.width), (png::ColorType::Rgba, info.height), "{}", path.display());
        bytes.truncate(info.buffer_size());
        (info.width as usize, bytes)
    }

    fn write_png(path: &PathBuf, image: &egui::ColorImage) {
        let file = std::fs::File::create(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), image.width() as u32, image.height() as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let bytes: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
        encoder.write_header().and_then(|mut w| w.write_image_data(&bytes)).unwrap_or_else(|e| panic!("{e}"));
    }

    /// The icon files are pictures of `icon`, not artwork of their own. After changing the mark
    /// or the icon, write them again with
    /// `BIOS_WRITE_ICONS=1 cargo test --release -p bios-ui the_icon_files`.
    #[test]
    fn the_icon_files_are_drawn_from_the_mark() {
        if std::env::var_os("BIOS_WRITE_ICONS").is_some() {
            for px in ICON_SIZES {
                write_png(&icon_file(px), &icon(px));
            }
        }
        // The small sizes are drawn again and compared; the large ones would be slow unoptimised.
        // Two steps of rounding either way are allowed for another machine's floating point.
        for px in [16, 24, 32, 48, 64] {
            let (width, bytes) = read_png(&icon_file(px));
            assert_eq!(width, px);
            let drawn: Vec<u8> = icon(px).pixels.iter().flat_map(|p| p.to_srgba_unmultiplied()).collect();
            let worst = bytes.iter().zip(&drawn).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(worst.is_some_and(|w| w <= 2), "icon_{px}.png is not icon({px}): off by {worst:?}");
        }
        for px in ICON_SIZES {
            assert_eq!(read_png(&icon_file(px)).0, px, "icon_{px}.png");
        }
    }

    #[test]
    fn the_icon_is_the_mark_on_a_paper_tile_with_clear_corners() {
        let px = 64;
        let image = icon(px);
        let at = |x: usize, y: usize| image.pixels[y * px + x];
        // Outside the tile's rounded corner there is nothing (the shadow falls below, not here).
        assert_eq!(at(1, 1).a(), 0);
        // Just inside the tile's edge, away from the mark: paper.
        let paper = at(32, 9);
        assert_eq!(paper.a(), 255);
        assert_eq!((paper.r(), paper.g(), paper.b()), (0xf9, 0xf7, 0xf3), "{paper:?}");
        // All four colours of the mark are in the middle of the tile.
        let colours: Vec<_> = (16..48).flat_map(|y| (16..48).map(move |x| (x, y))).map(|(x, y)| at(x, y)).collect();
        let near =
            |c: &egui::Color32, want: egui::Color32| c.r().abs_diff(want.r()) < 12 && c.g().abs_diff(want.g()) < 12 && c.b().abs_diff(want.b()) < 12;
        for want in [
            crate::theme::TOKENS.color.sana_green,
            crate::theme::TOKENS.color.sana_orange,
            crate::theme::TOKENS.color.sana_magenta,
            crate::theme::TOKENS.color.sana_blue,
        ] {
            assert!(colours.iter().any(|c| near(c, want)), "{want:?}");
        }
    }

    #[test]
    fn the_mark_has_its_four_colours_where_its_dots_are_and_nothing_in_the_corners() {
        let image = picture(50);
        let at = |x: usize, y: usize| image.pixels[y * 50 + x];
        // The corners are outside every droplet.
        for (x, y) in [(0, 0), (49, 0), (0, 49), (49, 49)] {
            assert_eq!(at(x, y).a(), 0, "corner {x},{y}");
        }
        // The middle of the big green purine, turned 30° about the centre: (51.3, 27.7) of 100.
        let a = at(25, 13);
        assert_eq!(a.a(), 255);
        assert!(a.g() > a.r() && a.g() > a.b(), "{a:?}");
        // The middle of the big magenta purine: (46.9, 71.3) of 100.
        let g = at(23, 35);
        assert_eq!(g.a(), 255);
        assert!(g.r() > g.g(), "{g:?}");
    }
}
