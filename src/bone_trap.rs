//! `ProctolSpike`: a bone in the flesh of the aliens that shoots out at whoever
//! comes before it.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::coop::{PlayerSlot, slot_of};
use crate::decor::{center, layer};
use crate::doodads::{DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, batter_mook, feet_of};
use crate::flame_worm::{enemy_step, strike_hero};
use crate::pathing::Cell;
use crate::player::bros::damage_single_cell;
use crate::player::{
    EnemyExplosion, Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF,
};
use crate::spikes::{Impaled, kill_impaled};
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{Breakable, VfxEvent, emit_vfx};

/// `DoodadType.TrapAlien`.
pub const BONE_TRAP: u16 = 58;

/// `protrusionHeight`.
const LENGTH: f32 = 28.0;
/// `Shake` of the bone that warns: its speed and how far it goes to each side.
const SHAKE: (f32, f32) = (70.0, 0.2);
/// How long the states last.
const WARNS: f32 = 0.25;
const SHOOTS: f32 = 0.075;
const STANDS: f32 = 2.0;
const RETREATS: f32 = 1.0;
const SETTLES: f32 = 0.1;
/// From the middle of the hidden bone it looks along this line.
const SIGHT: [f32; 2] = [12.0, 60.0];
/// It pierces along this line and those 3 px beside it.
const POINT: [f32; 2] = [-18.0, 15.0];
const ASIDE: f32 = 3.0;
/// Whoever falls slower is safe.
const DEADLY_FALL: f32 = 70.0;
/// `damageDelay` after the first blow.
const GUARD: f32 = 0.33;
/// The other parts fall so long after the first one (`CollapseDelayed`).
const FALLS_AFTER: f32 = 0.1;
const BODY_DAMAGE: i32 = 30;
/// More than the health of any hero or block.
const DEADLY: i32 = 100;

/// A piece of the sheet, its middle, and its depth.
const FRONT: (Rect, Vec2, f32) = (rect(16.0, 16.0), Vec2::new(4.0, -24.0), 3.6);
const BACK: (Rect, Vec2, f32) = (rect(0.0, 16.0), Vec2::new(4.0, -24.0), 6.0);
const BONE: (Rect, Vec2, f32) = (rect(34.0, 10.0), Vec2::new(4.3, -24.0), 3.9);
/// The surface of the ground, seen from the middle of the hidden bone.
const SURFACE: f32 = 16.0;

const fn rect(left: f32, width: f32) -> Rect {
    Rect {
        min: Vec2::new(left, 0.0),
        max: Vec2::new(left + width, 32.0),
    }
}

/// The hole from which the bone comes.
#[derive(Component)]
pub struct BoneTrap {
    /// The two blocks with the hole.
    blocks: [Cell; 2],
    back: Entity,
    bone: Entity,
    falls: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Armed,
    Warns,
    Shoots,
    Stands,
    Retreats,
    Settles,
}

/// The look of the bone and of its pieces (`SetBloodied`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stain {
    Clean,
    Red,
    Green,
}

#[derive(Component)]
pub struct Bone {
    /// The middle of the hidden bone, and where it points.
    home: Vec2,
    up: Vec2,
    state: State,
    time: f32,
    hp: i32,
    guard: f32,
    is_hurt: bool,
    /// Somebody hangs on it.
    holds: bool,
    stain: Stain,
}

