//! [`Film`]: writes the pictures of a Video track with a sound beside them, as an MP4 or a MOV. A single film that begins at
//! its own beginning is copied picture for picture, as it was coded. Anything else (cuts, gaps, several films) is coded
//! again, as H.264.

use crate::isobmff::{
    AacConfig, AvcConfig, Brand, CodecConfig, Edit, FourCc, Mp4Writer, PcmConfig, SampleEntry, Track, TrackConfig, WriteSample, WriterOptions,
};
use crate::movie::SharedSource;
use crate::{Frame, Movie, Result, VideoError};
use craft_video::h264::{Encoder, EncoderConfig, PacketFormat, Preset, RateControl, YuvFrame};
use std::io::{Seek, SeekFrom, Write};
use std::sync::Arc;

/// The ticks in a second that the lengths of the tracks are counted in.
const TICKS: u32 = 90_000;
/// The quality of pictures coded again: 18 can't be told from the original by eye.
const QUALITY: f32 = 18.0;
/// Two places in time that are the same one, in seconds.
const SAME: f64 = 0.000_5;
/// The largest side of a picture coded again.
const LARGEST: u32 = 4096;

/// A stretch of a movie on the film: from `start`, for `length` seconds, the movie from its second `from` on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cut {
    pub movie: usize,
    pub start: f64,
    pub from: f64,
    pub length: f64,
}

/// The sound beside the pictures.
#[derive(Debug, Clone, PartialEq)]
pub enum Sound {
    /// Packets of 1024 samples; the first `priming` samples they come to aren't heard.
    Aac { config: Vec<u8>, channels: u32, hz: u32, priming: u32 },
    /// Interleaved 24-bit samples, the low byte first.
    Pcm { channels: u32, hz: u32 },
}

/// Writes what the index of the file says of how the pictures are turned, which the writer of the container doesn't.
struct Turned<W> {
    out: W,
    matrix: Option<[i32; 9]>,
}

impl<W: Write> Write for Turned<W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        // The index comes in one piece.
        let whole = bytes.get(..4).and_then(|n| n.try_into().ok()).map(u32::from_be_bytes) == u32::try_from(bytes.len()).ok();
        if let Some(matrix) = self.matrix.filter(|_| whole && bytes.get(4..8) == Some(b"moov")) {
            let mut index = bytes.to_vec();
            if let Some(at) = matrix_place(&index) {
                for (to, v) in index.get_mut(at..).unwrap_or_default().as_chunks_mut::<4>().0.iter_mut().zip(matrix) {
                    to.copy_from_slice(&v.to_be_bytes());
                }
            }
            self.out.write_all(&index)?;
            return Ok(bytes.len());
        }
        self.out.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}

impl<W: Seek> Seek for Turned<W> {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        self.out.seek(to)
    }
}

/// Where the first track of the index `moov` has its matrix.
fn matrix_place(moov: &[u8]) -> Option<usize> {
    let inside = |name: &[u8; 4], from: usize| {
        let mut at = from;
        loop {
            let size = u32::from_be_bytes(moov.get(at..at + 4)?.try_into().ok()?) as usize;
            if moov.get(at + 4..at + 8)? == name {
                return Some(at + 8);
            }
            at = at.checked_add(size.max(8))?;
        }
    };
    let head = inside(b"tkhd", inside(b"trak", 8)?)?;
    Some(head + if moov.get(head) == Some(&1) { 52 } else { 40 })
}

/// How the pictures get there.
enum Pictures {
    /// The samples of the movie, from `next` up to `end`.
    Copied {
        movie: Box<Movie>,
        next: usize,
        end: usize,
    },
    Coded(Box<Coded>),
}

struct Coded {
    movies: Vec<Movie>,
    encoder: Encoder,
    size: (u32, u32),
    /// Pictures a second, as a fraction.
    rate: (u32, u32),
    next: u64,
    count: u64,
}

