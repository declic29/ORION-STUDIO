//! A flower of colours: two rings of petals, the pale ones inside, a ring that has the colour chosen, and an arc beside it
//! that goes from its light shades to its dark ones. After the lotus shape of BlossomColorPicker, copyright (c) 2026 Jayce
//! Li, MIT (see `NOTICE`), drawn here by the app itself.

use crate::localization::text;
use crate::theme::{Tokens, rgb};
use egui::epaint::Mesh;
use egui::{Color32, Key, Modifiers, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2};
use std::sync::LazyLock;

/// The hue in degrees, the saturation and the lightness of the petals, clockwise from the top.
const OUTER: [(f32, f32, f32); 12] = [
    (47.0, 0.97, 0.65),
    (37.0, 0.98, 0.65),
    (27.0, 0.95, 0.64),
    (14.0, 0.90, 0.64),
    (0.0, 0.85, 0.64),
    (327.0, 0.75, 0.62),
    (285.0, 0.51, 0.59),
    (257.0, 0.65, 0.64),
    (225.0, 0.71, 0.65),
    (202.0, 0.68, 0.65),
    (151.0, 0.43, 0.63),
    (96.0, 0.49, 0.67),
];
const INNER: [(f32, f32, f32); 6] =
    [(50.0, 0.95, 0.85), (26.0, 0.89, 0.89), (345.0, 0.77, 0.88), (283.0, 0.47, 0.84), (209.0, 0.70, 0.87), (116.0, 0.42, 0.87)];

const PETAL: f32 = 35.0;
const CORE: f32 = 17.5;
/// How far the petals' middles are from the flower's, inside and outside.
const RADII: [f32; 2] = [26.5, 42.0];
const RING: f32 = 81.5;
const ARC: f32 = 114.5;
/// How wide the ring and the arc are.
const BAR: f32 = 13.0;
/// The arc goes this far up and down from the right.
const SWEEP: f32 = std::f32::consts::FRAC_PI_6;
/// The darkest shade's lightness, at the arc's foot; its top is white.
const DARKEST: f32 = 0.2;
/// How long the flower takes to open, in seconds.
const BLOOM: f64 = 0.6;

/// A petal in a box one wide, its tip up, around the box's middle.
static LOTUS: LazyLock<Vec<Vec2>> = LazyLock::new(|| {
    let curves: [[(f32, f32); 4]; 4] = [
        [(50.0, 0.0), (58.0, 14.0), (96.0, 34.0), (96.0, 62.0)],
        [(96.0, 62.0), (96.0, 86.0), (76.0, 100.0), (50.0, 100.0)],
        [(50.0, 100.0), (24.0, 100.0), (4.0, 86.0), (4.0, 62.0)],
        [(4.0, 62.0), (4.0, 34.0), (42.0, 14.0), (50.0, 0.0)],
    ];
    let mut points = Vec::new();
    for c in &curves {
        for k in 0..8 {
            let t = k as f32 / 8.0;
            let weight = [(1.0 - t).powi(3), 3.0 * t * (1.0 - t).powi(2), 3.0 * t * t * (1.0 - t), t.powi(3)];
            let at = c.iter().zip(weight).fold(Vec2::ZERO, |sum, (p, w)| sum + vec2(p.0, p.1) * w);
            points.push(at / 100.0 - Vec2::splat(0.5));
        }
    }
    points
});

/// A colour by its hue (in degrees), its saturation and its lightness. The hue and the saturation stay while it is too light,
/// too dark or too grey to show them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Tone {
    hue: f32,
    /// What its shades have, but for the lightest.
    full: f32,
    now: [u8; 3],
}

fn srgb(hue: f32, saturation: f32, lightness: f32) -> [u8; 3] {
    let reach = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n: f32| {
        let k = (n + hue / 30.0).rem_euclid(12.0);
        ((lightness - reach * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0).round() as u8
    })
}

/// The hue, the saturation and the lightness of `c`.
fn hsl(c: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| f32::from(v) / 255.0);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((most + least) / 2.0, most - least);
    if d <= 0.0 {
        return (0.0, 0.0, l);
    }
    let h = if most == r {
        (g - b) / d
    } else if most == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    ((h * 60.0).rem_euclid(360.0), (d / (1.0 - (2.0 * l - 1.0).abs())).min(1.0), l)
}

