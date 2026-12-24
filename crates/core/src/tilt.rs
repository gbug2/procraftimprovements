//! Tilt to view: how far a model is seen from the side as the device is tilted, from its motion
//! sensors. A drawing made into a card moves and shines in the hand with it.
//!
//! Works from gravity alone (every tablet and phone has an accelerometer, many have no gyroscope),
//! or from the device's whole attitude where a gyroscope tells it.

/// What a motion sensor's reading is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum MotionSource {
    /// Which way is up, along the device's own x, y and z (its accelerometer at rest; any length).
    Gravity,
    /// The device's turn from the world (a quaternion: i, j, k, real).
    Attitude,
}

/// The furthest a model is seen from the side (radians). Tilted further, the pose it is seen
/// square on from follows, so tilting back moves it at once.
const FURTHEST: f32 = 0.5;
/// How long what shows takes to follow the device (ms): gravity as an accelerometer tells it
/// shakes with the hand, an attitude is steady already.
const GRAVITY_EASE_MS: f64 = 110.0;
const ATTITUDE_EASE_MS: f64 = 35.0;
/// The longest step eased over at once (ms): after a pause the model eases on, not jumps.
const LONGEST_STEP_MS: f64 = 34.0;
/// A move smaller than this isn't shown (radians): a device lying still draws no frames.
const LEAST: f32 = 0.0008;
/// The model holds still this long after a stroke (ms), for the next one to land beside it.
const HOLD_AFTER_STROKE_MS: f64 = 1200.0;

type Quaternion = [f32; 4];

/// Follows a device's tilt.
#[derive(Clone, Debug, Default)]
pub(crate) struct Tilt {
    /// The reading the model is seen square on at, and what it was: gravity's direction (its last
    /// number 0), or an attitude.
    rest: Option<(MotionSource, u32, [f32; 4])>,
    /// Where the camera is now: turned this far about the screen's x and y (radians).
    shown: [f32; 2],
    last_ms: Option<f64>,
    held_ms: Option<f64>,
}

impl Tilt {
    /// Takes a reading at `time_ms`, the screen turned `turns` quarter turns from the device's own
    /// way up (as Android's display rotation counts them). `held`: a stroke is under way. The
    /// camera's new turn about the screen's x and y, if it moved.
    pub(crate) fn reading(
        &mut self,
        source: MotionSource,
        values: &[f32],
        turns: u32,
        time_ms: f64,
        held: bool,
    ) -> Option<[f32; 2]> {
        let now = read(source, values)?;
        let step = self.last_ms.map_or(0.0, |t| time_ms - t).clamp(0.0, LONGEST_STEP_MS);
        self.last_ms = Some(time_ms);
        if held {
            self.held_ms = Some(time_ms);
        }
        // the first reading, or the screen turned: seen square on from here
        let rest = match self.rest {
            Some((s, t, rest)) if s == source && t == turns => rest,
            _ => now,
        };
        // how the way to the eye turned, in the device's own axes
        let mut turn = match source {
            MotionSource::Gravity => arc([rest[0], rest[1], rest[2]], [now[0], now[1], now[2]]),
            MotionSource::Attitude => vector(product(conjugate(now), rest)),
        };
        let mut rest = rest;
        let far = length(turn);
        if far > FURTHEST {
            turn = turn.map(|v| v * FURTHEST / far);
            let back = quaternion(turn);
            rest = match source {
                MotionSource::Gravity => {
                    let [x, y, z] = turned(conjugate(back), [now[0], now[1], now[2]]);
                    [x, y, z, 0.0]
                }
                MotionSource::Attitude => product(now, back),
            };
        }
        self.rest = Some((source, turns, rest));
        if self.held_ms.is_some_and(|t| time_ms - t < HOLD_AFTER_STROKE_MS) {
            return None;
        }
        let [x, y, z] = turn;
        let (x, y) = match turns % 4 {
            1 => (-y, x),
            2 => (-x, -y),
            3 => (y, -x),
            _ => (x, y),
        };
        // gravity can't tell a turn about itself: a device held up and rocked like a wheel turns
        // the model as one lying down and tipped to that side does
        let y = if source == MotionSource::Gravity { y - z } else { y };
        let target = [x, y].map(|v| v.clamp(-FURTHEST, FURTHEST));
        let ease = if source == MotionSource::Gravity { GRAVITY_EASE_MS } else { ATTITUDE_EASE_MS };
        let share = (1.0 - (-step / ease).exp()) as f32;
        let eased = |from: f32, to: f32| from + (to - from) * share;
        let next = [eased(self.shown[0], target[0]), eased(self.shown[1], target[1])];
        let moved = (target[0] - self.shown[0]).abs().max((target[1] - self.shown[1]).abs());
        if moved < LEAST || step <= 0.0 {
            return None;
        }
        self.shown = next;
        Some(next)
    }
}

