//! The figures themselves: a body's, a hand's and a head's joints (how far each goes, as a
//! person's do) and the solid shapes on them, and the poses to begin from. Original work, shaped
//! here in code.

use std::sync::OnceLock;

use super::shape::{Mouth, Piece, Skin, Solid, Step};
use super::{Figure, FigureKind, Joint, Part, Pose, UNTURNED, V3, about, between, cross, unit};

/// A solid added, melted in over `soft`.
fn plus(solid: Solid, soft: f32) -> Step {
    Step { solid, cut: false, soft }
}

/// A solid cut out, its edge eased over `soft`.
fn less(solid: Solid, soft: f32) -> Step {
    Step { solid, cut: true, soft }
}

fn ball(at: V3, radii: V3) -> Solid {
    Solid::Ball { at, radii, turn: UNTURNED }
}

fn bone(from: V3, to: V3, a: f32, b: f32) -> Solid {
    Solid::Bone { from, to, thick: [a, b] }
}

fn block(at: V3, half: V3, round: f32) -> Solid {
    Solid::Box { at, half, round, turn: UNTURNED }
}

/// Degrees to the radians joints go by.
fn degrees(limits: [[f32; 2]; 3]) -> [[f32; 2]; 3] {
    limits.map(|l| l.map(f32::to_radians))
}

const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];
const DOWN: V3 = [0.0, -1.0, 0.0];
const BACK: V3 = [0.0, 0.0, -1.0];
const RIGHT: V3 = [-1.0, 0.0, 0.0];
/// A joint that doesn't turn that way.
const STILL: [f32; 2] = [0.0, 0.0];

/// Joints and pieces as they are put together.
#[derive(Default)]
struct Making {
    joints: Vec<Joint>,
    pieces: Vec<Piece>,
    skins: Vec<Skin>,
}

/// A joint of the figure's left (mirrored for its right), or of its middle.
struct Bone {
    key: &'static str,
    at: V3,
    axes: [V3; 3],
    limits: [[f32; 2]; 3],
    part: Part,
    finger: bool,
}

impl Making {
    /// Adds joint `b` on `side` past `parent`, with `steps` on it; its place in the list.
    fn joint(&mut self, parent: Option<usize>, side: i8, b: Bone, steps: Vec<Step>) -> usize {
        let i = self.joints.len();
        let right = side < 0;
        // a turn's axis mirrored left to right keeps its x and loses the rest
        let axes = if right { b.axes.map(|a| [a[0], -a[1], -a[2]]) } else { b.axes };
        let at = if right { [-b.at[0], b.at[1], b.at[2]] } else { b.at };
        let limits = degrees(b.limits);
        self.joints.push(Joint { key: b.key, side, parent, at, axes, limits, part: b.part, finger: b.finger });
        if !steps.is_empty() {
            let piece = Piece { joint: i, steps };
            self.pieces.push(if right { piece.mirrored(i) } else { piece });
        }
        i
    }

    /// The pieces on `joints` made one skin, meshed on a grid of `step`.
    fn skin(&mut self, joints: &[usize], step: f32) {
        let on = self.pieces.iter().enumerate().filter(|(_, p)| joints.contains(&p.joint)).map(|(i, _)| i);
        let ids: Vec<usize> = on.collect();
        self.skins.push(Skin { pieces: ids, step, soft: 0.02, mouth: None });
    }

