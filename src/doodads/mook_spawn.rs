//! How an enemy enters the level: on its feet, thrown, or under a canopy.

use bevy::prelude::*;

use super::mook_kinds::MookKind;
use super::mook_mind::{Mind, Nature};
use super::mooks::{Mook, MookExtra, MookGun, MookParachute};
use super::{DoodadSprites, Z_ENEMY};
use crate::alien_ai;
use crate::boomer::{self, Wobble};
use crate::dogs::CorpseEater;
use crate::hell_brute::Brute;
use crate::level::{Doodad, LevelData};
use crate::lost_soul::LostSoul;
use crate::player::SPRITE_OFFSET_Y;
use crate::scout::enlist;

/// Exact `Map.PlaceDoodad` (`Map.cs:5312-5343`) Mook variation mapping +
/// deterministic `MapData` probability roll when `variation < 0`.
pub(super) fn pick_mook_kind(d: &Doodad, level: &LevelData) -> MookKind {
    match d.variation {
        0 => return MookKind::Regular,
        1 => return MookKind::Suicide,
        2 => return MookKind::RiotShield,
        3 => return MookKind::BigGuy,
        4 => return MookKind::Scout,
        5 => return MookKind::Dog,
        7 => return MookKind::Grenadier,
        8 => return MookKind::Bazooka,
        9 => return MookKind::Jetpack,
        12 => return MookKind::Skinless,
        14 => return MookKind::JetpackBazooka,
        15 => return MookKind::Snake,
        23 => return MookKind::SuicideBig,
        _ => {}
    }
    let roll = (d.variant_index(1000) as f32) / 1000.0;
    if level.meta.suicide_mook_prob > 0.0 && roll < level.meta.suicide_mook_prob {
        MookKind::Suicide
    } else if level.meta.big_mook_prob > 0.0
        && roll < level.meta.suicide_mook_prob + level.meta.big_mook_prob
    {
        MookKind::BigGuy
    } else {
        MookKind::Regular
    }
}

static MOOK_Z_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Spawns a Mook (`Regular`, `Suicide`, `RiotShield`, `BigGuy`, or `Dog`),
/// optionally dropping in under a visible `Parachute` canopy.
pub fn spawn_mook_entity(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    kind: MookKind,
    parachute: bool,
    alerted: bool,
) -> Entity {
    spawn_mook_with_vel(
        commands,
        sprites,
        feet,
        Vec2::ZERO,
        kind,
        parachute,
        alerted,
    )
}

/// The middle of the canopy over the feet of an enemy or a villager.
pub(crate) const MOOK_CANOPY: f32 = 17.7;

/// The canopy over an enemy.
pub(crate) fn spawn_parachute(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    owner: Entity,
    at: &Transform,
) -> Entity {
    let over = Vec3::new(0.0, MOOK_CANOPY - SPRITE_OFFSET_Y, -0.002);
    let at = Transform::from_translation(at.translation + over);
    let canopy = (canopy_sprite(sprites), at, MookParachute { owner });
    commands.spawn(canopy).id()
}

pub(crate) fn canopy_sprite(sprites: &DoodadSprites) -> Sprite {
    Sprite {
        image: sprites.mook_parachute.clone(),
        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
        custom_size: Some(Vec2::splat(32.0)),
        ..default()
    }
}

/// Spawns a Mook with an explicit initial velocity (used by `TankMookLauncher`).
pub fn spawn_mook_with_vel(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    vel: Vec2,
    kind: MookKind,
    parachute: bool,
    alerted: bool,
) -> Entity {
    let gun_sheet = match kind {
        MookKind::RiotShield => &sprites.mook_shield,
        MookKind::BigGuy => &sprites.mook_big_gun,
        MookKind::HellBigGuy => &sprites.hell_brute_gun,
        MookKind::Bazooka | MookKind::JetpackBazooka => &sprites.mook_bazooka_gun,
        MookKind::Skinless => &sprites.mook_skinless_gun,
        MookKind::Undead => &sprites.mook_undead_gun,
        _ => &sprites.mook_gun,
    };
    let (frame_w, frame_h, offset_y) = kind.frame_dims();
    let seq = MOOK_Z_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 500;
    let z_body = Z_ENEMY + (seq as f32) * 0.004;
    let body = commands
        .spawn((
            Sprite {
                image: sprites.body(kind).clone(),
                rect: Some(Rect::new(0.0, 0.0, frame_w, frame_h)),
                custom_size: Some(Vec2::new(frame_w, frame_h)),
                ..default()
            },
            Transform::from_xyz(feet.x, feet.y + offset_y, z_body),
        ))
        .id();
    let (gun_w, gun_x) = kind.gun_dims();
    let gun_vis = if kind.has_gun_sprite() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    let gun_row = if kind.is_trooper() { 2.0 } else { 0.0 };
    let gun = commands
        .spawn((
            Sprite {
                image: gun_sheet.clone(),
                rect: Some(Rect::new(
                    0.0,
                    gun_row * 32.0,
                    gun_w,
                    (gun_row + 1.0) * 32.0,
                )),
                custom_size: Some(Vec2::new(gun_w, 32.0)),
                ..default()
            },
            Transform::from_xyz(feet.x + gun_x, feet.y + offset_y, z_body + 0.002),
            gun_vis,
            MookGun,
        ))
        .id();
    let at = Transform::from_xyz(feet.x, feet.y + offset_y, z_body);
    let para_entity = parachute.then(|| spawn_parachute(commands, sprites, body, &at));
    let mook = Mook {
        vel,
        facing: if vel.x.abs() > 1.0 {
            vel.x.signum()
        } else {
            -1.0
        },
        grounded: !parachute && vel.y.abs() < 1.0,
        frame: 0,
        frame_counter: 0.0,
        gun_frame: 0,
        fire_timer: match Nature::of(kind, false) {
            Some(_) => 0.0,
            None if alerted => 0.3,
            None => 0.6,
        },
        fire_anim: 0.0,
        alive: true,
        gun,
        stun: 0.0,
    };
    commands.entity(body).insert((
        mook,
        MookExtra {
            kind,
            hp: kind.health(),
            has_shield: kind == MookKind::RiotShield,
            roused: alerted && kind == MookKind::AlienMelter,
            jetpack_y: if kind.is_hoverer() {
                feet.y + 48.0
            } else {
                0.0
            },
            parachute: para_entity,
            was_grounded: !parachute && kind != MookKind::AlienMosquito,
            fall_start_y: feet.y,
            fall_count: 0,
            mind: if alerted {
                Mind::roused()
            } else {
                Mind::default()
            },
            ..Default::default()
        },
    ));
    if matches!(kind, MookKind::Dog | MookKind::HellDog) {
        commands.entity(body).insert(CorpseEater::default());
    }
    if kind == MookKind::Scout {
        enlist(commands, sprites, body, at.translation);
    }
    alien_ai::enlist(commands, kind, body, feet, alerted);
    if kind == MookKind::HellBigGuy {
        commands.entity(body).insert(Brute::new(kind.health()));
    }
    if kind == MookKind::LostSoul {
        commands
            .entity(body)
            .insert(LostSoul::new(kind.health(), alerted));
    }
    if kind.is_boomer() {
        commands
            .entity(body)
            .insert((Wobble::new(kind.health()), boomer::anchor()));
    }
    body
}