/// Puts a trap into the ground beside a cell.
pub fn set_bone_trap(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    cell: Cell,
    is_sideways: bool,
) {
    let below = |up: Vec2, far: i32| {
        let way = up.as_ivec2() * far;
        (cell.0 - way.x, cell.1 - way.y)
    };
    // `rotate90` and `flipToClosestSurface`.
    let up = if is_sideways { Vec2::X } else { Vec2::Y };
    let (col, row) = below(up, 1);
    let up = if grid.is_solid(col, row) { up } else { -up };
    let turn = Rot2::radians(up.to_angle() - std::f32::consts::FRAC_PI_2);
    let pos = center(cell);
    let part = |(rect, middle, depth): (Rect, Vec2, f32)| {
        let sprite = Sprite {
            image: sprites.bone_trap.clone(),
            rect: Some(rect),
            ..default()
        };
        let z = layer(depth) + pos.x * 1e-5 + pos.y * 1e-6;
        let place = Transform::from_translation((pos + turn * middle).extend(z));
        (
            sprite,
            place.with_rotation(Quat::from_rotation_z(turn.as_radians())),
        )
    };
    let back = commands.spawn(part(BACK)).id();
    let bone = Bone {
        home: pos + turn * BONE.1,
        up,
        state: State::Armed,
        time: 0.0,
        hp: if is_sideways { 8 } else { 3 },
        guard: 0.0,
        is_hurt: false,
        holds: false,
        stain: Stain::Clean,
    };
    let bone = commands.spawn((bone, part(BONE))).id();
    let blocks = [below(up, 1), below(up, 2)];
    let trap = BoneTrap {
        blocks,
        back,
        bone,
        falls: None,
    };
    commands.spawn((trap, part(FRONT)));
}

impl Stain {
    fn of(kind: MookKind) -> Self {
        if kind.has_green_blood() {
            Self::Green
        } else {
            Self::Red
        }
    }
}

/// The box of a unit (`AddBoxCollider`). `None` is the hero.
fn body(kind: Option<MookKind>, facing: f32, feet: Vec2) -> Rect {
    let (size, ahead) = match kind {
        Some(MookKind::AlienXenomorph) => (Vec2::new(24.0, 15.0), 4.0),
        Some(MookKind::AlienFaceHugger) => (Vec2::new(15.0, 12.0), 2.0),
        Some(MookKind::AlienMelter) => (Vec2::new(15.0, 15.0), 2.0),
        Some(MookKind::Dog | MookKind::HellDog | MookKind::MegaDog) => (Vec2::new(13.0, 16.0), 0.0),
        _ => (Vec2::new(10.0, 19.0), 0.0),
    };
    Rect::from_center_size(feet + Vec2::new(ahead * facing, size.y * 0.5), size)
}

impl Bone {
    fn is_sideways(&self) -> bool {
        self.up.x != 0.0
    }

    /// How far it is out.
    fn length(&self) -> f32 {
        match self.state {
            State::Shoots => LENGTH * (self.time / SHOOTS).powi(3),
            State::Stands => LENGTH,
            State::Retreats => LENGTH * (1.0 - self.time / RETREATS),
            _ => 0.0,
        }
    }

    fn middle(&self) -> Vec2 {
        self.home + self.up * self.length()
    }

    /// Only the picture trembles.
    fn tremble(&self) -> Vec2 {
        let (speed, far) = SHAKE;
        match self.state {
            State::Warns => self.up.perp() * far * (speed * self.time).sin(),
            _ => Vec2::ZERO,
        }
    }

    fn line(&self, middle: Vec2, [from, to]: [f32; 2], aside: f32) -> Rect {
        let side = self.up.perp() * aside;
        Rect::from_corners(middle + self.up * from - side, middle + self.up * to + side)
    }

    fn sees(&self, body: Rect) -> bool {
        self.state == State::Armed && meet(self.line(self.home, SIGHT, 0.0), body)
    }

    /// `EvaluateImpalent`.
    fn touches(&self, body: Rect) -> bool {
        meet(self.line(self.middle(), POINT, ASIDE), body)
    }

    /// Where the feet of whoever hangs on it are after it has moved by `shift`. `None`:
    /// he is off it.
    fn carry(&self, kind: Option<MookKind>, feet: Vec2, shift: Vec2) -> Option<Vec2> {
        let mut feet = feet + shift;
        if self.up == Vec2::Y {
            feet.y = feet.y.max(self.home.y + SURFACE);
        }
        self.touches(body(kind, 1.0, feet)).then_some(feet)
    }