    /// A hand past `parent` at `at`, its fingers along +x, its palm down (−y) and its thumb ahead
    /// (+z), on `side`; meshed on a grid of `step`, its finger nails with it if they'd show.
    fn hand(&mut self, parent: usize, at: V3, side: i8, step: f32, nails: bool) -> usize {
        let mut palm = vec![
            plus(block([0.050, 0.0005, 0.000], [0.040, 0.0115, 0.036], 0.0105), 0.0),
            // the wrist, and the heel of the hand
            plus(ball([0.004, 0.0, -0.001], [0.026, 0.0185, 0.0255]), 0.020),
            plus(ball([0.030, -0.008, -0.022], [0.028, 0.012, 0.014]), 0.014),
            // the ball of the thumb
            plus(ball([0.034, -0.009, 0.024], [0.030, 0.0135, 0.017]), 0.016),
        ];
        // the knuckles over the fingers' roots
        for (x, z, _, thick) in FINGERS.map(|(_, x, z, long, thick)| (x, z, long, thick)) {
            palm.push(plus(ball([x - 0.004, 0.002, z], [0.013, thick + 0.0015, thick + 0.0005]), 0.008));
        }
        let hand = self.joint(
            Some(parent),
            side,
            Bone {
                key: "hand",
                at,
                axes: [BACK, DOWN, X],
                limits: [[-75.0, 80.0], [-30.0, 25.0], [-90.0, 90.0]],
                part: Part::Hand,
                finger: false,
            },
            palm,
        );
        let mut skins = vec![vec![hand]];
        for (keys, x, z, long, thick) in FINGERS {
            let mut above = hand;
            let mut from = [x, 0.001, z];
            for (k, (key, long)) in keys.into_iter().zip(long).enumerate() {
                // each bone thinner than the one before
                let (a, b) = (thick * (1.0 - 0.10 * k as f32), thick * (0.90 - 0.10 * k as f32));
                let last = k == 2;
                let end = if last { long - b } else { long };
                let mut steps = vec![plus(bone([0.0; 3], [end, 0.0, 0.0], a, b), 0.0)];
                // the pad under each bone
                steps.push(plus(ball([end * 0.52, -a * 0.16, 0.0], [end * 0.46, a * 0.92, a * 0.94]), 0.008));
                if last && nails {
                    steps.push(plus(ball([end - 0.0022, b * 0.50, 0.0], [0.0080, b * 0.60, b * 0.74]), 0.0006));
                }
                let limits = if k == 0 {
                    [[-25.0, 90.0], [-16.0, 16.0], [-10.0, 10.0]]
                } else {
                    [if last { [-5.0, 75.0] } else { [0.0, 105.0] }, STILL, STILL]
                };
                let part = if k == 0 { Part::First } else { Part::Hinge };
                let b = Bone { key, at: from, axes: [BACK, DOWN, X], limits, part, finger: true };
                above = self.joint(Some(above), side, b, steps);
                from = [long, 0.0, 0.0];
                skins.push(vec![above]);
            }
        }
        // the thumb, standing out ahead and a little down, closing across the palm
        let along = unit([0.66, -0.28, 0.70]);
        let closing = unit(cross(along, [0.35, -0.25, -0.9]));
        let across = unit(cross(closing, along));
        let mut above = hand;
        let mut from = [0.020, -0.006, 0.026];
        let bones = [
            ("thumb 1", 0.044, 0.0135, 0.0112),
            ("thumb 2", 0.033, 0.0110, 0.0098),
            ("thumb 3", 0.027, 0.0100, 0.0080),
        ];
        for (k, (key, long, a, b)) in bones.into_iter().enumerate() {
            let last = k == 2;
            let end = if last { long - b } else { long };
            let on = |t: f32| along.map(|c| c * t);
            let mut steps = vec![plus(bone([0.0; 3], on(end), a, b), 0.0)];
            if last && nails {
                // on the thumb's back, away from the way it closes
                let at = super::add(on(end - 0.0022), across.map(|c| -c * b * 0.50));
                let turn = between(X, along);
                steps.push(plus(Solid::Ball { at, radii: [0.0088, b * 0.62, b * 0.72], turn }, 0.0006));
            }
            let limits = match k {
                0 => [[-35.0, 45.0], [-35.0, 60.0], [-60.0, 60.0]],
                1 => [[-10.0, 60.0], STILL, STILL],
                _ => [[-15.0, 80.0], STILL, STILL],
            };
            let part = if k == 0 { Part::First } else { Part::Hinge };
            let b = Bone { key, at: from, axes: [closing, across, along], limits, part, finger: true };
            above = self.joint(Some(above), side, b, steps);
            from = on(long);
            skins.push(vec![above]);
        }
        for s in skins {
            self.skin(&s, step);
        }
        hand
    }

