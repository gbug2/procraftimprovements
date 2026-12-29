//! The weapons in the Poser: held in a figure's hand, going where it goes, or loose beside it (or
//! with no figure at all), each moved, turned and sized by itself.

use std::sync::Arc;

use procraft_engine::figure::{
    Placed, PropMesh, Quat, UNTURNED, V3, Weapon, WeaponGroup, about, add, back, dot, length, normal, rotate, scaled,
    sub, turned_by,
};
use procraft_engine::geom::Vec2;
use serde::{Deserialize, Serialize};

use super::{FigureChoice, FigurePreset, FigureSlider, Posing, Subject, percent};

/// The most weapons at once: what the figure's joints leave of the shader's room.
pub(super) const MOST_WEAPONS: usize = 8;

pub(super) const SIZE: u32 = 40;
pub(super) const SPIN: u32 = 41;

/// The least and most a weapon is of its true size.
const SIZES: [f32; 2] = [0.25, 4.0];

/// Where a weapon is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum WeaponPlace {
    RightHand,
    LeftHand,
    /// In no hand: by itself, wherever it is put.
    Loose,
}

impl WeaponPlace {
    pub(super) fn side(self) -> i8 {
        match self {
            WeaponPlace::RightHand => -1,
            WeaponPlace::LeftHand => 1,
            WeaponPlace::Loose => 0,
        }
    }
}

/// A weapon with the figure.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Arm {
    pub weapon: Weapon,
    /// The side whose hand holds it; 0 loose.
    pub side: i8,
    pub size: f32,
    /// Held: turned about its grip (radians), and end for end.
    pub spin: f32,
    pub over: bool,
    /// Loose: where its grip is, and how it is turned.
    pub at: V3,
    pub turn: Quat,
}

/// One as kept in `figures.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct KeptArm {
    weapon: String,
    side: i8,
    size: f32,
    spin: f32,
    over: bool,
    at: V3,
    turn: Quat,
}

impl From<&Arm> for KeptArm {
    fn from(a: &Arm) -> KeptArm {
        let weapon = a.weapon.key().to_owned();
        KeptArm { weapon, side: a.side, size: a.size, spin: a.spin, over: a.over, at: a.at, turn: a.turn }
    }
}

impl KeptArm {
    /// It again, if this version has such a weapon and it lies anywhere.
    pub fn arm(&self) -> Option<Arm> {
        let sound = self.at.iter().chain(&self.turn).chain([&self.size, &self.spin]).all(|v| v.is_finite());
        sound.then_some(())?;
        Some(Arm {
            weapon: Weapon::of(&self.weapon)?,
            side: self.side.signum(),
            size: self.size.clamp(SIZES[0], SIZES[1]),
            spin: self.spin,
            over: self.over,
            at: self.at,
            turn: normal(self.turn),
        })
    }
}

/// The weapon chosen, for the panel.
#[derive(Clone, Copy, Debug, PartialEq, uniffi::Record)]
pub struct FigureWeapon {
    pub place: WeaponPlace,
}