    /// Its collider, while it has one: `EvaluateImpalent` turns it off for a victim.
    fn wall(&self) -> Option<Rect> {
        let is_up = matches!(self.state, State::Stands | State::Retreats) && !self.holds;
        let width = if self.is_sideways() { 6.0 } else { 3.0 };
        let size = (self.up * 26.0 + self.up.perp() * width).abs();
        is_up.then(|| Rect::from_center_size(self.middle(), size))
    }

    /// `ProctolSpike.Update`. True when it is out.
    fn step(&mut self, dt: f32, sees: bool, fb: &mut PlayerFeedback) -> bool {
        self.guard -= dt;
        self.time += dt;
        let (lasts, next, sound) = match self.state {
            State::Armed if sees => (0.0, State::Warns, None),
            State::Armed => return false,
            State::Warns => (WARNS, State::Shoots, Some(Sfx::BoneShoots)),
            State::Shoots => (SHOOTS, State::Stands, None),
            State::Stands => (STANDS, State::Retreats, Some(Sfx::BoneRetreats)),
            State::Retreats => (RETREATS, State::Settles, Some(Sfx::BoneArmed)),
            State::Settles => (SETTLES, State::Armed, None),
        };
        if self.time < lasts {
            return false;
        }
        (self.state, self.time) = (next, 0.0);
        if let Some(sound) = sound {
            emit_sfx(&mut fb.sfx, sound);
        }
        next == State::Stands
    }

    /// `TryImpaleUnits`: a unit that moves against it, or anyone when it comes out.
    fn pierces(&self, is_out: bool, body: Rect, vel: Vec2) -> bool {
        let is_moving = matches!(self.state, State::Shoots | State::Stands | State::Retreats);
        let falls = if vel.y < 0.0 && vel.y > -DEADLY_FALL {
            0.0
        } else {
            vel.y
        };
        let way = Vec2::new(vel.x, falls).normalize_or_zero();
        let comes = !self.is_sideways() && way.dot(self.up) < -0.1;
        is_moving && (is_out || comes) && self.touches(body)
    }

    /// `DropGibs`.
    fn shatter(&self, commands: &mut Commands, fb: &mut PlayerFeedback, entity: Entity) {
        commands.entity(entity).try_despawn();
        emit_sfx(&mut fb.sfx, Sfx::BoneBreaks);
        let gibs = VfxEvent::DoodadGibs {
            doodad: Breakable::Bone(self.stain),
            pos: self.middle(),
            force: Vec2::new(50.0, 100.0),
            vel: Vec2::new(0.0, 50.0),
        };
        emit_vfx(&mut fb.vfx, gibs);
    }
}

/// Whether two boxes have more than an edge in common. A line is a box as well.
fn meet(a: Rect, b: Rect) -> bool {
    a.min.cmplt(b.max).all() && b.min.cmplt(a.max).all()
}

type NoUnit = (Without<Player>, Without<Mook>, Without<MookCorpse>);

