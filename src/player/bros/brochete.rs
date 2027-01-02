//! **Brochete (`id = 16`)** — 1-to-1 parity module matching `Brochete.cs`,
//! `BrocheteMachete.cs`, and serialized `Brochete.prefab` / `Brochete Machete.prefab`
//! / `Brochete Machete Spray.prefab` in `Assembly-CSharp.dll`.
//!
//! - **Primary (`Brochete.UseFire` + `RunGun` + `SetGunPosition`):**
//!   - `UseFire()` sets `gunFrame = 9` (with `fireDelay = 0.42 s` on even throws,
//!     and tap-to-throw bypass when `gunFrame <= 3`).
//!   - `RunGun()` decays `gunFrame` `9 -> 0` @ `0.0334 s` (`+0.025 s` throw pause)
//!     and flings **TWO machetes per swing**: on **`gunFrame == 7`** and **`gunFrame == 3`**
//!     from `(X + 10*dir, Y + 8 + Random(0..3))` at `270 px/s`, `life = 0.50 s`, `damage = 4`.
//!   - Gun sprite has Brochete's authentic `+5 px` horizontal offset (`SetGunPosition`).
//! - **Impaling Machetes (`BrocheteMachete.cs`):**
//!   - Non-heavy `Mook`s hit by a machete are **impaled** (`life += 0.20 s`, stunned/blinded,
//!     carried forward at `(machete.x + 3*dir, machete.y - 8)` with blood burst & `0.3` shake).
//!   - When the machete hits a wall or expires (`Unimpale`), the pinned Mook takes
//!     **`unimpalementDamage = 8`**! Heavy enemies (`MookBigGuy`,
//!     `PureEvil`) take direct `damage = 4`.
//! - **Special (`Brochete.PressSpecial` + `AnimateSpecial4Frame` + `UseSpecial`, `special_ammo = 3`):**
//!   - Suspends Brochete in mid-air (`xI = 0, yI = 0`) and hides the gun while flinging
//!     **`knifeSprayCount = 6` cycles × 2 = 14 super-machetes** (`Brochete Machete Spray`,
//!     `400 px/s`, `life = 0.44 s`, `damage = 4`, `superMachete = true` with `12 px`
//!     fading blade afterimages!).
//!   - **Live 8-way steering (`GetKnifeSprayAngle` + `LerpAngle(..., 0.33f)`):** holding
//!     directions smoothly sweeps the spray across all 8 angles with exact oscillating fan
//!     spread (`-13.25° + 7.5°*(n%3) + 2.5°*(n%6)`) and 5 directional body sprite sets on
//!     `row 7` (`cols 0..3` horiz, `4..7` diag-up, `8..11` up, `12..15` diag-down, `16..19` down).
//! - **Custom Melee (`Brochete.StartCustomMelee` + `AnimateCustomMelee` + `PerformDisembowelAttack`,
//!   `meleeType = 2`):**
//!   - `row 8 cols 25..=31`, `2.0×` speed forward lunge on frames `2..=3`, dramatic pause on
//!     frames `3` & `4`, **`25 dmg` disembowelment gib** on Mooks (`4 dmg` on heavy/bosses)
//!     + `84 px` Mook panic + `TryMeleeTerrain` (`2 dmg`), combo follow-up & Fire cancel.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::{PlayerSprites, bro_defs::BroDef};
use crate::audio::{Sfx, Voices, emit_sfx, emit_voice};
use crate::beheading::Victim;
use crate::coop::{PlayerSlot, slot_of};
use crate::cutscene::CutsceneState;
use crate::doodads::{DoodadSprites, Mook, MookExtra, fell_mook};
use crate::flow::MissionFail;
use crate::gore;
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{CellDamageResult, TerrainGrid, strike_terrain_cell};
use crate::undead_bomber::Fuse;
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

use super::super::{
    ActiveSpecialBuffs, Bullet, Flee, GUN_ANIM_STEP, Player, PlayerFeedback, SPRITE_OFFSET_Y,
    Z_BULLET, emit_panic,
};

