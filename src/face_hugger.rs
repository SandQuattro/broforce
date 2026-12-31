//! The facehugger (`AlienFaceHugger`, `FacehuggerAI`): it leaps at the face of
//! the hero or of a soldier, and a xenomorph comes out of his chest
//! (`TestVanDammeAnim.BurstChest`).

use bevy::prelude::*;

use crate::alien_war::Sides;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::climbers::Dangling;
use crate::coop::{CoopArt, CoopInputs, PlayerSlot};
use crate::dogs::Growing;
use crate::doodads::{
    DoodadSprites, MOOK_GRAVITY, MOOK_MAX_FALL, Mook, MookCorpse, MookExtra, MookKind, ThrownMook,
    batter_mook, feet_of, frame_rect, scare, settle, spawn_mook_corpse, spawn_mook_entity,
    unit_in_reach,
};
use crate::flame_worm::enemy_step;
use crate::gore;
use crate::hanging::Strung;
use crate::input::PlayerInput;
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, EnemyExplosion, Player, PlayerFeedback, PlayerIntro,
    PlayerLife, SPRITE_OFFSET_Y, Z_PLAYER, bros,
};
use crate::scout::Led;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};
use crate::warlock::Lifted;

const CELL: f32 = 32.0;
/// The five frames of the wind-up; the last one lasts `chargeUpHoldFrameDuration`.
const WIND_UP_FRAME: f32 = 0.125;
const WIND_UP_TIME: f32 = 0.75;
/// `attackJumpXSpeed` and `attackJumpYSpeed`.
const LEAP: Vec2 = Vec2::new(320.0, 140.0);
/// `ApplyFallingGravity` of the leap.
const LEAP_GRAVITY: f32 = MOOK_GRAVITY * 0.66;
/// The wait after `Launch`.
const LAUNCH_PAUSE: f32 = 2.0;
/// The boxes of `Map.InseminateUnits`, 4 px above its feet.
const LEAP_GRIP: Vec2 = Vec2::new(6.0, 8.0);
const TOUCH_GRIP: Vec2 = Vec2::new(6.0, 1.0);

/// `inseminationCounter` at the death of the hero, and the chest bursts
/// `inseminatedCounter` later.
const DIES_AT: f32 = 2.0;
const BURSTS_AT: f32 = DIES_AT + 1.5;
/// The hugger lets go of the dead (`inseminationCounter`).
const FALLS_OFF_AT: f32 = 2.33;
/// `Mook.Inseminate`: how long a soldier runs about.
const PANIC_TIME: f32 = 5.0;
/// `TestVanDammeAnim.Damage`: the hugger takes every blow for a soldier. This much
/// is added to his health to tell whether there was one.
const SHIELD: i32 = 10_000;
/// The last frames of the hero (`CalculateInseminationFrame`).
const CHEST_TIME: f32 = 0.45;
const CHEST_FRAME: f32 = 0.045;
/// The next bro comes when the xenomorph has grown.
const DEATH_PAUSE: f32 = 2.4;
const HUG_FRAME: f32 = 0.0334;
/// `RecoverFromInseminatioRPC`.
const RELIEF: f32 = 0.4;

/// What it does on its own, without [`crate::doodads::update_mooks`].
#[derive(Component)]
pub struct Leap {
    phase: Phase,
    /// How long it stays where it is after the start, if it has nothing to do.
    left: f32,
    at_hero: bool,
}

enum Phase {
    /// Time since the start (`chargingSpecial`).
    WindUp(f32),
    /// The leap, with the column of the last frame (`lastFlyingFrame`).
    Flight(Option<i32>),
    Rest,
}

impl Leap {
    /// `PressSpecial`. It turns to the hero in the end, not to the others.
    pub fn wind_up(at_hero: bool) -> Self {
        Self {
            phase: Phase::WindUp(0.0),
            left: 0.0,
            at_hero,
        }
    }

