//! Keyframe curve sampling.

/// Shape of the interpolation between two keyframes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Step,
}

/// A curve point. `easing` shapes the segment that starts at this keyframe,
/// so the last keyframe's `easing` has no effect.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe {
    pub t: f32,
    pub value: f32,
    pub easing: Easing,
}

/// Piecewise-linear interpolation over `(time, value)` keys sorted by time,
/// matching Unity `AnimationCurve`. Holds the end values outside the key range
/// and returns `0.0` for an empty slice.
pub fn sample_curve(keys: &[(f32, f32)], t: f32) -> f32 {
    if keys.is_empty() {
        return 0.0;
    }
    if t <= keys[0].0 {
        return keys[0].1;
    }
    for win in keys.windows(2) {
        let (t0, v0) = win[0];
        let (t1, v1) = win[1];
        if t <= t1 {
            let u = ((t - t0) / (t1 - t0).max(1e-5)).clamp(0.0, 1.0);
            return v0 + (v1 - v0) * u;
        }
    }
    keys[keys.len() - 1].1
}

/// Like [`sample_curve`], but shapes each segment with the [`Easing`] of its
/// starting keyframe.
pub fn sample_eased_curve(keys: &[Keyframe], t: f32) -> f32 {
    let (Some(first), Some(last)) = (keys.first(), keys.last()) else {
        return 0.0;
    };
    if t <= first.t {
        return first.value;
    }
    for win in keys.windows(2) {
        let (from, to) = (win[0], win[1]);
        if t <= to.t {
            let u = ((t - from.t) / (to.t - from.t).max(1e-5)).clamp(0.0, 1.0);
            let eased = match from.easing {
                Easing::Linear => u,
                Easing::EaseIn => u * u,
                Easing::EaseOut => 1.0 - (1.0 - u) * (1.0 - u),
                Easing::EaseInOut => u * u * (3.0 - 2.0 * u),
                Easing::Step if t < to.t => 0.0,
                Easing::Step => 1.0,
            };
            return from.value + (to.value - from.value) * eased;
        }
    }
    last.value
}

#[cfg(test)]
mod tests {
    use super::*;

    // The `camShake` curves of `broforce-rs` `eval_cam_shake` (`CLIP: rambro`).
    const SCALE: &[(f32, f32)] = &[
        (0.0, 1.12),
        (1.333, 1.038),
        (1.383, 1.105),
        (1.467, 1.048),
        (1.717, 1.02),
        (3.0, 1.02),
        (3.55, 2.2),
    ];
    const SHAKE_Y: &[(f32, f32)] = &[
        (0.0, 0.0),
        (1.333, 0.0),
        (1.350, 3.2),
        (1.367, 4.8),
        (1.383, 0.8),
        (1.400, -3.2),
        (1.433, 3.2),
        (1.467, 0.0),
    ];

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-4,
            "got {actual}, expected {expected}"
        );
    }

    fn segment(easing: Easing) -> [Keyframe; 2] {
        [
            Keyframe {
                t: 1.0,
                value: 10.0,
                easing,
            },
            Keyframe {
                t: 3.0,
                value: 30.0,
                easing: Easing::Linear,
            },
        ]
    }

    #[test]
    fn sample_curve_clamps_outside_key_range() {
        assert_eq!(sample_curve(&[], 1.0), 0.0);
        assert_eq!(sample_curve(&[(2.0, 7.0)], 0.0), 7.0);
        assert_eq!(sample_curve(&[(2.0, 7.0)], 9.0), 7.0);
        assert_eq!(sample_curve(SCALE, -1.0), 1.12);
        assert_eq!(sample_curve(SCALE, 10.0), 2.2);
    }

    #[test]
    fn sample_curve_matches_broforce_cam_shake_points() {
        for (t, expected) in [
            (0.0, 1.12),
            (1.333, 1.038),
            (1.375, 1.094_28),
            (1.383, 1.105),
            (1.467, 1.048),
            (3.0, 1.02),
            (3.55, 2.2),
        ] {
            assert_near(sample_curve(SCALE, t), expected);
        }
        for (t, expected) in [
            (1.0, 0.0),
            (1.350, 3.2),
            (1.367, 4.8),
            (1.375, 2.8),
            (1.400, -3.2),
            (1.467, 0.0),
        ] {
            assert_near(sample_curve(SHAKE_Y, t), expected);
        }
    }

    #[test]
    fn sample_curve_handles_coincident_key_times() {
        let step = [(0.0, 1.0), (1.0, 1.0), (1.0, 5.0), (2.0, 5.0)];
        assert_eq!(sample_curve(&step, 1.0), 1.0);
        assert_eq!(sample_curve(&step, 1.5), 5.0);
    }

    #[test]
    fn sample_eased_curve_shapes_segment_by_its_start_key() {
        // Values at 25 %, 50 % and 75 % of a segment rising from 10 to 30.
        for (easing, expected) in [
            (Easing::Linear, [15.0, 20.0, 25.0]),
            (Easing::EaseIn, [11.25, 15.0, 21.25]),
            (Easing::EaseOut, [18.75, 25.0, 28.75]),
            (Easing::EaseInOut, [13.125, 20.0, 26.875]),
            (Easing::Step, [10.0, 10.0, 10.0]),
        ] {
            let keys = segment(easing);
            for (t, value) in [1.5, 2.0, 2.5].into_iter().zip(expected) {
                assert_eq!(sample_eased_curve(&keys, t), value, "{easing:?} at {t}");
            }
            assert_eq!(sample_eased_curve(&keys, 1.0), 10.0, "{easing:?} start");
            assert_eq!(sample_eased_curve(&keys, 3.0), 30.0, "{easing:?} end");
        }
    }

    #[test]
    fn sample_eased_curve_step_snaps_exactly_at_next_key() {
        let keys = segment(Easing::Step);
        assert_eq!(sample_eased_curve(&keys, 2.999), 10.0);
        assert_eq!(sample_eased_curve(&keys, 3.0), 30.0);
    }

    #[test]
    fn sample_eased_curve_clamps_outside_key_range() {
        let keys = segment(Easing::EaseIn);
        assert_eq!(sample_eased_curve(&[], 1.0), 0.0);
        assert_eq!(sample_eased_curve(&keys[..1], 5.0), 10.0);
        assert_eq!(sample_eased_curve(&keys, 0.0), 10.0);
        assert_eq!(sample_eased_curve(&keys, 4.0), 30.0);
    }
}