/// `Brochete.prefab` & `Brochete.cs` constants.
pub(crate) const KNIFE_SPEED: f32 = 270.0;
pub(crate) const KNIFE_SPRAY_SPEED: f32 = 400.0;
pub(crate) const KNIFE_SPRAY_COUNT: u8 = 6;
pub(crate) const PRIMARY_LIFE: f32 = 0.50;
pub(crate) const SPRAY_LIFE: f32 = 0.44;
pub(crate) const MACHETE_DAMAGE: i32 = 4;
pub(crate) const UNIMPALE_DAMAGE: i32 = 8;
pub(crate) const IMPALE_LIFE_BONUS: f32 = 0.20;
pub(crate) const SUPER_TRAIL_DIST: f32 = 12.0;
pub(crate) const GUN_X_OFFSET: f32 = 5.0;

pub(crate) const SPRAY_FRAME_RATE: f32 = 0.0334;
pub(crate) const SPRAY_FAST_RATE: f32 = 0.020;

/// `Brochete.StartCustomMelee` / `PerformDisembowelAttack` constants.
pub(crate) const MELEE_FRAME_RATE: f32 = 0.0334;
pub(crate) const DISEMBOWEL_DAMAGE: i32 = 25;
pub(crate) const MELEE_TERRAIN_DAMAGE: i32 = 2;
pub(crate) const MELEE_LUNGE_MULT: f32 = 2.0;

/// Attached to every machete thrown by Brochete (`BrocheteMachete.cs`).
#[derive(Component, Debug)]
pub struct MacheteProjectile {
    pub super_machete: bool,
    pub last_trail_pos: Vec2,
    pub impaled: Option<Entity>,
    pub unimpale_damage: i32,
}

/// Attached to a `Mook` currently pinned onto a flying `MacheteProjectile`.
#[derive(Component, Debug)]
pub struct MacheteImpaled {
    pub machete: Entity,
    pub dir: f32,
    pub carry_vel: Vec2,
    pub unimpale_damage: i32,
}

/// Fading blade ghost left every `12 px` behind a `superMachete` (`BrocheteMachete.RunTrail`).
#[derive(Component, Debug)]
pub struct MacheteAfterimage {
    pub life: f32,
    pub max_life: f32,
}

fn next_unit(rng: &mut u32) -> f32 {
    if *rng == 0 {
        *rng = 0xB40C_4E7E;
    }
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    ((*rng >> 8) as f32) / ((1u32 << 24) as f32)
}

pub(crate) fn spawn_machete(
    commands: &mut Commands,
    def: &BroDef,
    sprites: &PlayerSprites,
    origin: Vec2,
    vel: Vec2,
    super_machete: bool,
) {
    let mut pdef = def.projectile;
    pdef.damage = MACHETE_DAMAGE;
    pdef.life = if super_machete {
        SPRAY_LIFE
    } else {
        PRIMARY_LIFE
    };
    pdef.max_penetrations = 1;
    let image = if super_machete {
        sprites
            .special
            .clone()
            .or_else(|| sprites.projectile.clone())
            .unwrap_or_default()
    } else {
        sprites.projectile.clone().unwrap_or_default()
    };
    let angle = if vel.x >= 0.0 {
        vel.y.atan2(vel.x.max(0.01))
    } else {
        (-vel.y).atan2(-vel.x)
    };
    commands.spawn((
        Bullet {
            vel,
            life: pdef.life,
            anim_time: 0.0,
            def: pdef,
            pierce_left: 1,
            hit_cooldown: 0.0,
        },
        MacheteProjectile {
            super_machete,
            last_trail_pos: origin,
            impaled: None,
            unimpale_damage: UNIMPALE_DAMAGE,
        },
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
            custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
            // `BrocheteMachete.png` is authored pointing left (-X), so flying right
            // (`vel.x >= 0`) flips X to put the sharp blade tip leading!
            flip_x: vel.x >= 0.0,
            ..default()
        },
        Transform::from_xyz(origin.x, origin.y, Z_BULLET)
            .with_rotation(Quat::from_rotation_z(angle)),
    ));
}