/// `ProctolSpike.Update` with `Impaler.ImpaleUnitRPC`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_bones(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    mut bones: Query<(Entity, &mut Bone, &mut Transform, &mut Sprite), NoUnit>,
    mut heroes: Query<
        (
            Entity,
            Option<&PlayerSlot>,
            &mut Player,
            &mut PlayerLife,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&Impaled>,
        ),
        (Without<Mook>, Without<MookCorpse>),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &mut Transform), Without<MookCorpse>>,
    mut corpses: Query<
        (Entity, &mut MookCorpse, &mut Transform, Option<&Impaled>),
        Without<Player>,
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut bone, mut tf, mut sprite) in &mut bones {
        let sees_hero = heroes.iter().any(|(_, _, _, life, tf, intro, _)| {
            let is_there = !life.dead && !intro.is_some_and(|intro| intro.pending);
            is_there && bone.sees(body(None, 1.0, feet_of(tf, SPRITE_OFFSET_Y)))
        });
        let sees_mook = mooks.iter().any(|(_, mook, ex, tf)| {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            bone.sees(body(Some(ex.kind), mook.facing, feet))
        });
        let before = bone.middle();
        let is_out = bone.step(dt, sees_hero || sees_mook, &mut fb);
        let middle = bone.middle();
        let shift = middle - before;
        tf.translation = (middle + bone.tremble()).extend(tf.translation.z);
        bone.holds = false;

        // `SnapUnitToPosition`.
        let lower = if bone.up == Vec2::NEG_Y { 0.0 } else { 4.0 };
        let point = middle + bone.up * 9.0 - Vec2::Y * lower;
        let force = bone.up * 10.0 + Vec2::Y * 4.0;
        let is_on = |impaled: Option<&Impaled>| impaled.is_some_and(|on| on.0 == entity);
        let mut stain = bone.stain;
        for (body_, mut corpse, mut tf, impaled) in &mut corpses {
            let height = corpse.kind.frame_dims().2;
            if is_on(impaled) {
                match bone.carry(Some(corpse.kind), corpse.feet(&tf), shift) {
                    Some(feet) => {
                        tf.translation.y = feet.y + height;
                        bone.holds = true;
                    }
                    None => drop(commands.entity(body_).remove::<Impaled>()),
                }
                continue;
            }
            let box_ = body(Some(corpse.kind), 1.0, corpse.feet(&tf));
            if bone.pierces(is_out, box_, corpse.vel) {
                corpse.hurt(BODY_DAMAGE);
                corpse.blow = force;
                stain = Stain::of(corpse.kind);
            }
        }
        for (victim, mut mook, mut ex, mut tf) in &mut mooks {
            let height = ex.kind.frame_dims().2;
            let box_ = body(Some(ex.kind), mook.facing, feet_of(&tf, height));
            if !mook.alive || !bone.pierces(is_out, box_, mook.vel) {
                continue;
            }
            let in_acid = ex.acid.is_some();
            let sticks = !bone.is_sideways() && !in_acid;
            let force = match (bone.is_sideways(), in_acid) {
                (true, _) => force,
                (false, true) => bone.up * 100.0,
                (false, false) => Vec2::ZERO,
            };
            let damage = ex.hp + 1;
            stain = if in_acid {
                Stain::Green
            } else {
                Stain::of(ex.kind)
            };
            if sticks {
                (tf.translation.x, tf.translation.y) = (point.x, point.y + height);
                emit_sfx(&mut fb.sfx, Sfx::Impale);
            }
            let dead = batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                (victim, &mut mook, &mut ex, &tf),
                damage,
                force,
            );
            if let Some(dead) = dead.filter(|_| sticks) {
                commands.entity(dead).insert(Impaled(entity));
            }
        }
        for (hero, slot, mut player, mut life, mut tf, intro, impaled) in &mut heroes {
            let feet = feet_of(&tf, SPRITE_OFFSET_Y);
            if is_on(impaled) {
                match bone.carry(None, feet, shift) {
                    Some(feet) => {
                        tf.translation.y = feet.y + SPRITE_OFFSET_Y;
                        bone.holds = true;
                    }
                    None => drop(commands.entity(hero).remove::<Impaled>()),
                }
                continue;
            }
            let buffs = fb.buffs_for(slot_of(slot).0);
            let is_safe = buffs.is_some_and(|b| b.is_out_of_reach());
            let is_away = is_safe || intro.is_some_and(|i| i.pending) || life.invuln > 0.0;
            if life.dead || is_away || !bone.pierces(is_out, body(None, 1.0, feet), player.vel) {
                continue;
            }
            stain = Stain::Red;
            if bone.is_sideways() {
                strike_hero(&mut enemy_booms, feet, DEADLY);
                continue;
            }
            (tf.translation.x, tf.translation.y) = (point.x, point.y + SPRITE_OFFSET_Y);
            kill_impaled(&mut player, &mut life);
            emit_sfx(&mut fb.sfx, Sfx::Impale);
            commands.entity(hero).insert(Impaled(entity));
        }
        if stain != bone.stain {
            bone.stain = stain;
            sprite.rect = Some(rect(34.0 + 16.0 * stain as u8 as f32, 10.0));
        }
    }
}