    /// A head past `parent` at `at` (where it sits on the neck). With `parts`, its jaw opens and
    /// its eyes turn. The joints of its skin.
    fn head(&mut self, parent: usize, at: V3, parts: bool) -> Vec<usize> {
        let mut skull = vec![
            plus(ball([0.0, 0.074, -0.012], [0.0745, 0.082, 0.094]), 0.0),
            plus(ball([0.0, 0.030, -0.012], [0.0665, 0.055, 0.076]), 0.030),
            // the face, narrowing down to the mouth
            plus(ball([0.0, 0.035, 0.034], [0.0615, 0.078, 0.052]), 0.030),
            plus(ball([0.0, -0.012, 0.050], [0.036, 0.030, 0.036]), 0.022),
            // where the neck goes in
            plus(bone([0.0, -0.030, -0.014], [0.0, 0.030, -0.018], 0.047, 0.056), 0.020),
        ];
        // the brow, the cheekbones, the sockets, the lids and the ears, each side
        for s in [1.0f32, -1.0] {
            skull.extend([
                plus(bone([0.010 * s, 0.052, 0.079], [0.046 * s, 0.054, 0.058], 0.009, 0.007), 0.016),
                plus(ball([0.043 * s, 0.010, 0.050], [0.017, 0.012, 0.018]), 0.026),
                plus(ball([0.033 * s, -0.016, 0.044], [0.021, 0.026, 0.026]), 0.024),
                less(ball([0.031 * s, 0.033, 0.089], [0.019, 0.0115, 0.016]), 0.014),
                plus(ball([0.0305 * s, 0.032, 0.0625], [0.0152; 3]), 0.004),
                less(
                    Solid::Ball {
                        at: [0.0310 * s, 0.0318, 0.079],
                        radii: [0.0128, 0.0058, 0.012],
                        turn: about(Z, 0.10 * s),
                    },
                    0.0018,
                ),
                // the ears, hollowed
                plus(
                    Solid::Ball {
                        at: [0.0720 * s, 0.026, -0.008],
                        radii: [0.0085, 0.030, 0.0180],
                        turn: about(Y, 0.45 * s),
                    },
                    0.006,
                ),
                less(
                    Solid::Ball {
                        at: [0.0805 * s, 0.031, -0.002],
                        radii: [0.0045, 0.018, 0.0095],
                        turn: about(Y, 0.45 * s),
                    },
                    0.004,
                ),
                // the nose's wings, and the nostrils
                plus(ball([0.0098 * s, 0.0005, 0.0905], [0.0072, 0.0062, 0.0085]), 0.006),
                less(ball([0.0060 * s, -0.0065, 0.0945], [0.0030, 0.0034, 0.0048]), 0.003),
            ]);
        }
        skull.extend([
            // the nose
            plus(bone([0.0, 0.042, 0.0830], [0.0, 0.003, 0.1010], 0.0056, 0.0083), 0.011),
            plus(ball([0.0, 0.0015, 0.1030], [0.0083, 0.0072, 0.0075]), 0.006),
            // the upper lip, its two rises and its corners
            plus(bone([0.0045, -0.0215, 0.0850], [0.0205, -0.0252, 0.0735], 0.0050, 0.0030), 0.004),
            plus(bone([-0.0045, -0.0215, 0.0850], [-0.0205, -0.0252, 0.0735], 0.0050, 0.0030), 0.004),
        ]);
        if parts {
            // the mouth, over the jaw
            skull.push(less(block([0.0, -0.0572, 0.0600], [0.0215, 0.0300, 0.0500], 0.006), 0.002));
        }
        let jaw = vec![
            plus(bone([0.050, -0.006, 0.006], [0.017, -0.053, 0.062], 0.0150, 0.0145), 0.0),
            plus(bone([-0.050, -0.006, 0.006], [-0.017, -0.053, 0.062], 0.0150, 0.0145), 0.012),
            // the chin, what is between the sides, and the lower lip
            plus(ball([0.0, -0.0560, 0.0700], [0.0210, 0.0135, 0.0140]), 0.016),
            plus(ball([0.0, -0.0460, 0.0400], [0.0390, 0.0165, 0.0420]), 0.018),
            plus(bone([0.0, -0.0325, 0.0815], [0.0205, -0.0290, 0.0725], 0.0050, 0.0034), 0.007),
            plus(bone([0.0, -0.0325, 0.0815], [-0.0205, -0.0290, 0.0725], 0.0050, 0.0034), 0.004),
            // the line of the mouth
            less(ball([0.0, -0.0268, 0.0840], [0.0190, 0.0011, 0.0120]), 0.0012),
        ];
        let head = self.joint(
            Some(parent),
            0,
            Bone {
                key: "head",
                at,
                axes: [X, BACK, Y],
                limits: [[-40.0, 35.0], [-25.0, 25.0], [-50.0, 50.0]],
                part: Part::Alone,
                finger: false,
            },
            skull,
        );
        // the jaw swings down from in front of the ears; the eyes sit in their sockets
        let limits = if parts { JAW } else { [STILL; 3] };
        let b =
            Bone { key: "jaw", at: [0.0, 0.008, -0.002], axes: [X, Y, Z], limits, part: Part::Alone, finger: false };
        let steps = jaw.into_iter().map(|s: Step| s.moved([0.0, -0.008, 0.002])).collect();
        let jaw = self.joint(Some(head), 0, b, steps);
        for side in [1i8, -1] {
            let limits = if parts { [[-25.0, 25.0], [-35.0, 35.0], STILL] } else { [STILL; 3] };
            // (looking the same way, not toward each other: neither is the other's mirror)
            let s = f32::from(side);
            let mut eye = vec![plus(ball([0.0; 3], [0.0136; 3]), 0.0)];
            if parts {
                eye.push(less(ball([0.0, 0.0, 0.0148], [0.0052, 0.0052, 0.0038]), 0.0004));
                eye.push(plus(ball([0.0, 0.0, 0.0098], [0.0018, 0.0018, 0.0020]), 0.0002));
            }
            let b = Bone {
                key: "eye",
                at: [0.0305 * s, 0.032, 0.0630],
                axes: [X, Y, Z],
                limits,
                part: Part::Alone,
                finger: false,
            };
            let eye = self.joint(Some(head), 0, b, eye);
            if let Some(j) = self.joints.get_mut(eye) {
                j.side = side;
            }
            self.skin(&[eye], if parts { 0.0012 } else { 0.0045 });
        }
        vec![head, jaw]
    }

    /// The neck past `parent`, and the head on it. The joints of their skin.
    fn neck(&mut self, parent: usize, at: V3, parts: bool) -> Vec<usize> {
        let steps = vec![
            plus(bone([0.0, -0.045, -0.012], [0.0, 0.105, 0.006], 0.058, 0.050), 0.0),
            // the cords from behind the ears to the collarbones
            plus(bone([0.052, 0.095, 0.000], [0.016, -0.038, 0.046], 0.011, 0.010), 0.016),
            plus(bone([-0.052, 0.095, 0.000], [-0.016, -0.038, 0.046], 0.011, 0.010), 0.016),
        ];
        let b = Bone {
            key: "neck",
            at,
            axes: [X, BACK, Y],
            limits: [[-35.0, 40.0], [-30.0, 30.0], [-40.0, 40.0]],
            part: Part::Alone,
            finger: false,
        };
        let neck = self.joint(Some(parent), 0, b, steps);
        let mut all = vec![neck];
        all.extend(self.head(neck, [0.0, 0.125, 0.012], parts));
        all
    }
}

/// Each finger: its joints, where it leaves the palm (along it, and toward the thumb), its bones'
/// lengths and how thick it begins.
#[allow(clippy::type_complexity)]
const FINGERS: [([&str; 3], f32, f32, [f32; 3], f32); 4] = [
    (["index 1", "index 2", "index 3"], 0.0900, 0.0275, [0.0430, 0.0260, 0.0240], 0.0098),
    (["middle 1", "middle 2", "middle 3"], 0.0930, 0.0085, [0.0480, 0.0300, 0.0250], 0.0100),
    (["ring 1", "ring 2", "ring 3"], 0.0890, -0.0105, [0.0440, 0.0280, 0.0245], 0.0094),
    (["little 1", "little 2", "little 3"], 0.0810, -0.0280, [0.0345, 0.0205, 0.0215], 0.0083),
];