    /// `Launch` out of an egg.
    pub fn launched() -> Self {
        Self {
            phase: Phase::Flight(None),
            left: LAUNCH_PAUSE,
            at_hero: false,
        }
    }
}

/// A facehugger on the face of a hero. It has no [`Mook`] meanwhile.
#[derive(Component)]
pub struct OnFace {
    gun: Entity,
    slot: u8,
}

/// A facehugger on the face of a soldier, and then on that of his body. It has no
/// [`Mook`] meanwhile.
#[derive(Component)]
pub struct OnSoldier {
    pub host: Entity,
    gun: Entity,
    /// `inseminationCounter`.
    time: f32,
    /// The health of the soldier.
    hp: i32,
}

/// A body with a xenomorph in it, and `inseminatedCounter`.
#[derive(Component)]
pub struct Brood(f32);

/// The hero's side of it.
#[derive(Default)]
pub struct Hug {
    /// `inseminatorUnit`.
    pub hugger: Option<Entity>,
    /// `inseminationCounter`, and from [`DIES_AT`] on `inseminatedCounter`,
    /// which nothing stops.
    time: f32,
    /// `DisconnectFaceHugger`.
    lets_go: bool,
}

impl Hug {
    /// The flex of the hero throws it off.
    pub fn throw_off(&mut self) {
        self.lets_go = self.hugger.is_some();
    }

    /// `TestVanDammeAnim.Damage`: it takes a deadly blow for the hero.
    pub fn shields(&mut self, life: &mut PlayerLife) -> bool {
        if self.hugger.is_none() || self.time > DIES_AT || self.lets_go {
            return false;
        }
        life.dead = false;
        life.invuln = life.invuln.max(RELIEF);
        self.lets_go = true;
        true
    }
}

/// `Math.GetAngle` in `AnimateSpecial` and `SetBackFlyingFrame`.
fn flight_col(vel: Vec2) -> i32 {
    let angle = vel.y.atan2(vel.x.abs());
    12 - ((angle / std::f32::consts::PI + 0.5) * 12.99) as i32
}

/// `CanInseminate` of the bros who cut it down first.
fn fends_off(id: usize, b: &ActiveSpecialBuffs, facing: f32, fires: bool, way: f32) -> bool {
    match id {
        // `Blade`, `BroveHeart`, `Xebro` and `BrocSnipes`.
        6 | 28 | 35 | 45 => fires && facing * way < 0.0,
        29 => bros::melee_running(id, b),
        _ => false,
    }
}

/// `DisconnectFaceHugger`: it dies.
fn fall_off(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    fb: &mut PlayerFeedback,
    (hugger, gun): (Entity, Entity),
    at: Vec2,
    (vel, facing): (Vec2, f32),
) {
    commands.entity(hugger).try_despawn();
    commands.entity(gun).try_despawn();
    let vel = Vec2::new(vel.x + 30.0 * facing, 120.0);
    let kind = MookKind::AlienFaceHugger;
    spawn_mook_corpse(commands, sprites, at, vel, facing, kind, Some(0));
    emit_sfx(&mut fb.sfx, Sfx::HuggerDeath);
    let feet = at - Vec2::new(0.0, SPRITE_OFFSET_Y);
    gore::bleed(&mut fb.vfx, kind, feet, vel);
}

/// `BurstChest`.
fn burst_chest(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    fb: &mut PlayerFeedback,
    who: Victim,
    feet: Vec2,
) {
    let kind = who.kind;
    gore::blow_apart(&mut fb.vfx, who, feet);
    emit_vfx(&mut fb.vfx, VfxEvent::BloodBlast { kind, feet });
    emit_sfx(&mut fb.sfx, Sfx::ChestBurst);
    if let Some(sprites) = sprites {
        let kind = MookKind::AlienXenomorph;
        let alien = spawn_mook_entity(commands, sprites, feet, kind, false, false);
        commands.entity(alien).insert(Growing::up());
    }
}

