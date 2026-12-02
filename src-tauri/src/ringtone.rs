//! The sounds of a ringing notice (`apps::Ring`): loops synthesized in memory and played over and
//! over by `sound::ring` until the notice is answered.
//!
//! Notes are sums of sine partials with a soft attack and a decay, the higher partials dying
//! sooner, as a struck or blown instrument does. Every loop is rendered whole and its tail is
//! wrapped onto its head, so the seam is silent. The timer's sound is wind chimes: notes of a
//! pentatonic scale at random moments, never a rhythm to get used to.

use crate::apps::Ring;
use std::f64::consts::TAU;

const RATE: f32 = crate::sound::SAMPLE_RATE as f32;
/// The loudest sample of a ring at full volume: loud enough to wake, far from clipping.
const PEAK: f32 = 0.6;
const PREVIEW_S: f32 = 4.5;
const PREVIEW_FADE_S: f32 = 0.4;
/// A struck bell or chime is never let go: it dies away by itself.
const RING_ON: f32 = 3.0;

struct Voice {
    /// Frequency multiplier and level.
    partials: &'static [(f32, f32)],
    attack: f32,
    /// The time to fall to a third, for the first partial; a partial `r` times higher falls in
    /// `decay / sqrt(r)`.
    decay: f32,
    release: f32,
}

const BELL: Voice = Voice {
    partials: &[(1.0, 1.0), (2.0, 0.32), (3.0, 0.1), (4.2, 0.05)],
    attack: 0.004,
    decay: 0.9,
    release: 0.3,
};

const MARIMBA: Voice = Voice {
    partials: &[(1.0, 1.0), (4.0, 0.18), (9.8, 0.04)],
    attack: 0.003,
    decay: 0.32,
    release: 0.12,
};

/// An electric piano: the bass under the melodies.
const PIANO: Voice = Voice {
    partials: &[(1.0, 1.0), (2.0, 0.22), (3.0, 0.06)],
    attack: 0.006,
    decay: 0.6,
    release: 0.1,
};

/// A barrel organ's reeds: held while the note lasts, a little chorus from a detuned partial.
const REED: Voice = Voice {
    partials: &[
        (1.0, 1.0),
        (1.004, 0.35),
        (2.0, 0.42),
        (3.0, 0.2),
        (4.0, 0.08),
    ],
    attack: 0.025,
    decay: 4.0,
    release: 0.05,
};

const BRASS: Voice = Voice {
    partials: &[(1.0, 1.0), (2.0, 0.45), (3.0, 0.22), (4.0, 0.09)],
    attack: 0.03,
    decay: 1.2,
    release: 0.06,
};

/// Tubes of a wind chime: partials that are not whole multiples.
const CHIME: Voice = Voice {
    partials: &[(1.0, 1.0), (2.76, 0.28), (5.4, 0.08)],
    attack: 0.002,
    decay: 1.1,
    release: 0.4,
};

struct Note {
    at: f32,
    /// Held this long, then let go.
    length: f32,
    freq: f32,
    gain: f32,
    voice: &'static Voice,
}

/// A brush on a drum: a band of noise.
struct Hit {
    at: f32,
    length: f32,
    gain: f32,
}

#[derive(Default)]
struct Score {
    notes: Vec<Note>,
    hits: Vec<Hit>,
}

impl Score {
    fn play(&mut self, voice: &'static Voice, at: f32, length: f32, midi: f32, gain: f32) {
        self.notes.push(Note {
            at,
            length,
            freq: pitch(midi),
            gain,
            voice,
        });
    }
}

fn pitch(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}

/// `(midi, steps)`, `None` a rest; calls `f(midi, at, length)` in seconds.
fn tune(notes: &[(Option<f32>, f32)], step: f32, mut f: impl FnMut(f32, f32, f32)) {
    let mut k = 0.0;
    for &(n, len) in notes {
        if let Some(n) = n {
            f(n, k * step, len * step);
        }
        k += len;
    }
}

/// A small generator of our own: the timer's chimes need chance, not a crate.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// C major pentatonic, high: any two of them sound well together.
const CHIMES: [f32; 8] = [79.0, 81.0, 84.0, 86.0, 88.0, 91.0, 93.0, 96.0];