/// Every way round: what the whole figure is turned by.
/// How far a jaw opens, and goes to a side, in degrees.
pub(super) const JAW: [[f32; 2]; 3] = [[0.0, 28.0], [-6.0, 6.0], [0.0, 0.0]];
const ROUND: [[f32; 2]; 3] = [[-179.0, 179.0]; 3];

fn body() -> Making {
    let mut m = Making::default();
    let pelvis = m.joint(
        None,
        0,
        Bone { key: "hips", at: [0.0, 0.960, 0.0], axes: [X, BACK, Y], limits: ROUND, part: Part::Root, finger: false },
        vec![
            plus(ball([0.0, -0.005, 0.0], [0.152, 0.098, 0.098]), 0.0),
            plus(ball([0.066, -0.052, -0.045], [0.078, 0.080, 0.070]), 0.040),
            plus(ball([-0.066, -0.052, -0.045], [0.078, 0.080, 0.070]), 0.040),
            plus(ball([0.0, -0.060, 0.030], [0.075, 0.062, 0.058]), 0.040),
        ],
    );
    let waist = m.joint(
        Some(pelvis),
        0,
        Bone {
            key: "waist",
            at: [0.0, 0.085, 0.0],
            axes: [X, BACK, Y],
            limits: [[-25.0, 50.0], [-28.0, 28.0], [-35.0, 35.0]],
            part: Part::Alone,
            finger: false,
        },
        vec![plus(ball([0.0, 0.040, 0.002], [0.119, 0.215, 0.086]), 0.0)],
    );
    let chest = m.joint(
        Some(waist),
        0,
        Bone {
            key: "chest",
            at: [0.0, 0.130, 0.0],
            axes: [X, BACK, Y],
            limits: [[-25.0, 35.0], [-22.0, 22.0], [-35.0, 35.0]],
            part: Part::Alone,
            finger: false,
        },
        vec![
            plus(ball([0.0, 0.110, -0.002], [0.142, 0.165, 0.100]), 0.0),
            plus(ball([0.063, 0.150, 0.056], [0.078, 0.056, 0.042]), 0.024),
            plus(ball([-0.063, 0.150, 0.056], [0.078, 0.056, 0.042]), 0.024),
            // the shoulders' yoke, and up to the neck
            plus(bone([-0.115, 0.215, -0.012], [0.115, 0.215, -0.012], 0.050, 0.050), 0.040),
            plus(bone([0.090, 0.228, -0.022], [0.022, 0.290, -0.018], 0.036, 0.042), 0.030),
            plus(bone([-0.090, 0.228, -0.022], [-0.022, 0.290, -0.018], 0.036, 0.042), 0.030),
            // the collarbones, and the hollow between them
            plus(bone([0.022, 0.236, 0.050], [0.120, 0.248, 0.018], 0.0085, 0.0085), 0.014),
            plus(bone([-0.022, 0.236, 0.050], [-0.120, 0.248, 0.018], 0.0085, 0.0085), 0.014),
        ],
    );
    let mut trunk = vec![pelvis, waist, chest];
    trunk.extend(m.neck(chest, [0.0, 0.285, -0.012], false));
    m.skin(&trunk, 0.0066);
    for side in [1i8, -1] {
        let collar = m.joint(
            Some(chest),
            side,
            Bone {
                key: "shoulder",
                at: [0.030, 0.215, -0.008],
                axes: [Z, DOWN, X],
                limits: [[-12.0, 35.0], [-22.0, 28.0], STILL],
                part: Part::Alone,
                finger: false,
            },
            vec![plus(bone([0.070, 0.004, 0.000], [0.135, 0.002, 0.000], 0.042, 0.047), 0.0)],
        );
        let upper = m.joint(
            Some(collar),
            side,
            Bone {
                key: "upper-arm",
                at: [0.145, 0.000, 0.000],
                axes: [Z, DOWN, X],
                limits: [[-95.0, 95.0], [-50.0, 135.0], [-95.0, 95.0]],
                part: Part::First,
                finger: false,
            },
            vec![
                plus(ball([0.022, 0.004, 0.0], [0.074, 0.054, 0.055]), 0.0),
                plus(bone([0.010, 0.0, 0.0], [0.280, 0.0, 0.0], 0.045, 0.0365), 0.030),
                plus(ball([0.155, -0.002, 0.012], [0.078, 0.038, 0.039]), 0.026),
                plus(ball([0.140, 0.000, -0.014], [0.082, 0.037, 0.036]), 0.026),
            ],
        );
        let lower = m.joint(
            Some(upper),
            side,
            Bone {
                key: "forearm",
                at: [0.280, 0.0, 0.0],
                axes: [DOWN, BACK, X],
                limits: [[0.0, 148.0], STILL, STILL],
                part: Part::Hinge,
                finger: false,
            },
            vec![
                plus(bone([0.0; 3], [0.250, 0.0, 0.0], 0.0365, 0.0215), 0.0),
                plus(ball([0.075, 0.000, 0.004], [0.080, 0.039, 0.043]), 0.026),
                plus(ball([-0.004, 0.0, -0.022], [0.020, 0.016, 0.016]), 0.014),
                plus(ball([0.238, 0.0, 0.0], [0.026, 0.0185, 0.0255]), 0.020),
            ],
        );
        m.skin(&[collar], 0.0100);
        m.skin(&[upper], 0.0085);
        m.skin(&[lower], 0.0070);
        m.hand(lower, [0.255, 0.0, 0.0], side, 0.0036, false);
        let thigh = m.joint(
            Some(pelvis),
            side,
            Bone {
                key: "thigh",
                at: [0.088, -0.045, 0.0],
                axes: [RIGHT, Z, Y],
                limits: [[-35.0, 128.0], [-28.0, 80.0], [-50.0, 50.0]],
                part: Part::First,
                finger: false,
            },
            vec![
                plus(bone([0.0, -0.010, -0.002], [0.0, -0.425, 0.0], 0.081, 0.0510), 0.0),
                plus(ball([0.004, -0.170, 0.016], [0.076, 0.160, 0.073]), 0.040),
                plus(ball([0.0, -0.200, -0.022], [0.062, 0.150, 0.060]), 0.040),
                plus(ball([-0.016, -0.372, 0.012], [0.040, 0.050, 0.044]), 0.026),
            ],
        );
        let shin = m.joint(
            Some(thigh),
            side,
            Bone {
                key: "shin",
                at: [0.0, -0.425, 0.0],
                axes: [X, Z, Y],
                limits: [[0.0, 148.0], STILL, STILL],
                part: Part::Hinge,
                finger: false,
            },
            vec![
                plus(bone([0.0; 3], [0.0, -0.405, -0.006], 0.0510, 0.0320), 0.0),
                plus(ball([0.0, -0.002, 0.034], [0.030, 0.034, 0.024]), 0.022),
                plus(ball([0.004, -0.130, -0.022], [0.0500, 0.115, 0.050]), 0.034),
                plus(bone([0.0, -0.050, 0.036], [0.0, -0.360, 0.016], 0.014, 0.014), 0.026),
                plus(ball([0.026, -0.405, -0.004], [0.012, 0.016, 0.014]), 0.012),
                plus(ball([-0.026, -0.395, 0.000], [0.012, 0.016, 0.014]), 0.012),
            ],
        );
        // flat on the ground at rest: what is under it cut away
        let floor = |at: V3| less(block([at[0], at[1] - 0.05, at[2]], [0.2, 0.05, 0.3], 0.0), 0.006);
        let foot = m.joint(
            Some(shin),
            side,
            Bone {
                key: "foot",
                at: [0.0, -0.408, -0.006],
                axes: [RIGHT, Z, Y],
                limits: [[-50.0, 30.0], [-25.0, 25.0], [-25.0, 25.0]],
                part: Part::Hinge,
                finger: false,
            },
            vec![
                plus(ball([0.0, 0.0, 0.0], [0.033, 0.034, 0.036]), 0.0),
                plus(ball([0.0, -0.046, -0.030], [0.032, 0.034, 0.036]), 0.024),
                plus(bone([0.0, -0.022, 0.012], [0.004, -0.054, 0.116], 0.034, 0.024), 0.026),
                plus(ball([0.004, -0.062, 0.095], [0.045, 0.022, 0.052]), 0.026),
                floor([0.0, -0.076, 0.05]),
            ],
        );
        let toes = m.joint(
            Some(foot),
            side,
            Bone {
                key: "toes",
                at: [0.004, -0.058, 0.128],
                axes: [RIGHT, Y, Z],
                limits: [[-30.0, 60.0], STILL, STILL],
                part: Part::Alone,
                finger: false,
            },
            vec![
                plus(ball([-0.022, -0.001, 0.028], [0.0165, 0.0155, 0.036]), 0.0),
                plus(ball([-0.001, -0.004, 0.026], [0.0115, 0.0115, 0.032]), 0.005),
                plus(ball([0.014, -0.005, 0.021], [0.0110, 0.0110, 0.030]), 0.005),
                plus(ball([0.028, -0.006, 0.014], [0.0105, 0.0105, 0.028]), 0.005),
                plus(ball([0.039, -0.007, 0.004], [0.0095, 0.0100, 0.025]), 0.005),
                plus(ball([0.002, -0.002, 0.000], [0.044, 0.0160, 0.022]), 0.012),
                floor([0.0, -0.018, 0.0]),
            ],
        );
        m.skin(&[thigh, shin], 0.0100);
        m.skin(&[foot], 0.0070);
        m.skin(&[toes], 0.0045);
    }
    m
}

