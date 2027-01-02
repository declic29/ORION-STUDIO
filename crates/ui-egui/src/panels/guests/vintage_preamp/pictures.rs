//! The faces of NOVA and ASTRIA: a file each, made for the plug-in, with the face at rest and a small picture of every
//! control as it looks lit, down or turned. They are read and sent to the graphics card the first time they are shown.

use egui::{Color32, Painter, Rect, TextureHandle, pos2, vec2};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// How many points of the files one unit of the face is.
const FINE: u32 = 2;

/// Where a picture goes, in points of the file, and its JPEG.
struct Patch {
    at: [u32; 4],
    jpeg: &'static [u8],
}

pub(super) struct Face {
    patches: HashMap<&'static str, Patch>,
    astria: bool,
}

static NOVA: LazyLock<Face> = LazyLock::new(|| Face::read(include_bytes!("../../../../../../assets/vintage-preamp/nova.bin"), false));
static ASTRIA: LazyLock<Face> = LazyLock::new(|| Face::read(include_bytes!("../../../../../../assets/vintage-preamp/astria.bin"), true));

/// The pictures that are on the graphics card, by model, size and name.
type Sent = Arc<Mutex<HashMap<(bool, bool, &'static str), Option<TextureHandle>>>>;

pub(super) fn face(astria: bool) -> &'static Face {
    if astria { &ASTRIA } else { &NOVA }
}

/// The next `N` bytes.
fn take<const N: usize>(file: &mut &'static [u8]) -> Option<[u8; N]> {
    let (head, rest) = file.split_first_chunk::<N>()?;
    *file = rest;
    Some(*head)
}

fn number(file: &mut &'static [u8]) -> Option<u32> {
    take(file).map(u32::from_le_bytes)
}

impl Face {
    fn read(file: &'static [u8], astria: bool) -> Self {
        let mut patches = HashMap::new();
        let mut file = file;
        let header: Option<[u8; 4]> = take(&mut file);
        let count = header.and_then(|_| number(&mut file)).unwrap_or(0);
        for _ in 0..count {
            let Some((name, patch)) = Self::patch(&mut file) else { break };
            patches.insert(name, patch);
        }
        Self { patches, astria }
    }

    fn patch(file: &mut &'static [u8]) -> Option<(&'static str, Patch)> {
        let (name, rest) = file.split_at_checked(32)?;
        *file = rest;
        let name = std::str::from_utf8(name).ok()?.trim_end_matches('\0');
        let at = [number(file)?, number(file)?, number(file)?, number(file)?];
        let size = number(file)? as usize;
        let (jpeg, rest) = file.split_at_checked(size)?;
        *file = rest;
        Some((name, Patch { at, jpeg }))
    }

    /// Draws one of the pictures on the face that fills `r`, if the file has it.
    pub(super) fn paint(&self, p: &Painter, r: Rect, name: &str) {
        let Some((&name, patch)) = self.patches.get_key_value(name) else { return };
        // Half as large where that is enough: a graphics card that shrinks a picture more than twice leaves points out.
        let half = r.width() * p.pixels_per_point() <= 1200.0;
        let sent = p.ctx().data_mut(|d| Arc::clone(d.get_temp_mut_or_default::<Sent>(egui::Id::unique("vintage_preamp_pictures"))));
        let mut sent = sent.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(texture) = sent.entry((self.astria, half, name)).or_insert_with(|| patch.send(p.ctx(), name, half)) else { return };
        let [x, y, w, h] = if half { patch.even() } else { patch.at }.map(|v| v as f32 / FINE as f32);
        let k = r.width() / 1200.0;
        let place = Rect::from_min_size(r.min + vec2(x, y) * k, vec2(w, h) * k);
        p.image(texture.id(), place, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
}

impl Patch {
    /// Where it goes, out to even points, so that it can be halved.
    fn even(&self) -> [u32; 4] {
        let [x, y, w, h] = self.at;
        let (left, top) = (x & !1, y & !1);
        [left, top, (x + w).next_multiple_of(2) - left, (y + h).next_multiple_of(2) - top]
    }

    fn send(&self, ctx: &egui::Context, name: &str, half: bool) -> Option<TextureHandle> {
        let mut img = image::load_from_memory(self.jpeg).ok()?.to_rgba8();
        if half {
            let ([x, y, ..], [left, top, w, h]) = (self.at, self.even());
            let (wide, tall) = img.dimensions();
            let whole = image::RgbaImage::from_fn(w, h, |i, j| {
                // Its edge is the face's own: it goes on by a point where it starts between two.
                let (i, j) = ((i + left).saturating_sub(x).min(wide - 1), (j + top).saturating_sub(y).min(tall - 1));
                *img.get_pixel(i, j)
            });
            img = image::imageops::resize(&whole, w / 2, h / 2, image::imageops::FilterType::Triangle);
        }
        let size = [img.width() as usize, img.height() as usize];
        let img = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        Some(ctx.load_texture(format!("preamp {name}"), img, egui::TextureOptions::LINEAR))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_files_have_every_picture_where_it_goes() {
        for (astria, frames) in [(false, 24), (true, 6)] {
            let f = face(astria);
            assert_eq!(f.patches["bg"].at, [0, 0, 2400, 1080]);
            let knobs = ["input", "drive", "output", "mix", "load", "oversampling"];
            let turned = knobs.iter().flat_map(|k| (0..frames).map(move |i| format!("kn_{k}_{i}")));
            let keys = ["prev", "next", "A", "B", "copy"].map(|k| format!("key_{k}"));
            let switches = ["model", "impedance", "transformer", "analog", "phase", "autolevel", "bypass"].map(|k| format!("sw_{k}"));
            for name in turned.chain(keys).chain(switches).chain(["lamp".to_owned()]) {
                let p = f.patches.get(name.as_str()).unwrap_or_else(|| panic!("{name}"));
                let img = image::load_from_memory(p.jpeg).unwrap();
                assert_eq!([img.width(), img.height()], [p.at[2], p.at[3]], "{name}");
                let [x, y, w, h] = p.even();
                assert!(x % 2 == 0 && y % 2 == 0 && w % 2 == 0 && h % 2 == 0 && x + w <= 2400 && y + h <= 1080);
            }
        }
    }
}