/// A film under way: [`Film::picture`] and [`Film::sound`] until both are at its end, then [`Film::finish`].
pub struct Film<W: Write + Seek> {
    out: Mp4Writer<Turned<W>>,
    pictures: Pictures,
    cuts: Vec<Cut>,
    length: f64,
    picture_track: usize,
    sound_track: usize,
}

impl<W: Write + Seek> std::fmt::Debug for Film<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Film").field("cuts", &self.cuts).field("length", &self.length).finish_non_exhaustive()
    }
}

fn wrong(e: impl std::fmt::Display) -> VideoError {
    VideoError::Write(e.to_string())
}

/// Cuts that go on where the one before them ends, in the film and in the movie, as one.
fn joined(cuts: Vec<Cut>) -> Vec<Cut> {
    let mut out: Vec<Cut> = Vec::new();
    for c in cuts {
        match out.last_mut() {
            Some(l)
                if l.movie == c.movie && (l.start + l.length - c.start).abs() < SAME && ((c.from - l.from) - (c.start - l.start)).abs() < SAME =>
            {
                l.length = c.start + c.length - l.start;
            }
            _ => out.push(c),
        }
    }
    out
}

/// The pictures a second of most films have names of their own: 23.976 is 24000/1001.
fn rate_of(movie: f64) -> (u32, u32) {
    let movie = if (1.0..=240.0).contains(&movie) { movie } else { 25.0 };
    let whole = movie.round();
    if (movie - whole).abs() < 0.003 {
        return (whole as u32, 1);
    }
    let above = movie.ceil();
    if (movie - above * 1000.0 / 1001.0).abs() < 0.003 {
        return (above as u32 * 1000, 1001);
    }
    ((movie * 1000.0).round() as u32, 1000)
}

/// What of `movie` is copied for a film of `length` seconds that is `cut` alone: the first sample, the one after the last,
/// the time in the track the film starts at, and the samples' timescale. None when it has to be coded again.
fn copied(movie: &Movie, cut: &Cut, length: f64, mov: bool) -> Option<(usize, usize, Vec<Edit>)> {
    let track = movie.mp4_track()?;
    let all_whole = matches!(track.codec()?, CodecConfig::ProRes { .. } | CodecConfig::Jpeg { .. });
    let fits = match track.codec()? {
        CodecConfig::Avc(_) | CodecConfig::Hevc(_) => true,
        CodecConfig::Av1(_) | CodecConfig::Vp9(_) => !mov,
        CodecConfig::ProRes { .. } | CodecConfig::Jpeg { .. } => mov,
        _ => false,
    };
    let whole = cut.start.abs() < SAME && cut.length + SAME >= length && (cut.from.abs() < SAME || all_whole);
    if !fits || !whole || track.has_mixed_descriptions() {
        return None;
    }
    let scale = f64::from(track.timescale.max(1));
    let shown = |i: usize| track.presentation_pts(i).unwrap_or(0) as f64 / scale;
    let n = track.samples.len();
    let first = if cut.from.abs() < SAME { 0 } else { (0..n).rev().find(|i| shown(*i) <= cut.from + SAME)? };
    let end = (first..n).rev().find(|i| shown(*i) < cut.from + length - SAME)? + 1;
    let begins = track.samples.get(first)?.dts;
    // What the movie itself starts with: a wait, or pictures that come before its first.
    let at = (cut.from * scale).round() as i64 - track.edit_offset - begins;
    let ticks = |secs: f64| (secs * f64::from(TICKS)).round() as u64;
    let wait = if at < 0 { ticks(-at as f64 / scale) } else { 0 };
    let mut edits = Vec::new();
    if wait > 0 {
        edits.push(Edit { segment_duration: wait, media_time: -1, media_rate: 0x1_0000 });
    }
    edits.push(Edit { segment_duration: ticks(length).saturating_sub(wait), media_time: at.max(0), media_rate: 0x1_0000 });
    Some((first, end, edits))
}

