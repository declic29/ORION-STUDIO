//! The effects of other authors that are played by their own code (crate `orion-guests`): what they have in common. Each has
//! its parameters and presets in a file of its own.

pub mod mastering;
pub mod skunk;
pub mod tube_channel;
pub mod voice;

use crate::params::Params;
use crate::plugins::live::Live;
use crate::util::{frames_in, sane_channels, sane_sr};
use crate::{Plugin, PluginInfo, Transport};
use std::sync::Arc;

/// What is particular to one of them.
#[derive(Clone, Copy)]
pub(crate) struct Guest {
    info: &'static PluginInfo,
    kind: orion_guests::Kind,
    /// The parameters that change how far it holds the sound back.
    latency: &'static [&'static str],
    /// The switch that has it listen to its sidechain, if it has one.
    keyed: Option<&'static str>,
}

/// A starting point: its name, and what it sets. The other parameters go back to where they start.
#[derive(Debug, Clone, Copy)]
pub struct Preset {
    pub name: &'static str,
    pub values: &'static [(&'static str, f32)],
}

pub(crate) const ALL: [Guest; 4] = [tube_channel::GUEST, voice::GUEST, mastering::GUEST, skunk::GUEST];

/// The one with this id.
pub(crate) fn make(id: &str) -> Option<Hosted> {
    ALL.into_iter().find(|g| g.info.id == id).map(Hosted::new)
}

/// One of them, playing.
pub struct Hosted {
    guest: Guest,
    p: Params,
    /// One for each pair of channels.
    #[cfg(not(target_arch = "wasm32"))]
    units: Vec<orion_guests::Guest>,
    channels: usize,
    /// The most frames at a time.
    block: usize,
    rate: f32,
    offline: bool,
    keyed: bool,
    live: Arc<Live>,
}

impl Hosted {
    fn new(guest: Guest) -> Self {
        Self {
            guest,
            p: Params::new(guest.info.params),
            #[cfg(not(target_arch = "wasm32"))]
            units: Vec::new(),
            channels: 0,
            block: 1,
            rate: 48_000.0,
            offline: false,
            keyed: false,
            live: Live::new(guest.info.id),
        }
    }

    fn update(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        for unit in &mut self.units {
            for (i, v) in self.p.all().iter().enumerate() {
                unit.set(i, *v);
            }
        }
    }

    fn play(&mut self, io: &mut [Vec<f32>], key: Option<&[Vec<f32>]>, frames: usize) {
        let ch = self.channels.min(io.len());
        let frames = frames_in(io, frames, ch);
        if frames == 0 || ch == 0 {
            return;
        }
        let side = |io: &[Vec<f32>], i: usize| i.min(ch - 1).min(io.len() - 1);
        if !self.offline {
            self.live.put_input(&io[0][..frames], &io[side(io, 1)][..frames]);
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            for what in self.live.take_asked() {
                self.units.iter_mut().for_each(|u| u.act(what as i32));
            }
            let key = key.and_then(|k| Some((k.first()?, k.get(1).or(k.first())?))).map(|(l, r)| (l.as_slice(), r.as_slice()));
            // Never more at a time than they were made ready for.
            for from in (0..frames).step_by(self.block) {
                let to = frames.min(from + self.block);
                let key = key.and_then(|(l, r)| Some((l.get(from..to)?, r.get(from..to)?)));
                for (pair, unit) in io[..ch].chunks_mut(2).zip(&mut self.units) {
                    match pair {
                        [l, r] => unit.process(&mut l[from..to], Some(&mut r[from..to]), key),
                        [m] => unit.process(&mut m[from..to], None, key),
                        _ => {}
                    }
                }
            }
            if let Some(unit) = self.units.first().filter(|_| !self.offline) {
                self.live.put_values(&unit.meters());
            }
        }
        #[cfg(target_arch = "wasm32")]
        let _ = key;
        if !self.offline {
            self.live.put(&io[0][..frames], &io[side(io, 1)][..frames]);
        }
    }
}

impl Plugin for Hosted {
    fn info(&self) -> &'static PluginInfo {
        self.guest.info
    }

    fn set_param(&mut self, id: &str, value: f32) -> bool {
        let Some(_at) = self.p.set(id, value) else { return false };
        #[cfg(not(target_arch = "wasm32"))]
        for unit in &mut self.units {
            unit.set(_at, self.p.v(_at));
        }
        true
    }

    fn param(&self, id: &str) -> Option<f32> {
        self.p.get(id)
    }

    fn set_offline(&mut self, offline: bool) {
        self.offline = offline;
    }

    fn set_place(&mut self, track: u64, slot: usize) {
        self.live.set_place(track, slot);
    }

    fn set_key_input(&mut self, on: bool) {
        self.keyed = on && self.guest.keyed.is_some();
    }

    fn key_channels(&self) -> usize {
        if self.keyed { 2 } else { 0 }
    }

    fn latency_params(&self) -> &'static [&'static str] {
        self.guest.latency
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn latency(&self) -> usize {
        self.units.first().map_or(0, orion_guests::Guest::latency)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn tail_samples(&self) -> usize {
        (self.units.first().map_or(0.0, orion_guests::Guest::tail).min(60.0) * f64::from(self.rate)) as usize
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn set_transport(&mut self, transport: &Transport) {
        self.units.iter_mut().for_each(|u| u.tempo(transport.tempo));
    }

    fn prepare(&mut self, sample_rate: f32, max_block: usize, channels: usize) {
        self.rate = sane_sr(sample_rate);
        self.channels = sane_channels(channels);
        self.block = max_block.max(1);
        self.live.set_rate(self.rate);
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.units = (0..self.channels.div_ceil(2)).map_while(|_| orion_guests::Guest::new(self.guest.kind)).collect();
            // Set before it is made ready, so that it starts as it is set.
            self.update();
            for (i, unit) in self.units.iter_mut().enumerate() {
                unit.prepare(f64::from(self.rate), self.block, (self.channels - 2 * i).min(2));
            }
        }
        if !self.offline {
            self.live.register();
        }
    }

    fn reset(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        self.units.iter_mut().for_each(orion_guests::Guest::reset);
    }

    fn process(&mut self, io: &mut [Vec<f32>], frames: usize) {
        self.play(io, None, frames);
    }

    fn process_keyed(&mut self, io: &mut [Vec<f32>], key: &[Vec<f32>], frames: usize) {
        self.play(io, Some(key), frames);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
