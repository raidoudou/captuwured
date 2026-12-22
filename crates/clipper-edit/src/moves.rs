//! The vertical frame that moves: positions the user set at moments of the
//! clip, and where the frame is between them. The front draws the frame with
//! the same maths (`editor/moves.ts`, on the cases of `frame-moves.json`).

use serde::{Deserialize, Serialize};

/// The most positions an edit may have.
pub const MAX_FRAME_KEYS: usize = 200;

/// Where the vertical frame is at one moment of the clip: `center_x` (0 to
/// 1) is its centre across the width.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FrameKey {
    pub at_ms: u64,
    pub center_x: f64,
}

/// The centre of the frame at `ms` of the clip, `keys` sorted; `None`
/// without any. It waits on the first position before it and on the last
/// after it. Between two it follows a monotone cubic (Fritsch-Carlson): it
/// leaves and arrives gently, never goes past a position, stops where it
/// turns back, and goes through a position on its way without stopping.
pub fn center_at(keys: &[FrameKey], ms: f64) -> Option<f64> {
    let (first, last) = (keys.first()?, keys.last()?);
    if ms <= first.at_ms as f64 {
        return Some(first.center_x);
    }
    if ms >= last.at_ms as f64 {
        return Some(last.center_x);
    }
    let i = keys.partition_point(|key| key.at_ms as f64 <= ms) - 1;
    let (from, to) = (keys[i], keys[i + 1]);
    let length = (to.at_ms - from.at_ms) as f64;
    let u = (ms - from.at_ms as f64) / length;
    let (leave, arrive) = (slope(keys, i) * length, slope(keys, i + 1) * length);
    let change = to.center_x - from.center_x;
    let bend = 3.0 * change - 2.0 * leave - arrive;
    let twist = leave + arrive - 2.0 * change;
    Some(from.center_x + u * (leave + u * (bend + u * twist)))
}

/// How fast the frame goes through the position `i`, per ms.
fn slope(keys: &[FrameKey], i: usize) -> f64 {
    if i == 0 || i + 1 >= keys.len() {
        return 0.0;
    }
    let span = |i: usize| (keys[i + 1].at_ms - keys[i].at_ms) as f64;
    let speed = |i: usize| (keys[i + 1].center_x - keys[i].center_x) / span(i);
    let (before, after) = (speed(i - 1), speed(i));
    if before * after <= 0.0 {
        return 0.0;
    }
    let near = 2.0 * span(i) + span(i - 1);
    let far = span(i) + 2.0 * span(i - 1);
    (near + far) / (near / before + far / after)
}

/// Positions made consistent for a clip of `duration_ms`: sorted, one per
/// moment (the last given), inside the clip and the image.
pub(crate) fn tidy(keys: &mut Vec<FrameKey>, duration_ms: u64) {
    keys.retain(|key| key.at_ms <= duration_ms);
    for key in keys.iter_mut() {
        key.center_x = if key.center_x.is_finite() {
            key.center_x.clamp(0.0, 1.0)
        } else {
            0.5
        };
    }
    keys.reverse();
    keys.sort_by_key(|key| key.at_ms);
    keys.dedup_by_key(|key| key.at_ms);
}
#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[(u64, f64)]) -> Vec<FrameKey> {
        list.iter()
            .map(|&(at_ms, center_x)| FrameKey { at_ms, center_x })
            .collect()
    }

    #[test]
    fn it_waits_before_the_first_and_after_the_last() {
        assert_eq!(center_at(&[], 500.0), None);
        let one = keys(&[(1_000, 0.3)]);
        for ms in [0.0, 1_000.0, 9_000.0] {
            assert_eq!(center_at(&one, ms), Some(0.3));
        }
        let two = keys(&[(1_000, 0.2), (3_000, 0.8)]);
        assert_eq!(center_at(&two, 0.0), Some(0.2));
        assert_eq!(center_at(&two, 1_000.0), Some(0.2));
        assert_eq!(center_at(&two, 3_000.0), Some(0.8));
        assert_eq!(center_at(&two, 8_000.0), Some(0.8));
    }

    #[test]
    fn it_leaves_and_arrives_gently() {
        let two = keys(&[(0, 0.0), (1_000, 1.0)]);
        let at = |ms: f64| center_at(&two, ms).unwrap();
        assert!((at(500.0) - 0.5).abs() < 1e-9);
        assert!(at(100.0) < 0.05 && at(900.0) > 0.95);
    }

    #[test]
    fn it_never_goes_past_a_position_and_does_not_stop_on_its_way() {
        let list = keys(&[
            (0, 0.2),
            (900, 0.2),
            (1_000, 0.7),
            (3_000, 0.75),
            (4_000, 0.4),
        ]);
        for pair in list.windows(2) {
            let (low, high) = (
                pair[0].center_x.min(pair[1].center_x),
                pair[0].center_x.max(pair[1].center_x),
            );
            for ms in (pair[0].at_ms..=pair[1].at_ms).step_by(10) {
                let center = center_at(&list, ms as f64).unwrap();
                assert!(
                    (low - 1e-9..=high + 1e-9).contains(&center),
                    "{ms}: {center}"
                );
            }
        }
        // Three positions the same way: the frame goes through the middle one.
        let through = keys(&[(0, 0.2), (1_000, 0.5), (2_000, 0.8)]);
        let step = center_at(&through, 1_010.0).unwrap() - center_at(&through, 990.0).unwrap();
        assert!(step > 0.004, "{step}");
    }

    #[test]
    fn positions_are_put_right() {
        let mut list = keys(&[(5_000, 1.7), (1_000, f64::NAN), (5_000, 0.4), (9_001, 0.5)]);
        tidy(&mut list, 9_000);
        assert_eq!(list, keys(&[(1_000, 0.5), (5_000, 0.4)]));
    }
}