fn sound_config(sound: &Sound, length: f64) -> TrackConfig {
    let (entry, hz, priming) = match sound {
        Sound::Aac { config, channels, hz, priming } => {
            let codec = CodecConfig::Aac(AacConfig::from_asc(config.clone()));
            (SampleEntry::audio(FourCc(*b"mp4a"), codec, *channels, f64::from(*hz), 16), *hz, *priming)
        }
        Sound::Pcm { channels, hz } => {
            let pcm = PcmConfig { bits: 24, float: false, big_endian: false, signed: true, channels: *channels, sample_rate: f64::from(*hz) };
            (SampleEntry::audio(FourCc(*b"lpcm"), CodecConfig::Pcm(pcm), *channels, f64::from(*hz), 24), *hz, 0)
        }
    };
    let mut track = TrackConfig::new(entry, hz);
    if priming > 0 {
        let all = (length * f64::from(TICKS)).round() as u64;
        track.edits = vec![Edit { segment_duration: all, media_time: i64::from(priming), media_rate: 0x1_0000 }];
        track.roll_distance = Some(-1);
    }
    track
}

impl<W: Write + Seek> Film<W> {
    /// Begins a film of `length` seconds in `out`. `cuts` follow one another and don't overlap; where there is none the film
    /// is black. The first movie says how large the pictures are and how many go in a second.
    pub fn new(out: W, movies: Vec<SharedSource>, cuts: Vec<Cut>, length: f64, mov: bool, sound: &Sound) -> Result<Film<W>> {
        let mut movies = movies.into_iter().map(Movie::open_source).collect::<Result<Vec<_>>>()?;
        let cuts = joined(cuts);
        let first = cuts.first().ok_or(VideoError::NoVideoTrack)?;
        if cuts.iter().any(|c| c.movie >= movies.len()) || !length.is_finite() || length <= 0.0 {
            return Err(VideoError::OutOfRange);
        }
        let whole = match cuts.as_slice() {
            [only] => movies.get(only.movie).and_then(|m| copied(m, only, length, mov)),
            _ => None,
        };
        let mut matrix = None;
        let (track, pictures) = if let Some((next, end, edits)) = whole {
            let movie = movies.swap_remove(first.movie);
            let from: &Track = movie.mp4_track().ok_or(VideoError::NoVideoTrack)?;
            let entry = from.decoded_entry().cloned().ok_or(VideoError::NoVideoTrack)?;
            let mut track = TrackConfig::new(entry, from.timescale);
            track.edits = edits;
            matrix = from.display_rotation().filter(|turns| *turns != 0).map(|_| from.matrix);
            (track, Pictures::Copied { movie: Box::new(movie), next, end })
        } else {
            let coded = Coded::new(movies, first.movie, length)?;
            (coded.track(length)?, Pictures::Coded(Box::new(coded)))
        };
        let mut options = WriterOptions::new(if mov { Brand::Mov } else { Brand::Mp4 });
        options.movie_timescale = TICKS;
        options.metadata = vec![("©too".into(), "Orion-Studio".into())];
        let mut out = Mp4Writer::new(Turned { out, matrix }, options).map_err(wrong)?;
        let picture_track = out.add_track(track).map_err(wrong)?;
        let sound_track = out.add_track(sound_config(sound, length)).map_err(wrong)?;
        Ok(Film { out, pictures, cuts, length, picture_track, sound_track })
    }

    /// Whether the pictures go in as they were coded.
    pub fn is_copied(&self) -> bool {
        matches!(self.pictures, Pictures::Copied { .. })
    }

    /// The time the pictures are at, in seconds; the film's length once they are all there.
    pub fn pictures_at(&self) -> f64 {
        match &self.pictures {
            Pictures::Copied { movie, next, end } if next < end => {
                movie.mp4_track().and_then(|t| Some((t, t.samples.get(*next)?))).map_or(self.length, |(t, s)| {
                    ((s.dts + t.edit_offset) as f64 / f64::from(t.timescale.max(1)) - self.cuts.first().map_or(0.0, |c| c.from)).max(0.0)
                })
            }
            Pictures::Coded(c) if c.next < c.count => c.time(c.next),
            _ => self.length,
        }
    }

