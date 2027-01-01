//! File › Export › Film with the Mix: the pictures of the Video track with the mix as their sound.

use super::render::{FailedPlugin, MissingAudio, missing_audio, note_failed_plugins};
use super::{Out, bounce_layout, fill, preflight_bounce_destination};
use crate::{Engine, EngineError, Result};
use craft_audio::{CodecId, EncodeFormat, EncodeOptions, PacketEncoder};
use orion_dsp::offline::StreamResampler;
use orion_mix::RangeRender;
use orion_mix::downmix::{Downmix, Fold};
use orion_model::{ClipContent, Session, SourceId, TrackKind};
use orion_time::{Range, Samples};
use orion_video::{Cut, Film, SharedSource, Sound};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const ID: &str = "file.export_film";
/// The sound of an MP4, in bits a second for each channel.
const AAC_RATE: u32 = 160_000;
/// The most samples a second the sound of a film has.
const MOST_HZ: u32 = 48_000;

fn bad(why: impl Into<String>) -> EngineError {
    EngineError::BadParams(ID.into(), why.into())
}

/// What the export of a film came to.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FilmDone {
    pub path: String,
    pub bytes: u64,
    pub seconds: f64,
    /// The pictures went in as they were coded in the movie, without loss.
    pub copied: bool,
    pub failed_plugins: Vec<FailedPlugin>,
    pub missing_audio: Vec<MissingAudio>,
}

/// An export under way: [`FilmExport::step`] until it is done.
pub struct FilmExport {
    session: Arc<Session>,
    path: PathBuf,
    replace: bool,
    range: Range,
    render: RangeRender,
    film: Option<Film<Out>>,
    /// None for the samples as they are.
    encoder: Option<PacketEncoder>,
    resampler: Option<StreamResampler>,
    fold: Option<Fold>,
    hz: u32,
    /// What a film lasts, and how much of its sound is written.
    frames: u64,
    written: u64,
    block: Vec<Vec<f32>>,
    ended: bool,
    reads: Vec<(SourceId, u64)>,
}

/// The pictures seen from `range.start` to `range.end`, as the Video window shows them: in each place the topmost Video track
/// that has one.
fn seen(s: &Session, range: Range) -> Vec<(SourceId, Range, Samples)> {
    let clips: Vec<_> = s
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Video && !t.inactive && !t.mixer.mute)
        .flat_map(|t| t.clips())
        .filter(|c| !c.muted && c.range().overlaps(&range))
        .filter_map(|c| match c.content {
            ClipContent::Video { source, offset } => Some((source, c.range(), offset)),
            _ => None,
        })
        .collect();
    let mut edges: Vec<Samples> = clips.iter().flat_map(|(_, r, _)| [r.start, r.end]).chain([range.start, range.end]).collect();
    edges.retain(|at| (range.start..=range.end).contains(at));
    edges.sort_unstable();
    edges.dedup();
    let between = edges.iter().zip(edges.iter().skip(1)).map(|(a, b)| Range::new(*a, *b));
    between
        .filter_map(|r| clips.iter().find(|(_, clip, _)| clip.contains(r.start)).map(|(id, clip, offset)| (*id, r, offset + r.start - clip.start)))
        .collect()
}

/// From the first picture of the Video tracks to the last; None without any.
pub fn film_range(s: &Session) -> Option<Range> {
    let tracks = s.tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.inactive && !t.mixer.mute);
    let clips = tracks.flat_map(|t| t.clips()).filter(|c| !c.muted && c.is_video()).map(|c| c.range());
    clips.reduce(|a, b| Range::new(a.start.min(b.start), a.end.max(b.end))).filter(|r| !r.is_empty())
}

