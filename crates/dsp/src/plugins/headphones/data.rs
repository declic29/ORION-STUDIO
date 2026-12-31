//! What `assets/headphones` holds, worked out from the data of ASH-Toolset by `packaging/headphones.py`: how each headphone is
//! put right, the listening targets, and the rooms as two heads heard them, at 44.1 kHz.

use std::sync::OnceLock;

static HEADPHONES: &[u8] = include_bytes!("../../../../../assets/headphones/headphones.bin");
static CURVES: &[u8] = include_bytes!("../../../../../assets/headphones/curves.bin");
static ROOMS: &[u8] = include_bytes!("../../../../../assets/headphones/rooms.bin");

/// How many points a curve has, evenly from 20 Hz to 20 kHz by ear.
pub const POINTS: usize = 96;
pub const RATE: u32 = 44_100;
/// The low end is kept at this rate.
pub(super) const LOW_RATE: u32 = RATE / 4;
pub(super) const ANGLES: usize = 4;
pub(super) const LISTENERS: usize = 2;

/// Decibels at each of the points.
pub type Curve = [f32; POINTS];

/// The frequency of a point.
pub fn point_hz(i: usize) -> f32 {
    20.0 * 1000f32.powf(i as f32 / (POINTS - 1) as f32)
}

/// A headphone that was measured.
#[derive(Debug, Clone, Copy)]
pub struct Headphone {
    pub name: &'static str,
    pub in_ear: bool,
    curve: &'static [u8],
}

impl Headphone {
    /// What puts it right.
    pub fn curve(&self) -> Curve {
        curve(self.curve)
    }
}

fn curve(bytes: &[u8]) -> Curve {
    let mut c = [0.0; POINTS];
    c.iter_mut().zip(bytes).for_each(|(to, b)| *to = f32::from(*b as i8) * 0.25);
    c
}

/// Reads one piece after the other; past the end it reads nothing.
struct Reader(&'static [u8]);

impl Reader {
    fn take(&mut self, n: usize) -> &'static [u8] {
        let (a, b) = self.0.split_at(n.min(self.0.len()));
        self.0 = b;
        a
    }
    fn byte(&mut self) -> u8 {
        self.take(1).first().copied().unwrap_or(0)
    }
    fn four(&mut self) -> [u8; 4] {
        self.take(4).try_into().unwrap_or_default()
    }
    fn count(&mut self) -> usize {
        u32::from_le_bytes(self.four()) as usize
    }
    fn number(&mut self) -> f32 {
        f32::from_le_bytes(self.four())
    }
    /// A sound of eight bits a sample, with a scale for every 32.
    fn sound(&mut self) -> Sound {
        let n = self.count().min(self.0.len() / 33);
        Sound { scales: self.take(n), samples: self.take(n * 32) }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Sound {
    scales: &'static [u8],
    samples: &'static [u8],
}

impl Sound {
    pub(super) fn samples(&self) -> Vec<f32> {
        let blocks = self.samples.chunks(32).zip(self.scales);
        blocks
            .flat_map(|(b, e)| {
                let scale = 8.0 * 10f32.powf(-f32::from(*e) / 40.0) / 127.0;
                b.iter().map(move |v| f32::from(*v as i8) * scale)
            })
            .collect()
    }
}

/// How a room is joined to one of the heads.
pub(super) struct Join {
    pub(super) level: f32,
    pub(super) eq: Curve,
    /// The low end, for each ear.
    pub(super) low: [Sound; 2],
}

pub(super) struct Room {
    /// What is below comes from the low end instead of the room.
    pub(super) crossover: f32,
    pub(super) order: u8,
    /// What comes back from the walls: for one or two ranges of angles, each speaker, each ear.
    pub(super) walls: Vec<[[Sound; 2]; 2]>,
    pub(super) joins: Vec<Join>,
}

pub(super) struct Data {
    pub(super) headphones: Vec<Headphone>,
    /// What the ear itself does to a headphone's sound: over it, and in it.
    pub(super) ears: [Curve; 2],
    pub(super) targets: Vec<Curve>,
    /// Straight from the speakers: each head, angle, speaker and ear.
    pub(super) direct: Vec<[[[Sound; 2]; 2]; ANGLES]>,
    /// The first is no room at all: outdoors, on a quiet day.
    pub(super) rooms: Vec<Room>,
}

pub(super) fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(read)
}

/// The headphones that can be chosen, by name. `headphone` 1 is the first.
pub fn headphones() -> &'static [Headphone] {
    &data().headphones
}

fn read() -> Data {
    let mut r = Reader(HEADPHONES);
    let head = r.four();
    let headphones = (0..u16::from_le_bytes([head[0], head[1]]))
        .map(|_| {
            let n = usize::from(r.byte());
            let name = std::str::from_utf8(r.take(n)).unwrap_or_default();
            Headphone { name, in_ear: r.byte() == 1, curve: r.take(POINTS) }
        })
        .collect();
    let mut curves = CURVES.chunks(POINTS).map(curve);
    let mut next = || curves.next().unwrap_or([0.0; POINTS]);
    let ears = [next(), next()];
    let targets = curves.collect();
    let mut r = Reader(ROOMS);
    let direct = (0..LISTENERS).map(|_| std::array::from_fn(|_| std::array::from_fn(|_| std::array::from_fn(|_| r.sound())))).collect();
    let mut rooms = Vec::new();
    while !r.0.is_empty() {
        let (crossover, order, ranges, _length) = (r.number(), r.byte(), r.byte(), r.count());
        let walls = (0..ranges.clamp(1, 2)).map(|_| std::array::from_fn(|_| std::array::from_fn(|_| r.sound()))).collect();
        let joins = (0..LISTENERS)
            .map(|_| {
                let (level, mean) = (r.number(), r.number());
                let eq = curve(r.take(POINTS)).map(|v| v + mean);
                Join { level, eq, low: std::array::from_fn(|_| r.sound()) }
            })
            .collect();
        rooms.push(Room { crossover, order, walls, joins });
    }
    Data { headphones, ears, targets, direct, rooms }
}
