//! Enemy weapon firing (minigun, grenadier throw, bazooka rocket, rifle) and gun
//! sprite positioning/visibility/lowering for [`super::update_mooks`].

use bevy::prelude::*;

use super::ai::{BehaviorDecision, Mark, StatusTick};
use super::animate::AnimResult;
use super::{Mook, MookExtra, MookGun, MookParachute};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::blindness::Stray;
use crate::doodads::enemy_bullets::{ENEMY_BULLET_LIFE, ENEMY_BULLET_SPEED, EnemyBullet};
use crate::doodads::evil_grenades;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::{DoodadSprites, Z_ENEMY_BULLET, nearest};
use crate::player::{Player, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vehicles::is_near;
use crate::vfx::{VfxEvent, emit_vfx};

/// Ticks weapon fire cooldowns, spawns projectiles, and updates the gun child sprite.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_weapons(
    grid: &TerrainGrid,
    sprites: &DoodadSprites,
    view: Option<&Transform>,
    elapsed: f32,
    dt: f32,
    is_hard: bool,
    marks: &[Mark],
    entity: Entity,
    pos: Vec2,
    status: StatusTick,
    decision: &BehaviorDecision,
    anim: &AnimResult,
    is_on_guard: bool,
    mook: &mut Mook,
    mut extra: Option<&mut MookExtra>,
    commands: &mut Commands,
    gun_q: &mut Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (
            With<MookGun>,
            Without<Mook>,
            Without<MookParachute>,
            Without<Player>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let StatusTick {
        burning,
        panicking,
        dancing,
        stunned,
        is_blind,
    } = status;
    let kind = decision.kind;

    // `RunGun`.
    if mook.gun_frame > 0 {
        mook.fire_anim += dt;
        if mook.fire_anim > 0.0334 {
            mook.fire_anim -= 0.0334;
            mook.gun_frame -= 1;
        }
    }

    let jetpack_busy = extra
        .as_deref()
        .is_some_and(|ex| ex.jetpack_spiral.is_busy());
    let can_fight = !(stunned || dancing || panicking || burning || jetpack_busy);
    let shoots = if let Some(nature) = &decision.nature {
        // `UseFire`: `IsItVisible` and `IsItSortOfVisible`.
        let (height, margin) = match kind {
            MookKind::BigGuy => (8.0, Vec2::new(6.0, 13.0)),
            MookKind::Bazooka => (8.0, Vec2::new(4.0, 8.0)),
            _ => (0.0, Vec2::ZERO),
        };
        let at = pos + Vec2::Y * height;
        let is_in_picture = view.is_none_or(|view| is_near(view, at, margin));
        let holds = can_fight && decision.deed.is_some_and(|deed| deed.fires);
        let delay = &mut mook.fire_timer;
        nature.has_gun()
            && extra.as_deref_mut().is_some_and(|ex| {
                let trigger = (holds, is_in_picture);
                ex.reflexes.pull(kind, trigger, delay, dt)
            })
    } else if kind == MookKind::AlienMosquito && decision.alert && can_fight {
        mook.fire_timer -= dt;
        let shoots = mook.fire_timer <= 0.0;
        if shoots {
            mook.fire_timer = if is_hard { 0.63 } else { 0.9 };
        }
        shoots
    } else {
        mook.fire_timer = mook.fire_timer.max(0.35);
        false
    };
    if shoots {
        if kind == MookKind::BigGuy {
            // `MookBigGuy`: rapid `0.07 s` minigun stream (`400 px/s`,
            // `ySpeed = random(-15..+30)`, brass shell ejection).
            if mook.gun_frame <= 1 {
                mook.gun_frame = 3;
            }
            let muzzle = pos + Vec2::new(mook.facing * 17.0, 9.0);
            let spread_y = ((mook.frame as f32 * 37.0 + pos.x * 0.7).sin() * 22.5) + 7.5;
            let mut shot = commands.spawn((
                EnemyBullet {
                    vel: Vec2::new(mook.facing * ENEMY_BULLET_SPEED, spread_y),
                    life: ENEMY_BULLET_LIFE,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(13.0)),
                    color: Color::srgb(1.0, 0.72, 0.30),
                    flip_x: mook.facing < 0.0,
                    ..default()
                },
                Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
            ));
            if is_blind {
                shot.insert(Stray(entity));
            }
            emit_sfx(sfx, Sfx::Rifle);
            emit_vfx(
                vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: mook.facing,
                },
            );
            emit_vfx(
                vfx,
                VfxEvent::ShellCasing {
                    pos: muzzle - Vec2::new(mook.facing * 6.0, 0.0),
                    facing: mook.facing,
                },
            );
        } else if kind == MookKind::Grenadier {
            let seen = extra.as_deref().and_then(|ex| ex.mind.seen_hero());
            let heroes = marks.iter().map(|mark| mark.feet);
            let hero = seen.and_then(|at| nearest(heroes, at));
            let luck = crate::hanging::chance(elapsed + pos.x);
            evil_grenades::throw(commands, grid, pos, mook.facing, hero, luck);
            emit_sfx(sfx, Sfx::GrenadierThrow);
        } else if kind == MookKind::Bazooka {
            // `MookBazooka`: fires `100 px/s` RPG rocket (`fireDelay = 1.4 s`, `-40` recoil).
            mook.gun_frame = 3;
            if let Some(ex) = extra.as_deref_mut() {
                ex.blast_x = -40.0 * mook.facing;
            }
            let muzzle = pos + Vec2::new(mook.facing * 12.0, 8.0);
            let vel = Vec2::new(mook.facing * 100.0, 0.0);
            let wobble = crate::hanging::chance(elapsed + muzzle.x);
            let knows = (extra.as_deref()).is_some_and(|ex| ex.mind.knows_hero());
            let launch = if knows {
                crate::enemies::EnemyRocket::seeking
            } else {
                crate::enemies::EnemyRocket::unaimed
            };
            launch(vel, wobble).launch(
                commands,
                sprites.enemy_rocket.clone(),
                muzzle.extend(Z_ENEMY_BULLET + 0.1),
            );
            emit_sfx(sfx, Sfx::Rocket);
            emit_vfx(
                vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: mook.facing,
                },
            );
        } else {
            mook.gun_frame = 3;
            let muzzle = pos + Vec2::new(mook.facing * 10.0, 8.0);
            let mut shot = commands.spawn((
                EnemyBullet {
                    vel: Vec2::new(mook.facing * ENEMY_BULLET_SPEED, 0.0),
                    life: ENEMY_BULLET_LIFE,
                },
                Sprite {
                    image: sprites.bullet.clone(),
                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(12.0)),
                    color: Color::srgb(1.0, 0.55, 0.45),
                    flip_x: mook.facing < 0.0,
                    ..default()
                },
                Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
            ));
            if is_blind {
                shot.insert(Stray(entity));
            }
            emit_sfx(sfx, Sfx::Rifle);
            emit_vfx(
                vfx,
                VfxEvent::MuzzleFlash {
                    pos: muzzle,
                    facing: mook.facing,
                },
            );
        }
    }

    if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.get_mut(mook.gun) {
        let (gun_w, gun_x) = kind.gun_dims();
        let lift = match mook.vel.y {
            _ if !anim.airborne => 0.0,
            y if y > 20.0 => 0.0,
            y if y < -55.0 => 2.0,
            _ => 1.0,
        };
        gun_tf.translation.x = pos.x + mook.facing * gun_x;
        gun_tf.translation.y = pos.y + SPRITE_OFFSET_Y + lift;
        gun_sprite.flip_x = mook.facing < 0.0;
        let running = anim.moving && mook.grounded;
        // `DeactivateGun`: the arms of these frames are in the body sheet.
        let hidden = !kind.has_gun_sprite()
            || anim.raised_hands
            || anim.hides_gun
            || dancing
            || kind == MookKind::RiotShield && extra.as_deref().is_some_and(|e| !e.has_shield)
            || kind == MookKind::Skinless && decision.alert && running;
        *gun_vis = if hidden {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
        // `MookTrooper.SetGunSprite`.
        let lowering = match extra {
            Some(ex) if kind.is_trooper() => {
                if mook.gun_frame > 0 {
                    ex.gun_lowering = 7;
                } else if !(decision.alert || is_on_guard || stunned) {
                    ex.gun_lowering = 0;
                } else if (decision.alert || is_on_guard) && anim.frame_changed {
                    ex.gun_lowering = (ex.gun_lowering + 1).min(7);
                }
                ex.gun_lowering
            }
            _ => 7,
        };
        let run_col = if running { mook.frame.max(0) % 8 } else { 0 };
        let (gun_col, gun_row) = if kind == MookKind::RiotShield {
            (0, 0)
        } else if mook.gun_frame > 0 {
            (mook.gun_frame, 0)
        } else {
            match lowering {
                0 => (run_col, 2),
                1..=6 => (lowering, 3),
                _ => (run_col, i32::from(running)),
            }
        };
        let corner = Vec2::new(gun_col as f32 * gun_w, gun_row as f32 * 32.0);
        gun_sprite.rect = Some(Rect::from_corners(corner, corner + Vec2::new(gun_w, 32.0)));
    }
}