impl Tone {
    pub(crate) fn new(c: [u8; 3]) -> Self {
        let (hue, full, _) = hsl(c);
        Self { hue, full, now: c }
    }

    pub(crate) fn srgb(&self) -> [u8; 3] {
        self.now
    }

    /// Becomes `c`, and keeps its hue when `c` has none.
    pub(crate) fn take(&mut self, c: [u8; 3]) {
        let (hue, full, _) = hsl(c);
        if full > 0.0 {
            (self.hue, self.full) = (hue, full);
        }
        self.now = c;
    }

    pub(crate) fn hue(&self) -> f32 {
        self.hue
    }

    pub(crate) fn saturation(&self) -> f32 {
        self.full
    }

    /// Takes the hue and the saturation. Black, white and the greys next to them take a shade that shows them.
    pub(crate) fn tint(&mut self, hue: f32, saturation: f32) {
        let l = hsl(self.now).2;
        let l = if (0.05..0.97).contains(&l) { l } else { 0.6 };
        (self.hue, self.full) = (hue.rem_euclid(360.0), saturation.clamp(0.0, 1.0));
        self.now = srgb(self.hue, self.full, l);
    }

    /// Where it is on the arc: 0 the lightest, 1 the darkest.
    fn shade(&self) -> f32 {
        ((1.0 - hsl(self.now).2) / (1.0 - DARKEST)).clamp(0.0, 1.0)
    }

    fn at_shade(&self, shade: f32) -> [u8; 3] {
        // White comes in softly.
        srgb(self.hue, self.full * (shade * 10.0).min(1.0), 1.0 - shade * (1.0 - DARKEST))
    }
}

/// A petal as it is drawn now.
struct Petal {
    ring: usize,
    color: (f32, f32, f32),
    middle: Pos2,
    size: f32,
    angle: f32,
    opacity: f32,
}

impl Petal {
    fn outline(&self) -> impl Iterator<Item = (Pos2, f32)> + '_ {
        let (sin, cos) = self.angle.sin_cos();
        LOTUS.iter().map(move |p| (self.middle + vec2(p.x * cos - p.y * sin, p.x * sin + p.y * cos) * self.size, p.y + 0.5))
    }

    fn holds(&self, at: Pos2) -> bool {
        // Back in the petal's own box, where its tip is up.
        let (sin, cos) = (-self.angle).sin_cos();
        let d = (at - self.middle) / self.size;
        let d = vec2(d.x * cos - d.y * sin, d.x * sin + d.y * cos);
        let mut inside = false;
        for (k, a) in LOTUS.iter().enumerate() {
            let Some(b) = LOTUS.get((k + 1) % LOTUS.len()) else { break };
            if (a.y > d.y) != (b.y > d.y) && d.x < (b.x - a.x) * (d.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
        }
        inside
    }

    /// Darker at its base and lighter at its tip.
    fn paint(&self, painter: &Painter, hovered: bool, chosen: bool) {
        let (h, s, l) = self.color;
        let fill = rgb(srgb(h, s, if hovered { (l * 1.07).min(0.95) } else { l }));
        let shaded = |from_base: f32| {
            let (with, by) =
                if from_base < 0.45 { (Color32::BLACK, 0.1 * (1.0 - from_base / 0.45)) } else { (Color32::WHITE, 0.33 * (from_base - 0.45)) };
            fill.lerp_to_gamma(with, by).gamma_multiply(self.opacity)
        };
        let mut mesh = Mesh::default();
        mesh.colored_vertex(self.middle, shaded(0.5));
        for (at, down) in self.outline() {
            mesh.colored_vertex(at, shaded(1.0 - down));
        }
        let n = LOTUS.len() as u32;
        for k in 0..n {
            mesh.add_triangle(0, 1 + k, 1 + (k + 1) % n);
        }
        painter.add(Shape::mesh(mesh));
        let edge = if chosen { Stroke::new(1.8, Color32::WHITE) } else { Stroke::new(1.0, fill.lerp_to_gamma(Color32::BLACK, 0.14)) };
        painter.add(Shape::closed_line(self.outline().map(|p| p.0).collect(), Stroke::new(edge.width, edge.color.gamma_multiply(self.opacity))));
    }
}

