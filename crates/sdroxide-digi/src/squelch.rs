//! A simple adaptive squelch for the keyboard-mode decoders: it tracks the
//! noise floor of a decoder's signal-magnitude estimate and opens only when the
//! current magnitude rises a tunable factor above that floor. This stops the
//! modems from "decoding" pure noise when no signal is present.

use std::time::{Duration, Instant};

/// How often the level for the meter beside the slider is sent at most.
const REPORT_EVERY: Duration = Duration::from_millis(200);

/// Adaptive noise-floor gate. `threshold` is 0..1 (0 = always open).
#[derive(Default)]
pub struct Squelch {
    floor: f32,
    seeded: bool,
    /// How far the signal stands above the floor, on the slider's own scale
    /// (0..1): the gate opens where this is above the slider. Rises at once
    /// and falls slowly, like a level meter, so it can be read.
    shown: f32,
    /// What was last sent to the meter, and when.
    reported: Option<Option<f32>>,
    reported_at: Option<Instant>,
}

impl Squelch {
    pub fn new() -> Self {
        Squelch::default()
    }

    /// Update the floor with `mag` and return whether the gate is open for the
    /// given `threshold` (0 disables the gate). The floor is a smoothed tracker
    /// of the ambient level: it follows quieter magnitudes fairly quickly and
    /// louder ones slowly, and it is frozen while the gate is open so a steady
    /// signal can't slowly squelch itself. Tracking a smoothed level (rather than
    /// the running minimum) keeps noise crest peaks from false-opening the gate.
    pub fn open(&mut self, mag: f32, threshold: f32) -> bool {
        if !self.seeded {
            self.floor = mag;
            self.seeded = true;
        }
        // The gate opens when `mag > floor * (1 + 5 * threshold)`, so this is
        // the threshold at which the current signal would just pass.
        let level =
            if self.floor > 0.0 { ((mag / self.floor - 1.0) / 5.0).clamp(0.0, 1.0) } else { 0.0 };
        self.shown =
            if level > self.shown { level } else { self.shown + (level - self.shown) * 0.1 };
        if threshold <= 0.01 {
            // Off: still track the floor so it's warm when the gate is enabled.
            self.floor += (mag - self.floor) * 0.05;
            return true;
        }
        // threshold 0..1 → require ~1.4× … 6× the noise floor.
        let ratio = 1.0 + threshold * 5.0;
        let open = mag > self.floor * ratio;
        if mag < self.floor {
            self.floor += (mag - self.floor) * 0.05; // attack down toward quiet
        } else if !open {
            self.floor += (mag - self.floor) * 0.02; // release up while squelched
        }
        open
    }

    /// The level for the meter beside the squelch slider, when it is time to
    /// send it: at most every 200 ms, and only when it changed. `applies` is
    /// false in modes where the decoder gates itself and the slider does
    /// nothing; the meter then gets `None` once.
    pub fn report(&mut self, applies: bool) -> Option<Option<f32>> {
        self.report_value(applies.then_some(self.shown))
    }

    /// Like [`Squelch::report`], for a mode whose decoder measures its own
    /// level on the slider's scale (RTTY's framing lock, PSK's coherence).
    pub fn report_value(&mut self, value: Option<f32>) -> Option<Option<f32>> {
        let now = Instant::now();
        let changed = match (self.reported, value) {
            (Some(Some(a)), Some(b)) => (a - b).abs() > 0.01,
            (Some(a), b) => a.is_some() != b.is_some(),
            (None, _) => true,
        };
        let due = self.reported_at.is_none_or(|t| now.duration_since(t) >= REPORT_EVERY);
        if !(changed && due) {
            return None;
        }
        self.reported = Some(value);
        self.reported_at = Some(now);
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A cheap deterministic pseudo-random in 0..1.
    fn rng(state: &mut u32) -> f32 {
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        (*state >> 8) as f32 / (1u32 << 24) as f32
    }

    #[test]
    fn noise_stays_closed_signal_opens() {
        let mut sq = Squelch::new();
        let mut st = 0x1234_5678u32;
        // Fluctuating noise around ~0.1 must not open the gate.
        let mut noise_opens = 0;
        for _ in 0..2000 {
            let mag = 0.06 + 0.08 * rng(&mut st); // 0.06..0.14
            if sq.open(mag, 0.35) {
                noise_opens += 1;
            }
        }
        assert_eq!(noise_opens, 0, "fluctuating noise must keep the squelch closed");
        // A signal well above the floor opens it.
        assert!(sq.open(0.8, 0.35), "a strong signal should open the squelch");
    }

    #[test]
    fn threshold_zero_is_always_open() {
        let mut sq = Squelch::new();
        for _ in 0..100 {
            assert!(sq.open(0.001, 0.0));
        }
    }

    /// The meter level is on the slider's scale: a signal that just opens the
    /// gate at a given slider position reads about that position.
    #[test]
    fn the_meter_reads_on_the_slider_scale() {
        let mut sq = Squelch::new();
        for _ in 0..200 {
            sq.open(1.0, 0.3);
        }
        // Three times the floor: 1 + 5 * 0.4 = 3, so the level is 0.4. The
        // slider is below that, so the gate is open and the floor stays put.
        for _ in 0..50 {
            sq.open(3.0, 0.3);
        }
        assert!((sq.shown - 0.4).abs() < 0.02, "{}", sq.shown);
        assert_eq!(sq.report(true).map(|l| l.map(|v| (v * 10.0).round())), Some(Some(4.0)));
        // Not again right away, and `None` where the slider does nothing.
        assert_eq!(sq.report(true), None);
        sq.reported_at = None;
        assert_eq!(sq.report(false), Some(None));
    }
}