fn weapon_label(w: Weapon) -> &'static str {
    match w {
        Weapon::Knife => crate::tr("Knife"),
        Weapon::Dagger => crate::tr("Dagger"),
        Weapon::Sword => crate::tr("Sword"),
        Weapon::Katana => crate::tr("Katana"),
        Weapon::Axe => crate::tr("Axe"),
        Weapon::BattleAxe => crate::tr("Battle axe"),
        Weapon::Hammer => crate::tr("Hammer"),
        Weapon::Mace => crate::tr("Mace"),
        Weapon::Bat => crate::tr("Bat"),
        Weapon::Spear => crate::tr("Spear"),
        Weapon::Staff => crate::tr("Staff"),
        Weapon::Bow => crate::tr("Bow"),
        Weapon::Shield => crate::tr("Shield"),
        Weapon::Pistol => crate::tr("Pistol"),
        Weapon::Revolver => crate::tr("Revolver"),
        Weapon::Shotgun => crate::tr("Shotgun"),
        Weapon::Rifle => crate::tr("Rifle"),
        Weapon::AssaultRifle => crate::tr("Assault rifle"),
        Weapon::HeavyPistol => crate::tr("Heavy pistol"),
        Weapon::CompactPistol => crate::tr("Compact pistol"),
        Weapon::SilencedPistol => crate::tr("Silenced pistol"),
        Weapon::OldPistol => crate::tr("Old pistol"),
        Weapon::SnubRevolver => crate::tr("Snub revolver"),
        Weapon::Flintlock => crate::tr("Flintlock"),
        Weapon::Smg => crate::tr("SMG"),
        Weapon::CompactSmg => crate::tr("Compact SMG"),
        Weapon::DrumSmg => crate::tr("Drum SMG"),
        Weapon::MachinePistol => crate::tr("Machine pistol"),
        Weapon::BullpupSmg => crate::tr("Bullpup SMG"),
        Weapon::Striker => crate::tr("Striker"),
        Weapon::DoubleBarrel => crate::tr("Double barrel"),
        Weapon::SawnOff => crate::tr("Sawn-off"),
        Weapon::AutoShotgun => crate::tr("Auto shotgun"),
        Weapon::ShortPump => crate::tr("Short pump"),
        Weapon::Carbine => crate::tr("Carbine"),
        Weapon::BullpupRifle => crate::tr("Bullpup rifle"),
        Weapon::HeavySniper => crate::tr("Heavy sniper"),
        Weapon::LeverRifle => crate::tr("Lever rifle"),
        Weapon::MachineGun => crate::tr("Machine gun"),
        Weapon::Musket => crate::tr("Musket"),
        Weapon::Machete => crate::tr("Machete"),
        Weapon::Cleaver => crate::tr("Cleaver"),
        Weapon::Greatsword => crate::tr("Greatsword"),
        Weapon::Scimitar => crate::tr("Scimitar"),
        Weapon::Rapier => crate::tr("Rapier"),
        Weapon::Tomahawk => crate::tr("Tomahawk"),
        Weapon::Pickaxe => crate::tr("Pickaxe"),
        Weapon::WarHammer => crate::tr("War hammer"),
        Weapon::Flail => crate::tr("Flail"),
        Weapon::MetalBat => crate::tr("Metal bat"),
        Weapon::NailBat => crate::tr("Nail bat"),
        Weapon::Club => crate::tr("Club"),
        Weapon::Baton => crate::tr("Baton"),
        Weapon::Crowbar => crate::tr("Crowbar"),
        Weapon::Nunchaku => crate::tr("Nunchaku"),
        Weapon::BrassKnuckles => crate::tr("Brass knuckles"),
        Weapon::Quarterstaff => crate::tr("Quarterstaff"),
        Weapon::CrystalStaff => crate::tr("Crystal staff"),
        Weapon::RingStaff => crate::tr("Ring staff"),
        Weapon::Trident => crate::tr("Trident"),
        Weapon::Halberd => crate::tr("Halberd"),
        Weapon::Glaive => crate::tr("Glaive"),
        Weapon::Scythe => crate::tr("Scythe"),
        Weapon::Crossbow => crate::tr("Crossbow"),
    }
}

/// Weapons of a kind, to pick one from.
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct FigureWeaponGroup {
    pub label: String,
    pub weapons: Vec<FigurePreset>,
}

/// Every weapon by name, in its group (they stay the same while the Poser is open).
#[uniffi::export]
pub fn figure_weapon_groups() -> Vec<FigureWeaponGroup> {
    let weapon = |w: &Weapon| FigurePreset { key: w.key().to_owned(), label: weapon_label(*w).to_owned() };
    let group = |g: &WeaponGroup| {
        let label = match g {
            WeaponGroup::Pistols => crate::tr("Pistols"),
            WeaponGroup::Smgs => crate::tr("SMGs"),
            WeaponGroup::Shotguns => crate::tr("Shotguns"),
            WeaponGroup::Rifles => crate::tr("Rifles"),
            WeaponGroup::Blades => crate::tr("Knives and swords"),
            WeaponGroup::Axes => crate::tr("Axes and hammers"),
            WeaponGroup::Clubs => crate::tr("Bats and clubs"),
            WeaponGroup::Staffs => crate::tr("Staffs and spears"),
            WeaponGroup::Bows => crate::tr("Bows and shields"),
        };
        FigureWeaponGroup { label: label.to_owned(), weapons: g.weapons().iter().map(weapon).collect() }
    };
    WeaponGroup::ALL.iter().map(group).collect()
}

/// The middle of a weapon's box, in its own space.
fn middle(w: Weapon) -> V3 {
    let (lo, hi) = w.mesh().bounds();
    scaled(add(lo, hi), 0.5)
}

/// What a finger or the pen touched of the weapons.
#[derive(Clone, Copy, Debug)]
pub(super) struct Touched {
    pub arm: usize,
    /// How far along the line of sight.
    pub at: f32,
    pub hit: bool,
}

