//! The dead enemies.

use bevy::prelude::*;

use super::evil_grenades::{Dropped, drop_grenade};
use super::mook_kinds::MookKind;
use super::mooks::{MOOK_GRAVITY, MOOK_HALF, MOOK_MAX_FALL};
use super::shocks::Shock;
use super::thrown_mooks::DEADLY_FALL_SPEED;
use super::{DoodadSprites, EnemyClock, Z_ENEMY, feet_of, frame_rect};
use crate::acid;
use crate::beheading::Victim;
use crate::boomer::{self, Bursting};
use crate::gore;
use crate::hanging::{Strung, is_frozen};
use crate::lost_soul::DeadSoul;
use crate::melter;
use crate::parallax::TILE;
use crate::player::SPRITE_OFFSET_Y;
use crate::spikes::Impaled;
use crate::terrain::{
    OneWayPlatforms, TerrainGrid, move_and_collide, move_on_floors, standing_on_floor,
};
use crate::undead::Undead;
use crate::undead_bomber::Fuse;

pub(super) const CORPSE_LIFE: f32 = 12.0;

/// `frictionM`.
const CORPSE_FRICTION: f32 = 10.0;
/// The boxes of a swing live shorter than this.
pub(super) const FRESH_BODY_TIME: f32 = 0.25;

/// Physics corpse launched away from fatal bullets/explosions; bounces off
/// terrain, sprays blood droplets while airborne, and settles on the ground.
#[derive(Component, Debug, Clone)]
pub struct MookCorpse {
    pub kind: MookKind,
    pub headless: bool,
    /// What is left of his health: 0 or less.
    pub hp: i32,
    pub vel: Vec2,
    /// The last force that has struck him.
    pub blow: Vec2,
    pub life: f32,
    pub grounded: bool,
    /// Time since he was thrown or lay down.
    pub time: f32,
    /// He was hurt after his death. [`crate::undead_bomber::burn_fuses`] looks at it.
    pub is_hurt: bool,
    pub shock: Shock,
}

impl MookCorpse {
    pub fn feet(&self, tf: &Transform) -> Vec2 {
        feet_of(tf, self.kind.frame_dims().2)
    }

    /// `Damage`.
    pub fn hurt(&mut self, damage: i32) {
        self.hp -= damage;
        self.is_hurt = true;
    }

    /// `Damage` with the `Knock` of a blade.
    pub fn strike(&mut self, damage: i32, force: Vec2) {
        self.hurt(damage);
        self.blow = force;
        let reach = Vec2::new(200.0, 400.0);
        self.vel = (self.vel + force * Vec2::new(0.5, 1.0)).clamp(-reach, reach);
        self.grounded = false;
    }

    /// `AnimateFallingDeath` and `AnimateActualDeath`.
    pub fn cell(&self, lies: bool) -> Rect {
        let frame = |time: f32| (self.time / time) as usize;
        let shocked = self.shock.dead_cell(self.kind, lies, self.time);
        let (col, row) = shocked.unwrap_or_else(|| match (self.kind, lies) {
            (MookKind::AlienBrute, false) => (frame(0.033).min(4), 6),
            (MookKind::AlienBrute, true) => ((2 + frame(0.045)).min(8), 0),
            (MookKind::AlienMelter, false) => (20 + frame(melter::FRAME_TIME) % 12, 2),
            (MookKind::AlienMelter, true) => (5 + frame(0.045) % 3, 0),
            (MookKind::AlienMosquito | MookKind::LostSoul, false) => (4 + frame(0.0334) % 3, 0),
            (MookKind::AlienMosquito | MookKind::LostSoul, true) => (4 + frame(0.0334) % 4, 0),
            _ => (4 + usize::from(lies), 0),
        });
        let (w, h, _) = self.kind.frame_dims();
        let corner = Vec2::new(col as f32 * w, row as f32 * h);
        Rect::from_corners(corner, corner + Vec2::new(w, h))
    }
}

