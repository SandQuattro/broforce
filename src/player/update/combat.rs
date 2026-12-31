//! Per-frame special press/release dispatch and primary weapon firing
//! (`RunGun` + `RunFiring`).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::BroDef;
use crate::audio::{Sfx, emit_sfx, weapon_sfx};
use crate::input::PlayerInput;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::ziplines::Ride;

use super::super::bros::{
    self, BroCtx, anderbro, ash, boondock, brade, brobocop, brochete, brodell, brohard, broinblack,
    brominator, brommando, broracus, dredd, indiana, macbrover, rambro, snake,
};
use super::super::specials::execute_special_release;
use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::*;
use super::FrameStats;
use super::motion::MovementOutcome;

pub(super) struct FiringOutcome {
    pub(super) gun_ready: bool,
    pub(super) fire: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn dispatch_special_press(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &TerrainGrid,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    rng: &mut u32,
    pos: Vec2,
    stats: &FrameStats,
    melee_active: bool,
) -> BroSpecialKind {
    // --- Special attack (PressSpecial / AnimateSpecial). ---
    let skind = special_kind(def);
    let can_use_special = (skind != BroSpecialKind::Grenade || def.special.class != "None")
        && !(def.id == 10 && stats.metal_on)
        && !stats.brobocop_targeting;
    let retriggered = fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.retriggered_this_frame))
        .unwrap_or(false);
    let has_pocketed = fb
        .buffs
        .as_deref()
        .is_some_and(|b| !b.pocketed_specials.is_empty());
    if input.special_just_pressed
        && !retriggered
        && !player.using_special
        && !melee_active
        && has_pocketed
        && !stats.brobocop_targeting
    {
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.using_pocketed_special = b.pocketed_specials.last().copied();
        }
        player.using_special = true;
        player.special_thrown = false;
        player.frame = 0;
        player.frame_counter = 0.0;
        player.frame_rate = SPECIAL_FRAME_RATE;
    } else if input.special_just_pressed
        && !retriggered
        && !player.using_special
        && !melee_active
        && player.special_ammo > 0
        && can_use_special
    {
        if skind == BroSpecialKind::IndianaRevolver {
            indiana::fire_magnum_special(commands, player, def, sprites, fb, rng, pos);
        } else if def.id == 5 {
            macbrover::throw_turkey_special(commands, player, def, sprites, grid, input, fb, pos);
        } else if def.id == 6 {
            brade::try_start_dash(player, fb, pos);
        } else if def.id == 16
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            brochete::start_machete_spray(player, b, input);
        } else {
            player.using_special = true;
            player.special_thrown = false;
            player.frame = 0;
            player.frame_counter = 0.0;
            player.frame_rate = SPECIAL_FRAME_RATE;
        }
    }
    skind
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_primary_firing(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    real_input: &PlayerInput,
    input: &PlayerInput,
    mut life: Option<&mut PlayerLife>,
    rng: &mut u32,
    stats: &FrameStats,
    melee_active: bool,
    moved: &mut MovementOutcome,
    ride: Option<Ride>,
    t: f32,
) -> FiringOutcome {
    let brade_dashing = moved.brade_dashing;
    let anderbro_airdash = moved.anderbro_airdash;
    let new_pos = &mut moved.new_pos;
    // --- Firing (BroBase.Update order: RunGun, then RunFiring). ---
    if def.id == 16 {
        brochete::tick_run_gun(commands, player, def, sprites, fb, rng, *new_pos, t);
    } else if player.wall_dir == 0 {
        player.gun_counter += t;
        while player.gun_counter > GUN_ANIM_STEP {
            player.gun_counter -= GUN_ANIM_STEP;
            if player.gun_frame > 0 {
                player.gun_frame -= 1;
                // `BroHard.RunGun`, `SnakeBroskin` & `BoondockBro`: back-gun frames 6->5->4 skip 3 straight back to 0!
                if matches!(def.id, 4 | 9 | 15) && player.gun_frame == 3 {
                    player.gun_frame = 0;
                }
            }
        }
    }
    let gun_ready = !player.using_special
        && !melee_active
        && !stats.remote_steering
        && !stats.brobocop_targeting
        && !brade_dashing
        && !anderbro_airdash;
    // `RunFiring` checks neither ladders nor walls: bros shoot while climbing.
    let fire = gun_ready && input.fire_held;
    let is_minigun = def.id == 10;
    let is_brobocop = def.id == 11;

    let primary_handled = {
        let mut ctx = BroCtx {
            commands,
            player,
            def,
            sprites,
            grid,
            fb,
            input: real_input,
            life: life.as_deref_mut(),
            rng,
            pos: *new_pos,
            t,
        };
        let ok = bros::run_primary(&mut ctx);
        *new_pos = ctx.pos;
        ok
    };

    if primary_handled {
        // Handled by per-bro primary hook.
    } else if is_minigun {
        brominator::run_minigun_firing(
            commands,
            player,
            def,
            sprites,
            fb,
            input,
            rng,
            *new_pos,
            fire,
            stats.fire_rate,
            stats.metal_on,
            t,
        );
    } else if is_brobocop {
        brobocop::run_auto9_firing(
            commands, player, def, sprites, fb, input, rng, *new_pos, fire, gun_ready, t,
        );
    } else if def.id == 13 {
        ash::run_boomstick_firing(
            commands,
            player,
            def,
            sprites,
            fb,
            rng,
            *new_pos,
            fire,
            stats.fire_rate,
            gun_ready,
            t,
        );
    } else {
        if fire && (!player.was_fire || input.fire_just_pressed) {
            player.fire_counter = stats.fire_rate - GUN_ANIM_STEP;
        }
        let mut shots_to_fire = 0usize;
        if def.id == 12 {
            // `IndianaBrones.RunFiring`: one crack per press.
            shots_to_fire = usize::from(fire && !player.was_fire);
        } else if fire {
            player.fire_counter += t;
            while player.fire_counter >= stats.fire_rate {
                player.fire_counter -= stats.fire_rate;
                shots_to_fire += 1;
            }
        }
        for _ in 0..shots_to_fire {
            player.gun_frame = 3; // FireWeapon: gunFrame = 3, SetGunSprite(3, 0)
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
            let jitter_y = spread_next(rng) * 0.12; // ±2.4 px muzzle jitter
            let mut pdef = def.projectile;
            let is_noisy = pdef.class == "NoisyCricket";
            let is_plasma = pdef.class == "PlasmaBullet";

            let origin = if is_noisy {
                *new_pos + Vec2::new(player.facing * 14.0, if player.ducking { 6.5 } else { 9.5 })
            } else {
                *new_pos + Vec2::new(player.facing * 10.0, muzzle_y + jitter_y)
            };

            if def.id == 0 {
                rambro::fire_m60(commands, player, def, sprites, fb, rng, *new_pos);
                continue;
            }

            if def.id == 1 {
                brommando::fire_rpg(commands, player, def, sprites, fb, *new_pos);
                continue;
            }

            if def.id == 3 {
                brodell::fire_shotgun(commands, player, def, sprites, fb, rng, *new_pos);
                continue;
            }

            if def.id == 4 {
                brohard::fire_dual_smg(commands, player, def, sprites, fb, rng, *new_pos);
                continue;
            }

            if def.id == 15 {
                boondock::fire_dual_pistols(commands, player, def, sprites, fb, rng, *new_pos);
                continue;
            }

            if def.id == 16
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                brochete::start_primary_throw(player, b);
                continue;
            }

            if def.id == 6 {
                brade::start_katana_slash(commands, player, grid, fb, *new_pos);
                continue;
            }

            if def.id == 5 {
                macbrover::fire_dynamite(commands, player, def, sprites, grid, input, fb, *new_pos);
                continue;
            }

            if def.id == 7 {
                let parity = fb
                    .buffs
                    .as_deref_mut()
                    .map(|b| {
                        b.dredd_shot_parity = b.dredd_shot_parity.wrapping_add(1);
                        b.dredd_shot_parity
                    })
                    .unwrap_or(0);
                dredd::fire_lawgiver(commands, player, def, sprites, fb, *new_pos, parity);
                continue;
            }

            if def.id == 8 {
                broinblack::fire_noisy_cricket(commands, player, def, sprites, fb, *new_pos);
                continue;
            }

            if def.id == 9 {
                snake::fire_silenced_smgs(commands, player, def, sprites, fb, rng, *new_pos);
                continue;
            }

            if def.id == 12 {
                indiana::start_whip_windup(player, fb);
                continue;
            }

            if def.id == 14 && ride.is_some() {
                anderbro::dash_off_cable(&mut BroCtx {
                    commands,
                    player,
                    def,
                    sprites,
                    grid,
                    fb,
                    input,
                    life: life.as_deref_mut(),
                    rng,
                    pos: *new_pos,
                    t,
                });
                continue;
            }

            if def.id == 14 {
                anderbro::start_kungfu_punch(commands, player, grid, fb, *new_pos);
                continue;
            }

            if def.id == 2 {
                broracus::fire_flamethrower(commands, player, def, sprites, fb, rng, *new_pos);
                continue;
            }

            if def.id == 14 {
                // Anderbro (`Nebro.FireWeapon`): kung-fu melee punch wave + bullet deflection
                // + mid-air forward punch air-dash!
                pdef.life = 0.085;
                pdef.damage = 5;
                pdef.max_penetrations = 4;
                pdef.affect_scenery = true;
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.24;
                }
                if !player.grounded {
                    player.vel.x = player.facing * 175.0;
                    player.vel.y = player.vel.y.max(40.0);
                }
            } else if def.id == 6 {
                // Brade (`Blade.FireWeapon`): katana slash deflects enemy bullets + brief boost!
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.22;
                }
                player.vel.x = (player.vel.x + player.facing * 45.0).clamp(-180.0, 180.0);
            }

            let image = sprites.projectile.clone();
            let bullet_vel = match def.id {
                1 => Vec2::new(player.facing * 150.0, 0.0), // Brommando RPG
                3 | 13 => Vec2::new(player.facing * 300.0, spread_next(rng) * 0.5),
                4 => Vec2::new(player.facing * 450.0, spread_next(rng) * 1.4),
                5 => Vec2::new(player.facing * 100.0 + player.vel.x * 0.7, 105.0),
                6 => Vec2::new(player.facing * 250.0, 0.0),
                7 => Vec2::new(player.facing * 320.0, spread_next(rng) * 0.5),
                8 => Vec2::new(player.facing * 700.0, 0.0), // NoisyCricket
                9 => Vec2::new(player.facing * 300.0, spread_next(rng) * 2.2),
                14 => Vec2::new(player.facing * 240.0, 0.0), // Anderbro punch
                16 => Vec2::new(player.facing * 270.0, 0.0), // Machete
                _ => Vec2::new(player.facing * BULLET_SPEED, spread_next(rng) * 1.35),
            };
            let pierce = match pdef.class {
                "BulletSnakeBroskin" | "BulletShockWave" | "None" => {
                    pdef.max_penetrations.max(1) as i32
                }
                "FlameShotgunProjectile" => 6,
                _ => {
                    if def.id == 14 {
                        pdef.max_penetrations.max(3) as i32
                    } else {
                        1
                    }
                }
            };
            let (spawn_pos, vel, color) = if is_noisy || is_plasma || def.id == 14 {
                (origin, bullet_vel, Color::NONE)
            } else if pdef.sprite.is_some() {
                (origin, bullet_vel, Color::WHITE)
            } else {
                (
                    *new_pos + Vec2::new(player.facing * 8.0, 6.0),
                    Vec2::ZERO,
                    Color::NONE,
                )
            };
            let facing_left = player.facing < 0.0;
            spawn_primary_shot(
                commands,
                spawn_pos,
                vel,
                pdef,
                pierce,
                image.clone(),
                color,
                facing_left,
            );
            // Weapon recoil impulses matching original C# `FireWeapon` / `UseFire`:
            if is_noisy {
                player.vel.y = (player.vel.y + 150.0).min(260.0);
                player.vel.x = (player.vel.x - player.facing * 185.0).clamp(-260.0, 260.0);
                player.grounded = false;
            }
            let shot_sfx = if def.id == 14 {
                Sfx::Melee
            } else {
                match weapon_sfx(pdef.class, def.id) {
                    Sfx::Rifle => Sfx::BroPrimary,
                    other => other,
                }
            };
            emit_sfx(&mut fb.sfx, shot_sfx);
            // Brass shell casings for bullet/shotgun weapons.
            if matches!(def.id, 0 | 3) {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::ShellCasing {
                        pos: origin - Vec2::new(player.facing * 6.0, 0.0),
                        facing: player.facing,
                    },
                );
            }
            if is_noisy {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyMuzzleKick {
                        pos: origin,
                        facing: player.facing,
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyBeamSegment {
                        pos: origin + Vec2::new(player.facing * 8.0, 0.0),
                        frame_time: 0.025,
                    },
                );
            } else if is_plasma {
                emit_vfx(&mut fb.vfx, VfxEvent::PlasmaTrail { pos: origin });
            } else if pdef.sprite.is_some() && !matches!(def.id, 5 | 6 | 14 | 16) {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: player.facing,
                    },
                );
            }
            if matches!(def.id, 3 | 13) {
                // Shotgun bros (`BrodellWalker`, `AshBrolliams`):
                // authentic 5-pellet cone!
                let base_spd = 300.0;
                for (spd_m, vy) in [
                    (0.93_f32, -50.0_f32),
                    (0.96, -24.0),
                    (0.96, 24.0),
                    (0.93, 50.0),
                ] {
                    let pel_vel = Vec2::new(
                        player.facing * (base_spd * spd_m),
                        vy + spread_next(rng) * 0.5,
                    );
                    spawn_primary_shot(
                        commands,
                        origin,
                        pel_vel,
                        pdef,
                        pierce,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
            }
        }
    }
    player.was_fire = fire;

    if def.id == 12 {
        indiana::tick_whip_windup(commands, player, grid, fb, input, *new_pos, t);
    }

    FiringOutcome { gun_ready, fire }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn run_special_release(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    real_input: &PlayerInput,
    input: &PlayerInput,
    mut life: Option<&mut PlayerLife>,
    rng: &mut u32,
    skind: BroSpecialKind,
    new_pos: &mut Vec2,
    world_w: f32,
    t: f32,
) {
    let special_handled = {
        let mut ctx = BroCtx {
            commands,
            player,
            def,
            sprites,
            grid,
            fb,
            input: real_input,
            life: life.as_deref_mut(),
            rng,
            pos: *new_pos,
            t,
        };
        let ok = bros::run_special(&mut ctx);
        *new_pos = ctx.pos;
        ok
    };
    if !special_handled {
        execute_special_release(
            commands, player, def, sprites, fb, input, life, skind, new_pos, world_w,
        );
    }
}