/// `Brochete.UseFire`: kicks off the 9-frame double-throw gun swing (`gunFrame = 9`).
/// Actual machetes release inside `tick_run_gun` at `gunFrame == 7` and `gunFrame == 3`!
pub(crate) fn start_primary_throw(player: &mut Player, b: &mut ActiveSpecialBuffs) {
    player.gun_frame = 9;
    player.gun_counter = 0.0;
    if b.brochete_fire_count.is_multiple_of(2) {
        player.fire_counter = -0.23; // ~0.42s delay on alternating cycles
    }
}

/// `Brochete.RunGun`: steps `gunFrame` `9 -> 0` @ `0.0334 s`, flinging machetes
/// at **`gunFrame == 7`** and **`gunFrame == 3`** with `0.025 s` throw pause!
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_run_gun(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    pos: Vec2,
    t: f32,
) {
    if player.gun_frame <= 0 {
        return;
    }
    player.gun_counter += t;
    while player.gun_counter > GUN_ANIM_STEP && player.gun_frame > 0 {
        player.gun_counter -= GUN_ANIM_STEP;
        player.gun_frame -= 1;
        if player.gun_frame == 7 || player.gun_frame == 3 {
            let y_rand = (next_unit(rng) * 3.0).floor();
            let origin = Vec2::new(pos.x + player.facing * 10.0, pos.y + 8.0 + y_rand);
            spawn_machete(
                commands,
                def,
                sprites,
                origin,
                Vec2::new(player.facing * KNIFE_SPEED, 0.0),
                false,
            );
            emit_sfx(&mut fb.sfx, Sfx::Melee);
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.brochete_fire_count = b.brochete_fire_count.wrapping_add(1);
            }
            player.gun_counter -= 0.025;
        }
    }
}

fn input_spray_angle(input: &PlayerInput, facing: f32, fallback: f32, use_facing: bool) -> f32 {
    if input.move_x > 0.0 {
        if input.move_y > 0.0 {
            45.0
        } else if input.move_y < 0.0 {
            -45.0
        } else {
            0.0
        }
    } else if input.move_x < 0.0 {
        if input.move_y > 0.0 {
            135.0
        } else if input.move_y < 0.0 {
            -135.0
        } else {
            -180.0
        }
    } else if input.move_y > 0.0 {
        90.0
    } else if input.move_y < 0.0 {
        -90.0
    } else if !use_facing {
        fallback
    } else if facing > 0.0 {
        0.0
    } else {
        -180.0
    }
}

fn lerp_angle_deg(a: f32, b: f32, factor: f32) -> f32 {
    let mut delta = (b - a) % 360.0;
    if delta > 180.0 {
        delta -= 360.0;
    } else if delta < -180.0 {
        delta += 360.0;
    }
    a + delta * factor
}

/// `Brochete.PressSpecial`: suspends Brochete mid-air and begins the steerable
/// `knifeSprayCount = 6` cycle (`14` super-machetes!) flurry!
pub(crate) fn start_machete_spray(
    player: &mut Player,
    b: &mut ActiveSpecialBuffs,
    input: &PlayerInput,
) {
    let ang = input_spray_angle(input, player.facing, 0.0, true);
    b.brochete_spray_active = true;
    b.brochete_spray_left = KNIFE_SPRAY_COUNT;
    b.brochete_spray_angle = ang;
    b.brochete_spray_last_angle = ang;
    b.brochete_spray_frame = 0;
    b.brochete_spray_counter = 0.0;
    b.brochete_spray_rate = SPRAY_FRAME_RATE;
    b.brochete_spray_shot_index = -1;
    player.vel = Vec2::ZERO;
    player.using_special = true;
    player.special_thrown = true;
}

