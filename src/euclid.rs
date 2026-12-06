//! Euclidean pattern and clock maths. Kept free of plugin types so it can be
//! unit-tested, and mirrored 1:1 by the web prototype (`web/index.html`).

pub const MAX_STEPS: usize = 32;

/// Is step `index` a hit in E(pulses, steps) rotated right by `rotate`?
///
/// Uses the "bucket" form of Bjorklund's algorithm: step `i` is a hit when
/// `(i * pulses) mod steps < pulses`. It distributes the pulses maximally
/// evenly and always puts a hit on step 0 before rotation.
pub fn is_hit(pulses: i32, steps: i32, rotate: i32, index: i64) -> bool {
    let steps = steps.clamp(1, MAX_STEPS as i32) as i64;
    let pulses = pulses.clamp(0, steps as i32) as i64;
    let i = index.rem_euclid(steps);
    let src = (i - rotate as i64).rem_euclid(steps);
    (src * pulses) % steps < pulses
}

/// Full pattern, mainly for tests and display.
pub fn pattern(pulses: i32, steps: i32, rotate: i32) -> Vec<bool> {
    let n = steps.clamp(1, MAX_STEPS as i32);
    (0..n as i64).map(|i| is_hit(pulses, steps, rotate, i)).collect()
}

/// Map a position measured in steps (fractional) to the step index that is
/// sounding, with swing applied. `swing` is 0.0..=0.75, as in the UI; odd
/// steps are delayed by `swing * 0.5` of a step.
pub fn swung_step(pos_steps: f64, swing: f64) -> i64 {
    let k = pos_steps.floor();
    let frac = pos_steps - k;
    let k = k as i64;
    if k.rem_euclid(2) == 1 && frac < swing * 0.5 {
        k - 1
    } else {
        k
    }
}

/// Turns a stream of song positions into step triggers.
#[derive(Default)]
pub struct StepClock {
    last: Option<i64>,
}

impl StepClock {
    pub fn stop(&mut self) {
        self.last = None;
    }

    /// Feed the position (in beats) of one sample. Returns the step index if a
    /// new step starts on this sample.
    #[inline]
    pub fn tick(&mut self, beats: f64, steps_per_beat: f64, swing: f64) -> Option<i64> {
        if beats < 0.0 {
            return None;
        }
        let step = swung_step(beats * steps_per_beat, swing);
        if self.last == Some(step) {
            None
        } else {
            self.last = Some(step);
            Some(step)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(p: &[bool]) -> String {
        p.iter().map(|&b| if b { 'x' } else { '.' }).collect()
    }

    #[test]
    fn known_patterns() {
        assert_eq!(s(&pattern(3, 8, 0)), "x..x..x.");
        assert_eq!(s(&pattern(4, 16, 0)), "x...x...x...x...");
        assert_eq!(s(&pattern(5, 8, 0)), "x.x.xx.x"); // a rotation of the Bjorklund x.xx.xx.
        assert_eq!(s(&pattern(0, 5, 0)), ".....");
        assert_eq!(s(&pattern(7, 7, 0)), "xxxxxxx");
    }

    #[test]
    fn pulse_count_and_clamping() {
        for steps in 1..=32 {
            for pulses in 0..=steps {
                let n = pattern(pulses, steps, 3).iter().filter(|&&b| b).count();
                assert_eq!(n as i32, pulses, "E({pulses},{steps})");
            }
        }
        // pulses > steps is clamped
        assert_eq!(pattern(9, 4, 0).iter().filter(|&&b| b).count(), 4);
    }

    #[test]
    fn rotation_shifts_right_and_wraps() {
        assert_eq!(s(&pattern(3, 8, 2)), "x.x..x..");
        assert_eq!(pattern(3, 8, 10), pattern(3, 8, 2));
        assert!(is_hit(3, 8, 0, 8)); // index wraps
    }

    #[test]
    fn swing() {
        assert_eq!(swung_step(0.5, 0.0), 0);
        assert_eq!(swung_step(1.1, 0.0), 1);
        assert_eq!(swung_step(1.1, 0.5), 0); // odd step delayed by 0.25
        assert_eq!(swung_step(1.3, 0.5), 1);
        assert_eq!(swung_step(2.0, 0.75), 2); // even steps never move
    }

    #[test]
    fn clock_fires_every_step_once_across_blocks() {
        // 120 BPM, 48 kHz, 16ths, one bar rendered in 512-sample blocks
        let (sr, bpm, spb) = (48000.0, 120.0, 4.0);
        let bps = bpm / 60.0 / sr;
        let mut clock = StepClock::default();
        let mut fired = vec![];
        let total = (4.0 / bps) as usize; // samples in 4 beats
        for start in (0..total).step_by(512) {
            let block_start = start as f64 * bps;
            for i in 0..512.min(total - start) {
                if let Some(s) = clock.tick(block_start + i as f64 * bps, spb, 0.0) {
                    fired.push((s, start + i));
                }
            }
        }
        assert_eq!(fired.iter().map(|f| f.0).collect::<Vec<_>>(), (0..16).collect::<Vec<_>>());
        // a 16th at 120 BPM is 6000 samples
        assert!(fired.windows(2).all(|w| (w[1].1 - w[0].1) as i64 - 6000 <= 1));
        let kicks = fired.iter().filter(|f| is_hit(4, 16, 0, f.0)).count();
        assert_eq!(kicks, 4);
    }

    #[test]
    fn clock_restarts_cleanly_after_stop() {
        let mut c = StepClock::default();
        assert_eq!(c.tick(0.0, 4.0, 0.0), Some(0));
        assert_eq!(c.tick(0.01, 4.0, 0.0), None);
        c.stop();
        assert_eq!(c.tick(0.01, 4.0, 0.0), Some(0));
        assert_eq!(c.tick(-0.5, 4.0, 0.0), None); // count-in / pre-roll
    }
}