impl Posing {
    /// The hands there are to hold a weapon.
    pub(super) fn places(&self) -> Vec<WeaponPlace> {
        let has = |side: i8| self.figure().is_some_and(|f| f.joint("hand", side).is_some());
        let all = [WeaponPlace::RightHand, WeaponPlace::LeftHand, WeaponPlace::Loose];
        let weapons = matches!(self.subject, Subject::Figure(_));
        all.into_iter().filter(|p| weapons && (p.side() == 0 || has(p.side()))).collect()
    }

    /// Where each weapon is, how it is turned and its size.
    pub(super) fn arms_placed(&self) -> Vec<(V3, Quat, f32)> {
        let figure = self.figure();
        let placed = figure.as_ref().map(|f| f.placed(&self.pose)).unwrap_or_default();
        let on = |a: &Arm| {
            let held = figure.as_ref().filter(|_| a.side != 0);
            let p = held.and_then(|f| f.gripped(&placed, a.side, a.weapon, a.spin, a.over));
            let p = p.unwrap_or(Placed { at: a.at, turn: a.turn });
            (p.at, p.turn, a.size)
        };
        self.arms.iter().map(on).collect()
    }

    /// Their meshes, each with the joint that moves it.
    pub(super) fn arm_meshes(&self) -> Vec<(Arc<PropMesh>, usize)> {
        let first = self.figure().map_or(0, |f| f.carrier_count());
        self.arms.iter().enumerate().map(|(i, a)| (a.weapon.mesh(), first + i)).collect()
    }

    /// The weapon the line from `eye` along `sight` meets first, or else the loose one it passes
    /// nearest to within `reach` times the distance (one held is among fingers: only it itself).
    pub(super) fn arm_touched(&self, eye: V3, sight: V3, reach: f32) -> Option<Touched> {
        let mut best: Option<(Touched, f32)> = None;
        for (i, (a, (at, turn, size))) in self.arms.iter().zip(self.arms_placed()).enumerate() {
            let own = |v: V3| rotate(back(turn), v);
            let met = a.weapon.mesh().met(scaled(own(sub(eye, at)), 1.0 / size), own(sight));
            if !met.hit && (a.side != 0 || met.miss > reach) {
                continue;
            }
            let t = Touched { arm: i, at: met.at * size, hit: met.hit };
            let nearer = best.is_none_or(|(b, miss)| match (t.hit, b.hit) {
                (true, true) => t.at < b.at,
                (false, false) => met.miss < miss,
                (hit, _) => hit,
            });
            if nearer {
                best = Some((t, met.miss));
            }
        }
        best.map(|(t, _)| t)
    }

    /// The chosen weapon, if it is loose.
    pub(super) fn loose(&mut self) -> Option<&mut Arm> {
        let i = self.chosen_arm?;
        self.arms.get_mut(i).filter(|a| a.side == 0)
    }

    pub(super) fn arm_chosen(&self) -> Option<&Arm> {
        self.arms.get(self.chosen_arm?)
    }

    /// Where the line of sight through canvas point `p` is as far off as `q`.
    fn beside(&self, p: Vec2, q: V3) -> V3 {
        let (eye, along) = self.sight(p);
        let ahead = rotate(self.seen.turn, [0.0, 0.0, -1.0]);
        add(eye, scaled(along, dot(sub(q, eye), ahead) / dot(along, ahead).max(1e-3)))
    }

    /// Turns the loose weapon chosen about its middle, `across` about the camera's upright and
    /// `over` about what goes across its view (radians).
    pub(super) fn turn_loose(&mut self, across: f32, over: f32) {
        let view = self.seen.turn;
        let Some(a) = self.loose() else { return };
        let m = scaled(middle(a.weapon), a.size);
        let mid = add(a.at, rotate(a.turn, m));
        let by = turned_by(about(rotate(view, [0.0, 1.0, 0.0]), across), about(rotate(view, [1.0, 0.0, 0.0]), over));
        a.turn = normal(turned_by(by, a.turn));
        a.at = sub(mid, rotate(a.turn, m));
    }

    /// Two fingers on the loose weapon chosen: their middle `was` and is `now` on the canvas; it
    /// is grown by `scale` and rolled by `radians` about it.
    pub(super) fn move_loose(&mut self, was: Vec2, now: Vec2, scale: f32, radians: f32) {
        let Some(a) = self.loose().copied() else { return };
        let mid = add(a.at, rotate(a.turn, scaled(middle(a.weapon), a.size)));
        let (from, to) = (self.beside(was, mid), self.beside(now, mid));
        let size = (a.size * scale).clamp(SIZES[0], SIZES[1]);
        // (clockwise on the screen)
        let roll = about(rotate(self.seen.turn, [0.0, 0.0, 1.0]), -radians);
        let at = add(to, scaled(rotate(roll, sub(a.at, from)), size / a.size));
        let turn = normal(turned_by(roll, a.turn));
        if let Some(a) = self.loose() {
            (a.at, a.turn, a.size) = (at, turn, size);
        }
    }