/// `AnimateSpecial` and `RunFiring`: it leaps at the hero and at the soldiers, and
/// holds on to a face.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn leap_face_huggers(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    (active, coop_art): (Option<Res<ActiveBroDef>>, Option<Res<CoopArt>>),
    (input, coop_inputs): (
        Option<Res<PlayerInput>>,
        Option<Res<CoopInputs<PlayerInput>>>,
    ),
    sides: Option<Res<Sides>>,
    hosts: Query<&OnSoldier>,
    mut fb: PlayerFeedback,
    heroes: Query<(
        Option<&PlayerSlot>,
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mut huggers: Query<
        (
            Entity,
            &mut Mook,
            &MookExtra,
            &Led,
            &mut Transform,
            &mut Sprite,
            Option<&mut Leap>,
        ),
        (
            Without<Player>,
            Without<ThrownMook>,
            Without<Strung>,
            Without<Lifted>,
            Without<Dangling>,
        ),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
    let live_heroes: Vec<(u8, usize, bool, Vec2, f32, bool)> = heroes
        .iter()
        .filter_map(|(slot_opt, player, tf, intro, life)| {
            let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
            let away = intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead);
            let hides = fb.buffs_for(slot).is_some_and(|b| b.hides_player());
            if away || boarded || hides {
                return None;
            }
            let id = if slot == 0 {
                active.as_deref().map_or(0, |a| a.0.id)
            } else {
                coop_art
                    .as_deref()
                    .and_then(|a| a.def(slot))
                    .map(|d| d.id)
                    .unwrap_or(0)
            };
            let fires = if slot == 0 {
                input.as_deref().is_some_and(|i| i.fire_held)
            } else {
                coop_inputs
                    .as_deref()
                    .is_some_and(|c| c.get(slot).fire_held)
            };
            let invuln = life.is_some_and(|l| l.invuln > 0.0);
            Some((
                slot,
                id,
                fires,
                feet_of(tf, SPRITE_OFFSET_Y),
                player.facing,
                invuln,
            ))
        })
        .collect();
    let safe = |b: &ActiveSpecialBuffs| {
        b.is_invulnerable() || b.tank_bro.piloting.is_some() || b.hug.hugger.is_some()
    };
    let soldiers = sides.as_deref().map_or(&[][..], |sides| &sides.soldiers);
    let mut taken: Vec<_> = hosts.iter().map(|hug| hug.host).collect();
    for (entity, mut mook, ex, led, mut tf, mut sprite, leap) in &mut huggers {
        if ex.kind != MookKind::AlienFaceHugger || !mook.alive {
            continue;
        }
        let mut feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let upset = mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0;
        let prey = live_heroes
            .iter()
            .min_by(|a, b| {
                a.3.distance_squared(feet)
                    .total_cmp(&b.3.distance_squared(feet))
            })
            .map(|h| h.3);
        let grip = match leap.as_deref().map(|leap| &leap.phase) {
            _ if upset || ex.lure.is_some() => None,
            Some(Phase::Flight(_)) => Some(LEAP_GRIP),
            _ => led.bites.then_some(TOUCH_GRIP),
        };
        if let Some(mut leap) = leap {
            leap.left -= dt;
            if upset || matches!(leap.phase, Phase::Rest) && leap.left <= 0.0 {
                commands.entity(entity).remove::<Leap>();
                continue;
            }
            let turns = leap.at_hero;
            let (col, row) = match &mut leap.phase {
                Phase::WindUp(age) => {
                    settle(&grid, &mut mook, &mut tf, SPRITE_OFFSET_Y, dt);
                    *age += dt;
                    let frame = ((*age / WIND_UP_FRAME) as usize).min(4);
                    if let Some(prey) = prey.filter(|_| turns && frame == 4) {
                        mook.facing = if prey.x < feet.x { -1.0 } else { 1.0 };
                    }
                    if *age >= WIND_UP_TIME {
                        mook.vel = LEAP * Vec2::new(mook.facing, 1.0);
                        mook.grounded = false;
                        leap.phase = Phase::Flight(None);
                        emit_sfx(&mut fb.sfx, Sfx::HuggerLeap);
                    }
                    (10 + frame, 2)
                }
                Phase::Rest => {
                    settle(&grid, &mut mook, &mut tf, SPRITE_OFFSET_Y, dt);
                    (0, 0)
                }
                Phase::Flight(last) => {
                    mook.vel.y = (mook.vel.y - LEAP_GRAVITY * dt).max(MOOK_MAX_FALL);
                    let (moved, hit_x, hit_y) =
                        move_and_collide(&grid, feet, ex.kind.half(), mook.vel * dt);
                    feet = moved;
                    tf.translation.x = feet.x;
                    tf.translation.y = feet.y + SPRITE_OFFSET_Y;
                    if hit_x {
                        mook.vel.x = 0.0;
                    }
                    let col = flight_col(mook.vel);
                    let col = last.map_or(col, |last| col.clamp(last - 1, last + 1));
                    *last = Some(col);
                    if hit_y {
                        mook.grounded = mook.vel.y < 0.0;
                        mook.vel.y = 0.0;
                    }
                    if mook.grounded {
                        mook.vel = Vec2::ZERO;
                        leap.phase = Phase::Rest;
                    }
                    (col as usize, 7)
                }
            };
            sprite.rect = Some(frame_rect(col, row, CELL));
            sprite.flip_x = mook.facing < 0.0;
        }

        let Some(grip) = grip else {
            continue;
        };
        let size = MookKind::Regular.unit_size();
        let mouth = feet + Vec2::new(0.0, 4.0);
        let gun = mook.gun;
        let mut hugger = commands.entity(entity);
        // A blind one takes only its own (`firingPlayerNum`).
        let grabbed_slot = if ex.blind <= 0.0 {
            live_heroes
                .iter()
                .find(|&&(slot, id, fires, hfeet, facing, invuln)| {
                    if invuln || !unit_in_reach(mouth, grip, hfeet, size) {
                        return false;
                    }
                    let Some(buffs) = fb.buffs_for(slot) else {
                        return false;
                    };
                    !safe(buffs) && !fends_off(id, buffs, facing, fires, mook.vel.x)
                })
                .map(|h| h.0)
        } else {
            None
        };
        if let Some(slot) = grabbed_slot
            && let Some(buffs) = fb.buffs_for_mut(slot)
        {
            buffs.sprint = default();
            buffs.hug = Hug {
                hugger: Some(entity),
                ..default()
            };
            hugger.insert(OnFace { gun, slot });
        } else if let Some(soldier) = soldiers
            .iter()
            .find(|soldier| soldier.is_in_reach(mouth, grip) && !taken.contains(&soldier.who))
        {
            let host = soldier.who;
            taken.push(host);
            hugger.insert(OnSoldier {
                host,
                gun,
                time: 0.0,
                hp: 0,
            });
        } else {
            continue;
        }
        hugger.remove::<(Mook, Leap)>();
        emit_sfx(&mut fb.sfx, Sfx::HuggerGrab);
        emit_sfx(&mut fb.sfx, Sfx::MuffledScream);
    }
}

