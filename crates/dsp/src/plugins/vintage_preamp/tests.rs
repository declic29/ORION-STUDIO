use super::*;
use crate::plugins::live::live;
use std::f64::consts::TAU;

const RATE: u32 = 48_000;

fn made(set: &[(&str, f32)], channels: usize) -> VintagePreamp {
    let mut v = VintagePreamp::new();
    set.iter().for_each(|(id, x)| assert!(v.set_param(id, *x), "{id}"));
    v.set_offline(true);
    v.prepare(RATE as f32, 512, channels);
    v
}

fn sine(i: usize, hz: f64, level: f64) -> f32 {
    (level * (TAU * hz * i as f64 / f64::from(RATE)).sin()) as f32
}

/// Two seconds of a sine through it, in blocks; the last second.
fn played(v: &mut VintagePreamp, hz: f64, level: f64) -> Vec<f64> {
    let mut out = Vec::new();
    for b in 0..2 * RATE as usize / 480 {
        let mut io = vec![(0..480).map(|i| sine(b * 480 + i, hz, level)).collect::<Vec<_>>()];
        v.process(&mut io, 480);
        out.extend(io[0].iter().map(|x| f64::from(*x)));
    }
    out.split_off(out.len() - RATE as usize)
}

/// How loud `hz` is in a second of sound.
fn part(x: &[f64], hz: f64) -> f64 {
    let (mut c, mut s) = (0.0, 0.0);
    for (i, v) in x.iter().enumerate() {
        let a = TAU * hz * i as f64 / f64::from(RATE);
        c += v * a.cos();
        s += v * a.sin();
    }
    2.0 * c.hypot(s) / x.len() as f64
}

/// The harmonics 2 to 5 beside the first, in per cent.
fn distortion(x: &[f64]) -> f64 {
    let first = part(x, 220.0);
    assert!(first > 1e-3 && x.iter().all(|v| v.is_finite()), "{first}");
    100.0 * (2..=5).map(|n| part(x, 220.0 * f64::from(n)).powi(2)).sum::<f64>().sqrt() / first
}

#[test]
fn both_models_play_at_an_even_level_and_the_drive_adds_harmonics() {
    for (model, name) in MODELS.iter().enumerate() {
        let at = |drive: f32, level: f64| {
            let x = played(&mut made(&[("model", model as f32), ("drive", drive)], 1), 220.0, level);
            let db = 20.0 * ((x.iter().map(|v| v * v).sum::<f64>() / x.len() as f64).sqrt() * 2f64.sqrt() / level).log10();
            println!("{name} at {drive}: {:.3} %, {db:+.2} dB", distortion(&x));
            assert!(db.abs() < 1.0, "{name} at {drive}: {db} dB");
            distortion(&x)
        };
        // ASTRIA stays clean up to where it clips.
        let (low, high) = (at(0.0, 0.126), at(28.0, 0.35));
        assert!(low < 0.3 && high > 0.3 && high > low * 4.0, "{name}: {low} to {high}");
    }
}

#[test]
fn the_dry_sound_is_held_back_as_much_as_it_says() {
    for oversampling in 0..4 {
        let mut v = made(&[("mix", 0.0), ("oversampling", oversampling as f32)], 2);
        let late = v.latency();
        assert!((1..256).contains(&late), "{late}");
        let given: Vec<f32> = (0..2048).map(|i| sine(i, 997.0, 0.5)).collect();
        let mut io = vec![given.clone(), given.clone()];
        v.process(&mut io, 2048);
        for ch in &io {
            for (i, y) in ch.iter().enumerate().skip(late) {
                assert!((y - given[i - late]).abs() < 1e-5, "sample {i} at {oversampling}");
            }
        }
    }
}

#[test]
fn a_change_of_circuit_while_it_plays_makes_no_click() {
    let mut v = made(&[], 2);
    let (mut last, mut step) = (0.0f32, 0.0f32);
    for b in 0..400 {
        match b {
            60 => assert!(v.set_param("model", 1.0)),
            120 => assert!(v.set_param("impedance", 1.0)),
            // The second asks for its circuit while the first fades in.
            180 => assert!(v.set_param("transformer", 0.0)),
            183 => assert!(v.set_param("model", 0.0)),
            _ => {}
        }
        let block: Vec<f32> = (0..480).map(|i| sine(b * 480 + i, 110.0, 0.1)).collect();
        let mut io = vec![block.clone(), block];
        v.process(&mut io, 480);
        for y in &io[0] {
            assert!(y.is_finite() && y.abs() < 1.0, "{y} in block {b}");
            if b > 10 {
                step = step.max((y - last).abs());
            }
            last = *y;
        }
    }
    assert!(step < 0.02, "a jump of {step}");
}