const MELODY: &[(Option<f32>, f32)] = &[
    (Some(72.0), 1.0),
    (Some(76.0), 1.0),
    (Some(79.0), 1.0),
    (Some(84.0), 1.0),
    (Some(83.0), 1.0),
    (Some(79.0), 1.0),
    (Some(74.0), 1.0),
    (Some(79.0), 1.0),
    (Some(77.0), 1.0),
    (Some(81.0), 1.0),
    (Some(84.0), 1.0),
    (Some(81.0), 1.0),
    (Some(79.0), 1.0),
    (Some(76.0), 1.0),
    (Some(74.0), 2.0),
    (Some(72.0), 1.0),
    (Some(76.0), 1.0),
    (Some(79.0), 1.0),
    (Some(84.0), 1.0),
    (Some(86.0), 1.0),
    (Some(84.0), 1.0),
    (Some(83.0), 1.0),
    (Some(79.0), 1.0),
    (Some(81.0), 1.0),
    (Some(77.0), 1.0),
    (Some(74.0), 1.0),
    (Some(77.0), 1.0),
    (Some(76.0), 2.0),
    (Some(72.0), 3.0),
    (None, 3.0),
];
/// One root a bar of four steps.
const MELODY_BASS: [f32; 9] = [48.0, 43.0, 41.0, 43.0, 48.0, 43.0, 41.0, 48.0, 48.0];

const ORGAN_TUNE: &[(Option<f32>, f32)] = &[
    (Some(76.0), 1.0),
    (Some(79.0), 1.0),
    (Some(83.0), 1.0),
    (Some(81.0), 2.0),
    (Some(79.0), 1.0),
    (Some(77.0), 1.0),
    (Some(76.0), 1.0),
    (Some(74.0), 1.0),
    (Some(76.0), 3.0),
    (Some(72.0), 1.0),
    (Some(76.0), 1.0),
    (Some(79.0), 1.0),
    (Some(78.0), 2.0),
    (Some(76.0), 1.0),
    (Some(75.0), 1.0),
    (Some(72.0), 1.0),
    (Some(71.0), 1.0),
    (Some(76.0), 2.0),
    (None, 1.0),
];
/// A waltz: one root a bar of three steps, the chord on the two after it.
const ORGAN_BASS: [(f32, f32, f32); 8] = [
    (52.0, 59.0, 64.0),
    (52.0, 59.0, 64.0),
    (53.0, 57.0, 62.0),
    (52.0, 59.0, 64.0),
    (48.0, 55.0, 64.0),
    (50.0, 57.0, 62.0),
    (47.0, 54.0, 63.0),
    (52.0, 59.0, 64.0),
];

const MARCH_TUNE: &[(Option<f32>, f32)] = &[
    (Some(67.0), 1.0),
    (Some(72.0), 1.0),
    (Some(76.0), 1.0),
    (Some(79.0), 2.0),
    (Some(76.0), 1.0),
    (Some(79.0), 2.0),
    (Some(77.0), 1.0),
    (Some(74.0), 1.0),
    (Some(71.0), 1.0),
    (Some(67.0), 2.0),
    (Some(71.0), 1.0),
    (Some(74.0), 2.0),
    (Some(76.0), 1.0),
    (Some(79.0), 1.0),
    (Some(84.0), 1.0),
    (Some(83.0), 1.0),
    (Some(81.0), 1.0),
    (Some(79.0), 1.0),
    (Some(77.0), 1.0),
    (Some(76.0), 1.0),
    (Some(74.0), 2.0),
    (Some(79.0), 2.0),
    (Some(72.0), 4.0),
];