/// How far a petal is on its way, 0 to 1: it goes past its place, by `over`, and comes back.
fn spring(t: f32, over: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let way = (t / 0.36).min(1.0);
    let travel = way * way * (3.0 - 2.0 * way);
    let back = ((t - 0.36) / 0.56).clamp(0.0, 1.0);
    travel + over * (back * std::f32::consts::PI).sin()
}

/// What the flower's parts are at, `since` seconds after it began to open.
struct Opening {
    ms: f32,
}

impl Opening {
    fn after(&self, delay: f32, lasts: f32) -> f32 {
        ((self.ms - delay) / lasts).clamp(0.0, 1.0)
    }

    fn scale(&self) -> f32 {
        egui::lerp(0.72..=1.0, self.after(15.0, 105.0))
    }

    /// The petal's distance, size and opacity, as shares of what they come to. The outer ring opens clockwise, the inner one
    /// the other way.
    fn petal(&self, ring: usize, index: usize, of: usize) -> (f32, f32, f32) {
        let order = if ring == 1 { index } else { of - 1 - index } as f32 / (of - 1) as f32;
        let delay = 210.0 * order.powf(1.3);
        let way = spring(self.after(delay, 340.0), egui::lerp(0.15..=0.04, order));
        (0.5 + 0.5 * way, egui::lerp(0.7..=1.0, self.after(delay, 80.0)), self.after(delay, 80.0))
    }
}

/// The petals, from the lowest to the topmost. Each lies over the one before it, clockwise from the foot of its ring.
fn petals(middle: Pos2, opening: &Opening, pointer: Option<Pos2>) -> Vec<Petal> {
    let mut all = Vec::with_capacity(OUTER.len() + INNER.len());
    for (ring, colors, radius) in [(1, &OUTER[..], RADII[1]), (0, &INNER[..], RADII[0])] {
        let of = colors.len();
        for step in 0..of {
            let index = (of / 2 + step) % of;
            let Some(&color) = colors.get(index) else { continue };
            let angle = index as f32 / of as f32 * std::f32::consts::TAU;
            let (far, size, opacity) = opening.petal(ring, index, of);
            let mut place = middle + vec2(angle.sin(), -angle.cos()) * radius * far * opening.scale();
            // They make room for the pointer.
            if let Some(d) = pointer.map(|p| place - p).filter(|d| d.length() < 60.0 && d.length() > PETAL / 2.0) {
                place += d.normalized() * (1.0 - d.length() / 60.0) * 5.0;
            }
            all.push(Petal { ring, color, middle: place, size: PETAL * size * opening.scale(), angle, opacity });
        }
    }
    all
}

fn arrows(ui: &Ui, id: egui::Id) -> Vec2 {
    let locked = egui::EventFilter { horizontal_arrows: true, vertical_arrows: true, ..Default::default() };
    ui.memory_mut(|m| m.set_focus_lock_filter(id, locked));
    let step = |key| if ui.input_mut(|i| i.consume_key(Modifiers::NONE, key)) { 1.0 } else { 0.0 };
    vec2(step(Key::ArrowRight) - step(Key::ArrowLeft), step(Key::ArrowUp) - step(Key::ArrowDown))
}