/// `rises` is the health left to an undead who may stand up again, `None` after
/// a silent kill. It means nothing for the other enemies.
pub(crate) fn spawn_mook_corpse(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    pos: Vec2,
    impulse: Vec2,
    facing: f32,
    who: impl Into<Victim>,
    rises: Option<i32>,
) -> Option<Entity> {
    static CORPSE_Z_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let sprites = sprites?;
    let who = who.into();
    let Victim { kind, headless, .. } = who;
    if who.in_acid {
        acid::break_bones(commands, sprites, kind, pos, facing, impulse);
        return None;
    }
    let seq = CORPSE_Z_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
    let rises_again = kind == MookKind::Undead && !headless && rises.is_some();
    // `MookHellBoomer.Knock`.
    let weight = if kind.is_boomer() {
        Vec2::new(0.05, 0.2)
    } else {
        Vec2::ONE
    };
    let body = MookCorpse {
        kind,
        headless,
        hp: rises.unwrap_or(0),
        vel: impulse * weight,
        blow: impulse,
        life: if rises_again {
            f32::INFINITY
        } else {
            CORPSE_LIFE
        },
        grounded: false,
        time: 0.0,
        is_hurt: false,
        shock: who.shock,
    };
    let rect = body.cell(false);
    let mut corpse = commands.spawn((
        Sprite {
            image: sprites.body(who).clone(),
            rect: Some(rect),
            custom_size: Some(rect.size()),
            flip_x: facing < 0.0,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_ENEMY - 0.3 - (seq as f32) * 1e-4),
        body,
    ));
    if rises_again {
        corpse.insert(Undead::default());
    }
    if kind.is_bomber() || kind == MookKind::AlienMelter {
        corpse.insert(Fuse::new(who, rises.unwrap_or(0)));
    }
    if kind == MookKind::LostSoul {
        corpse.insert(DeadSoul::default());
    }
    if kind == MookKind::Grenadier {
        let feet = pos - Vec2::Y * kind.frame_dims().2;
        corpse.insert(Dropped(feet));
        // `Gib` comes before `Death`, which gives the body its speed.
        let is_torn = rises.is_some_and(|hp| hp < gore::BURSTS_BELOW);
        let vel = if is_torn { Vec2::ZERO } else { impulse };
        drop_grenade(corpse.commands_mut(), feet, vel);
    }
    if kind.is_boomer() {
        corpse.insert((Bursting::new(kind, rises.unwrap_or(0)), boomer::anchor()));
    }
    Some(corpse.id())
}

/// [`spawn_mook_corpse`] of one whom `blow` has killed.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fell_mook(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    pos: Vec2,
    blow: Vec2,
    facing: f32,
    who: impl Into<Victim>,
    rises: Option<i32>,
) -> Option<Entity> {
    let vel = gore::thrown_by(blow);
    let body = spawn_mook_corpse(commands, sprites, pos, vel, facing, who, rises)?;
    commands
        .entity(body)
        .entry::<MookCorpse>()
        .and_modify(move |mut body| body.blow = blow);
    Some(body)
}

