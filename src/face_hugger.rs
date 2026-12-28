//! The facehugger (`AlienFaceHugger`, `FacehuggerAI`): it leaps at the face of
//! the hero, and a xenomorph comes out of his chest
//! (`TestVanDammeAnim.BurstChest`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::climbers::Dangling;
use crate::dogs::Growing;
use crate::doodads::{
    DoodadSprites, MOOK_GRAVITY, MOOK_MAX_FALL, Mook, MookExtra, MookKind, ThrownMook, feet_of,
    frame_rect, settle, spawn_mook_corpse, spawn_mook_entity, unit_in_reach,
};
use crate::flame_worm::enemy_step;
use crate::gore;
use crate::hanging::Strung;
use crate::input::PlayerInput;
use crate::player::{
    Action, ActiveBroDef, ActiveSpecialBuffs, Player, PlayerFeedback, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, Z_PLAYER, bros,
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
}

enum Phase {
    /// Time since the start (`chargingSpecial`).
    WindUp(f32),
    /// The leap, with the column of the last frame (`lastFlyingFrame`).
    Flight(Option<i32>),
    Rest,
}

impl Leap {
    /// `PressSpecial`.
    pub fn wind_up() -> Self {
        Self {
            phase: Phase::WindUp(0.0),
            left: 0.0,
        }
    }

    /// `Launch` out of an egg.
    pub fn launched() -> Self {
        Self {
            phase: Phase::Flight(None),
            left: LAUNCH_PAUSE,
        }
    }
}

/// A facehugger on the face of the hero. It has no [`Mook`] meanwhile.
#[derive(Component)]
pub struct OnFace {
    gun: Entity,
}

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
fn fends_off(id: usize, b: &ActiveSpecialBuffs, hero: &Player, fires: bool, way: f32) -> bool {
    match id {
        // `Blade`, `BroveHeart`, `Xebro` and `BrocSnipes`.
        6 | 28 | 35 | 45 => fires && hero.facing * way < 0.0,
        29 => bros::melee_running(id, b),
        _ => false,
    }
}

/// `AnimateSpecial` and `RunFiring`: it leaps at the hero and holds on to his
/// face.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn leap_face_huggers(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    active: Option<Res<ActiveBroDef>>,
    input: Option<Res<PlayerInput>>,
    mut fb: PlayerFeedback,
    heroes: Query<(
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
    let id = active.map_or(0, |active| active.0.id);
    let fires = input.is_some_and(|input| input.fire_held);
    let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
    let hides = fb.buffs.as_deref().is_some_and(|b| b.hides_player());
    let hero = heroes.single().ok().filter(|(_, _, intro, life)| {
        let away = intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead);
        !(away || boarded || hides)
    });
    let safe = |b: &ActiveSpecialBuffs| {
        b.is_invulnerable() || b.tank_bro.piloting.is_some() || b.hug.hugger.is_some()
    };
    for (entity, mut mook, ex, led, mut tf, mut sprite, leap) in &mut huggers {
        if ex.kind != MookKind::AlienFaceHugger || !mook.alive {
            continue;
        }
        let mut feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let upset = mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0;
        let prey = hero.map(|(_, tf, ..)| feet_of(tf, SPRITE_OFFSET_Y));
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
            let (col, row) = match &mut leap.phase {
                Phase::WindUp(age) => {
                    settle(&grid, &mut mook, &mut tf, SPRITE_OFFSET_Y, dt);
                    *age += dt;
                    let frame = ((*age / WIND_UP_FRAME) as usize).min(4);
                    if let Some(prey) = prey.filter(|_| frame == 4) {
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

        let (Some(grip), Some((player, hero_tf, _, life)), Some(buffs)) =
            (grip, hero, fb.buffs.as_deref_mut())
        else {
            continue;
        };
        let size = MookKind::Regular.unit_size();
        let mouth = feet + Vec2::new(0.0, 4.0);
        if safe(buffs)
            || life.is_some_and(|l| l.invuln > 0.0)
            || fends_off(id, buffs, player, fires, mook.vel.x)
            || !unit_in_reach(mouth, grip, feet_of(hero_tf, SPRITE_OFFSET_Y), size)
        {
            continue;
        }
        buffs.sprint = default();
        buffs.hug = Hug {
            hugger: Some(entity),
            ..default()
        };
        let mut hugger = commands.entity(entity);
        hugger.remove::<(Mook, Leap)>();
        hugger.insert(OnFace { gun: mook.gun });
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
    active: Option<Res<ActiveBroDef>>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut heroes: Query<
        (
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
    let (Some(buffs), Ok((player, hero_tf, mut body, mut shown, mut life))) =
        (fb.buffs.as_deref_mut(), heroes.single_mut())
    else {
        return;
    };
    let sprites = sprites.as_deref();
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
    if std::mem::take(&mut hug.lets_go) || bursts {
        hug.hugger = None;
    }
    let is_doomed = hug.time > DIES_AT;
    if !is_doomed && hug.hugger.is_none() || bursts {
        hug.time = 0.0;
    }
    let (time, hugger) = (hug.time, hug.hugger);

    for (entity, face, mut tf, mut sprite) in &mut huggers {
        if hugger != Some(entity) {
            let pos = tf.translation.truncate();
            commands.entity(entity).try_despawn();
            commands.entity(face.gun).try_despawn();
            let vel = Vec2::new(player.vel.x + 30.0 * player.facing, 120.0);
            let kind = MookKind::AlienFaceHugger;
            spawn_mook_corpse(
                &mut commands,
                sprites,
                pos,
                vel,
                player.facing,
                kind,
                Some(0),
            );
            emit_sfx(&mut fb.sfx, Sfx::HuggerDeath);
            gore::bleed(&mut fb.vfx, kind, feet_of(&tf, SPRITE_OFFSET_Y), vel);
            continue;
        }
        let stoop = if matches!(player.action, Action::DuckIdle | Action::DuckRun) {
            Vec2::new(2.0 * player.facing, -2.0)
        } else {
            Vec2::ZERO
        };
        let at = hero_tf.translation.truncate() + stoop;
        tf.translation = at.extend(Z_PLAYER + 0.15);
        let frame = (time / HUG_FRAME) as usize;
        let col = if life.dead { 28 } else { 14 + frame.min(12) };
        sprite.rect = Some(frame_rect(col, 1, CELL));
        sprite.flip_x = player.facing < 0.0;
    }

    if life.dead && is_doomed && time > BURSTS_AT - CHEST_TIME {
        let frame = ((time - BURSTS_AT + CHEST_TIME) / CHEST_FRAME) as usize;
        let (first, row) = match active.map_or(0, |active| active.0.id) {
            15 => (24, 6),
            16 | 25 => (24, 7),
            _ => (11, 7),
        };
        body.rect = Some(frame_rect(first + frame.min(7), row, CELL));
    }
    if !bursts {
        return;
    }
    if !life.dead {
        life.dead = true;
        life.timer = DEATH_PAUSE;
        life.hit_applied = false;
    }
    *shown = Visibility::Hidden;
    let feet = feet_of(hero_tf, SPRITE_OFFSET_Y);
    let kind = MookKind::Regular;
    gore::blow_apart(&mut fb.vfx, kind, feet);
    emit_vfx(&mut fb.vfx, VfxEvent::BloodBlast { kind, feet });
    emit_sfx(&mut fb.sfx, Sfx::ChestBurst);
    if let Some(sprites) = sprites {
        let kind = MookKind::AlienXenomorph;
        let alien = spawn_mook_entity(&mut commands, sprites, feet, kind, false, false);
        commands.entity(alien).insert(Growing::up());
    }
}