#[test]
fn a_render_starts_with_the_circuit_it_is_set_to() {
    let play = |v: &mut VintagePreamp| {
        let mut io = vec![(0..480).map(|i| sine(i, 220.0, 0.1)).collect::<Vec<_>>()];
        v.process(&mut io, 480);
        io.remove(0)
    };
    let mut late = made(&[], 1);
    assert!(late.set_param("model", 1.0) && late.set_param("drive", 12.0));
    assert_eq!(play(&mut late), play(&mut made(&[("model", 1.0), ("drive", 12.0)], 1)));
}

#[test]
fn bad_sounds_do_not_stay_in_it() {
    for model in [0.0, 1.0] {
        let mut v = made(&[("model", model)], 2);
        for bad in [f32::NAN, f32::INFINITY, 1e9, 50.0] {
            v.process(&mut [vec![bad; 480], vec![-bad; 480]], 480);
        }
        let x = played(&mut v, 220.0, 0.1);
        assert!(x.iter().all(|y| y.is_finite()) && part(&x, 220.0) > 1e-3);
    }
}

#[test]
fn its_window_sees_how_loud_it_is() {
    let mut v = VintagePreamp::new();
    v.prepare(RATE as f32, 512, 1);
    v.set_place(909_090, 10);
    played(&mut v, 220.0, 0.126);
    let l = live(ID, 909_090, 10).unwrap();
    // The needle stands at 0 for a sine of -18 dBFS.
    for which in [METER_IN, METER_OUT] {
        assert!((l.value(which) / 0.0802 - 1.0).abs() < 0.12, "{}", l.value(which));
    }
    assert!(l.value(METER_BEAT) >= 200.0);
    drop((v, l));
    assert!(live(ID, 909_090, 10).is_none());
}

#[test]
fn a_mono_and_a_surround_track_have_it_too() {
    for channels in [1, 2, 6, 8] {
        let mut v = made(&[], channels);
        let mut io = vec![(0..4800).map(|i| sine(i, 220.0, 0.1)).collect::<Vec<_>>(); channels];
        v.process(&mut io, 4800);
        assert!(io.iter().all(|c| c[2400..].iter().any(|x| x.abs() > 1e-3)), "{channels} channels");
    }
}

#[test]
fn while_it_plays_a_circuit_is_built_beside_it() {
    let level = |model: f32| part(&played(&mut made(&[("model", model), ("drive", 28.0)], 1), 220.0, 0.126), 660.0);
    let (nova, astria) = (level(0.0), level(1.0));
    assert!((nova - astria).abs() > 0.2 * nova.max(astria), "{nova} and {astria} can be told apart");
    let mut v = VintagePreamp::new();
    v.set_param("drive", 28.0);
    v.prepare(RATE as f32, 512, 1);
    v.set_param("model", 1.0);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while (part(&played(&mut v, 220.0, 0.126), 660.0) - astria).abs() > 0.02 * astria {
        assert!(std::time::Instant::now() < end, "the circuit never came");
    }
}

#[test]
fn half_way_the_load_is_1200_ohms() {
    let p = INFO.param("load").unwrap();
    assert!((p.from_normalized(0.5) - 1200.0).abs() < 1.0 && (p.to_normalized(600.0) - 0.385).abs() < 0.003);
}

#[test]
#[ignore = "a measurement: run with --release -- --ignored --nocapture"]
fn how_much_of_a_core_a_stereo_track_takes() {
    for (model, name) in MODELS.iter().enumerate() {
        for (oversampling, drive) in [(0, 0.0), (1, 0.0), (2, 0.0), (2, 28.0), (3, 0.0)] {
            let set = [("model", model as f32), ("oversampling", oversampling as f32), ("drive", drive)];
            let built = std::time::Instant::now();
            let mut v = made(&set, 2);
            let built = built.elapsed().as_secs_f64() * 1e3;
            let start = std::time::Instant::now();
            for b in 0..200 {
                let block: Vec<f32> = (0..480).map(|i| sine(b * 480 + i, 220.0, 0.126)).collect();
                v.process(&mut [block.clone(), block], 480);
            }
            let share = start.elapsed().as_secs_f64() * 50.0;
            println!("{name} at {}x, drive {drive}: {share:.0} %, built in {built:.0} ms, {} samples late", 1 << oversampling, v.latency());
        }
    }
}