/// `TestVanDammeAnim.Update` and `LateUpdate` with an `inseminatorUnit`, and
/// `BurstChest`.
#[allow(clippy::type_complexity)]
pub fn hug_heroes(
    mut commands: Commands,
    time: Res<Time>,
    (active, coop_art): (Option<Res<ActiveBroDef>>, Option<Res<CoopArt>>),
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut heroes: Query<
        (
            Option<&PlayerSlot>,
            &Player,
            &Transform,
            &mut Sprite,
            &mut Visibility,
            &mut PlayerLife,
        ),
        Without<OnFace>,
    >,
    mut huggers: Query<(Entity, &OnFace, &mut Transform, &mut Sprite)>,
) {
    if enemy_step(&fb, &time).is_none() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let sprites = sprites.as_deref();
    let mut slot_state: [Option<(f32, Option<Entity>, Vec2, Vec2, f32, bool, bool)>;
        crate::coop::MAX_LOCAL_PLAYERS] = [None; crate::coop::MAX_LOCAL_PLAYERS];

    for (slot_opt, player, hero_tf, mut body, mut shown, mut life) in &mut heroes {
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1).0;
        let Some(buffs) = fb.buffs_for_mut(slot) else {
            continue;
        };
        let flexes = buffs.flex.is_on();
        let hug = &mut buffs.hug;
        let was_doomed = hug.time > DIES_AT;
        if hug.hugger.is_some() || was_doomed {
            hug.time += dt;
        }
        if hug.time > DIES_AT && !was_doomed && !life.dead && !flexes {
            life.dead = true;
            life.timer = DEATH_PAUSE;
            life.hit_applied = false;
        }
        let bursts = hug.time > BURSTS_AT;
        let falls_off = life.dead && hug.time > FALLS_OFF_AT;
        if std::mem::take(&mut hug.lets_go) || falls_off || bursts {
            hug.hugger = None;
        }
        let is_doomed = hug.time > DIES_AT;
        if !is_doomed && hug.hugger.is_none() || bursts {
            hug.time = 0.0;
        }
        let (hug_time, hugger) = (hug.time, hug.hugger);
        let ducking = matches!(player.action, Action::DuckIdle | Action::DuckRun);
        slot_state[slot as usize] = Some((
            hug_time,
            hugger,
            hero_tf.translation.truncate(),
            player.vel,
            player.facing,
            life.dead,
            ducking,
        ));

        if life.dead && is_doomed && hug_time > BURSTS_AT - CHEST_TIME {
            let frame = ((hug_time - BURSTS_AT + CHEST_TIME) / CHEST_FRAME) as usize;
            let bro_id = if slot == 0 {
                active.as_deref().map_or(0, |a| a.0.id)
            } else {
                coop_art
                    .as_deref()
                    .and_then(|a| a.def(slot))
                    .map(|d| d.id)
                    .unwrap_or(0)
            };
            let (first, row) = match bro_id {
                15 => (24, 6),
                16 | 25 => (24, 7),
                _ => (11, 7),
            };
            body.rect = Some(frame_rect(first + frame.min(7), row, CELL));
        }
        if bursts {
            if !life.dead {
                life.dead = true;
                life.timer = DEATH_PAUSE;
                life.hit_applied = false;
            }
            *shown = Visibility::Hidden;
            let feet = feet_of(hero_tf, SPRITE_OFFSET_Y);
            burst_chest(
                &mut commands,
                sprites,
                &mut fb,
                MookKind::Regular.into(),
                feet,
            );
        }
    }

    for (entity, face, mut tf, mut sprite) in &mut huggers {
        let Some((hug_time, hugger, hero_pos, vel, facing, dead, ducking)) =
            slot_state.get(face.slot as usize).and_then(|s| *s)
        else {
            let units = (entity, face.gun);
            fall_off(
                &mut commands,
                sprites,
                &mut fb,
                units,
                tf.translation.truncate(),
                (Vec2::ZERO, 1.0),
            );
            continue;
        };
        if hugger != Some(entity) {
            let units = (entity, face.gun);
            let (at, way) = (tf.translation.truncate(), (vel, facing));
            fall_off(&mut commands, sprites, &mut fb, units, at, way);
            continue;
        }
        let stoop = if ducking {
            Vec2::new(2.0 * facing, -2.0)
        } else {
            Vec2::ZERO
        };
        let at = hero_pos + stoop;
        tf.translation = at.extend(Z_PLAYER + 0.15);
        let frame = (hug_time / HUG_FRAME) as usize;
        let col = if dead { 28 } else { 14 + frame.min(12) };
        sprite.rect = Some(frame_rect(col, 1, CELL));
        sprite.flip_x = facing < 0.0;
    }
}