fn hand(left: bool) -> Making {
    let mut m = Making::default();
    let side = if left { 1 } else { -1 };
    let arm = m.joint(
        None,
        side,
        Bone { key: "wrist", at: [0.0; 3], axes: [BACK, DOWN, X], limits: ROUND, part: Part::Root, finger: false },
        vec![
            plus(bone([-0.100, 0.0, 0.0], [0.0, 0.0, 0.0], 0.0300, 0.0205), 0.0),
            plus(ball([-0.006, 0.0, 0.0], [0.030, 0.0185, 0.0255]), 0.020),
            plus(ball([-0.012, 0.012, -0.018], [0.010, 0.008, 0.009]), 0.010),
            less(block([-0.140, 0.0, 0.0], [0.045, 0.1, 0.1], 0.0), 0.006),
        ],
    );
    m.skin(&[arm], 0.0018);
    m.hand(arm, [0.004, 0.0, 0.0], side, 0.0014, true);
    m
}

fn head() -> Making {
    let mut m = Making::default();
    let bust = m.joint(
        None,
        0,
        Bone { key: "shoulders", at: [0.0; 3], axes: [X, BACK, Y], limits: ROUND, part: Part::Root, finger: false },
        vec![
            plus(ball([0.0, -0.062, -0.008], [0.118, 0.066, 0.074]), 0.0),
            plus(bone([0.085, -0.048, -0.020], [0.024, 0.004, -0.014], 0.034, 0.044), 0.030),
            plus(bone([-0.085, -0.048, -0.020], [-0.024, 0.004, -0.014], 0.034, 0.044), 0.030),
            plus(bone([0.018, -0.046, 0.052], [0.095, -0.046, 0.004], 0.008, 0.007), 0.014),
            plus(bone([-0.018, -0.046, 0.052], [-0.095, -0.046, 0.004], 0.008, 0.007), 0.014),
            less(block([0.0, -0.165, 0.0], [0.3, 0.055, 0.3], 0.0), 0.012),
        ],
    );
    let mut skin = vec![bust];
    skin.extend(m.neck(bust, [0.0, 0.0, -0.004], true));
    m.skin(&skin, 0.0026);
    let of = |key| m.joints.iter().position(|j| j.key == key);
    if let (Some(skull), Some(jaw), Some(skin)) = (of("head"), of("jaw"), m.skins.last_mut()) {
        skin.soft = 0.014;
        skin.mouth = Some(Mouth {
            skull,
            jaw,
            open: about(X, 3f32.to_radians()),
            hollow: vec![
                // between the lips, and the mouth behind them
                less(ball([0.0, -0.0290, 0.0700], [0.0205, 0.0026, 0.0300]), 0.0008),
                less(ball([0.0, -0.0300, 0.0500], [0.0190, 0.0110, 0.0230]), 0.002),
            ],
        });
    }
    m
}