    /// Another weapon, `key`, at `place`, and chosen: in a hand in place of what that held, its
    /// fingers closed on it; loose, facing the viewer beside what there is. False with no room.
    pub(super) fn add_arm(&mut self, key: &str, place: WeaponPlace) -> bool {
        let Some(weapon) = Weapon::of(key) else { return false };
        let place = if self.places().contains(&place) { place } else { WeaponPlace::Loose };
        let mut arm = Arm { weapon, side: 0, size: 1.0, spin: 0.0, over: false, at: [0.0; 3], turn: UNTURNED };
        let swapped = self.arms.iter().position(|a| place.side() != 0 && a.side == place.side());
        if swapped.is_none() && self.arms.len() >= MOST_WEAPONS {
            return false;
        }
        if place == WeaponPlace::Loose {
            self.lay_loose(&mut arm);
        } else {
            self.close_hand(&mut arm, place.side());
        }
        let i = match swapped.and_then(|i| self.arms.get_mut(i).map(|a| (i, a))) {
            Some((i, a)) => {
                *a = arm;
                i
            }
            None => {
                self.arms.push(arm);
                self.arms.len() - 1
            }
        };
        self.choose_arm(Some(i));
        true
    }

    pub(super) fn choose_arm(&mut self, i: Option<usize>) {
        self.chosen_arm = i;
        self.chosen = None;
    }

    fn close_hand(&mut self, arm: &mut Arm, side: i8) {
        arm.side = side;
        if let Some(f) = self.figure() {
            self.pose = f.holding(&self.pose, side, arm.weapon);
        }
    }

    /// The hands that hold something closed on it again (another pose has been taken).
    pub(super) fn close_hands(&mut self) {
        let Some(f) = self.figure() else { return };
        for a in self.arms.iter().filter(|a| a.side != 0) {
            self.pose = f.holding(&self.pose, a.side, a.weapon);
        }
    }

    /// `arm` laid loose, flat to the viewer, where there is room for it.
    fn lay_loose(&self, arm: &mut Arm) {
        let (lo, hi) = arm.weapon.mesh().bounds();
        let long = length(sub(hi, lo)).max(1e-3);
        let body = matches!(self.subject, Subject::Figure(FigureChoice::Body));
        // by a body its true size; else to be seen by itself, the longer ones still longer
        arm.size =
            if body { 1.0 } else { (self.size * (0.42 + 0.38 * long.min(1.0)) / long).clamp(SIZES[0], SIZES[1]) };
        let flat = turned_by(self.seen.turn, about([1.0, 0.0, 0.0], -std::f32::consts::FRAC_PI_2));
        arm.turn = normal(if arm.weapon.faces_out() {
            turned_by(flat, about([0.0, 0.0, 1.0], std::f32::consts::PI))
        } else {
            flat
        });
        // beside a figure, on one side and the other; with none, the first in the middle
        const BESIDE: [[f32; 2]; 6] =
            [[0.36, 0.0], [-0.36, 0.0], [0.42, 0.24], [-0.42, 0.24], [0.42, -0.24], [-0.42, -0.24]];
        const ALONE: [[f32; 2]; 7] =
            [[0.0, 0.0], [0.30, 0.24], [-0.30, 0.24], [0.30, -0.24], [-0.30, -0.24], [0.0, 0.36], [0.0, -0.36]];
        let n = self.arms.iter().filter(|a| a.side == 0).count();
        let spots: &[[f32; 2]] = if self.figure().is_none() { &ALONE } else { &BESIDE };
        let [across, up] = spots.get(n % spots.len()).copied().unwrap_or_default().map(|v| v * self.size);
        let across = if body || self.figure().is_none() { across } else { across * 1.25 };
        let mid = add(self.middle, rotate(self.seen.turn, [across, up, 0.0]));
        arm.at = sub(mid, rotate(arm.turn, scaled(middle(arm.weapon), arm.size)));
    }

