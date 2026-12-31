//! Satan (`PureEvil`), who waits at the end of a level.

use bevy::prelude::*;

use super::mook_kinds::MookKind;
use super::mook_spawn::spawn_mook_entity;
use super::mooks::{MOOK_GRAVITY, MOOK_HALF, MOOK_MAX_FALL};
use super::{DoodadSprites, EnemyClock, Z_ENEMY, feet_of, frame_rect};
use crate::audio::{Sfx, emit_sfx};
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, SPRITE_OFFSET_Y};
use crate::scenes::{Acting, Stance};
use crate::terrain::{
    OneWayPlatforms, TerrainGrid, move_on_floors, standing_on_floor, sweep_solid_centered,
};
use crate::vehicles::is_near;
use crate::vfx::{VfxEvent, emit_vfx, next_unit, run_dust};
use crate::villagers::ACTIVE_MARGIN;

/// `speed`.
const SPEED: f32 = 70.0;

#[derive(Component, Clone)]
pub struct PureEvil {
    pub health: i32,
    pub alive: bool,
    pub vel_y: f32,
    pub anim_counter: f32,
}

/// `MookGeneral` (`PureEvil` variation 2, `MookGeneral.cs`): evil commander who
/// uses `SatanAI`, blocks checkpoints (`IsEvil() => true`), and calls 3
/// parachuted alert mook reinforcements during `AnimateSpecial` (row 6, cols
/// `0..4` at `0.0667 s/frame`, 3 s cooldown).
#[derive(Component, Debug, Clone, Copy)]
pub struct MookGeneral {
    pub cooldown: f32,
    pub spawned_in_cycle: bool,
    pub seed: u32,
}

/// Authentic `Satan` (`PureEvil`) + `SatanAI` state (`Satan.cs` + `SatanAI.cs`):
/// - Unarmed comic villain (`UseFire() {}` is empty); `SatanAI.GetInput`
///   intercepts `Fire` into `special1 = true` (maniacal laughing frames 17..20).
/// - Panics and flees when hit/knocked back (`BackSomersault`).
/// - Blocks the final checkpoint within `96 px` while alive (`CheckPoint.IsBlockedByUnit`).
/// - On bullet death, plays the 22-frame dramatic disintegration (`AnimateDeath`,
///   cols 25..45) shooting dark `EvilParticle` wisps (`ShootOffEvilSpunk`);
///   on explosion/overkill, gibs with blood + 8 `EvilSpunk` wisps (`Satan.Gib`).
#[derive(Component, Debug, Clone)]
pub struct SatanAi {
    pub home_x: f32,
    pub vel_x: f32,
    pub facing: f32,
    pub flee_dir: f32,
    pub using_special: bool,
    pub laugh_frame: i32,
    pub laugh_count: i32,
    pub panic_timer: f32,
    pub patrol_timer: f32,
    pub fade_in_frames: i32,
    pub fade_counter: f32,
    pub dead_frames: i32,
    pub death_frame: i32,
    pub death_counter: f32,
    pub evil_spunk_count: u8,
    pub invuln: f32,
    pub run_frame: i32,
    pub run_counter: f32,
}

impl SatanAi {
    pub fn new(home_x: f32) -> Self {
        Self {
            home_x,
            vel_x: 0.0,
            facing: -1.0,
            flee_dir: 1.0,
            using_special: false,
            laugh_frame: 0,
            laugh_count: 0,
            panic_timer: 0.0,
            patrol_timer: 1.2,
            fade_in_frames: 0,
            fade_counter: 0.0,
            dead_frames: 0,
            death_frame: 0,
            death_counter: 0.0,
            evil_spunk_count: 0,
            invuln: 0.0,
            run_frame: 0,
            run_counter: 0.0,
        }
    }

    fn start_laughing(&mut self) {
        self.using_special = true;
        self.laugh_frame = 0;
        self.laugh_count = 0;
    }
}

pub(super) fn spawn_pure_evil(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    pos: Vec2,
    ground_y: f32,
) -> Entity {
    spawn_satan(commands, sprites, pos, ground_y, false, &mut None)
}