/// The collider of a bone that is out stops whoever walks.
#[allow(clippy::type_complexity)]
pub fn stop_at_bones(
    grid: Res<TerrainGrid>,
    bones: Query<&Bone>,
    mut units: Query<
        (&mut Transform, Option<&MookExtra>),
        (Or<(With<Player>, With<Mook>)>, Without<Impaled>),
    >,
) {
    for bone in &bones {
        let Some(wall) = bone.wall() else {
            continue;
        };
        for (mut tf, extra) in &mut units {
            let (half, lift) = extra.map_or((TERRAIN_HALF, SPRITE_OFFSET_Y), |extra| {
                (extra.kind.half(), extra.kind.frame_dims().2)
            });
            let middle = feet_of(&tf, lift) + Vec2::new(0.0, half.y);
            let gap = middle - wall.center();
            let reach = wall.half_size() + half;
            if gap.abs().cmpge(reach).any() {
                continue;
            }
            let x = wall.center().x + gap.x.signum() * reach.x;
            if !collides_solid_centered(&grid, Vec2::new(x, middle.y), half - 0.1) {
                tf.translation.x += x - middle.x;
            }
        }
    }
}

/// `DoodadDestroyable.Damage`.
pub fn strike_bones(mut blows: Blows, mut bones: Query<(Entity, &mut Bone)>) {
    let mut bones: Vec<_> = (bones.iter_mut())
        .filter_map(|(entity, bone)| Some((entity, bone.wall()?, bone)))
        .collect();
    let shells: Vec<Shell> = (bones.iter())
        .map(|(_, wall, _)| Shell {
            center: wall.center(),
            half: wall.half_size(),
            round: 0.0,
        })
        .collect();
    for (i, damage) in blows.at_doodads(&shells) {
        let (entity, _, bone) = &mut bones[i];
        if bone.guard > 0.0 || bone.hp <= 0 {
            continue;
        }
        bone.hp -= damage;
        if bone.hp <= 0 {
            bone.shatter(&mut blows.commands, &mut blows.fb, *entity);
        } else if !std::mem::replace(&mut bone.is_hurt, true) {
            bone.guard = GUARD;
        }
    }
}

/// `Doodad.Collapse` of the hole: it takes both blocks and the bone with it.
pub fn crumble_bone_traps(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut traps: Query<(Entity, &mut BoneTrap)>,
    bones: Query<&Bone>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut trap) in &mut traps {
        let Some(left) = &mut trap.falls else {
            let is_whole = |&(col, row): &Cell| grid.is_solid(col, row);
            if !trap.blocks.iter().all(is_whole) {
                trap.falls = Some(FALLS_AFTER);
            }
            continue;
        };
        *left -= dt;
        if *left > 0.0 {
            continue;
        }
        for (col, row) in trap.blocks {
            if grid.is_solid(col, row) {
                let (col, row) = (col as usize, row as usize);
                damage_single_cell(
                    &mut grid,
                    &mut fb,
                    col,
                    row,
                    center((col as i32, row as i32)),
                    DEADLY,
                );
            }
        }
        if let Ok(bone) = bones.get(trap.bone) {
            bone.shatter(&mut commands, &mut fb, trap.bone);
        }
        commands.entity(trap.back).try_despawn();
        commands.entity(entity).try_despawn();
    }
}