/// `Brochete.AnimateSpecial4Frame` + `UseSpecial`: steps the steerable 8-way
/// super-machete flurry, firing on `frame == 1` and `frame == 3` of each loop!
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_machete_spray(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    input: &PlayerInput,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    t: f32,
) -> bool {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return false;
    };
    if !b.brochete_spray_active {
        return false;
    }
    player.vel = Vec2::ZERO;
    b.brochete_spray_counter += t;
    while b.brochete_spray_counter >= b.brochete_spray_rate {
        b.brochete_spray_counter -= b.brochete_spray_rate;
        b.brochete_spray_frame += 1;
        if b.brochete_spray_frame == 1 || b.brochete_spray_frame == 3 {
            b.brochete_spray_shot_index += 1;
            let target = input_spray_angle(input, player.facing, b.brochete_spray_angle, false);
            b.brochete_spray_angle = lerp_angle_deg(b.brochete_spray_angle, target, 0.33);
            let n = b.brochete_spray_shot_index.max(0) as f32;
            let spread_deg =
                720.0 + b.brochete_spray_angle - 13.25 + 7.5 * (n % 3.0) + 2.5 * (n % 6.0);
            let rad = spread_deg.to_radians();
            let dir = Vec2::new(rad.cos(), rad.sin());
            let origin = Vec2::new(pos.x + dir.x * 10.0, pos.y + dir.y * 8.0 + 8.0);
            spawn_machete(
                commands,
                def,
                sprites,
                origin,
                dir * KNIFE_SPRAY_SPEED,
                true,
            );
            b.brochete_spray_last_angle = b.brochete_spray_angle;
            if dir.x.abs() > 0.15 {
                player.facing = dir.x.signum();
            }
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        }
        if b.brochete_spray_frame >= 4 && b.brochete_spray_left > 0 {
            b.brochete_spray_frame = 0;
            b.brochete_spray_left -= 1;
            b.brochete_spray_rate = SPRAY_FAST_RATE;
        }
        if b.brochete_spray_frame >= 5 {
            b.brochete_spray_active = false;
            // `AnimateSpecial4Frame` ends in `ActionState.Jumping`.
            player.on_ladder = false;
            player.using_special = false;
            player.special_thrown = false;
            player.special_ammo = player.special_ammo.saturating_sub(1);
            break;
        }
    }
    true
}

/// Exact `Brochete.AnimateSpecial` 5-direction body frame selection (`row 7 cols 0..=19`).
pub(crate) fn spray_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    let rad = (720.0 + b.brochete_spray_last_angle).to_radians();
    let v = Vec2::new(rad.cos(), rad.sin());
    let f = b.brochete_spray_frame.clamp(0, 3) as usize;
    let base = if v.x.abs() * 0.25 > v.y.abs() {
        0 // horizontal
    } else if v.x.abs() * 1.3 > v.y.abs() {
        if v.y > 0.0 { 4 } else { 12 } // diagonal up / down
    } else if v.y > 0.0 {
        8 // straight up
    } else {
        16 // straight down
    };
    (base + f, 7)
}

/// `Brochete.StartCustomMelee`: starts (or queues follow-up on) the Disembowelment
/// Slash (`meleeType = 2`, `row 8 cols 25..=31`).
pub(crate) fn start_disembowel_melee(
    player: &Player,
    input: &PlayerInput,
    fb: &mut PlayerFeedback,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.brochete_melee_active || b.brochete_melee_frame > 4 {
        b.brochete_melee_active = true;
        b.brochete_melee_air = !player.grounded;
        b.brochete_melee_dashing = player.vel.x.abs() > 40.0 || input.move_x.abs() > 0.1;
        b.brochete_melee_frame = 0;
        b.brochete_melee_counter = -0.05;
        b.brochete_melee_hit = false;
        b.brochete_melee_followup = false;
        emit_sfx(&mut fb.sfx, Sfx::Melee);
    } else {
        b.brochete_melee_followup = true;
    }
}

pub(crate) fn cancel_disembowel_melee(b: &mut ActiveSpecialBuffs) {
    b.brochete_melee_active = false;
    b.brochete_melee_frame = 0;
    b.brochete_melee_counter = 0.0;
    b.brochete_melee_hit = false;
    b.brochete_melee_followup = false;
}