impl FilmExport {
    pub fn new(e: &Engine, path: &Path, range: Range, replace: bool) -> Result<FilmExport> {
        let s = e.session();
        if range.is_empty() || range.len() > s.sample_rate.samples(super::MAX_BOUNCE_SECS) {
            return Err(bad("the range is empty or longer than 4 hours"));
        }
        if orion_mix::uses_hardware(s) {
            return Err(bad("RELAY plays through outboard hardware: bypass it, or bounce the mix in real time first"));
        }
        preflight_bounce_destination(e, path, replace)?;
        let rate = s.sample_rate.as_f64();
        let (mut movies, mut ids, mut cuts) = (Vec::<SharedSource>::new(), Vec::new(), Vec::new());
        for (id, r, offset) in seen(s, range) {
            let movie = match ids.iter().position(|i| *i == id) {
                Some(known) => known,
                None => {
                    let v = s.video(id).ok_or_else(|| bad("a film is missing from the session"))?;
                    if let Some(why) = &v.offline {
                        return Err(EngineError::Io(format!("{}: {why}", v.name)));
                    }
                    movies.push(Arc::new(super::open_read(Path::new(&v.path))?));
                    ids.push(id);
                    movies.len() - 1
                }
            };
            let secs = |x: Samples| x as f64 / rate;
            cuts.push(Cut { movie, start: secs(r.start - range.start), from: secs(offset), length: secs(r.len()) });
        }
        if cuts.is_empty() {
            return Err(bad("there is no picture there: import a film on a Video track first"));
        }
        let (_, channels, fold) = bounce_layout(s, None, Some(Downmix::Stereo));
        let hz = s.sample_rate.hz().min(MOST_HZ);
        let resampler = (hz != s.sample_rate.hz()).then(|| StreamResampler::new(channels, s.sample_rate.hz(), hz));
        let length = range.len() as f64 / rate;
        let mov = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("mov"));
        let count = u32::try_from(channels).unwrap_or(2);
        let (encoder, sound) = if mov {
            (None, Sound::Pcm { channels: count, hz })
        } else {
            let options = EncodeOptions::new(EncodeFormat::Aac).with_bitrate(AAC_RATE * count);
            let encoder = PacketEncoder::new(CodecId::Aac, &options, hz, u16::try_from(channels).unwrap_or(2)).map_err(|err| bad(err.to_string()))?;
            let sound = Sound::Aac { config: encoder.codec_params().extradata.to_vec(), channels: count, hz, priming: encoder.priming() };
            (Some(encoder), sound)
        };
        let out = Out::create(path).map_err(|err| EngineError::Io(format!("{}: {err}", path.display())))?;
        let film = Film::new(out, movies, cuts, length, mov, &sound).map_err(|err| EngineError::Io(err.to_string()))?;
        let session = e.session_arc();
        Ok(FilmExport {
            render: RangeRender::new(&session, None, range, 1024),
            reads: orion_mix::read_failures_by_source(&session),
            session,
            path: path.to_owned(),
            replace,
            range,
            film: Some(film),
            encoder,
            resampler,
            fold,
            hz,
            frames: (length * f64::from(hz)).round().max(1.0) as u64,
            written: 0,
            block: Vec::new(),
            ended: false,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 0 to 1.
    pub fn progress(&self) -> f32 {
        let length = self.frames as f64 / f64::from(self.hz);
        let pictures = self.film.as_ref().map_or(1.0, |f| f.pictures_at() / length);
        (pictures.min(self.written as f64 / self.frames as f64) as f32).clamp(0.0, 1.0)
    }

    /// Goes on while `more` says so. The result once the file is there.
    pub fn step(&mut self, mut more: impl FnMut() -> bool) -> Result<Option<FilmDone>> {
        loop {
            let film = self.film.as_mut().ok_or_else(|| bad("the export is over"))?;
            let sound_at = if self.ended { f64::INFINITY } else { self.written as f64 / f64::from(self.hz) };
            // The pictures keep up with the sound, so that a player finds both in one place of the file.
            let drawn = film.pictures_at() <= sound_at && film.picture().map_err(|err| EngineError::Io(err.to_string()))?;
            if !drawn {
                if self.ended {
                    return self.finish().map(Some);
                }
                self.sound()?;
            }
            if !more() {
                return Ok(None);
            }
        }
    }

    pub fn run(mut self) -> Result<FilmDone> {
        loop {
            if let Some(done) = self.step(|| true)? {
                return Ok(done);
            }
        }
    }

    /// Renders a block of the mix and writes it.
    fn sound(&mut self) -> Result<()> {
        match self.render.next_block(&self.session) {
            Some((chunk, n)) => fill(&mut self.block, chunk, n, self.fold.as_ref(), 1.0),
            None => {
                self.ended = true;
                self.block = self.resampler.as_mut().map(StreamResampler::finish).unwrap_or_default();
                self.write_sound()?;
                return self.close_sound();
            }
        }
        if orion_mix::read_failures_since(&self.session, self.render.rendered(), &self.reads) > 0 {
            return Err(EngineError::Io(format!("{}: a streamed source could not be read", self.path.display())));
        }
        if let Some(resampler) = &mut self.resampler {
            self.block = resampler.push(&self.block);
        }
        self.write_sound()
    }

    fn write_sound(&mut self) -> Result<()> {
        let n = self.block.first().map_or(0, Vec::len);
        let n = n.min(usize::try_from(self.frames - self.written).unwrap_or(usize::MAX));
        if n == 0 {
            return Ok(());
        }
        for c in &mut self.block {
            c.iter_mut().for_each(|v| *v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { 0.0 });
        }
        self.written += n as u64;
        let io = |err: orion_video::VideoError| EngineError::Io(err.to_string());
        let Some(film) = &mut self.film else { return Ok(()) };
        let Some(encoder) = &mut self.encoder else {
            let mut bytes = Vec::with_capacity(n * self.block.len() * 3);
            for i in 0..n {
                for c in &self.block {
                    let v = (f64::from(c.get(i).copied().unwrap_or(0.0)) * 8_388_607.0).round() as i32;
                    bytes.extend_from_slice(v.to_le_bytes().get(..3).unwrap_or_default());
                }
            }
            return film.sound(&bytes, 1).map_err(io);
        };
        for packet in encoder.encode(&self.block, n).map_err(|err| EngineError::Io(err.to_string()))? {
            film.sound(&packet.data, packet.duration).map_err(io)?;
        }
        Ok(())
    }

    fn close_sound(&mut self) -> Result<()> {
        let (Some(encoder), Some(film)) = (&mut self.encoder, &mut self.film) else { return Ok(()) };
        for packet in encoder.finish().map_err(|err| EngineError::Io(err.to_string()))? {
            film.sound(&packet.data, packet.duration).map_err(|err| EngineError::Io(err.to_string()))?;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<FilmDone> {
        let film = self.film.take().ok_or_else(|| bad("the export is over"))?;
        let copied = film.is_copied();
        let out = film.finish().map_err(|err| EngineError::Io(format!("{}: {err}", self.path.display())))?;
        let bytes = out.complete(&self.path, self.replace)?;
        let mut failed_plugins = Vec::new();
        note_failed_plugins(&mut failed_plugins, &self.session, &self.render.failed_plugins(&self.session));
        Ok(FilmDone {
            path: self.path.to_string_lossy().into_owned(),
            bytes,
            seconds: self.frames as f64 / f64::from(self.hz),
            copied,
            failed_plugins,
            missing_audio: missing_audio(&self.session, &self.render.tracks_heard(&self.session), self.range),
        })
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    #[test]
    fn the_film_of_a_video_track_gets_the_mix() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
        crate::io::write_file(&file("film.mp4"), &orion_video::synth::h264_mp4(30, 10).unwrap()).unwrap();
        let mut e = crate::demo::demo_engine();
        assert!(e.execute("file.export_film", &json!({"path": file("none.mp4")})).unwrap_err().to_string().contains("no picture"));
        // On the Video track asked for, though another comes first.
        e.execute("track.new", &json!({"kind": "video", "name": "First"})).unwrap();
        let second = e.execute("track.new", &json!({"kind": "video", "name": "Second"})).unwrap()["tracks"][0].as_u64().unwrap();
        let placed = e.execute("file.import_video", &json!({"path": file("film.mp4"), "at": 48_000, "track": second})).unwrap();
        assert_eq!(placed["video"]["track"], second);
        let seconds = placed["video"]["info"]["duration"].as_f64().unwrap();
        // (packed sound is never quite the same)
        for (name, most) in [("out.mp4", 0.1), ("out.mov", 1e-6)] {
            let done = e.execute("file.export_film", &json!({"path": file(name)})).unwrap();
            assert_eq!(done["copied"], true, "{name}");
            assert!((done["seconds"].as_f64().unwrap() - seconds).abs() < 0.001);
            let heard =
                |name: &str| -> Vec<f32> { crate::io::decode_import(&file(name), 48_000).unwrap().audio.buffer.channels[0][..40_000].to_vec() };
            let a = heard(name);
            let mix = e.execute(
                "file.bounce_mix",
                &json!({"path": file("mix.wav"), "replace": true, "start": 48_000, "length": (seconds * 48_000.0) as i64}),
            );
            mix.unwrap();
            let b = heard("mix.wav");
            let apart: f32 = a.iter().zip(&b).map(|(a, b)| (a - b).powi(2)).sum();
            let loud: f32 = b.iter().map(|b| b * b).sum();
            assert!(loud > 1.0 && apart < loud * most, "{name}: {apart} of {loud}");
        }
        // The mix alone, packed the same way.
        e.execute("file.bounce_mix", &json!({"path": file("mix.m4a"), "start": 48_000, "end": 96_000})).unwrap();
        assert!(crate::io::decode_import(&file("mix.m4a"), 48_000).unwrap().audio.buffer.channels[0].len() >= 48_000);
        assert!(e.execute("file.export_film", &json!({"path": file("out.mp4")})).is_err(), "not over a file there is");
        // A wait before the film: black, and coded again.
        let done = e.execute("file.export_film", &json!({"path": file("black"), "start": 24_000, "end": 72_000})).unwrap();
        assert_eq!((done["copied"].as_bool(), done["path"].as_str().unwrap().ends_with("black.mp4")), (Some(false), true));
    }
}
