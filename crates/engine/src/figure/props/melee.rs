//! What is swung, stabbed or thrown a fist in: more of it beside the first few in `props.rs`.

use super::Stuff::{Brass, Cord, Crystal, Dark, Leather, Steel, Wood};
use super::{Making, Stuff, Weapon, add, axe_head, on, unit};

/// Puts `w` together; false for what isn't here.
#[allow(clippy::too_many_lines)]
pub(super) fn made(w: Weapon, m: &mut Making) -> bool {
    match w {
        Weapon::Machete => {
            m.beam(Dark, on(-0.004, -0.066), on(0.0, 0.060), [0.0170, 0.0145], 0.0110);
            m.blade(
                &[
                    (0.058, [-0.013, 0.016], 0.0020),
                    (0.300, [-0.014, 0.030], 0.0020),
                    (0.440, [-0.010, 0.042], 0.0018),
                    (0.500, [0.002, 0.034], 0.0014),
                    (0.520, [0.012, 0.018], 0.0006),
                ],
                false,
            );
            m.line(on(0.0, -0.06), on(0.0, 0.06));
        }
        Weapon::Cleaver => {
            m.beam(Wood, on(0.0, -0.066), on(0.0, 0.058), [0.0150, 0.0130], 0.0105);
            m.blade(
                &[
                    (0.056, [-0.012, 0.012], 0.0026),
                    (0.074, [-0.016, 0.014], 0.0026),
                    (0.078, [-0.016, 0.076], 0.0026),
                    (0.250, [-0.016, 0.084], 0.0022),
                    (0.256, [-0.010, 0.078], 0.0010),
                ],
                false,
            );
            m.wheel(Dark, on(0.0, 0.232), 0.0060, 0.0030);
            m.line(on(0.0, -0.06), on(0.0, 0.06));
            m.line(on(0.05, 0.09), on(0.05, 0.24));
        }
        Weapon::Greatsword => {
            m.rod(Leather, on(0.0, -0.240), on(0.0, 0.070), 0.0145);
            m.ball(Steel, on(0.0, -0.258), 0.029);
            for s in [1.0f32, -1.0] {
                let arm = [(0.0, 0.080, 0.0140), (0.110, 0.084, 0.0115), (0.165, 0.108, 0.0130)];
                m.round(Steel, &arm.map(|(x, z, r)| (on(x * s, z), r)), 10);
            }
            m.blade(
                &[
                    (0.090, [-0.030, 0.030], 0.0070),
                    (0.180, [-0.030, 0.030], 0.0070),
                    (0.200, [-0.043, 0.043], 0.0070),
                    (1.050, [-0.034, 0.034], 0.0055),
                    (1.200, [-0.0005, 0.0005], 0.0006),
                ],
                true,
            );
            m.line(on(0.0, -0.25), on(0.0, 0.08));
        }
        Weapon::Scimitar => {
            m.round(Leather, &[(on(0.016, -0.070), 0.0135), (on(0.0, -0.030), 0.0130), (on(0.0, 0.056), 0.0130)], 14);
            m.ball(Brass, on(0.022, -0.078), 0.0190);
            m.beam(Brass, on(-0.062, 0.062), on(0.062, 0.062), [0.0075, 0.0075], 0.0100);
            let row = |k: u8| {
                let t = f32::from(k) / 10.0;
                let mid = 0.075 * (t * 2.6).sin() - 0.200 * t * t;
                // broadest far out, then to its point
                let wide = 0.019 + 0.020 * (t * std::f32::consts::PI).sin() * t;
                (0.068 + 0.68 * t, [mid - wide, mid + wide * if k == 10 { -0.9 } else { 1.0 }], 0.0034)
            };
            m.blade(&(0..=10).map(row).collect::<Vec<_>>(), false);
            m.line(on(0.02, -0.07), on(0.0, 0.06));
            m.line(on(0.0, 0.07), on(0.06, 0.4));
        }
        Weapon::Rapier => {
            m.rod(Leather, on(0.0, -0.058), on(0.0, 0.050), 0.0115);
            m.ball(Steel, on(0.0, -0.072), 0.0180);
            // a cup over the hand, and a bow back to the pommel
            let cup = [(0.046, 0.0520), (0.058, 0.0460), (0.072, 0.0270), (0.080, 0.0060)];
            m.round(Steel, &cup.map(|(z, r)| (on(0.0, z), r)), 24);
            let bow = [(0.044, 0.050), (0.058, 0.020), (0.054, -0.030), (0.030, -0.062), (0.0, -0.072)];
            m.round(Steel, &bow.map(|(x, z)| (on(x, z), 0.0040)), 8);
            m.rod(Steel, on(-0.095, 0.066), on(0.095, 0.066), 0.0048);
            m.blade(
                &[
                    (0.076, [-0.0100, 0.0100], 0.0050),
                    (1.020, [-0.0048, 0.0048], 0.0032),
                    (1.060, [-0.0004, 0.0004], 0.0005),
                ],
                true,
            );
            m.line(on(0.0, -0.07), on(0.0, 0.08));
        }
        Weapon::Tomahawk => {
            m.round(Wood, &[(on(-0.004, -0.150), 0.0140), (on(0.0, 0.0), 0.0125), (on(0.0, 0.270), 0.0140)], 14);
            axe_head(m, 0.235, 1.0, 0.75);
            m.slab(Steel, &[(-0.018, [0.218, 0.252], 0.0160), (0.020, [0.216, 0.254], 0.0160)]);
            m.round(Steel, &[(on(-0.012, 0.236), 0.0120), (on(-0.095, 0.226), 0.0008)], 8);
            m.rod(Leather, on(-0.004, -0.130), on(-0.002, -0.060), 0.0158);
            m.rod(Cord, on(0.0, 0.190), on(0.0, 0.210), 0.0165);
            m.line(on(0.0, -0.15), on(0.0, 0.27));
        }
        Weapon::Pickaxe => {
            m.round(Wood, &[(on(0.0, -0.180), 0.0185), (on(0.0, -0.060), 0.0150), (on(0.0, 0.560), 0.0185)], 14);
            m.slab(Dark, &[(-0.034, [0.490, 0.545], 0.0260), (0.034, [0.490, 0.545], 0.0260)]);
            let arm = [(0.030, 0.518, 0.0175), (0.140, 0.500, 0.0160), (0.240, 0.455, 0.0110), (0.300, 0.405, 0.0010)];
            for s in [1.0f32, -1.0] {
                m.round(Steel, &arm.map(|(x, z, r)| (on(x * s, z), r)), 10);
                m.line(on(0.03 * s, 0.518), on(0.28 * s, 0.42));
            }
            m.line(on(0.0, -0.18), on(0.0, 0.55));
        }
        Weapon::WarHammer => {
            m.rod(Wood, on(0.0, -0.260), on(0.0, 0.520), 0.0150);
            m.ball(Steel, on(0.0, -0.262), 0.020);
            m.rod(Leather, on(0.0, -0.080), on(0.0, 0.080), 0.0170);
            m.rod(Steel, on(0.0, 0.330), on(0.0, 0.530), 0.0185);
            m.slab(
                Steel,
                &[
                    (0.010, [0.460, 0.505], 0.0200),
                    (0.055, [0.462, 0.503], 0.0180),
                    (0.060, [0.446, 0.519], 0.0330),
                    (0.098, [0.446, 0.519], 0.0330),
                ],
            );
            // a beak behind, a spike on top
            m.round(
                Steel,
                &[(on(-0.010, 0.484), 0.0200), (on(-0.080, 0.476), 0.0130), (on(-0.150, 0.444), 0.0008)],
                10,
            );
            m.round(Steel, &[(on(0.0, 0.528), 0.0125), (on(0.0, 0.640), 0.0008)], 10);
            m.line(on(0.0, -0.26), on(0.0, 0.63));
            m.line(on(-0.14, 0.46), on(0.09, 0.48));
        }
        Weapon::Flail => {
            m.rod(Wood, on(0.0, -0.120), on(0.0, 0.330), 0.0150);
            m.rod(Leather, on(0.0, -0.090), on(0.0, 0.070), 0.0168);
            m.rod(Steel, on(0.0, 0.300), on(0.0, 0.345), 0.0180);
            m.chain(&[on(0.0, 0.350), on(0.030, 0.385), on(0.075, 0.385), on(0.108, 0.340), on(0.118, 0.250)]);
            m.spiked(on(0.120, 0.198), 0.050);
            m.line(on(0.0, -0.12), on(0.0, 0.34));
            m.line(on(0.05, 0.385), on(0.12, 0.2));
        }
        Weapon::Bat => bat(m, Wood),
        Weapon::MetalBat => bat(m, Steel),
        Weapon::NailBat => {
            bat(m, Wood);
            for k in 0..12u8 {
                let k = f32::from(k);
                let ((s, c), z) = ((k * 2.2).sin_cos(), 0.400 + k * 0.026);
                let at = |r: f32| [c * r, s * r, z + r * 0.12];
                m.round(Steel, &[(at(0.020), 0.0032), (at(0.070), 0.0026)], 6);
                m.round(Steel, &[(at(0.069), 0.0065), (at(0.073), 0.0065)], 8);
            }
        }
        Weapon::Club => {
            let line = [
                (0.0, -0.105, 0.0170),
                (0.0, -0.090, 0.0190),
                (0.0, 0.040, 0.0145),
                (0.004, 0.200, 0.0250),
                (-0.004, 0.340, 0.0420),
                (0.002, 0.450, 0.0560),
                (0.0, 0.530, 0.0520),
                (0.0, 0.565, 0.0260),
            ];
            m.round(Wood, &line.map(|(x, z, r)| (on(x, z), r)), 12);
            // knots
            for at in [[0.046, 0.018, 0.420], [-0.040, 0.030, 0.480], [0.010, -0.050, 0.445], [-0.034, -0.016, 0.350]] {
                m.ball(Wood, at, 0.0170);
            }
            m.line(on(0.0, -0.1), on(0.0, 0.56));
        }
        Weapon::Baton => {
            // held by the handle at its side, it lies along the arm
            let handle = [(-0.066, 0.0145), (-0.058, 0.0190), (-0.050, 0.0140), (0.075, 0.0140)];
            m.round(Dark, &handle.map(|(z, r)| (on(0.0, z), r)), 14);
            let stick = [(-0.440, 0.0120), (-0.430, 0.0165), (0.150, 0.0165), (0.160, 0.0120)];
            m.round(Dark, &stick.map(|(x, r)| (on(x, 0.078), r)), 16);
            m.line(on(-0.43, 0.078), on(0.15, 0.078));
            m.line(on(0.0, -0.06), on(0.0, 0.07));
        }
        Weapon::Crowbar => {
            let bar = [
                (0.030, -0.190),
                (0.010, -0.165),
                (0.0, -0.130),
                (0.0, 0.390),
                (0.010, 0.430),
                (0.036, 0.455),
                (0.068, 0.448),
                (0.086, 0.418),
            ];
            m.round(Dark, &bar.map(|(x, z)| (on(x, z), 0.0110)), 8);
            // both ends beaten flat
            m.beam(Dark, on(0.083, 0.424), on(0.096, 0.376), [0.0100, 0.0020], 0.0150);
            m.beam(Dark, on(0.026, -0.184), on(0.052, -0.216), [0.0100, 0.0020], 0.0150);
            m.line(on(0.0, -0.17), on(0.0, 0.42));
        }
        Weapon::Nunchaku => {
            m.round(Wood, &[(on(0.0, -0.120), 0.0165), (on(0.0, 0.165), 0.0130)], 14);
            m.chain(&[on(0.0, 0.172), on(0.022, 0.212), on(0.070, 0.216), on(0.098, 0.182)]);
            m.round(Wood, &[(on(0.101, 0.176), 0.0130), (on(0.175, -0.099), 0.0165)], 14);
            m.rod(Steel, on(0.0, 0.150), on(0.0, 0.170), 0.0155);
            m.rod(Steel, on(0.103, 0.169), on(0.108, 0.150), 0.0155);
            m.line(on(0.0, -0.12), on(0.0, 0.16));
            m.line(on(0.1, 0.17), on(0.175, -0.1));
        }
        Weapon::BrassKnuckles => {
            // a ring round each finger's first bone as the fist closes, joined to a bar in the palm
            let along = unit([0.50, -0.87, 0.0]);
            let ring = |z: f32| [0.0260, 0.0140, z];
            for z in [-0.0285, -0.0095, 0.0095, 0.0285] {
                m.hoop(Brass, ring(z), along, 0.0128, 0.0042);
                // the knuckle ahead of it
                m.ball(Brass, add(ring(z), [0.0125, 0.0072, 0.0]), 0.0068);
            }
            m.rod(Brass, on(0.0, -0.040), on(0.0, 0.040), 0.0070);
            for s in [1.0f32, -1.0] {
                m.round(Brass, &[(on(0.0, 0.039 * s), 0.0068), (ring(0.0415 * s), 0.0050)], 10);
                m.ball(Brass, on(0.0, 0.040 * s), 0.0070);
            }
            m.line(ring(-0.04), ring(0.04));
        }
        Weapon::Quarterstaff => {
            m.rod(Wood, on(0.0, -0.850), on(0.0, 0.850), 0.0150);
            for s in [1.0f32, -1.0] {
                m.rod(Steel, on(0.0, 0.760 * s), on(0.0, 0.856 * s), 0.0175);
            }
            m.rod(Leather, on(0.0, -0.090), on(0.0, 0.090), 0.0168);
            m.line(on(0.0, -0.85), on(0.0, 0.85));
        }
        Weapon::CrystalStaff => {
            m.round(Wood, &[(on(0.0, -0.850), 0.0130), (on(0.0, 0.0), 0.0150), (on(0.0, 0.660), 0.0185)], 12);
            m.rod(Leather, on(0.0, -0.080), on(0.0, 0.080), 0.0168);
            m.rod(Brass, on(0.0, 0.630), on(0.0, 0.665), 0.0225);
            // prongs about a crystal
            for k in 0..4u8 {
                let (s, c) = (f32::from(k) * std::f32::consts::FRAC_PI_2).sin_cos();
                let prong =
                    [(0.010, 0.655, 0.0100), (0.052, 0.710, 0.0085), (0.056, 0.780, 0.0065), (0.032, 0.835, 0.0015)];
                m.round(Wood, &prong.map(|(out, z, r)| ([c * out, s * out, z], r)), 8);
            }
            let stone = [(0.680, 0.0010), (0.745, 0.0340), (0.790, 0.0320), (0.900, 0.0010)];
            m.round(Crystal, &stone.map(|(z, r)| (on(0.0, z), r)), 6);
            m.line(on(0.0, -0.85), on(0.0, 0.88));
        }
        Weapon::RingStaff => {
            // a pilgrim monk's, with rings that jingle
            m.rod(Wood, on(0.0, -0.850), on(0.0, 0.720), 0.0150);
            m.rod(Leather, on(0.0, -0.080), on(0.0, 0.080), 0.0168);
            m.round(Brass, &[(on(0.0, -0.850), 0.0170), (on(0.0, -0.900), 0.0060)], 12);
            m.rod(Brass, on(0.0, 0.680), on(0.0, 0.752), 0.0190);
            m.hoop(Brass, on(0.0, 0.830), [0.0, 1.0, 0.0], 0.0800, 0.0080);
            m.round(Brass, &[(on(0.0, 0.745), 0.0110), (on(0.0, 0.860), 0.0090), (on(0.0, 0.905), 0.0090)], 10);
            m.round(Brass, &[(on(0.0, 0.905), 0.0130), (on(0.0, 0.965), 0.0008)], 10);
            for s in [1.0f32, -1.0] {
                for (x, z) in [(0.094, 0.785), (0.074, 0.745)] {
                    m.hoop(Brass, on(x * s, z), [0.0, 1.0, 0.0], 0.0230, 0.0030);
                }
            }
            m.line(on(0.0, -0.88), on(0.0, 0.9));
        }
        Weapon::Trident => {
            m.rod(Wood, on(0.0, -0.850), on(0.0, 0.720), 0.0145);
            m.rod(Steel, on(0.0, 0.690), on(0.0, 0.770), 0.0180);
            m.rod(Steel, on(0.0, 0.760), on(0.0, 0.980), 0.0085);
            for s in [1.0f32, -1.0] {
                let side = [(0.0, 0.762), (0.055, 0.776), (0.082, 0.812), (0.084, 0.940)];
                m.round(Steel, &side.map(|(x, z)| (on(x * s, z), 0.0085)), 10);
            }
            for (x, z) in [(0.0, 0.970), (0.084, 0.930), (-0.084, 0.930)] {
                let barb = [(-0.022, 0.004, 0.0010), (0.0, 0.095, 0.0080), (0.022, 0.004, 0.0010)];
                m.slab(Steel, &barb.map(|(dx, up, deep)| (x + dx, [z, z + up], deep)));
            }
            m.round(Steel, &[(on(0.0, -0.850), 0.0160), (on(0.0, -0.900), 0.0010)], 10);
            m.line(on(0.0, -0.88), on(0.0, 1.05));
            m.line(on(-0.08, 0.9), on(0.08, 0.9));
        }
        Weapon::Halberd => {
            m.rod(Wood, on(0.0, -0.900), on(0.0, 0.860), 0.0150);
            m.rod(Steel, on(0.0, 0.700), on(0.0, 0.880), 0.0195);
            axe_head(m, 0.800, 1.0, 1.7);
            m.slab(
                Steel,
                &[(-0.140, [0.752, 0.756], 0.0008), (-0.060, [0.778, 0.806], 0.0060), (-0.005, [0.776, 0.830], 0.0100)],
            );
            m.blade(
                &[
                    (0.870, [-0.014, 0.014], 0.0080),
                    (0.920, [-0.020, 0.020], 0.0065),
                    (1.180, [-0.0005, 0.0005], 0.0006),
                ],
                true,
            );
            m.round(Steel, &[(on(0.0, -0.900), 0.0165), (on(0.0, -0.950), 0.0010)], 10);
            m.line(on(0.0, -0.93), on(0.0, 0.9));
            m.line(on(-0.12, 0.76), on(0.17, 0.8));
        }
        Weapon::Glaive => {
            m.rod(Wood, on(0.0, -0.900), on(0.0, 0.640), 0.0150);
            m.rod(Cord, on(0.0, 0.560), on(0.0, 0.632), 0.0170);
            m.rod(Steel, on(0.0, 0.632), on(0.0, 0.642), 0.0340);
            let row = |k: u8| {
                let t = f32::from(k) / 8.0;
                let mid = 0.012 * (t * 3.0).sin() - 0.080 * t * t * t;
                let wide = 0.017 + 0.010 * t;
                (0.640 + 0.46 * t, [mid - wide, mid + wide * if k == 8 { -0.8 } else { 1.0 }], 0.0045)
            };
            m.blade(&(0..=8).map(row).collect::<Vec<_>>(), false);
            m.round(Steel, &[(on(0.0, -0.900), 0.0165), (on(0.0, -0.945), 0.0010)], 10);
            m.line(on(0.0, -0.93), on(0.0, 0.64));
        }
        Weapon::Scythe => {
            let pole = [(-0.030, -0.800), (0.0, -0.200), (0.0, 0.200), (-0.020, 0.840)];
            m.round(Wood, &pole.map(|(x, z)| (on(x, z), 0.0150)), 12);
            m.rod(Leather, on(0.0, -0.080), on(0.0, 0.080), 0.0168);
            m.rod(Steel, on(-0.019, 0.750), on(-0.021, 0.850), 0.0205);
            // its long blade ahead, bending down to a point
            let row = |k: u8| {
                let t = f32::from(k) / 12.0;
                let back = 0.836 + 0.050 * (t * 2.4).sin() - 0.330 * t * t;
                let wide = 0.078 * (1.0 - t.powi(3)) + 0.002;
                (-0.020 + 0.62 * t, [back - wide, back], 0.0050 * (1.0 - 0.8 * t))
            };
            m.slab(Steel, &(0..=12).map(row).collect::<Vec<_>>());
            m.line(on(-0.03, -0.8), on(-0.02, 0.82));
            m.line(on(0.0, 0.82), on(0.55, 0.6));
        }
        _ => return false,
    }
    true
}

/// A bat of `stuff`.
fn bat(m: &mut Making, stuff: Stuff) {
    let line = [
        (-0.108, 0.0120),
        (-0.106, 0.0235),
        (-0.094, 0.0235),
        (-0.082, 0.0130),
        (0.100, 0.0130),
        (0.300, 0.0210),
        (0.460, 0.0315),
        (0.680, 0.0330),
        (0.715, 0.0290),
        (0.726, 0.0160),
    ];
    m.round(stuff, &line.map(|(z, r)| (on(0.0, z), r)), 20);
    m.rod(Leather, on(0.0, -0.082), on(0.0, 0.110), 0.0142);
    m.line(on(0.0, -0.1), on(0.0, 0.72));
}