/// The flower, which began to open at `opened` (the time of the frames). True when it changed `tone`: by the pointer, or by
/// the arrow keys while it has the focus.
pub(crate) fn show(ui: &mut Ui, tone: &mut Tone, opened: f64) -> bool {
    let half = RING + BAR / 2.0 + 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(half + ARC + BAR / 2.0 + 2.0, half * 2.0), Sense::hover());
    let flower = Rect::from_min_size(rect.min, Vec2::splat(half * 2.0));
    let middle = flower.center();
    let still = ui.style().animation_time <= 0.0;
    let since = ui.input(|i| i.time) - opened;
    if since < BLOOM && !still {
        ui.ctx().request_repaint();
    }
    let opening = Opening { ms: if still { 1e6 } else { (since * 1_000.0) as f32 } };
    let resp = ui.interact(flower, ui.scope_id().with("blossom"), Sense::click_and_drag());
    let dial = Rect::from_min_max(
        pos2(middle.x + ARC * SWEEP.cos() - BAR, middle.y - ARC * SWEEP.sin() - BAR),
        pos2(rect.max.x, middle.y + ARC * SWEEP.sin() + BAR),
    );
    let shades = ui.interact(dial, ui.scope_id().with("blossom-shade"), Sense::click_and_drag());
    let pointer = resp.hover_pos().filter(|_| since >= BLOOM || still);
    let petals = petals(middle, &opening, pointer);
    let under = pointer.and_then(|at| top_at(&petals, at));
    let mut changed = false;
    if (resp.is_pointer_button_down_on() || resp.dragged())
        && let Some(petal) = resp.interact_pointer_pos().and_then(|at| top_at(&petals, at)).and_then(|k| petals.get(k))
    {
        let (h, s, l) = petal.color;
        tone.take(srgb(h, s, l));
        (tone.hue, tone.full) = (h, s);
        changed = true;
    }
    if resp.has_focus() {
        let by = arrows(ui, resp.id);
        if by != Vec2::ZERO {
            tone.tint(tone.hue + by.x * 7.0, tone.full + by.y * 0.05);
            changed = true;
        }
    }
    if let Some(shade) = shade_asked(ui, &shades, middle, tone) {
        tone.now = tone.at_shade(shade);
        changed = true;
    }
    let code = {
        let [r, g, b] = tone.now;
        format!("#{r:02X}{g:02X}{b:02X}")
    };
    resp.widget_info(|| {
        let mut info = egui::WidgetInfo::labeled(egui::Role::ColorWell, true, text("Color flower"));
        info.current_text_value = Some(code.clone());
        info
    });
    shades.widget_info(|| egui::WidgetInfo::slider(true, f64::from(tone.shade() * 100.0).round(), text("Shade")));
    let painter = ui.painter_at(rect.expand(2.0));
    paint_ring(&painter, middle, &opening, tone.now, resp.has_focus());
    paint_petals(&painter, &petals, under, tone);
    painter.circle_filled(middle, CORE * opening.scale(), Color32::WHITE);
    paint_arc(&painter, middle, tone, opening.after(180.0, 200.0), &shades);
    let hand = under.is_some() || shades.hovered();
    if hand {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    changed
}

/// The petal one sees at `at`; the flower's heart covers them.
fn top_at(petals: &[Petal], at: Pos2) -> Option<usize> {
    let found = petals.iter().rposition(|p| p.holds(at))?;
    let (petal, middle) = (petals.get(found)?, petals.iter().fold(Vec2::ZERO, |sum, p| sum + p.middle.to_vec2()) / petals.len() as f32);
    if (at.to_vec2() - middle).length() < CORE {
        return None;
    }
    // The petal at a ring's foot lies over its neighbour on the right.
    let foot = petals.iter().position(|p| p.ring == petal.ring)?;
    Some(if at.x > middle.x && petals.get(foot)?.holds(at) { foot } else { found })
}

/// The shade the pointer or the arrow keys ask for.
fn shade_asked(ui: &Ui, resp: &egui::Response, middle: Pos2, tone: &Tone) -> Option<f32> {
    if (resp.is_pointer_button_down_on() || resp.dragged())
        && let Some(at) = resp.interact_pointer_pos()
    {
        let d = at - middle;
        return Some(((d.y.atan2(d.x).clamp(-SWEEP, SWEEP) + SWEEP) / (2.0 * SWEEP)).clamp(0.0, 1.0));
    }
    if !resp.has_focus() {
        return None;
    }
    let by = arrows(ui, resp.id);
    (by != Vec2::ZERO).then(|| (tone.shade() + (by.x - by.y) * 0.02).clamp(0.0, 1.0))
}