/// `Brochete.RunCustomMeleeMovement`: pauses frames `0..1`, `2.0×` forward lunge
/// on frames `2..=3`, stops on frames `4..=7`.
pub(crate) fn apply_melee_movement(player: &mut Player, b: &ActiveSpecialBuffs, run_speed: f32) {
    if b.brochete_melee_air {
        return;
    }
    if b.brochete_melee_dashing {
        if b.brochete_melee_frame < 2 {
            player.vel.x = 0.0;
        } else if b.brochete_melee_frame <= 3 {
            player.vel.x = run_speed * MELEE_LUNGE_MULT * player.facing;
        } else {
            player.vel.x = 0.0;
        }
    } else {
        player.vel.x = 0.0;
    }
}

/// `Brochete.AnimateCustomMelee` + `PerformDisembowelAttack`: advances `row 8 cols 25..=31`,
/// deals `25 dmg` disembowelment slash + `TryMeleeTerrain(2)` on frame `4`.
pub(crate) fn tick_disembowel_melee(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    pos: Vec2,
    t: f32,
) {
    let (emit_hit, hit_pos, dir) = {
        let Some(b) = fb.buffs.as_deref_mut() else {
            return;
        };
        if !b.brochete_melee_active {
            return;
        }
        b.brochete_melee_counter += t;
        let mut emit_hit = false;
        while b.brochete_melee_counter >= MELEE_FRAME_RATE {
            b.brochete_melee_counter -= MELEE_FRAME_RATE;
            b.brochete_melee_frame += 1;
            if b.brochete_melee_frame == 3 {
                b.brochete_melee_counter -= 0.066;
            }
            if b.brochete_melee_frame == 4 {
                b.brochete_melee_counter -= 0.066;
                if !b.brochete_melee_hit {
                    b.brochete_melee_hit = true;
                    emit_hit = true;
                }
            }
            if b.brochete_melee_frame >= 7 {
                if b.brochete_melee_followup {
                    b.brochete_melee_frame = 0;
                    b.brochete_melee_counter = -0.05;
                    b.brochete_melee_hit = false;
                    b.brochete_melee_followup = false;
                } else {
                    cancel_disembowel_melee(b);
                }
                break;
            }
        }
        (
            emit_hit,
            Vec2::new(pos.x + player.facing * 14.0, pos.y + 8.0),
            player.facing,
        )
    };

    if emit_hit {
        // `Brochete.PerformDisembowelAttack`: the witnesses of a hit panic.
        if fb
            .strikes
            .as_deref()
            .is_some_and(|s| s.has_enemy_within(hit_pos - Vec2::new(0.0, 8.0), Vec2::splat(16.0)))
        {
            emit_panic(
                &mut fb.panics,
                pos,
                Vec2::new(84.0, 24.0),
                Flee::Away,
                (2.0, true),
            );
        }
        // Spawn short-lived high-damage disembowel hitbox (`damage = 25`).
        let mdef = crate::assets::bro_defs::ProjectileDef {
            class: "BrocheteDisembowel",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 24.0,
            draw_h: 18.0,
            damage: DISEMBOWEL_DAMAGE,
            life: 0.06,
            size: 14.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 3,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::new(dir * 180.0, 40.0),
                life: mdef.life,
                anim_time: 0.0,
                def: mdef,
                pierce_left: 3,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                custom_size: Some(Vec2::new(24.0, 18.0)),
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));
        emit_sfx(&mut fb.sfx, Sfx::Melee);

        // `TryMeleeTerrain`: damage adjacent destructible terrain cell by 2.
        let tx = ((hit_pos.x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((hit_pos.y + TILE * 0.5) / TILE).floor() as i32;
        if tx >= 0
            && ty >= 0
            && let Some(hp) = fb.terrain_hp.as_deref_mut()
        {
            match strike_terrain_cell(grid, hp, tx as usize, ty as usize, MELEE_TERRAIN_DAMAGE) {
                CellDamageResult::Destroyed(raw) => {
                    if let Some(d) = fb.dirty.as_deref_mut() {
                        d.0 = true;
                    }
                    let wood = matches!(raw, 4 | 18);
                    emit_sfx(
                        &mut fb.sfx,
                        if wood {
                            Sfx::TileBreakWood
                        } else if matches!(raw, 2 | 8 | 21) {
                            Sfx::TileBreakStone
                        } else {
                            Sfx::TileBreakDirt
                        },
                    );
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::TileChip {
                            pos: hit_pos,
                            wood,
                            count: 5,
                        },
                    );
                }
                CellDamageResult::Chipped(raw) => {
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::TileChip {
                            pos: hit_pos,
                            wood: matches!(raw, 4 | 18),
                            count: 2,
                        },
                    );
                }
                CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
            }
        }
    }
}