/// Despawns a `MookCorpse` and spawns a friendly zombie [`crate::player::RevivedAlly`]
/// using the original Mook body/gun sheets (`TestVanDammeAnim.Revive`,
/// `BroniversalSoldier.cs:96-104, 466-532`).
pub fn revive_corpse(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    corpse: Entity,
    feet: Vec2,
    facing: f32,
    seed: u32,
) -> Entity {
    static ALLY_Z_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    commands.entity(corpse).try_despawn();
    let seq = ALLY_Z_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
    let mut s = if seed == 0 { 0x4E51_7E20 } else { seed };
    let mut next = || -> f32 {
        s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((s >> 8) as f32) / ((1u32 << 24) as f32)
    };
    let sign = if next() < 0.5 { -1.0 } else { 1.0 };
    // `TestVanDammeAnim.Awake` (`:1144-1145`): offset ±(14..28), timer_offset 2..21.
    let offset_x = sign * (14.0 + next() * 14.0);
    let timer_offset = 2 + (next() * 19.0) as usize;
    let tint = Color::srgb(0.65, 0.92, 0.72);
    let body_img = sprites.map(|sp| sp.mook_body.clone()).unwrap_or_default();
    let gun_img = sprites.map(|sp| sp.mook_gun.clone()).unwrap_or_default();

    let gun = commands
        .spawn((
            Sprite {
                image: gun_img,
                rect: Some(frame_rect(0, 0, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                flip_x: facing < 0.0,
                color: tint,
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 0.05),
            crate::player::RevivedAllyGun,
        ))
        .id();

    let parent = commands
        .spawn((
            Sprite {
                image: body_img,
                rect: Some(frame_rect(1, 2, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                flip_x: facing < 0.0,
                color: tint,
                ..default()
            },
            Transform::from_xyz(
                feet.x,
                feet.y + SPRITE_OFFSET_Y,
                crate::player::Z_PLAYER - 0.4 - (seq as f32) * 1e-4,
            ),
            crate::player::RevivedAlly {
                vel: Vec2::new(0.0, 120.0),
                facing,
                fire_delay: 0.0,
                copy_delay: 0.0,
                offset_x,
                grounded: false,
                life: 1,
                timer_offset,
                gun_entity: Some(gun),
                gun_frame: 0,
                gun_counter: 0.0,
                run_time: 0.0,
                rng: s.max(1),
            },
        ))
        .id();
    commands.entity(parent).add_child(gun);
    parent
}

/// Moves the thrown bodies (`TestVanDammeAnim.RunDeadGravity`): they bounce off
/// walls, slide over floors, and fall again with the floor under them.
pub fn update_mook_corpses(
    mut commands: Commands,
    time: Res<Time>,
    (grid, platforms): (Option<Res<TerrainGrid>>, Option<Res<OneWayPlatforms>>),
    clock: EnemyClock,
    mut q: Query<
        (Entity, &mut MookCorpse, &mut Transform, &mut Sprite),
        (Without<Strung>, Without<Impaled>),
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let floors = platforms.as_deref().map_or(&[][..], |all| &all.0);
    for (entity, mut c, mut tf, mut sprite) in &mut q {
        c.life -= dt;
        c.time += dt;
        if c.life <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let feet = c.feet(&tf);
        if c.grounded
            && let Some(grid) = grid.as_deref()
            && !standing_on_floor(grid, floors, feet, MOOK_HALF.x)
        {
            // Floor beneath the corpse was destroyed: unground and fall!
            c.grounded = false;
            c.time = 0.0;
        }
        if c.grounded {
            c.vel.x *= 1.0 - (CORPSE_FRICTION * dt).min(1.0);
            if c.vel.x.abs() < 1.0 {
                c.vel.x = 0.0;
            }
            if let Some(grid) = grid.as_deref() {
                let slide = Vec2::new(c.vel.x * dt, 0.0);
                tf.translation.x = move_and_collide(grid, feet, c.kind.half(), slide).0.x;
            }
        } else {
            c.vel.y = (c.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
            if let Some(grid) = grid.as_deref() {
                let step = c.vel * dt;
                let (moved, hit_x, hit_y) = move_on_floors(grid, floors, feet, c.kind.half(), step);
                if hit_x {
                    c.vel.x = -c.vel.x * 0.45;
                }
                if hit_y && c.vel.y < 0.0 {
                    if -c.vel.y > DEADLY_FALL_SPEED {
                        c.hurt(0);
                    }
                    c.grounded = true;
                    c.time = 0.0;
                    c.vel.y = 0.0;
                }
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + c.kind.frame_dims().2;
                if moved.y < -TILE * 3.0 {
                    commands.entity(entity).try_despawn();
                    continue;
                }
            } else {
                tf.translation.x += c.vel.x * dt;
                tf.translation.y += c.vel.y * dt;
            }
        }
        sprite.rect = Some(c.cell(c.grounded));
        if c.life < 1.2 {
            let alpha = (c.life / 1.2).clamp(0.0, 1.0);
            sprite.color = Color::srgba(1.0, 1.0, 1.0, alpha);
        }
    }
}