fn paint_ring(painter: &Painter, middle: Pos2, opening: &Opening, now: [u8; 3], focus: bool) {
    let t = Tokens::current();
    let scale = opening.scale();
    // A disc over a larger one: what is left of the larger one is the ring.
    let (inner, outer) = (RING - BAR / 2.0, RING + BAR / 2.0);
    let ground = t.toolbar_bg.lerp_to_gamma(rgb(now), 0.15);
    painter.circle_filled(middle, outer * scale, ground.lerp_to_gamma(rgb(now), opening.after(90.0, 170.0)));
    painter.circle_filled(middle, inner * scale, ground);
    let line = if focus { Stroke::new(2.0, t.text) } else { Stroke::new(1.0, crate::panels::palette_outline(&t)) };
    painter.circle_stroke(middle, outer * scale - line.width / 2.0, line);
}

fn paint_petals(painter: &Painter, petals: &[Petal], under: Option<usize>, tone: &Tone) {
    let chosen = |p: &Petal| {
        let (h, s, l) = p.color;
        tone.now == srgb(h, s, l)
    };
    for ring in [1, 0] {
        for (k, p) in petals.iter().enumerate().filter(|(_, p)| p.ring == ring) {
            p.paint(painter, under == Some(k), chosen(p));
        }
        // The last one laid is under the first, so that the ring has no beginning.
        if let Some((k, foot)) = petals.iter().enumerate().find(|(_, p)| p.ring == ring) {
            let clip = painter.clip_rect();
            let right = painter.with_clip_rect(Rect::from_min_max(pos2(foot.middle.x, clip.min.y), clip.max));
            foot.paint(&right, under == Some(k), chosen(foot));
        }
    }
}

fn paint_arc(painter: &Painter, middle: Pos2, tone: &Tone, opacity: f32, resp: &egui::Response) {
    const STEPS: u32 = 90;
    let place = |shade: f32| middle + Vec2::angled((shade * 2.0 - 1.0) * SWEEP) * ARC;
    let t = Tokens::current();
    for k in 0..=STEPS {
        painter.circle_filled(place(k as f32 / STEPS as f32), BAR / 2.0, rgb(tone.at_shade(k as f32 / STEPS as f32)).gamma_multiply(opacity));
    }
    let at = place(tone.shade());
    let line = if resp.has_focus() || resp.hovered() { 3.0 } else { 2.0 };
    painter.circle_filled(at, BAR / 2.0 + line, t.toolbar_bg.gamma_multiply(opacity));
    painter.circle(at, BAR / 2.0, rgb(tone.now).gamma_multiply(opacity), Stroke::new(line, Color32::WHITE.gamma_multiply(opacity)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_comes_back_from_its_hue_saturation_and_lightness() {
        for c in [[255, 0, 0], [12, 200, 90], [80, 80, 255], [201, 199, 3], [7, 7, 7], [255, 255, 255], [0, 0, 0]] {
            let (h, s, l) = hsl(c);
            assert_eq!(srgb(h, s, l), c);
            assert_eq!(Tone::new(c).srgb(), c);
        }
        let mut tone = Tone::new([12, 200, 90]);
        let hue = tone.hue();
        tone.now = tone.at_shade(0.0);
        assert_eq!(tone.srgb(), [255, 255, 255]);
        tone.take([0, 0, 0]);
        assert!((tone.hue() - hue).abs() < 0.01, "black keeps the hue it was");
        tone.tint(0.0, 1.0);
        assert!(tone.srgb()[0] > 200, "and a hue can be seen again");
    }

    #[test]
    fn every_petal_can_be_picked_at_its_tip() {
        let (middle, open) = (pos2(200.0, 200.0), Opening { ms: 1e6 });
        let all = petals(middle, &open, None);
        for (colors, out) in [(&OUTER[..], RADII[1] + 12.0), (&INNER[..], RADII[0] + 9.0)] {
            for (k, color) in colors.iter().enumerate() {
                let angle = k as f32 / colors.len() as f32 * std::f32::consts::TAU;
                let found = top_at(&all, middle + vec2(angle.sin(), -angle.cos()) * out).and_then(|p| all.get(p));
                assert_eq!(found.map(|p| p.color), Some(*color), "petal {k}");
            }
        }
        assert!(top_at(&all, middle).is_none(), "the heart");
    }
}