/// A reading as kept: a unit direction or a unit quaternion. None if it is no such thing.
fn read(source: MotionSource, values: &[f32]) -> Option<[f32; 4]> {
    let v = match (source, values) {
        (MotionSource::Gravity, &[x, y, z, ..]) => [x, y, z, 0.0],
        (MotionSource::Attitude, &[i, j, k, r, ..]) => [i, j, k, r],
        _ => return None,
    };
    let n = v.iter().map(|c| c * c).sum::<f32>().sqrt();
    (n.is_finite() && n > 1e-3).then(|| v.map(|c| c / n))
}

fn length(v: [f32; 3]) -> f32 {
    v.iter().map(|c| c * c).sum::<f32>().sqrt()
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The shortest turn from unit `a` to unit `b`: its axis, as long as its angle (radians).
fn arc(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let axis = cross(a, b);
    let (s, c) = (length(axis), a[0] * b[0] + a[1] * b[1] + a[2] * b[2]);
    if s < 1e-6 {
        return [0.0; 3];
    }
    axis.map(|v| v * s.atan2(c) / s)
}

fn product(a: Quaternion, b: Quaternion) -> Quaternion {
    let ([ax, ay, az, aw], [bx, by, bz, bw]) = (a, b);
    [
        aw * bx + ax * bw + ay * bz - az * by,
        aw * by - ax * bz + ay * bw + az * bx,
        aw * bz + ax * by - ay * bx + az * bw,
        aw * bw - ax * bx - ay * by - az * bz,
    ]
}

fn conjugate([i, j, k, r]: Quaternion) -> Quaternion {
    [-i, -j, -k, r]
}

/// A turn as an axis as long as its angle (radians), the short way round.
fn vector(q: Quaternion) -> [f32; 3] {
    let [i, j, k, r] = if q[3] < 0.0 { q.map(|c| -c) } else { q };
    let s = length([i, j, k]);
    if s < 1e-7 { [0.0; 3] } else { [i, j, k].map(|c| c * 2.0 * s.atan2(r) / s) }
}

fn quaternion(v: [f32; 3]) -> Quaternion {
    let angle = length(v);
    if angle < 1e-7 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let (s, c) = (angle / 2.0).sin_cos();
    [v[0] * s / angle, v[1] * s / angle, v[2] * s / angle, c]
}

fn turned(q: Quaternion, v: [f32; 3]) -> [f32; 3] {
    let u = [q[0], q[1], q[2]];
    let t = cross(u, v).map(|c| 2.0 * c);
    let ut = cross(u, t);
    [v[0] + q[3] * t[0] + ut[0], v[1] + q[3] * t[1] + ut[1], v[2] + q[3] * t[2] + ut[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What shows once `values` has been read for a second from `start` (ms).
    fn settle(t: &mut Tilt, source: MotionSource, values: &[f32], turns: u32, start: f64) -> [f32; 2] {
        for i in 0..100 {
            t.reading(source, values, turns, start + f64::from(i) * 10.0, false);
        }
        t.shown
    }

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01)
    }

    /// Up as a device pitched `held` from lying flat, then turned `angle` about its own upright
    /// (y) and `tip` about its x, tells it.
    fn up(held: f32, angle: f32, tip: f32) -> [f32; 3] {
        let flat = turned(conjugate(quaternion([held, 0.0, 0.0])), [0.0, 0.0, 9.81]);
        let y = turned(conjugate(quaternion([0.0, angle, 0.0])), flat);
        turned(conjugate(quaternion([tip, 0.0, 0.0])), y)
    }

    #[test]
    fn a_device_with_only_an_accelerometer_turns_the_model() {
        for held in [0.0f32, 0.4, 0.8] {
            let mut t = Tilt::default();
            let g = MotionSource::Gravity;
            assert_eq!(settle(&mut t, g, &up(held, 0.0, 0.0), 0, 0.0), [0.0, 0.0]);
            // its right side tipped away: seen from the left, as far as it was tipped or more
            let [x, y] = settle(&mut t, g, &up(held, 0.2, 0.0), 0, 1000.0);
            assert!(x.abs() < 0.03 && (-0.3..-0.18).contains(&y), "{held}: {x} {y}");
            assert!(near(settle(&mut t, g, &up(held, 0.0, 0.2), 0, 2000.0), [-0.2, 0.0]), "{held}");
            assert!(near(settle(&mut t, g, &up(held, 0.0, 0.0), 0, 3000.0), [0.0, 0.0]), "{held}");
        }
    }

    #[test]
    fn a_gyroscope_tells_the_same_turns_and_those_about_gravity() {
        let mut t = Tilt::default();
        let a = MotionSource::Attitude;
        let held = quaternion([1.4, 0.0, 0.0]);
        settle(&mut t, a, &held, 0, 0.0);
        let turned = product(held, quaternion([0.0, 0.2, 0.0]));
        assert!(near(settle(&mut t, a, &turned, 0, 1000.0), [0.0, -0.2]), "{:?}", t.shown);
        // the same attitude told with its signs turned round is no move
        assert!(near(settle(&mut t, a, &turned.map(|c| -c), 0, 2000.0), [0.0, -0.2]));
    }

    #[test]
    fn a_turned_screen_keeps_the_models_own_way_up() {
        // the device's right side tipped away is, a quarter turn on, the screen's top or bottom
        for (turns, want) in [(0, [0.0, -0.2]), (1, [0.2, 0.0]), (2, [0.0, 0.2]), (3, [-0.2, 0.0])] {
            let mut t = Tilt::default();
            settle(&mut t, MotionSource::Gravity, &up(0.0, 0.0, 0.0), turns, 0.0);
            let shown = settle(&mut t, MotionSource::Gravity, &up(0.0, 0.2, 0.0), turns, 1000.0);
            assert!(near(shown, want), "{turns}: {shown:?}");
        }
    }

    #[test]
    fn it_stops_at_the_furthest_and_comes_back_at_once() {
        for source in [MotionSource::Gravity, MotionSource::Attitude] {
            let at = |angle: f32| match source {
                MotionSource::Gravity => up(0.0, angle, 0.0).to_vec(),
                MotionSource::Attitude => quaternion([0.0, angle, 0.0]).to_vec(),
            };
            let mut t = Tilt::default();
            for i in 0..=20 {
                settle(&mut t, source, &at(i as f32 * 0.06), 0, f64::from(i) * 1000.0);
            }
            assert!(near(t.shown, [0.0, -FURTHEST]), "{source:?} {:?}", t.shown);
            let back = settle(&mut t, source, &at(1.1), 0, 21_000.0);
            assert!(near(back, [0.0, -FURTHEST + 0.1]), "{source:?} {back:?}");
        }
    }

    #[test]
    fn a_still_device_draws_nothing_and_a_stroke_holds_the_model() {
        let mut t = Tilt::default();
        let g = MotionSource::Gravity;
        settle(&mut t, g, &up(0.4, 0.0, 0.0), 0, 0.0);
        // as an accelerometer lying still shakes
        for i in 0..200 {
            let shake = if i % 2 == 0 { 0.003 } else { -0.003 };
            let v = [0.0 + shake, 9.81 * 0.4f32.sin(), 9.81 * 0.4f32.cos()];
            assert_eq!(t.reading(g, &v, 0, 1000.0 + f64::from(i) * 8.0, false), None);
        }
        let tipped = up(0.4, 0.2, 0.0);
        for i in 0..50 {
            assert_eq!(t.reading(g, &tipped, 0, 3000.0 + f64::from(i) * 10.0, true), None);
        }
        assert_eq!(t.reading(g, &tipped, 0, 3500.0, false), None);
        // let go, it eases there: no jump
        let first = t.reading(g, &tipped, 0, 5000.0, false).unwrap();
        assert!(first[1].abs() < 0.08, "{first:?}");
    }

    #[test]
    fn readings_that_say_nothing_are_left_out() {
        let mut t = Tilt::default();
        for bad in [&[][..], &[0.0, 0.0, 0.0], &[f32::NAN, 0.0, 1.0], &[1.0, 2.0]] {
            assert_eq!(t.reading(MotionSource::Gravity, bad, 0, 0.0, false), None);
        }
        assert_eq!(t.reading(MotionSource::Attitude, &[0.0, 0.0, 1.0], 0, 0.0, false), None);
    }
}