    /// Writes the next picture. False once they are all there.
    pub fn picture(&mut self) -> Result<bool> {
        match &mut self.pictures {
            Pictures::Copied { movie, next, end } => {
                if next >= end {
                    return Ok(false);
                }
                let data = movie.sample(*next)?;
                let sample = movie.mp4_track().and_then(|t| t.samples.get(*next)).ok_or(VideoError::OutOfRange)?;
                let sample = WriteSample {
                    data: &data,
                    duration: sample.duration,
                    composition_offset: i32::try_from(sample.pts - sample.dts).unwrap_or(0),
                    is_sync: sample.is_sync,
                };
                self.out.write_sample(self.picture_track, sample).map_err(wrong)?;
                *next += 1;
                Ok(true)
            }
            Pictures::Coded(coded) => {
                let more = coded.next < coded.count;
                let packets = if more {
                    let (at, pts) = (coded.time(coded.next) + 0.5 * f64::from(coded.rate.1) / f64::from(coded.rate.0), coded.next as i64);
                    let cut = self.cuts.iter().rev().find(|c| c.start <= at && at < c.start + c.length);
                    let picture = coded.picture(cut, at)?;
                    coded.next += 1;
                    let (w, _) = coded.size;
                    let w = w as usize;
                    let frame = YuvFrame { y: &picture.y, u: &picture.u, v: &picture.v, y_stride: w, uv_stride: w / 2 };
                    let mut packets = coded.encoder.encode(&frame, pts).map_err(wrong)?;
                    if coded.next == coded.count {
                        packets.extend(coded.encoder.flush());
                    }
                    packets
                } else {
                    Vec::new()
                };
                for p in packets {
                    let sample = WriteSample {
                        data: &p.data,
                        duration: coded.rate.1,
                        composition_offset: i32::try_from((p.pts - p.dts) * i64::from(coded.rate.1)).unwrap_or(0),
                        is_sync: p.keyframe,
                    };
                    self.out.write_sample(self.picture_track, sample).map_err(wrong)?;
                }
                Ok(more)
            }
        }
    }

    /// Writes a packet of the sound, `samples` long, or any number of samples that aren't packed.
    pub fn sound(&mut self, data: &[u8], samples: u32) -> Result<()> {
        let sample = WriteSample { data, duration: samples, composition_offset: 0, is_sync: true };
        self.out.write_sample(self.sound_track, sample).map_err(wrong)
    }

    /// Writes the pictures that are left and the index of the file.
    pub fn finish(mut self) -> Result<W> {
        while self.picture()? {}
        Ok(self.out.finish().map_err(wrong)?.out)
    }
}

/// A picture as the encoder takes it, its colours at half the size.
struct Yuv {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

impl Coded {
    fn new(movies: Vec<Movie>, first: usize, length: f64) -> Result<Coded> {
        let info = movies.get(first).ok_or(VideoError::NoVideoTrack)?.info();
        if let Some(why) = movies.iter().find(|m| !m.info().decodable) {
            return Err(VideoError::Unsupported(format!("{} pictures can't be shown", why.info().codec_detail)));
        }
        let even = |v: f64| ((v / 2.0).round() as u32 * 2).clamp(16, LARGEST);
        let (wide, high) = (f64::from(info.height) * info.display_aspect(), f64::from(info.height));
        let fit = (f64::from(LARGEST) / wide.max(high)).min(1.0);
        let size = (even(wide * fit), even(high * fit));
        let rate = rate_of(info.frame_rate);
        let mut config = EncoderConfig::new(size.0, size.1, rate.0, rate.1);
        config.preset = Preset::Balanced;
        config.rate = RateControl::Crf(QUALITY);
        config.format = PacketFormat::LengthPrefixed;
        config.writer = "Orion-Studio".into();
        let encoder = Encoder::new(config).map_err(wrong)?;
        let count = ((length * f64::from(rate.0) / f64::from(rate.1)) - 0.01).ceil().max(1.0) as u64;
        Ok(Coded { movies, encoder, size, rate, next: 0, count })
    }