    /// The chosen weapon put at `place`: another hand's own goes to the hand this one was in, or
    /// loose.
    pub(super) fn place_arm(&mut self, place: WeaponPlace) {
        let Some(i) = self.chosen_arm.filter(|_| self.places().contains(&place)) else { return };
        let Some(mut arm) = self.arms.get(i).copied().filter(|a| a.side != place.side()) else { return };
        let was = arm.side;
        if place == WeaponPlace::Loose {
            // where it is in the hand
            if let Some((at, turn, _)) = self.arms_placed().get(i).copied() {
                (arm.side, arm.at, arm.turn) = (0, at, turn);
            }
        } else {
            if let Some(j) = self.arms.iter().position(|a| a.side == place.side())
                && let Some(mut other) = self.arms.get(j).copied()
            {
                if was == 0 {
                    self.lay_loose(&mut other);
                    other.side = 0;
                } else {
                    self.close_hand(&mut other, was);
                }
                if let Some(o) = self.arms.get_mut(j) {
                    *o = other;
                }
            }
            self.close_hand(&mut arm, place.side());
        }
        if let Some(a) = self.arms.get_mut(i) {
            *a = arm;
        }
    }

    pub(super) fn remove_arm(&mut self) {
        if let Some(i) = self.chosen_arm.take().filter(|i| *i < self.arms.len()) {
            self.arms.remove(i);
        }
    }

    /// Another like the chosen weapon, loose beside it.
    pub(super) fn copy_arm(&mut self) {
        let Some(mut arm) = self.arm_chosen().copied().filter(|_| self.arms.len() < MOST_WEAPONS) else { return };
        let i = self.chosen_arm.unwrap_or_default();
        if let Some((at, turn, _)) = self.arms_placed().get(i).copied() {
            let aside = rotate(self.seen.turn, [self.size * 0.12, -self.size * 0.06, 0.0]);
            (arm.side, arm.at, arm.turn) = (0, add(at, aside), turn);
            self.arms.push(arm);
            self.choose_arm(Some(self.arms.len() - 1));
        }
    }

    /// The chosen weapon end for end.
    pub(super) fn turn_arm_over(&mut self) {
        let view = self.seen.turn;
        let Some(a) = self.chosen_arm.and_then(|i| self.arms.get_mut(i)) else { return };
        if a.side != 0 {
            a.over = !a.over;
            return;
        }
        // (loose: left for right, as it is seen)
        let m = scaled(middle(a.weapon), a.size);
        let mid = add(a.at, rotate(a.turn, m));
        a.turn = normal(turned_by(about(rotate(view, [0.0, 1.0, 0.0]), std::f32::consts::PI), a.turn));
        a.at = sub(mid, rotate(a.turn, m));
    }

    pub(super) fn arm_name(&self) -> Option<String> {
        self.arm_chosen().map(|a| weapon_label(a.weapon).to_owned())
    }

    pub(super) fn arm_shown(&self) -> Option<FigureWeapon> {
        let place = match self.arm_chosen()?.side {
            1 => WeaponPlace::LeftHand,
            -1 => WeaponPlace::RightHand,
            _ => WeaponPlace::Loose,
        };
        Some(FigureWeapon { place })
    }

    pub(super) fn arm_sliders(&self) -> Vec<FigureSlider> {
        let Some(a) = self.arm_chosen() else { return Vec::new() };
        // (half as large as far to the left as twice is to the right)
        let value = (a.size / SIZES[0]).ln() / (SIZES[1] / SIZES[0]).ln();
        let mut out =
            vec![FigureSlider { id: SIZE, label: crate::tr("Size").to_owned(), value, shown: percent(a.size) }];
        if a.side != 0 {
            let turn = a.spin / std::f32::consts::TAU;
            let shown = format!("{}°", a.spin.to_degrees().round() as i32);
            out.push(FigureSlider {
                id: SPIN,
                label: crate::tr("Turn in the hand").to_owned(),
                value: turn + 0.5,
                shown,
            });
        }
        out
    }

    pub(super) fn slide_arm(&mut self, id: u32, v: f32) {
        let Some(a) = self.chosen_arm.and_then(|i| self.arms.get_mut(i)) else { return };
        if id == SPIN {
            a.spin = (v - 0.5) * std::f32::consts::TAU;
            return;
        }
        // a loose one grows about its middle, one held about its grip
        let m = middle(a.weapon);
        let mid = add(a.at, rotate(a.turn, scaled(m, a.size)));
        a.size = SIZES[0] * (SIZES[1] / SIZES[0]).powf(v);
        if a.side == 0 {
            a.at = sub(mid, rotate(a.turn, scaled(m, a.size)));
        }
    }
}
