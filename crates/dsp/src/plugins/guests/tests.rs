#![allow(clippy::unwrap_used)]

use super::*;
use crate::plugins::live::live;

const RATE: f32 = 48_000.0;

fn made(id: &str, channels: usize, set: &[(&str, f32)]) -> Hosted {
    let mut p = make(id).unwrap();
    for (k, v) in set {
        assert!(p.set_param(k, *v), "{k}");
    }
    p.prepare(RATE, 512, channels);
    p
}

fn tone(hz: f32, amp: f32, frames: usize) -> Vec<f32> {
    (0..frames).map(|n| (n as f32 * hz * std::f32::consts::TAU / RATE).sin() * amp).collect()
}

fn play(p: &mut Hosted, io: &mut [Vec<f32>]) {
    let frames = io[0].len();
    for at in (0..frames).step_by(480) {
        let n = 480.min(frames - at);
        let mut part: Vec<Vec<f32>> = io.iter().map(|c| c[at..at + n].to_vec()).collect();
        p.process(&mut part, n);
        for (to, from) in io.iter_mut().zip(part) {
            to[at..at + n].copy_from_slice(&from);
        }
    }
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
}

#[test]
fn each_plays_every_layout_and_its_window_sees_it() {
    for g in ALL {
        for channels in [1, 2, 3] {
            let mut p = made(g.info.id, channels, &[]);
            p.set_place(3, channels);
            let mut io = vec![tone(440.0, 0.2, 48_000); channels];
            play(&mut p, &mut io);
            for c in &io {
                assert!(
                    c.iter().all(|v| v.is_finite()) && (0.05..1.0).contains(&rms(&c[24_000..])),
                    "{} on {channels}: {}",
                    g.info.id,
                    rms(&c[24_000..])
                );
            }
            let seen = live(g.info.id, 3, channels).unwrap();
            assert!((seen.take_input_peaks()[0] + 13.98).abs() < 0.1 && seen.take_peaks()[0] > -40.0);
        }
    }
}

#[test]
fn every_preset_sets_what_there_is_in_range_and_sounds() {
    let all: [(&Guest, &[Preset]); 3] = [(&ALL[0], &tube_channel::PRESETS), (&ALL[1], &voice::PRESETS), (&ALL[2], &mastering::PRESETS)];
    for (g, presets) in all {
        for preset in presets {
            for (id, v) in preset.values {
                let info = g.info.param(id).unwrap_or_else(|| panic!("{} has no {id}", g.info.id));
                assert_eq!(info.clamp(*v), *v, "{id} of {}", preset.name);
            }
            let mut p = made(g.info.id, 2, preset.values);
            let mut io = vec![tone(300.0, 0.1, 24_000); 2];
            play(&mut p, &mut io);
            let peak = io.iter().flatten().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.01 && peak < 4.0, "{} of {}: {peak}", preset.name, g.info.id);
        }
    }
}

#[test]
fn the_parameters_reach_what_they_name() {
    let after = |id: &str, set: &[(&str, f32)], hz: f32, amp: f32| {
        let mut p = made(id, 2, set);
        let mut io = vec![tone(hz, amp, 48_000); 2];
        play(&mut p, &mut io);
        rms(&io[0][24_000..])
    };
    // Tube Channel: the low band, the output and the oversampling.
    let flat = after("tube_channel", &[("comp", 0.0)], 40.0, 0.05);
    assert!(after("tube_channel", &[("comp", 0.0), ("low", 1.0)], 40.0, 0.05) > flat * 2.0);
    assert!(after("tube_channel", &[("comp", 0.0), ("master", 0.4)], 40.0, 0.05) < flat * 0.8);
    assert!(
        (after("tube_channel", &[("comp", 0.0), ("oversampling", 2.0)], 1000.0, 0.05) / after("tube_channel", &[("comp", 0.0)], 1000.0, 0.05) - 1.0)
            .abs()
            < 0.05
    );
    assert!(after("tube_channel", &[("delta", 1.0), ("comp", 0.0)], 1000.0, 0.02) < 0.01, "what it adds is little");
    // This Is The Voice: its body band and its output.
    let flat = after("this_is_the_voice", &[("compress_amount", 0.0)], 180.0, 0.05);
    assert!(after("this_is_the_voice", &[("compress_amount", 0.0), ("tone_body_db", 12.0)], 180.0, 0.05) > flat * 1.5);
    assert!(after("this_is_the_voice", &[("compress_amount", 0.0), ("output_gain_db", -12.0)], 180.0, 0.05) < flat * 0.3);
    // The mastering chain: a bell, the limiter's ceiling, one of the last parameters in the list.
    let flat = after("orion_mastering", &[], 1000.0, 0.05);
    assert!((after("orion_mastering", &[("p2_gain", 6.0)], 1000.0, 0.05) / flat - 1.995).abs() < 0.05);
    let loud = after("orion_mastering", &[("lim_gain", 24.0), ("lim_ceiling", -6.0)], 1000.0, 0.5);
    assert!((0.3..0.36).contains(&loud), "a sine under -6 dB: {loud}");
    let bits = |v: f32| after("orion_mastering", &[("dither_bits", v), ("lim_on", 0.0)], 1000.0, 0.0);
    assert!(bits(0.0) < 1e-9 && bits(2.0) > 1e-6, "dither at the end of the list");
}

#[test]
fn the_mastering_chain_says_how_far_it_holds_the_sound_back() {
    for set in [&[][..], &[("mb_linear", 1.0), ("mb_on", 1.0)], &[("lim_style", 1.0)]] {
        let mut p = made("orion_mastering", 2, set);
        let late = p.latency();
        let mut io = vec![vec![0.0; 24_000]; 2];
        io.iter_mut().for_each(|c| c[4_800] = 0.25);
        play(&mut p, &mut io);
        let at = io[0].iter().enumerate().max_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).unwrap().0;
        assert_eq!(at - 4_800, late, "{set:?}");
    }
}

#[test]
fn auto_level_listens_when_asked_and_says_what_it_heard() {
    let mut p = made("this_is_the_voice", 2, &[]);
    p.set_place(9, 0);
    let seen = live("this_is_the_voice", 9, 0).unwrap();
    seen.ask(voice::LISTEN);
    let mut io = vec![tone(220.0, 0.05, 48_000 * 11); 2];
    play(&mut p, &mut io);
    // The tone has an RMS of -29 dB, and it aims at -18.
    assert!((seen.value(5) - 11.0).abs() < 0.3 && seen.value(6) == 1.0, "{} {}", seen.value(5), seen.value(6));
}