/// The score of one loop and its length in seconds; `seed` only moves the timer's chance.
fn score(ring: Ring, seed: u64) -> (Score, f32) {
    let mut s = Score::default();
    let length = match ring {
        Ring::Timer => {
            let mut r = Chance(seed | 1);
            let length = 14.0;
            let mut t = r.next() * 0.3;
            while t < length {
                // Now and then a gust: two or three notes close together.
                let gust = if r.next() < 0.4 {
                    2 + (r.next() * 2.0) as usize
                } else {
                    1
                };
                for i in 0..gust {
                    let note = CHIMES[(r.next() * CHIMES.len() as f32) as usize % CHIMES.len()];
                    let at = t + i as f32 * (0.05 + r.next() * 0.06);
                    s.play(&CHIME, at, 1.6, note, 0.35 + r.next() * 0.45);
                }
                t += 0.1 + r.next() * r.next() * 0.5;
            }
            length
        }
        Ring::Tritone => {
            for (k, top) in [(0.0, 85.0), (1.3, 88.0)] {
                for (i, n) in [76.0, 81.0, top].into_iter().enumerate() {
                    let at = k + i as f32 * 0.17;
                    s.play(&BELL, at, RING_ON, n, if i == 2 { 0.9 } else { 0.7 });
                }
            }
            2.9
        }
        Ring::Melody => {
            let step = 0.19;
            tune(MELODY, step, |n, at, d| {
                s.play(&MARIMBA, at, d + 0.4, n, 0.75);
            });
            for (bar, &root) in MELODY_BASS.iter().enumerate() {
                let at = bar as f32 * 4.0 * step;
                s.play(&PIANO, at, 3.5 * step, root, 0.45);
                s.play(&PIANO, at + 2.0 * step, 1.5 * step, root + 12.0, 0.2);
            }
            36.0 * step
        }
        Ring::Rise => {
            let phrase = 1.6;
            let reps = 6;
            for rep in 0..reps {
                let gain = 0.18 + 0.82 * rep as f32 / (reps - 1) as f32;
                for (i, n) in [84.0, 88.0, 91.0, 96.0].into_iter().enumerate() {
                    let at = rep as f32 * phrase + i as f32 * 0.2;
                    s.play(&BELL, at, RING_ON, n, gain * 0.7);
                    if rep >= 2 {
                        s.play(&BELL, at, RING_ON, n - 12.0, gain * 0.35);
                    }
                }
            }
            reps as f32 * phrase
        }
        Ring::Organ => {
            let step = 0.22;
            tune(ORGAN_TUNE, step, |n, at, d| {
                s.play(&REED, at, d * 0.92, n, 0.55);
            });
            for (bar, &(root, third, fifth)) in ORGAN_BASS.iter().enumerate() {
                let at = bar as f32 * 3.0 * step;
                s.play(&PIANO, at, step * 0.9, root - 12.0, 0.5);
                for k in [1.0, 2.0] {
                    for n in [third, fifth] {
                        s.play(&REED, at + k * step, step * 0.5, n - 12.0, 0.12);
                    }
                }
            }
            24.0 * step
        }
        Ring::March => {
            let step = 0.15;
            let phrase = 32.0 * step;
            // Each repeat a semitone higher, four of them, then from the start.
            for up in 0..4 {
                let start = up as f32 * phrase;
                let up = up as f32;
                tune(MARCH_TUNE, step, |n, at, d| {
                    s.play(&BRASS, start + at, d * 0.8, n + up, 0.55);
                });
                for bar in 0..4 {
                    let b = start + bar as f32 * 8.0 * step;
                    let root = if bar % 2 == 1 { 43.0 } else { 48.0 } + up;
                    for (k, n) in [(0.0, root), (4.0, root + 7.0)] {
                        s.play(&PIANO, b + k * step, 1.5 * step, n, 0.5);
                    }
                    let hits: &[f32] = if bar == 3 {
                        &[2.0, 6.0, 6.5, 7.0, 7.5]
                    } else {
                        &[2.0, 6.0]
                    };
                    for h in hits {
                        s.hits.push(Hit {
                            at: b + h * step,
                            length: 0.08,
                            gain: 0.1,
                        });
                    }
                }
            }
            4.0 * phrase
        }
    };
    (s, length)
}

/// One note into the loop, every partial a sine turned by a rotation (no sine per sample).
fn add(out: &mut [f32], n: &Note) {
    let len = out.len();
    let v = n.voice;
    let first = (n.at * RATE) as usize;
    // Past six of its decays a note is under a thousandth: it is not worth the samples.
    let span = (n.length + v.release).min(v.attack + 6.0 * v.decay);
    let count = (span * RATE) as usize;
    for &(ratio, level) in v.partials {
        let f = n.freq * ratio;
        if f > RATE * 0.45 {
            continue;
        }
        let tau = v.decay / ratio.sqrt();
        let fall = (-1.0 / (tau * RATE)).exp();
        let w = TAU * f64::from(f) / f64::from(RATE);
        let (cw, sw) = (w.cos(), w.sin());
        let (mut c, mut s) = (1.0f64, 0.0f64);
        let mut env = level * n.gain;
        for i in 0..count {
            let t = i as f32 / RATE;
            let rise = (t / v.attack).min(1.0);
            let let_go = if t > n.length {
                (1.0 - (t - n.length) / v.release).max(0.0)
            } else {
                1.0
            };
            out[(first + i) % len] += s as f32 * env * rise * let_go;
            env *= fall;
            (c, s) = (c * cw - s * sw, s * cw + c * sw);
        }
    }
}