    fn track(&self, length: f64) -> Result<TrackConfig> {
        let config = AvcConfig::parse(&self.encoder.avcc()).map_err(wrong)?;
        let size = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
        let mut track = TrackConfig::new(SampleEntry::avc(config, size(self.size.0), size(self.size.1)), self.rate.0);
        // The pictures that wait for later ones to be coded first put off the first.
        let late = i64::from(self.count > 1) * i64::from(self.rate.1);
        track.edits = vec![Edit { segment_duration: (length * f64::from(TICKS)).round() as u64, media_time: late, media_rate: 0x1_0000 }];
        Ok(track)
    }

    fn time(&self, picture: u64) -> f64 {
        picture as f64 * f64::from(self.rate.1) / f64::from(self.rate.0)
    }

    /// What is shown at `at`, black without a `cut`.
    fn picture(&mut self, cut: Option<&Cut>, at: f64) -> Result<Yuv> {
        let (w, h) = (self.size.0 as usize, self.size.1 as usize);
        let mut out = Yuv { y: vec![16; w * h], u: vec![128; w * h / 4], v: vec![128; w * h / 4] };
        let Some(cut) = cut else { return Ok(out) };
        let Some(movie) = self.movies.get_mut(cut.movie) else { return Ok(out) };
        // (the last picture stays for a length rounded up)
        let secs = (cut.from + at - cut.start).clamp(0.0, (movie.info().duration - 0.001).max(0.0));
        let aspect = movie.info().display_aspect();
        let frame = match movie.frame_at(secs) {
            Ok(frame) => frame,
            Err(VideoError::OutOfRange) => return Ok(out),
            Err(e) => return Err(e),
        };
        place(&mut out, (w, h), &frame, aspect);
        Ok(out)
    }
}

/// Puts `frame` in the middle of a picture of `size`, as large as fits.
fn place(out: &mut Yuv, (w, h): (usize, usize), frame: &Arc<Frame>, aspect: f64) {
    let even = |v: f64, most: usize| ((v / 2.0).round() as usize * 2).clamp(2, most);
    let (fw, fh) = if w as f64 / h as f64 > aspect { (even(h as f64 * aspect, w), h) } else { (w, even(w as f64 / aspect, h)) };
    let (sw, sh) = (frame.width as usize, frame.height as usize);
    let scaled;
    let rgba = if (sw, sh) == (fw, fh) {
        &frame.rgba
    } else {
        scaled = crate::convert::scale_rgba(&frame.rgba, sw, sh, fw, fh);
        &scaled
    };
    let (left, top) = ((w - fw) / 4 * 2, (h - fh) / 4 * 2);
    // BT.709, the colours of high definition, from 16 to 235.
    for (row, line) in rgba.chunks_exact(fw * 4).enumerate() {
        let at = (top + row) * w + left;
        let Some(to) = out.y.get_mut(at..at + fw) else { continue };
        for (y, px) in to.iter_mut().zip(line.as_chunks::<4>().0) {
            let [r, g, b, _] = px.map(i32::from);
            *y = (((11_966 * r + 40_254 * g + 4_064 * b + 32_768) >> 16) + 16) as u8;
        }
    }
    for (row, lines) in rgba.chunks_exact(fw * 8).enumerate() {
        let (upper, lower) = lines.split_at(fw * 4);
        let at = (top / 2 + row) * (w / 2) + left / 2;
        for (k, (a, b)) in upper.as_chunks::<8>().0.iter().zip(lower.as_chunks::<8>().0).enumerate() {
            let sum = |c: usize| [a[c], a[c + 4], b[c], b[c + 4]].into_iter().map(i32::from).sum::<i32>();
            let (r, g, b) = (sum(0), sum(1), sum(2));
            let round = 131_072 + (128 << 18);
            if let (Some(u), Some(v)) = (out.u.get_mut(at + k), out.v.get_mut(at + k)) {
                *u = ((-6_596 * r - 22_189 * g + 28_785 * b + round) >> 18).clamp(16, 240) as u8;
                *v = ((28_785 * r - 26_145 * g - 2_640 * b + round) >> 18).clamp(16, 240) as u8;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn export(movies: &[&[u8]], cuts: &[Cut], length: f64, mov: bool) -> (bool, Movie) {
        let sources = movies.iter().map(|m| Arc::new(m.to_vec()) as SharedSource).collect();
        let sound = Sound::Pcm { channels: 2, hz: 48_000 };
        let mut film = Film::new(Cursor::new(Vec::new()), sources, cuts.to_vec(), length, mov, &sound).unwrap();
        film.sound(&vec![0; (length * 48_000.0) as usize * 6], 1).unwrap();
        while film.picture().unwrap() {}
        assert!((film.pictures_at() - length).abs() < 1e-9);
        let copied = film.is_copied();
        (copied, Movie::open(film.finish().unwrap().into_inner()).unwrap())
    }

    fn cut(movie: usize, start: f64, from: f64, length: f64) -> Cut {
        Cut { movie, start, from, length }
    }

    #[test]
    fn a_whole_film_is_copied_also_when_it_is_cut_and_goes_on() {
        let bytes = crate::synth::h264_mp4(30, 10).unwrap();
        let mut movie = Movie::open(bytes.clone()).unwrap();
        let length = movie.info().duration;
        let at = length / 2.0;
        let (copied, mut made) = export(&[&bytes], &[cut(0, 0.0, 0.0, at), cut(0, at, at, length - at)], length, false);
        assert!(copied && made.info().has_audio);
        assert!((made.info().duration - length).abs() < 0.01, "{}", made.info().duration);
        assert_eq!(made.info().frame_count, 30);
        for k in [0, 11, 29] {
            assert_eq!(made.frame(k).unwrap().rgba, movie.frame(k).unwrap().rgba, "{k}");
        }
        // Its end left out.
        let (copied, made) = export(&[&bytes], &[cut(0, 0.0, 0.0, at)], at, true);
        assert!(copied && made.info().frame_count == 15, "{}", made.info().frame_count);
    }

    #[test]
    fn a_film_shot_upright_stays_upright() {
        let phone = include_bytes!("data/hevc-10bit-turned.mp4");
        let (copied, mut made) = export(&[phone], &[cut(0, 0.0, 0.0, 1.0)], 1.0, false);
        assert!(copied);
        assert_eq!((made.info().width, made.info().height), (48, 64));
        assert_eq!(made.frame(3).unwrap().rgba, Movie::open(phone.to_vec()).unwrap().frame(3).unwrap().rgba);
    }

    #[test]
    fn cuts_gaps_and_other_films_are_coded_again() {
        let (phone, web) = (&include_bytes!("data/hevc-10bit-turned.mp4")[..], &include_bytes!("data/vp9.mp4")[..]);
        // The one from the web, nothing, and the upright one in the middle.
        let (copied, mut made) = export(&[web, phone], &[cut(0, 0.0, 0.5, 0.5), cut(1, 1.0, 0.0, 1.0)], 2.0, false);
        assert!(!copied);
        let info = made.info().clone();
        assert_eq!((info.width, info.height, info.frame_count, info.codec.as_str()), (64, 48, 20, "h264"));
        let mut look = |k: usize, x: usize, y: usize| {
            let f = made.frame(k).unwrap();
            let px = &f.rgba[(y * 64 + x) * 4..][..3];
            match (px[0] > 120, px[2] > 120) {
                (true, false) => "red",
                (false, true) => "blue",
                (false, false) => "black",
                _ => "?",
            }
        };
        assert_eq!((look(2, 10, 24), look(2, 54, 24)), ("blue", "red"));
        assert_eq!((look(7, 10, 24), look(7, 54, 24)), ("black", "black"), "nothing there");
        assert_eq!((look(15, 32, 8), look(15, 32, 40), look(15, 4, 24)), ("blue", "red", "black"), "the upright one");
    }

    #[test]
    fn rates_keep_their_names() {
        for (rate, name) in [(23.976, (24_000, 1001)), (29.97, (30_000, 1001)), (25.0, (25, 1)), (59.9401, (60_000, 1001)), (12.5, (12_500, 1000))] {
            assert_eq!(rate_of(rate), name);
        }
    }
}