pub(super) fn figure(kind: FigureKind) -> Figure {
    let m = match kind {
        FigureKind::Body => body(),
        FigureKind::Hand { left } => hand(left),
        FigureKind::Head => head(),
    };
    Figure {
        kind,
        joints: m.joints,
        pieces: m.pieces,
        skins: m.skins,
        mesh: OnceLock::new(),
        shape: None,
        twists: Vec::new(),
    }
}

/// A pose to begin from: its joints' bend, side and twist, in degrees, by name; each on both sides
/// but where its name begins with "L:" or "R:". `fingers`: how far they are all curled first.
pub struct Preset {
    pub key: &'static str,
    pub fingers: f32,
    pub turns: &'static [(&'static str, [f32; 3])],
}

/// The poses for a body, a hand and a head.
pub const PRESETS: [&[Preset]; 3] = [
    &[
        Preset {
            key: "standing",
            fingers: 0.16,
            turns: &[("upper-arm", [-78.0, 8.0, 0.0]), ("forearm", [12.0, 0.0, 0.0])],
        },
        Preset { key: "t-pose", fingers: 0.0, turns: &[] },
        Preset {
            key: "contrapposto",
            fingers: 0.2,
            turns: &[
                ("hips", [0.0, -7.0, 8.0]),
                ("waist", [2.0, 8.0, -6.0]),
                ("chest", [-2.0, 7.0, -8.0]),
                ("neck", [4.0, -6.0, 8.0]),
                ("head", [2.0, -6.0, 14.0]),
                ("R:thigh", [4.0, -5.0, 0.0]),
                ("L:thigh", [16.0, 16.0, 14.0]),
                ("L:shin", [28.0, 0.0, 0.0]),
                ("L:foot", [-10.0, 0.0, 0.0]),
                ("R:upper-arm", [-66.0, -18.0, 40.0]),
                ("R:forearm", [82.0, 0.0, 0.0]),
                ("L:upper-arm", [-80.0, 4.0, 0.0]),
                ("L:forearm", [14.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "walking",
            fingers: 0.25,
            turns: &[
                ("waist", [3.0, 0.0, 6.0]),
                ("L:thigh", [28.0, 0.0, 0.0]),
                ("L:shin", [10.0, 0.0, 0.0]),
                ("L:foot", [6.0, 0.0, 0.0]),
                ("R:thigh", [-20.0, 0.0, 0.0]),
                ("R:shin", [26.0, 0.0, 0.0]),
                ("R:foot", [-14.0, 0.0, 0.0]),
                ("R:toes", [28.0, 0.0, 0.0]),
                ("L:upper-arm", [-78.0, -28.0, 0.0]),
                ("L:forearm", [18.0, 0.0, 0.0]),
                ("R:upper-arm", [-72.0, 34.0, 0.0]),
                ("R:forearm", [30.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "running",
            fingers: 0.7,
            turns: &[
                ("hips", [14.0, 0.0, 0.0]),
                ("waist", [8.0, 0.0, 10.0]),
                ("neck", [-10.0, 0.0, 0.0]),
                ("L:thigh", [78.0, 0.0, 0.0]),
                ("L:shin", [88.0, 0.0, 0.0]),
                ("L:foot", [8.0, 0.0, 0.0]),
                ("R:thigh", [-28.0, 0.0, 0.0]),
                ("R:shin", [38.0, 0.0, 0.0]),
                ("R:foot", [-38.0, 0.0, 0.0]),
                ("R:toes", [30.0, 0.0, 0.0]),
                ("L:upper-arm", [-72.0, -44.0, 0.0]),
                ("L:forearm", [92.0, 0.0, 0.0]),
                ("R:upper-arm", [-66.0, 48.0, 0.0]),
                ("R:forearm", [96.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "sitting",
            fingers: 0.2,
            turns: &[
                ("waist", [6.0, 0.0, 0.0]),
                ("thigh", [86.0, 10.0, 0.0]),
                ("shin", [84.0, 0.0, 0.0]),
                ("upper-arm", [-66.0, 38.0, 0.0]),
                ("forearm", [46.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "crouching",
            fingers: 0.3,
            turns: &[
                ("hips", [22.0, 0.0, 0.0]),
                ("waist", [18.0, 0.0, 0.0]),
                ("chest", [10.0, 0.0, 0.0]),
                ("neck", [-18.0, 0.0, 0.0]),
                ("head", [-14.0, 0.0, 0.0]),
                ("thigh", [118.0, 20.0, 0.0]),
                ("shin", [124.0, 0.0, 0.0]),
                ("foot", [26.0, 0.0, 0.0]),
                ("upper-arm", [-52.0, 62.0, 0.0]),
                ("forearm", [58.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "fighting",
            fingers: 1.0,
            turns: &[
                ("hips", [4.0, 0.0, -28.0]),
                ("waist", [8.0, 0.0, -8.0]),
                ("head", [0.0, 0.0, 26.0]),
                ("L:thigh", [30.0, 16.0, 0.0]),
                ("L:shin", [34.0, 0.0, 0.0]),
                ("R:thigh", [-12.0, 26.0, 0.0]),
                ("R:shin", [30.0, 0.0, 0.0]),
                ("R:foot", [-12.0, 0.0, 0.0]),
                ("L:upper-arm", [-62.0, 34.0, 0.0]),
                ("L:forearm", [112.0, 0.0, 0.0]),
                ("R:upper-arm", [-72.0, 14.0, 0.0]),
                ("R:forearm", [134.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "jumping",
            fingers: 0.05,
            turns: &[
                ("waist", [-10.0, 0.0, 0.0]),
                ("chest", [-10.0, 0.0, 0.0]),
                ("head", [-12.0, 0.0, 0.0]),
                ("shoulder", [22.0, 0.0, 0.0]),
                ("upper-arm", [44.0, 14.0, 0.0]),
                ("forearm", [14.0, 0.0, 0.0]),
                ("L:thigh", [48.0, 18.0, 0.0]),
                ("L:shin", [84.0, 0.0, 0.0]),
                ("R:thigh", [-16.0, 14.0, 0.0]),
                ("R:shin", [46.0, 0.0, 0.0]),
                ("foot", [-42.0, 0.0, 0.0]),
            ],
        },
    ],
    &[
        Preset { key: "relaxed", fingers: 0.0, turns: RELAXED },
        Preset {
            key: "open",
            fingers: 0.0,
            turns: &[
                ("index 1", [0.0, 9.0, 0.0]),
                ("ring 1", [0.0, -7.0, 0.0]),
                ("little 1", [0.0, -15.0, 0.0]),
                ("thumb 1", [-15.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "fist",
            fingers: 0.0,
            turns: &[
                ("index 1", [84.0, 0.0, 0.0]),
                ("index 2", [100.0, 0.0, 0.0]),
                ("index 3", [56.0, 0.0, 0.0]),
                ("middle 1", [86.0, 0.0, 0.0]),
                ("middle 2", [102.0, 0.0, 0.0]),
                ("middle 3", [56.0, 0.0, 0.0]),
                ("ring 1", [87.0, 0.0, 0.0]),
                ("ring 2", [102.0, 0.0, 0.0]),
                ("ring 3", [56.0, 0.0, 0.0]),
                ("little 1", [88.0, 0.0, 0.0]),
                ("little 2", [100.0, 0.0, 0.0]),
                ("little 3", [56.0, 0.0, 0.0]),
                ("thumb 1", [32.0, 29.0, 18.0]),
                ("thumb 2", [22.0, 0.0, 0.0]),
                ("thumb 3", [51.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "pointing",
            fingers: 0.0,
            turns: &[
                ("index 1", [4.0, 0.0, 0.0]),
                ("index 2", [6.0, 0.0, 0.0]),
                ("middle 1", [80.0, 0.0, 0.0]),
                ("middle 2", [98.0, 0.0, 0.0]),
                ("middle 3", [50.0, 0.0, 0.0]),
                ("ring 1", [84.0, 0.0, 0.0]),
                ("ring 2", [98.0, 0.0, 0.0]),
                ("ring 3", [50.0, 0.0, 0.0]),
                ("little 1", [86.0, 0.0, 0.0]),
                ("little 2", [96.0, 0.0, 0.0]),
                ("little 3", [50.0, 0.0, 0.0]),
                ("thumb 1", [41.0, 23.0, 18.0]),
                ("thumb 2", [12.0, 0.0, 0.0]),
                ("thumb 3", [34.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "peace",
            fingers: 0.0,
            turns: &[
                ("index 1", [0.0, 10.0, 0.0]),
                ("middle 1", [0.0, -9.0, 0.0]),
                ("ring 1", [82.0, 0.0, 0.0]),
                ("ring 2", [98.0, 0.0, 0.0]),
                ("ring 3", [50.0, 0.0, 0.0]),
                ("little 1", [86.0, 0.0, 0.0]),
                ("little 2", [96.0, 0.0, 0.0]),
                ("little 3", [50.0, 0.0, 0.0]),
                ("thumb 1", [45.0, 18.0, 0.0]),
                ("thumb 2", [27.0, 0.0, 0.0]),
                ("thumb 3", [30.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "thumbs-up",
            fingers: 0.0,
            turns: &[
                ("index 1", [84.0, 0.0, 0.0]),
                ("index 2", [98.0, 0.0, 0.0]),
                ("index 3", [54.0, 0.0, 0.0]),
                ("middle 1", [86.0, 0.0, 0.0]),
                ("middle 2", [98.0, 0.0, 0.0]),
                ("middle 3", [54.0, 0.0, 0.0]),
                ("ring 1", [87.0, 0.0, 0.0]),
                ("ring 2", [98.0, 0.0, 0.0]),
                ("ring 3", [54.0, 0.0, 0.0]),
                ("little 1", [88.0, 0.0, 0.0]),
                ("little 2", [96.0, 0.0, 0.0]),
                ("little 3", [54.0, 0.0, 0.0]),
                ("thumb 1", [-25.0, -20.0, 0.0]),
                ("thumb 3", [-12.0, 0.0, 0.0]),
            ],
        },
        Preset {
            key: "holding",
            fingers: 0.0,
            turns: &[
                ("index 1", [46.0, 0.0, 0.0]),
                ("index 2", [52.0, 0.0, 0.0]),
                ("index 3", [26.0, 0.0, 0.0]),
                ("middle 1", [52.0, 0.0, 0.0]),
                ("middle 2", [56.0, 0.0, 0.0]),
                ("middle 3", [28.0, 0.0, 0.0]),
                ("ring 1", [58.0, 0.0, 0.0]),
                ("ring 2", [60.0, 0.0, 0.0]),
                ("ring 3", [30.0, 0.0, 0.0]),
                ("little 1", [62.0, 0.0, 0.0]),
                ("little 2", [62.0, 0.0, 0.0]),
                ("little 3", [30.0, 0.0, 0.0]),
                ("thumb 1", [37.0, 5.0, 3.0]),
                ("thumb 2", [10.0, 0.0, 0.0]),
                ("thumb 3", [41.0, 0.0, 0.0]),
            ],
        },
    ],
    &[
        Preset { key: "neutral", fingers: 0.0, turns: &[] },
        Preset {
            key: "looking-up",
            fingers: 0.0,
            turns: &[("neck", [-20.0, 0.0, 0.0]), ("head", [-30.0, 0.0, 0.0]), ("eye", [-10.0, 0.0, 0.0])],
        },
        Preset {
            key: "looking-down",
            fingers: 0.0,
            turns: &[("neck", [22.0, 0.0, 0.0]), ("head", [24.0, 0.0, 0.0]), ("eye", [10.0, 0.0, 0.0])],
        },
        Preset {
            key: "over-the-shoulder",
            fingers: 0.0,
            turns: &[
                ("neck", [4.0, 0.0, 34.0]),
                ("head", [2.0, -6.0, 44.0]),
                ("L:eye", [0.0, 16.0, 0.0]),
                ("R:eye", [0.0, 16.0, 0.0]),
            ],
        },
        Preset { key: "tilted", fingers: 0.0, turns: &[("neck", [2.0, 14.0, 4.0]), ("head", [2.0, 20.0, 8.0])] },
        Preset {
            key: "shouting",
            fingers: 0.0,
            turns: &[("neck", [12.0, 0.0, 0.0]), ("head", [-16.0, 0.0, 0.0]), ("jaw", [26.0, 0.0, 0.0])],
        },
    ],
];

/// A hand at rest, as it hangs.
const RELAXED: &[(&str, [f32; 3])] = &[
    ("index 1", [14.0, 3.0, 0.0]),
    ("index 2", [20.0, 0.0, 0.0]),
    ("index 3", [10.0, 0.0, 0.0]),
    ("middle 1", [20.0, 0.0, 0.0]),
    ("middle 2", [24.0, 0.0, 0.0]),
    ("middle 3", [12.0, 0.0, 0.0]),
    ("ring 1", [25.0, -2.0, 0.0]),
    ("ring 2", [28.0, 0.0, 0.0]),
    ("ring 3", [14.0, 0.0, 0.0]),
    ("little 1", [28.0, -5.0, 0.0]),
    ("little 2", [30.0, 0.0, 0.0]),
    ("little 3", [15.0, 0.0, 0.0]),
    ("thumb 1", [4.0, 8.0, 0.0]),
    ("thumb 2", [10.0, 0.0, 0.0]),
    ("thumb 3", [12.0, 0.0, 0.0]),
];

fn presets(kind: FigureKind) -> &'static [Preset] {
    let [body, hand, head] = PRESETS;
    match kind {
        FigureKind::Body => body,
        FigureKind::Hand { .. } => hand,
        FigureKind::Head => head,
    }
}

/// The keys of the poses `kind` can begin from.
pub fn preset_names(kind: FigureKind) -> impl ExactSizeIterator<Item = &'static str> {
    presets(kind).iter().map(|p| p.key)
}

impl Figure {
    /// The pose `name`, by its key.
    pub fn preset(&self, name: &str) -> Option<Pose> {
        let preset = presets(self.kind).iter().find(|p| p.key == name)?;
        let mut pose = self.rest();
        if preset.fingers > 0.0 {
            for hand in (0..self.joints.len()).filter(|&i| self.joints.get(i).is_some_and(|j| j.key == "hand")) {
                self.set_curl(&mut pose, hand, preset.fingers);
            }
        }
        for (name, turn) in preset.turns {
            let (side, key) = match name.split_once(':') {
                Some(("L", key)) => (Some(1), key),
                Some(("R", key)) => (Some(-1), key),
                _ => (None, *name),
            };
            for (j, a) in self.joints.iter().zip(pose.angles.iter_mut()) {
                if j.key == key && side.is_none_or(|s| s == j.side) {
                    *a = turn.map(f32::to_radians);
                }
            }
        }
        Some(self.kept(&pose))
    }
}