/// `Mook.Inseminate` and `TestVanDammeAnim.Update` of a soldier: he runs about with
/// the hugger on his face, dies, and bursts.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn hug_soldiers(
    mut commands: Commands,
    time: Res<Time>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut huggers: Query<(Entity, &mut OnSoldier, &mut Transform, &mut Sprite)>,
    mut soldiers: Query<(&mut Mook, &mut MookExtra, &Transform), Without<OnSoldier>>,
    mut bodies: Query<
        (
            Entity,
            &MookCorpse,
            &Transform,
            &mut Sprite,
            Option<&mut Brood>,
        ),
        Without<OnSoldier>,
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let sprites = sprites.as_deref();
    for (entity, mut hug, mut tf, mut sprite) in &mut huggers {
        let is_new = hug.time == 0.0;
        hug.time += dt;
        let units = (entity, hug.gun);
        let frame = (hug.time / HUG_FRAME) as usize;
        let (host, facing, col) = if let Ok((mut mook, mut ex, host)) = soldiers.get_mut(hug.host)
            && mook.alive
        {
            let facing = mook.facing;
            if is_new {
                hug.hp = ex.hp;
                ex.hp += SHIELD;
                let unit = (&mut *mook, &mut *ex, host);
                scare(unit, facing, (PANIC_TIME, true), &mut fb.sfx, &mut fb.vfx);
            }
            let is_struck = ex.hp < hug.hp + SHIELD;
            if is_struck || hug.time > DIES_AT {
                ex.hp = hug.hp;
            }
            if is_struck {
                let (at, way) = (host.translation.truncate(), (mook.vel, facing));
                fall_off(&mut commands, sprites, &mut fb, units, at, way);
                continue;
            }
            if hug.time > DIES_AT {
                let force = gore::thrown_by(mook.vel * 2.0);
                let body = batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites,
                    (hug.host, &mut mook, &mut ex, host),
                    hug.hp,
                    force,
                );
                if let Some(body) = body {
                    hug.host = body;
                    commands.entity(body).insert(Brood(BURSTS_AT - DIES_AT));
                }
            }
            (*host, facing, 14 + frame.min(12))
        } else if let Ok((_, _, host, body, _)) = bodies.get(hug.host)
            && hug.time < FALLS_OFF_AT
        {
            let facing = if body.flip_x { -1.0 } else { 1.0 };
            (*host, facing, 28)
        } else {
            let facing = if sprite.flip_x { -1.0 } else { 1.0 };
            let at = tf.translation.truncate() + Vec2::new(6.0 * facing, 0.0);
            let way = (Vec2::ZERO, facing);
            fall_off(&mut commands, sprites, &mut fb, units, at, way);
            continue;
        };
        tf.translation = host.translation + Vec3::Z * 0.15;
        sprite.rect = Some(frame_rect(col, 1, CELL));
        sprite.flip_x = facing < 0.0;
    }

    for (entity, body, tf, mut sprite, brood) in &mut bodies {
        let Some(mut brood) = brood else {
            continue;
        };
        brood.0 -= dt;
        if brood.0 <= 0.0 {
            commands.entity(entity).try_despawn();
            let (kind, headless) = (body.kind, body.headless);
            let who = Victim {
                headless,
                ..kind.into()
            };
            burst_chest(&mut commands, sprites, &mut fb, who, body.feet(tf));
        } else if brood.0 < CHEST_TIME {
            // `AnimateInseminationFrames`, also of `MookTrooper`.
            let frame = ((CHEST_TIME - brood.0) / CHEST_FRAME) as usize;
            let first = if body.kind.is_trooper() { 12 } else { 11 };
            let width = body.kind.frame_dims().0;
            let corner = Vec2::new((first + frame.min(7)) as f32 * width, 7.0 * CELL);
            sprite.rect = Some(Rect::from_corners(corner, corner + Vec2::new(width, CELL)));
        }
    }
}
