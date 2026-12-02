//! Wideband RSID skimmer: finds fldigi's mode ID bursts anywhere in the skim
//! window, with [`RsidIqRx`]. Each burst becomes a spot that stays for two
//! minutes, so the operator has time to click it.

use std::time::{Duration, Instant};

use sdroxide_dsp::Complex32 as C32;
use sdroxide_dsp::rsid::{RSID_EOT, RsidEvent, RsidIqRx};
use sdroxide_types::{SkimmerKind, SkimmerSpot};

/// How long an RSID spot stays on the panadapter.
pub const RSID_SPOT_LIFE: Duration = Duration::from_secs(120);

/// The spot for a burst at `hz` (absolute). `None` for EOT, which names no
/// mode. Also used by the engine for the bursts it finds in audio.
pub fn rsid_spot(ev: &RsidEvent, hz: f64) -> Option<SkimmerSpot> {
    if ev.id.code == RSID_EOT {
        return None;
    }
    Some(SkimmerSpot {
        // The code plus the frequency to 10 Hz: the same burst keeps its box.
        id: 0x5253_4944_0000_0000 ^ ((ev.id.code as u64) << 40) ^ ((hz / 10.0).round() as u64),
        kind: SkimmerKind::Rsid,
        freq_hz: hz,
        callsign: None,
        text: ev.id.name.to_string(),
        snr_db: 0,
        wpm: 0,
        // Active until it expires: the UI fades out an inactive box within
        // seconds.
        active: true,
    })
}

/// Add `spot` to `spots`. A burst of the same mode close by replaces the old
/// spot, and spots older than [`RSID_SPOT_LIFE`] go.
pub fn add_rsid_spot(spots: &mut Vec<(Instant, SkimmerSpot)>, spot: SkimmerSpot, now: Instant) {
    spots.retain(|(t, s)| {
        now.duration_since(*t) < RSID_SPOT_LIFE
            && !(s.text == spot.text && (s.freq_hz - spot.freq_hz).abs() < 50.0)
    });
    spots.push((now, spot));
}

pub struct RsidSkimmer {
    rx: RsidIqRx,
    center_hz: f64,
    view: Option<(f64, f64)>,
    spots: Vec<(Instant, SkimmerSpot)>,
}

impl RsidSkimmer {
    pub fn new(rate: f64, center_hz: f64) -> Self {
        RsidSkimmer { rx: RsidIqRx::new(rate), center_hz, view: None, spots: Vec::new() }
    }

    /// The window moved. The spots stay: they are in absolute Hz.
    pub fn set_center(&mut self, center_hz: f64) {
        if center_hz != self.center_hz {
            self.center_hz = center_hz;
            self.rx.reset();
            self.apply_view();
        }
    }

    /// Search only the part of the window the operator can see. `None`
    /// searches the whole window.
    pub fn set_view(&mut self, view: Option<(f64, f64)>) {
        self.view = view;
        self.apply_view();
    }

    fn apply_view(&mut self) {
        match self.view {
            Some((lo, hi)) => self.rx.set_band(lo - self.center_hz, hi - self.center_hz),
            None => self.rx.set_band(f64::NEG_INFINITY, f64::INFINITY),
        }
    }

    /// Forget everything, the spots too. For when RSID is switched off.
    pub fn reset(&mut self) {
        self.rx.reset();
        self.spots.clear();
    }

    pub fn process(&mut self, iq: &[C32]) {
        let now = Instant::now();
        for ev in self.rx.process(iq) {
            let hz = self.center_hz + ev.freq_hz;
            if let Some(spot) = rsid_spot(&ev, hz) {
                tracing::info!(mode = ev.id.name, hz, "RSID found");
                add_rsid_spot(&mut self.spots, spot, now);
            }
        }
    }

    /// The current spots, without the ones that have expired.
    pub fn spots(&mut self) -> Vec<SkimmerSpot> {
        let now = Instant::now();
        self.spots.retain(|(t, _)| now.duration_since(*t) < RSID_SPOT_LIFE);
        self.spots.iter().map(|(_, s)| s.clone()).collect()
    }
}