/// Exact `Brochete.AnimateCustomMelee` sprite (`row 8 cols 25..=31`).
pub(crate) fn melee_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (25 + b.brochete_melee_frame.clamp(0, 6) as usize, 8)
}

#[derive(SystemParam)]
pub struct MacheteEnv<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, MissionFail>>,
    pub shake: Option<ResMut<'w, CameraShake>>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub voices: Option<ResMut<'w, Voices>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
}

/// Steps Brochete's flying `MacheteProjectile`s:
/// - Spawns `12 px` fading `MacheteAfterimage` trails behind `superMachete` sprays.
/// - Impales non-heavy `Mook`s onto flying machetes (`life += 0.20 s`, stuns/blinds,
///   carries forward with blood spray & `0.3` shake).
/// - Slams/unimpales pinned Mooks for `unimpalementDamage = 8` when
///   the machete hits a wall or expires!
#[allow(clippy::type_complexity)]
pub fn update_brochete_machetes(
    mut commands: Commands,
    time: Res<Time>,
    mut env: MacheteEnv,
    mut machetes: Query<
        (
            Entity,
            &mut Bullet,
            &mut MacheteProjectile,
            &Transform,
            &Sprite,
            Option<&PlayerSlot>,
        ),
        (Without<Mook>, Without<MacheteAfterimage>),
    >,
    mut mooks: Query<
        (
            Entity,
            &mut Mook,
            Option<&mut MookExtra>,
            Option<&mut MacheteImpaled>,
            &mut Transform,
        ),
        (Without<MacheteProjectile>, Without<MacheteAfterimage>),
    >,
    mut trails: Query<
        (Entity, &mut MacheteAfterimage, &mut Sprite),
        (Without<MacheteProjectile>, Without<Mook>),
    >,
) {
    if env.cutscene.as_deref().is_some_and(|c| c.active)
        || env.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    // 1) Fade `superMachete` afterimage trails.
    for (te, mut trail, mut sprite) in &mut trails {
        trail.life -= dt;
        if trail.life <= 0.0 {
            commands.entity(te).try_despawn();
            continue;
        }
        let a = (trail.life / trail.max_life.max(0.01)).clamp(0.0, 1.0) * 0.55;
        sprite.color = Color::srgba(1.0, 1.0, 1.0, a);
    }

    // 2) Step super-machete trails and impale non-heavy Mooks (`BrocheteMachete.HitUnits`).
    for (me, mut bullet, mut mp, mtf, msprite, owner) in &mut machetes {
        let mpos = mtf.translation.truncate();
        if mp.super_machete {
            let delta = mpos - mp.last_trail_pos;
            if delta.length_squared() >= SUPER_TRAIL_DIST * SUPER_TRAIL_DIST {
                mp.last_trail_pos = mpos;
                commands.spawn((
                    MacheteAfterimage {
                        life: 0.14,
                        max_life: 0.14,
                    },
                    Sprite {
                        image: msprite.image.clone(),
                        rect: msprite.rect,
                        custom_size: msprite.custom_size,
                        flip_x: msprite.flip_x,
                        color: Color::srgba(1.0, 1.0, 1.0, 0.55),
                        ..default()
                    },
                    *mtf,
                ));
            }
        }

        if mp.impaled.is_none() {
            let dir = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
            for (mook_e, mut mook, mut extra, impaled_opt, mut mook_tf) in &mut mooks {
                if !mook.alive || impaled_opt.is_some() {
                    continue;
                }
                let is_heavy = extra.as_deref().is_some_and(|e| e.kind.is_heavy());
                if is_heavy {
                    continue;
                }
                let mook_center = mook_tf.translation.truncate();
                if mook_center.distance(mpos) <= 11.0 {
                    mp.impaled = Some(mook_e);
                    bullet.life += IMPALE_LIFE_BONUS;
                    mook.stun = mook.stun.max(1.2);
                    mook.vel = bullet.vel;
                    mook_tf.translation.x = mpos.x + dir * 3.0;
                    mook_tf.translation.y = mpos.y - 8.0 + SPRITE_OFFSET_Y;
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.panic = ex.panic.max(1.5);
                    }
                    commands.entity(mook_e).insert(MacheteImpaled {
                        machete: me,
                        dir,
                        carry_vel: bullet.vel,
                        unimpale_damage: mp.unimpale_damage,
                    });
                    if let Some(s) = env.shake.as_deref_mut() {
                        s.add(0.24);
                    }
                    emit_voice(&mut env.sfx, &mut env.voices, slot_of(owner), Sfx::Melee);
                    let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                    let blood = VfxEvent::Blood {
                        kind,
                        pos: mpos,
                        count: 4,
                        force: 60.0,
                        vel: bullet.vel * Vec2::new(0.2, 0.5) + Vec2::new(0.0, 40.0),
                    };
                    emit_vfx(&mut env.vfx, blood);
                    break;
                }
            }
        }
    }

    // 3) Carry impaled Mooks along their machete; on machete death/wall-hit,
    // execute `Unimpale` (`unimpalementDamage = 8`).
    for (mook_e, mut mook, mut extra, impaled_opt, mut mook_tf) in &mut mooks {
        let Some(mut imp) = impaled_opt else {
            continue;
        };
        if !mook.alive {
            commands.entity(mook_e).remove::<MacheteImpaled>();
            continue;
        }
        if let Ok((_, bullet, _, mtf, ..)) = machetes.get(imp.machete) {
            let mpos = mtf.translation.truncate();
            imp.carry_vel = bullet.vel;
            mook.vel = bullet.vel;
            mook.stun = mook.stun.max(0.5);
            mook_tf.translation.x = mpos.x + imp.dir * 3.0;
            mook_tf.translation.y = mpos.y - 8.0 + SPRITE_OFFSET_Y;
        } else {
            // Machete hit a wall or expired -> `Unimpale(unimpalementDamage = 8)`!
            commands.entity(mook_e).remove::<MacheteImpaled>();
            let hp = extra.as_deref().map(|e| e.hp).unwrap_or(1) - imp.unimpale_damage;
            if let Some(ex) = extra.as_deref_mut() {
                ex.hp = hp;
            }
            if hp <= 0 {
                mook.alive = false;
                commands.entity(mook_e).try_despawn();
                commands.entity(mook.gun).try_despawn();
                emit_sfx(&mut env.sfx, Sfx::GibSplat);
                let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                let (pos, blow) = (mook_tf.translation.truncate(), imp.carry_vel * 0.5);
                let feet = pos - Vec2::new(0.0, kind.frame_dims().2);
                gore::cut(&mut env.vfx, kind, feet, imp.unimpale_damage, blow);
                gore::bleed(&mut env.vfx, kind, feet, gore::thrown_by(blow));
                let body = fell_mook(
                    &mut commands,
                    env.sprites.as_deref(),
                    pos,
                    blow,
                    mook.facing,
                    Victim::of(extra.as_deref()),
                    Some(hp),
                );
                if let Some(body) = body.filter(|_| kind.is_bomber()) {
                    let mut body = commands.entity(body);
                    body.entry::<Fuse>().and_modify(|mut fuse| fuse.set_off());
                }
            }
        }
    }
}