/// One loop as samples from -1 to 1, at `volume` (0..1).
pub fn render(ring: Ring, volume: f32, seed: u64) -> Vec<f32> {
    let (score, length) = score(ring, seed);
    let len = (length * RATE) as usize;
    let mut out = vec![0.0f32; len];
    for n in &score.notes {
        add(&mut out, n);
    }
    let mut noise = Chance(seed ^ 0x9E37_79B9_7F4A_7C15);
    for h in &score.hits {
        let first = (h.at * RATE) as usize;
        let count = (h.length * RATE) as usize;
        // A band around 1.8 kHz (a two-pole resonator): a brush, not a hiss.
        let (w, q) = (std::f32::consts::TAU * 1800.0 / RATE, 0.8f32);
        let alpha = w.sin() / (2.0 * q);
        let (b0, a0, a1, a2) = (alpha, 1.0 + alpha, -2.0 * w.cos(), 1.0 - alpha);
        let (mut x1, mut x2, mut y1, mut y2) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for i in 0..count {
            let t = i as f32 / RATE;
            let x = noise.next() * 2.0 - 1.0;
            let y = (b0 * x - b0 * x2 - a1 * y1 - a2 * y2) / a0;
            (x2, x1, y2, y1) = (x1, x, y1, y);
            let decay = (0.001f32).powf(t / h.length);
            out[(first + i) % len] += y * h.gain * 3.0 * decay;
        }
    }
    let peak = out.iter().fold(0.0f32, |m, s| m.max(s.abs())).max(1e-6);
    let k = PEAK / peak * volume.clamp(0.0, 1.0);
    out.iter_mut().for_each(|s| *s *= k);
    out
}

/// The first seconds of a ring, faded out: what the user hears while picking it.
pub fn preview(ring: Ring, volume: f32) -> Vec<f32> {
    let mut out = render(ring, volume, 1);
    out.truncate((PREVIEW_S * RATE) as usize);
    let fade = (PREVIEW_FADE_S * RATE) as usize;
    let from = out.len().saturating_sub(fade);
    let n = out.len() - from;
    for (i, s) in out[from..].iter_mut().enumerate() {
        *s *= 1.0 - i as f32 / n as f32;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Ring; 6] = [
        Ring::Timer,
        Ring::Tritone,
        Ring::Melody,
        Ring::Rise,
        Ring::Organ,
        Ring::March,
    ];

    #[test]
    fn every_ring_sounds_and_stays_far_from_clipping() {
        for ring in ALL {
            let samples = render(ring, 1.0, 7);
            let peak = samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(peak > 0.5 && peak <= PEAK + 1e-4, "{ring:?}: peak {peak}");
        }
    }

    #[test]
    fn the_timer_s_ring_is_long_and_different_every_time() {
        let a = render(Ring::Timer, 1.0, 1);
        assert!(a.len() as f32 >= 14.0 * RATE - 1.0);
        assert_ne!(a, render(Ring::Timer, 1.0, 2));
    }

    #[test]
    fn the_march_climbs_four_times_before_it_loops() {
        let (score, length) = score(Ring::March, 0);
        assert!((length - 4.0 * 32.0 * 0.15).abs() < 1e-3);
        let first = score.notes[0].freq;
        let fourth = score
            .notes
            .iter()
            .find(|n| (n.at - 3.0 * 32.0 * 0.15).abs() < 1e-4)
            .unwrap()
            .freq;
        assert!((fourth / first - 2f32.powf(3.0 / 12.0)).abs() < 1e-3);
    }

    #[test]
    fn a_preview_is_short_and_ends_in_silence() {
        let p = preview(Ring::Melody, 1.0);
        assert!(p.len() as f32 <= PREVIEW_S * RATE);
        assert!(p.last().is_some_and(|s| s.abs() < 1e-3));
    }
}