/// `Map.PlaceDoodad` (`DoodadType.PureEvil`, variation `2` → `activeTheme.mookGeneral`).
pub fn spawn_mook_general(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    pos: Vec2,
    ground_y: f32,
) -> Entity {
    let seed = ((pos.x as u32).wrapping_mul(73856093) ^ (pos.y as u32).wrapping_mul(19349663)) | 1;
    commands
        .spawn((
            Sprite {
                image: sprites.mook_general.clone(),
                rect: Some(frame_rect(0, 0, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(pos.x, ground_y + SPRITE_OFFSET_Y, Z_ENEMY),
            PureEvil {
                health: 3,
                alive: true,
                vel_y: 0.0,
                anim_counter: 0.0,
            },
            SatanAi::new(pos.x),
            MookGeneral {
                cooldown: 0.0,
                spawned_in_cycle: false,
                seed,
            },
        ))
        .id()
}

/// `Satan.Start` / `Satan.FadeInMysteriously`: spawns `PureEvil` (`ZSatan`) on
/// `ground_y`; when `fade_in` is true, plays the 18-frame row-1 materialization
/// (`Satan.cs:26-38, 222-233`) with 3 `EvilSpunk` wisps.
pub fn spawn_satan(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    pos: Vec2,
    ground_y: f32,
    fade_in: bool,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) -> Entity {
    let mut ai = SatanAi::new(pos.x);
    let rect = if fade_in {
        ai.fade_in_frames = 18;
        ai.invuln = 0.2;
        emit_vfx(
            vfx,
            VfxEvent::EvilSpunk {
                pos: Vec2::new(pos.x, ground_y),
                count: 3,
            },
        );
        frame_rect(17, 1, 32.0)
    } else {
        frame_rect(0, 0, 32.0)
    };
    let evil = commands.spawn((
        Sprite {
            image: sprites.satan.clone(),
            rect: Some(rect),
            custom_size: Some(Vec2::splat(32.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, ground_y + SPRITE_OFFSET_Y, Z_ENEMY),
        PureEvil {
            health: 3, // `BroforceObject.health = 3` (dies easily like original Satan!)
            alive: true,
            vel_y: 0.0,
            anim_counter: 0.0,
        },
        ai,
    ));
    evil.id()
}

#[allow(clippy::too_many_arguments)]
pub fn update_pure_evil(
    mut commands: Commands,
    time: Res<Time>,
    (grid, platforms): (Option<Res<TerrainGrid>>, Option<Res<OneWayPlatforms>>),
    (sprites, level): (Option<Res<DoodadSprites>>, Option<Res<LevelData>>),
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    player_q: Query<&Transform, (With<Player>, Without<PureEvil>)>,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<PureEvil>)>,
    mut evil_q: Query<(
        Entity,
        &mut PureEvil,
        Option<&mut SatanAi>,
        Option<&mut MookGeneral>,
        Option<&mut Acting>,
        &mut Transform,
        &mut Sprite,
    )>,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.05) * slow;
    let player_positions: Vec<Vec2> = player_q
        .iter()
        .map(|tf| tf.translation.truncate())
        .collect();
    let view = cameras.single().ok();
    let floors = platforms.as_deref().map_or(&[][..], |all| &all.0);
    for (entity, mut evil, mut ai_opt, mut general_opt, acting, mut tf, mut sprite) in &mut evil_q {
        let mut feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let player_pos = player_positions.iter().copied().min_by(|a, b| {
            a.distance_squared(feet)
                .total_cmp(&b.distance_squared(feet))
        });
        if let Some(general) = general_opt.as_deref_mut() {
            general.cooldown = (general.cooldown - dt).max(0.0);
        }

        // `Satan.AnimateDeath` (`Satan.cs:135-169`): dead Satan falls (col 4),
        // lies flat for 6 frames (col 5), then plays the 22-frame soul-leaving
        // disintegration (`cols 25..45`) shooting dark `EvilSpunk` wisps!
        // `MookGeneral` dies without Satan's soul disintegration.
        if !evil.alive {
            if general_opt.is_some() {
                commands.entity(entity).try_despawn();
                continue;
            }
            let Some(ai) = ai_opt.as_deref_mut() else {
                commands.entity(entity).try_despawn();
                continue;
            };
            let mut grounded = true;
            if let Some(grid) = grid.as_deref() {
                grounded = standing_on_floor(grid, floors, feet, MOOK_HALF.x) && evil.vel_y <= 0.0;
                if !grounded || ai.vel_x.abs() > 1.0 {
                    evil.vel_y = (evil.vel_y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
                    let (moved, hit_x, hit_y) = move_on_floors(
                        grid,
                        floors,
                        feet,
                        MOOK_HALF,
                        Vec2::new(ai.vel_x * dt, evil.vel_y * dt),
                    );
                    if hit_x {
                        ai.vel_x = 0.0;
                    }
                    if hit_y && evil.vel_y < 0.0 {
                        evil.vel_y = 0.0;
                        ai.vel_x *= 0.4;
                        grounded = true;
                    }
                    feet = moved;
                    tf.translation.x = moved.x;
                    tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                    if moved.y < -TILE * 3.0 {
                        commands.entity(entity).try_despawn();
                        continue;
                    }
                }
            }
            if !grounded {
                ai.dead_frames = 0;
                sprite.rect = Some(frame_rect(4, 0, 32.0));
                continue;
            }
            ai.vel_x = 0.0;
            ai.death_counter += dt;
            if ai.dead_frames <= 6 {
                sprite.rect = Some(frame_rect(5, 0, 32.0));
                while ai.death_counter >= 0.055 {
                    ai.death_counter -= 0.055;
                    ai.dead_frames += 1;
                    if ai.dead_frames > 6 {
                        ai.invuln = 99.0;
                        ai.death_frame = 0;
                        break;
                    }
                }
            } else {
                while ai.death_counter >= 0.055 {
                    ai.death_counter -= 0.055;
                    ai.death_frame += 1;
                    if ai.death_frame % 3 == 1 && ai.evil_spunk_count < 8 {
                        ai.evil_spunk_count += 1;
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::EvilSpunk {
                                pos: tf.translation.truncate(),
                                count: 1,
                            },
                        );
                    }
                }
                if ai.death_frame > 21 {
                    commands.entity(entity).try_despawn();
                } else {
                    let col = (25 + ai.death_frame).min(45) as usize;
                    sprite.rect = Some(frame_rect(col, 0, 32.0));
                }
            }
            continue;
        }

        // `DisableWhenOffCamera`.
        let is_far = view.is_some_and(|view| !is_near(view, feet, ACTIVE_MARGIN));
        if is_far && acting.is_none() && evil.vel_y == 0.0 {
            continue;
        }

        // `Satan.FadeInMysteriously` (`Satan.cs:76-92`): 18-frame row-1 materialization.
        if let Some(ai) = ai_opt.as_deref_mut()
            && ai.fade_in_frames > 0
        {
            ai.invuln = 0.2;
            ai.fade_counter += dt;
            while ai.fade_counter >= 0.0445 && ai.fade_in_frames > 0 {
                ai.fade_counter -= 0.0445;
                let col = (35 - ai.fade_in_frames).clamp(17, 34) as usize;
                sprite.rect = Some(frame_rect(col, 1, 32.0));
                ai.fade_in_frames -= 1;
                if ai.fade_in_frames <= 0 {
                    ai.invuln = 0.0;
                }
            }
            continue;
        }

        let mut deed = None;
        if let (Some(mut acting), Some(ai), Some(grid)) =
            (acting, ai_opt.as_deref(), grid.as_deref())
        {
            let stance = Stance {
                feet,
                facing: ai.facing,
                grounded: evil.vel_y == 0.0,
                half_width: Some(MOOK_HALF.x),
            };
            deed = acting.step(grid, stance, dt);
            if deed.is_none() {
                commands.entity(entity).remove::<Acting>();
            }
        }
        let mut running = false;
        if let Some(ai) = ai_opt.as_deref_mut() {
            if ai.invuln > 0.0 {
                ai.invuln = (ai.invuln - dt).max(0.0);
            }
            let dist_to_player = player_pos
                .map(|p| p.distance(tf.translation.truncate()))
                .unwrap_or(9999.0);
            let sees_player = player_pos.is_some_and(|pp| {
                dist_to_player < 230.0
                    && (pp.y - tf.translation.y).abs() < 96.0
                    && grid.as_deref().is_none_or(|g| {
                        !sweep_solid_centered(g, tf.translation.truncate(), pp, Vec2::splat(2.0))
                    })
            });

            if ai.panic_timer > 0.0 {
                // Panicked flight after being hit (`Satan.BackSomersault`); preserve
                // horizontal throw velocity while airborne.
                ai.panic_timer = (ai.panic_timer - dt).max(0.0);
                ai.using_special = false;
                if evil.vel_y == 0.0 {
                    ai.vel_x = ai.flee_dir * 92.0;
                }
                ai.facing = ai.flee_dir;
                running = true;
            } else if let Some(deed) = deed {
                if deed.questions {
                    emit_sfx(&mut sfx, Sfx::MookConfused);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::QuestionBubble {
                            whom: entity,
                            over: 36.0 - SPRITE_OFFSET_Y,
                        },
                    );
                }
                if deed.laughs {
                    emit_sfx(
                        &mut sfx,
                        if general_opt.is_some() {
                            Sfx::MookAlert
                        } else {
                            Sfx::SatanLaugh
                        },
                    );
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::AlertBubble {
                            pos: feet + Vec2::new(0.0, 28.0),
                        },
                    );
                }
                if (deed.fires || deed.special) && !ai.using_special {
                    ai.start_laughing();
                    emit_sfx(
                        &mut sfx,
                        if general_opt.is_some() {
                            Sfx::MookAlert
                        } else {
                            Sfx::SatanLaugh
                        },
                    );
                }
                ai.vel_x = deed.side * SPEED;
                if deed.side != 0.0 {
                    ai.facing = deed.side;
                    running = true;
                }
            } else if ai.using_special {
                // `SatanAI.GetInput`: instead of firing a gun, Satan stands in
                // place and laughs maniacally (`Satan.AnimateSpecial`, cols 17..20)!
                ai.vel_x = 0.0;
                if let Some(pp) = player_pos {
                    let dx = pp.x - feet.x;
                    if dx.abs() > 4.0 {
                        ai.facing = dx.signum();
                    }
                }
            } else if sees_player {
                // Trigger maniacal laugh (`special1 = true`, `PlaySpecialSound(0.4f)`).
                ai.start_laughing();
                evil.anim_counter = 0.0;
                ai.vel_x = 0.0;
                if let Some(pp) = player_pos {
                    let dx = pp.x - feet.x;
                    if dx.abs() > 4.0 {
                        ai.facing = dx.signum();
                    }
                }
                emit_sfx(
                    &mut sfx,
                    if general_opt.is_some() {
                        Sfx::MookAlert
                    } else {
                        Sfx::SatanLaugh
                    },
                );
            } else {
                // Calm rooftop patrol near the final checkpoint.
                ai.patrol_timer -= dt;
                if ai.patrol_timer <= 0.0 {
                    if ai.vel_x.abs() > 1.0 {
                        ai.vel_x = 0.0;
                        ai.patrol_timer = 1.4;
                    } else {
                        if (feet.x - ai.home_x).abs() > 44.0 {
                            ai.flee_dir = (ai.home_x - feet.x).signum();
                        } else {
                            ai.flee_dir = -ai.flee_dir;
                        }
                        ai.facing = ai.flee_dir;
                        ai.vel_x = ai.flee_dir * 52.0;
                        ai.patrol_timer = 0.85;
                    }
                }
                running = ai.vel_x.abs() > 1.0;
            }
            sprite.flip_x = ai.facing < 0.0;
        }

        if let Some(grid) = grid.as_deref() {
            let vx = ai_opt.as_deref().map(|a| a.vel_x).unwrap_or(0.0);
            let grounded_before = standing_on_floor(grid, floors, feet, MOOK_HALF.x);
            if !grounded_before || evil.vel_y != 0.0 || vx.abs() > 0.1 {
                if !grounded_before || evil.vel_y != 0.0 {
                    evil.vel_y = (evil.vel_y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
                }
                let step = Vec2::new(vx * dt, evil.vel_y * dt);
                let (moved, hit_x, hit_y) = move_on_floors(grid, floors, feet, MOOK_HALF, step);
                if let Some(ai) = ai_opt.as_deref_mut() {
                    let ledge_ahead = grounded_before
                        && vx.abs() > 1.0
                        && !standing_on_floor(
                            grid,
                            floors,
                            Vec2::new(moved.x + vx.signum() * 8.0, moved.y),
                            MOOK_HALF.x,
                        );
                    if hit_x || ledge_ahead {
                        ai.flee_dir = -ai.flee_dir;
                        ai.vel_x = 0.0;
                    }
                }
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                if hit_y && evil.vel_y < 0.0 {
                    evil.vel_y = 0.0;
                }
                if moved.y < -TILE * 3.0 {
                    evil.alive = false;
                    commands.entity(entity).try_despawn();
                    continue;
                }
            }
        }

        if let Some(ai) = ai_opt.as_deref_mut() {
            if ai.using_special {
                if let Some(general) = general_opt.as_deref_mut() {
                    // `MookGeneral.AnimateSpecial` (`MookGeneral.cs:40-51`):
                    // `frameRate = 0.0667`, row 6 (`spritePixelHeight * 7`), cols `0..4`,
                    // calls `UseSpecial()` on `frame % 4 == 2` (3 s cooldown, 3 paradropped mooks).
                    evil.anim_counter += dt;
                    while evil.anim_counter >= 0.0667 {
                        evil.anim_counter -= 0.0667;
                        let step = (ai.laugh_frame % 4) as usize;
                        sprite.rect = Some(frame_rect(step, 6, 32.0));
                        if step == 2 {
                            if !general.spawned_in_cycle && general.cooldown <= 0.0 {
                                general.spawned_in_cycle = true;
                                general.cooldown = 3.0;
                                emit_sfx(&mut sfx, Sfx::MookAlert);
                                if let Some(sprites) = sprites.as_deref() {
                                    let offset =
                                        (next_unit(&mut general.seed) * 128.0 - 64.0).round();
                                    let base_x = tf.translation.x + offset;
                                    let drop_y = view
                                        .map(|cam| cam.translation.y + 180.0)
                                        .unwrap_or(tf.translation.y + 180.0);
                                    let suicide_prob =
                                        level.as_deref().map_or(0.0, |l| l.meta.suicide_mook_prob);
                                    for i in 0..3 {
                                        let kind = if next_unit(&mut general.seed) < suicide_prob {
                                            MookKind::Suicide
                                        } else {
                                            MookKind::Regular
                                        };
                                        let mx = base_x - 16.0 + 16.0 * i as f32;
                                        spawn_mook_entity(
                                            &mut commands,
                                            sprites,
                                            Vec2::new(mx, drop_y),
                                            kind,
                                            true,
                                            true,
                                        );
                                    }
                                }
                            }
                        } else {
                            general.spawned_in_cycle = false;
                        }
                        ai.laugh_frame += 1;
                        if ai.laugh_frame >= 16 {
                            ai.using_special = false;
                            ai.laugh_frame = 0;
                            general.spawned_in_cycle = false;
                            ai.patrol_timer = 0.5;
                            sprite.rect = Some(frame_rect(0, 0, 32.0));
                            break;
                        }
                    }
                } else {
                    // `Satan.AnimateSpecial` (`Satan.cs:54-73`): `frameRate = 0.0333`,
                    // cols `17..20`, 15 frames per cycle x 8 cycles.
                    evil.anim_counter += dt;
                    while evil.anim_counter >= 0.0333 {
                        evil.anim_counter -= 0.0333;
                        let col = 17 + (ai.laugh_frame % 4) as usize;
                        sprite.rect = Some(frame_rect(col, 0, 32.0));
                        ai.laugh_frame += 1;
                        if ai.laugh_frame >= 15 {
                            ai.laugh_frame = 0;
                            ai.laugh_count += 1;
                            if ai.laugh_count > 8 {
                                ai.using_special = false;
                                ai.laugh_count = 0;
                                ai.patrol_timer = 0.4;
                                sprite.rect = Some(frame_rect(0, 0, 32.0));
                                break;
                            }
                        }
                    }
                }
            } else if running {
                // `Satan.AnimateRunning` (`Satan.cs:40-52`): `frameRate = 0.044455`,
                // cols `1..3` on row 0!
                ai.run_counter += dt;
                while ai.run_counter >= 0.044455 {
                    ai.run_counter -= 0.044455;
                    ai.run_frame += 1;
                    if ai.run_frame % 2 == 0 {
                        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
                        emit_vfx(&mut vfx, run_dust(feet, ai.facing, false));
                    }
                }
                let col = 1 + (ai.run_frame.max(0) % 3) as usize;
                sprite.rect = Some(frame_rect(col, 0, 32.0));
            } else {
                sprite.rect = Some(frame_rect(0, 0, 32.0));
            }
        } else {
            sprite.rect = Some(frame_rect(0, 0, 32.0));
        }
    }
}
