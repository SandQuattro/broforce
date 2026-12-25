//! **B.A. Broracus (`id = 2`, `BaBroracus.cs` + `FlameBullet.cs` +
//! `GrenadeFlameWave` / `FlashBangExplosion.cs`)** — exact 1-to-1 parity module.
//!
//! Extracted from `BaBroracus.cs`, `FlameBullet.cs`, `GrenadeCluster.cs`,
//! `FlashBangExplosion.cs`, and serialized `BA_Broracus2.prefab` /
//! `FlameThrower Bullet 1/2/3.prefab` / `GrenadeFlameWave.prefab` /
//! `flameWaveExplosion.prefab`:
//! - **Primary (Dual-Stream Flamethrower — `BaBroracus.UseFire` / `FlameBullet`):**
//!   - Emits two billowing `32×32×10` flame streams every shot:
//!     - Stream 1: `(X + 11*dir, Y + 6)` at `(120*dir + xI, rand(-30..+30))`, `life = 0.35 s`
//!     - Stream 2: `(X + 11*dir, Y + 7)` at `(150*dir + xI, rand(-35..+35))`, `life = 0.36 s`
//!   - Ignites Mooks into burning panic (`BurnOthers`) and sets soft terrain alight (`FirePatch`).
//! - **Special (`GrenadeFlameWave` -> `flameWaveExplosion`):**
//!   - Throws the `GrenadeFlameWave` incendiary canister (`life = 1.6 s`,
//!     `range = 35 px`, `damage = 25`).
//!   - Detonation spawns an authentic BFS-flooding `FlameWaveCloud`
//!     (`totalExplosions = 55`, `explosionRate = 0.15 s`, `damageAmount = 3`,
//!     `burnGround = true`) that pours through open corridors and tunnels around
//!     solid walls, emitting billowing `FlamePuff`s, igniting enemies, and
//!     lighting ground `FirePatch`es on every floor tile it washes over.
//! - **Custom Melee (`meleeType = 5` — Mr. T Heavy Dash-Punch):**
//!   - `row 8 cols 25..=31` ground (`row 9` airborne), starts on `frame = 1`,
//!     combo follow-up chaining (`meleeFollowUp`), forward dash lunge
//!     (`1.0× speed` on frames `2..=4`, `0.3×` on frame `5`), double freeze-frame
//!     impact pause on frame 4 (`-0.0668 s`), heavy punch hitbox (`damage = 6`,
//!     knockback `(250*dir, +250)`), and wall-smashing `TryMeleeTerrain`
//!     (`damage = 5`, 2.5× standard knife damage!).

use std::collections::HashSet;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef, SpecialDef};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::FirePatch;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, damage_terrain_cell, schedule_bridge_crumble,
    schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::specials::Grenade;
use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::*;

/// `BaBroracus.UseFire` & `FlameThrower Bullet 1/2/3.prefab` constants.
pub(crate) const FLAME_OFFSET_X: f32 = 11.0;
pub(crate) const FLAME_STREAM1_Y: f32 = 6.0;
pub(crate) const FLAME_STREAM2_Y: f32 = 7.0;
pub(crate) const FLAME_STREAM1_VX: f32 = 120.0;
pub(crate) const FLAME_STREAM2_VX: f32 = 150.0;
pub(crate) const FLAME_STREAM1_SPREAD_Y: f32 = 30.0;
pub(crate) const FLAME_STREAM2_SPREAD_Y: f32 = 35.0;
pub(crate) const FLAME_LIFE_1: f32 = 0.35;
pub(crate) const FLAME_LIFE_2: f32 = 0.36;

/// Serialized `GrenadeFlameWave.prefab` & `flameWaveExplosion.prefab` constants.
pub(crate) const FLAME_GRENADE_LIFE: f32 = 1.6;
pub(crate) const FLAME_GRENADE_RANGE: f32 = 35.0;
pub(crate) const FLAME_GRENADE_DAMAGE: i32 = 25;
pub(crate) const FLAME_WAVE_TOTAL_CELLS: usize = 55;
pub(crate) const FLAME_WAVE_RATE: f32 = 0.15;
pub(crate) const FLAME_WAVE_DAMAGE: i32 = 3;
pub(crate) const FLAME_WAVE_MAX_TIME: f32 = 3.5;

/// `BaBroracus.cs` custom Mr. T Dash-Punch (`meleeType = 5`) constants.
pub(crate) const MELEE_FRAME_STEP: f32 = 0.0334;
pub(crate) const PUNCH_DAMAGE: i32 = 6;
pub(crate) const PUNCH_TERRAIN_DAMAGE: i32 = 5;
pub(crate) const PUNCH_KNOCK_X: f32 = 250.0;
pub(crate) const PUNCH_KNOCK_Y: f32 = 250.0;

/// Marker on B.A. Broracus's `GrenadeFlameWave` special canister so detonation
/// spawns a BFS-flooding `FlameWaveCloud` instead of grey cluster bomblets.
#[derive(Component, Clone, Copy, Debug)]
pub struct FlameWaveGrenade;

/// Active BFS-flooding incendiary fire wave (`flameWaveExplosion : FlashBangExplosion`).
#[derive(Component, Debug)]
pub struct FlameWaveCloud {
    pub visited: HashSet<(usize, usize)>,
    /// Active wave front: `(col, row, dir_col, dir_row)` matching `FlashBangPoint`.
    pub frontier: Vec<(usize, usize, i32, i32)>,
    pub remaining: usize,
    pub counter: f32,
    pub elapsed: f32,
    pub cells_ignited: usize,
}

impl FlameWaveCloud {
    pub fn new(pos: Vec2, grid: &TerrainGrid) -> Self {
        let col = ((pos.x + TILE * 0.5) / TILE)
            .floor()
            .clamp(0.0, grid.width.saturating_sub(1) as f32) as usize;
        let row = ((pos.y + TILE * 0.5) / TILE)
            .floor()
            .clamp(0.0, grid.height.saturating_sub(1) as f32) as usize;
        let mut visited = HashSet::with_capacity(FLAME_WAVE_TOTAL_CELLS);
        visited.insert((col, row));
        Self {
            visited,
            frontier: vec![(col, row, 0, 0)],
            remaining: FLAME_WAVE_TOTAL_CELLS,
            counter: FLAME_WAVE_RATE, // trigger initial ring on first tick
            elapsed: 0.0,
            cells_ignited: 0,
        }
    }
}

/// `BaBroracus.UseFire` / `FireWeapon`: fires dual billowing `FlameBullet`
/// streams (`120` & `150 px/s + xI`, vertical scatter `±30` / `±35 px/s`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn fire_flamethrower(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    rng: &mut u32,
    feet: Vec2,
) {
    let dir = player.facing;
    player.gun_frame = 3;
    player.gun_counter = 0.0;

    let image = sprites.projectile.clone();
    let facing_left = dir < 0.0;
    let streams = [
        (
            FLAME_STREAM1_VX,
            FLAME_STREAM1_Y,
            FLAME_STREAM1_SPREAD_Y,
            FLAME_LIFE_1,
        ),
        (
            FLAME_STREAM2_VX,
            FLAME_STREAM2_Y,
            FLAME_STREAM2_SPREAD_Y,
            FLAME_LIFE_2,
        ),
    ];
    for (base_vx, y_off, spread_y, life) in streams {
        let mut pdef = def.projectile;
        pdef.life = life;
        pdef.damage = 1;
        let fpos = feet + Vec2::new(dir * FLAME_OFFSET_X, y_off);
        let fvel = Vec2::new(
            dir * base_vx + player.vel.x,
            spread_next(rng) * (spread_y / BULLET_SPREAD),
        );
        spawn_primary_shot(
            commands,
            fpos,
            fvel,
            pdef,
            1,
            image.clone(),
            Color::WHITE,
            facing_left,
        );
    }

    emit_sfx(&mut fb.sfx, Sfx::Flame);
    emit_vfx(
        &mut fb.vfx,
        VfxEvent::MuzzleFlash {
            pos: feet + Vec2::new(dir * FLAME_OFFSET_X, FLAME_STREAM2_Y),
            facing: dir,
        },
    );
}

/// Spawns B.A. Broracus's `GrenadeFlameWave` incendiary special canister.
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_flame_wave_grenade(
    commands: &mut Commands,
    player: &Player,
    sdef: SpecialDef,
    simage: Handle<Image>,
    fb: &mut PlayerFeedback,
    feet: Vec2,
    sign: f32,
) {
    emit_sfx(&mut fb.sfx, Sfx::Melee);
    let (gx, gy, vx, vy) = if player.ducking {
        (feet.x + sign * 6.0, feet.y + 3.0, sign * 30.0, 70.0)
    } else {
        (feet.x + sign * 8.0, feet.y + 8.0, sign * 200.0, 150.0)
    };
    let mut fdef = sdef;
    fdef.damage = FLAME_GRENADE_DAMAGE;
    fdef.range = FLAME_GRENADE_RANGE;
    commands.spawn((
        Grenade {
            vel: Vec2::new(vx, vy),
            life: FLAME_GRENADE_LIFE,
            spin: sign * 12.0,
            def: fdef,
            stuck: false,
        },
        FlameWaveGrenade,
        Sprite {
            image: simage,
            rect: Some(Rect::new(0.0, 0.0, fdef.frame_w, fdef.frame_h)),
            custom_size: Some(Vec2::new(fdef.draw_w, fdef.draw_h)),
            ..default()
        },
        Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
    ));
}

/// Spawns the `flameWaveExplosion` BFS flood-fill cloud upon `GrenadeFlameWave`
/// detonation (`GrenadeCluster.Death`).
pub(crate) fn spawn_flame_wave_cloud(commands: &mut Commands, pos: Vec2, grid: &TerrainGrid) {
    commands.spawn(FlameWaveCloud::new(pos, grid));
}

/// Steps all active `FlameWaveCloud` BFS flood-fill fire waves (`FlashBangExplosion.RunPoints`).
pub(crate) fn tick_flame_wave_clouds(
    commands: &mut Commands,
    grid: &TerrainGrid,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    waves: &mut Query<(Entity, &mut FlameWaveCloud), Without<Grenade>>,
    dt: f32,
) {
    let fire_hitbox_def = bro_defs::ProjectileDef {
        class: "FlameBullet",
        sprite: None,
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 1,
        draw_w: 18.0,
        draw_h: 18.0,
        damage: FLAME_WAVE_DAMAGE,
        life: 0.08,
        size: 16.0,
        affect_scenery: false,
        wide: true,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 8,
    };

    for (entity, mut wave) in waves.iter_mut() {
        wave.elapsed += dt;
        wave.counter += dt;
        if wave.counter >= FLAME_WAVE_RATE {
            wave.counter -= FLAME_WAVE_RATE;
            let current = std::mem::take(&mut wave.frontier);
            let mut next_front: Vec<(usize, usize, i32, i32)> = Vec::new();
            let mut expanded_any = false;

            for (c, r, dc, dr) in current {
                // Expand to 4 cardinal neighbors without backtracking (`FlashBangExplosion.RunPoints`).
                let dirs: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
                for (nx_d, ny_d) in dirs {
                    if wave.remaining == 0 {
                        break;
                    }
                    if (nx_d < 0 && dc > 0)
                        || (nx_d > 0 && dc < 0)
                        || (ny_d < 0 && dr > 0)
                        || (ny_d > 0 && dr < 0)
                    {
                        continue;
                    }
                    let nc = c as i32 + nx_d;
                    let nr = r as i32 + ny_d;
                    if nc < 0 || nr < 0 || nc >= grid.width as i32 || nr >= grid.height as i32 {
                        continue;
                    }
                    let key = (nc as usize, nr as usize);
                    if wave.visited.contains(&key) || grid.is_solid(nc, nr) {
                        continue;
                    }
                    wave.visited.insert(key);
                    wave.remaining -= 1;
                    wave.cells_ignited += 1;
                    expanded_any = true;
                    next_front.push((key.0, key.1, nx_d, ny_d));

                    let wx = nc as f32 * TILE;
                    let wy = nr as f32 * TILE;
                    emit_vfx(
                        vfx,
                        VfxEvent::FlamePuff {
                            pos: Vec2::new(wx, wy),
                        },
                    );
                    emit_vfx(
                        vfx,
                        VfxEvent::FlamePuff {
                            pos: Vec2::new(wx + nx_d as f32 * 4.0, wy + 5.0),
                        },
                    );
                    commands.spawn((
                        Bullet {
                            vel: Vec2::new(nx_d as f32 * 40.0, ny_d as f32 * 40.0),
                            life: fire_hitbox_def.life,
                            anim_time: 0.0,
                            def: fire_hitbox_def,
                            pierce_left: 8,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            color: Color::NONE,
                            ..default()
                        },
                        Transform::from_xyz(wx, wy, Z_BULLET),
                    ));
                    // `burnGround`: ignite ground `FirePatch` on floor-supported cells!
                    if nr > 0 && grid.is_solid(nc, nr - 1) {
                        commands.spawn((FirePatch::new(2.4, 1), Transform::from_xyz(wx, wy, 0.0)));
                    }
                }
            }

            if expanded_any {
                emit_sfx(sfx, Sfx::Flame);
            }
            wave.frontier = next_front;
        }

        if wave.remaining == 0 || wave.frontier.is_empty() || wave.elapsed >= FLAME_WAVE_MAX_TIME {
            commands.entity(entity).try_despawn();
        }
    }
}

/// `BaBroracus.StartCustomMelee`: starts Mr. T's heavy wall-smashing Dash-Punch
/// (`row 8 cols 25..=31` ground, `row 9 cols 25..=31` airborne).
pub(crate) fn start_custom_melee(player: &Player, fb: &mut PlayerFeedback) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if b.broracus_melee_active && b.broracus_melee_frame < 6 {
        b.broracus_melee_followup = true;
        return;
    }
    b.broracus_melee_active = true;
    b.broracus_melee_air = !player.grounded;
    b.broracus_melee_frame = 1;
    b.broracus_melee_counter = -0.05;
    b.broracus_melee_hit = false;
    b.broracus_melee_followup = false;
    emit_sfx(&mut fb.sfx, Sfx::Melee);
}

/// Applies `BaBroracus.RunCustomMeleeMovement` forward dash lunge
/// (`0` on frames `<= 1`, `1.0 * speed` on frames `2..=4`, `0.3 * speed` on `5`).
pub(crate) fn apply_melee_dash(player: &mut Player, b: &ActiveSpecialBuffs, speed: f32) {
    if !b.broracus_melee_active || b.broracus_melee_air {
        return;
    }
    if b.broracus_melee_frame <= 1 {
        player.vel.x = 0.0;
    } else if b.broracus_melee_frame <= 4 {
        player.vel.x = player.facing * speed;
    } else if b.broracus_melee_frame == 5 {
        player.vel.x = player.facing * speed * 0.3;
    } else {
        player.vel.x = 0.0;
    }
}

/// Steps B.A. Broracus's Mr. T Dash-Punch (`AnimateCustomMelee` / `PerformPunchAttack`
/// / `TryMeleeTerrain` with heavy `damage = 5` terrain smash!).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_custom_melee(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    feet: Vec2,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.broracus_melee_active {
        return;
    }

    b.broracus_melee_counter += t;
    while b.broracus_melee_counter >= MELEE_FRAME_STEP {
        b.broracus_melee_counter -= MELEE_FRAME_STEP;
        b.broracus_melee_frame += 1;
        // `BaBroracus.AnimateCustomMelee`: double impact hold on frame 4.
        if b.broracus_melee_frame == 4 {
            b.broracus_melee_counter -= MELEE_FRAME_STEP * 2.0;
        }
    }

    if b.broracus_melee_frame >= 4 && !b.broracus_melee_hit {
        b.broracus_melee_hit = true;
        let hit_pos = feet + Vec2::new(player.facing * 7.0, 12.0);
        let punch_def = bro_defs::ProjectileDef {
            class: "BroracusPunch",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 20.0,
            draw_h: 16.0,
            damage: PUNCH_DAMAGE,
            life: 0.06,
            size: 16.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 2,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::new(player.facing * PUNCH_KNOCK_X, PUNCH_KNOCK_Y),
                life: punch_def.life,
                anim_time: 0.0,
                def: punch_def,
                pierce_left: 2,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));

        // `BaBroracus.TryMeleeTerrain`: 5-damage wall smash (2.5x standard knife)!
        if let Some((tx, ty, tile_hit)) = sweep_hit_solid_cell(
            grid,
            feet + Vec2::new(-player.facing * 4.0, 8.0),
            feet + Vec2::new(player.facing * 16.0, 8.0),
            Vec2::splat(3.5),
        ) {
            if grid.raw(tx as i32, ty as i32) == 16 {
                let variant = crate::terrain::barrel_variant_at(grid, fb.level.as_deref(), tx, ty);
                grid.cells[ty][tx] = 0;
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                let (radius, fire) = match variant {
                    2 => (64.0, false),
                    1 => (48.0, true),
                    _ => (48.0, false),
                };
                commands.spawn((
                    BarrelExplosion {
                        timer: 0.24,
                        radius,
                        damage: 25,
                        fire,
                    },
                    Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                ));
            } else if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                match damage_terrain_cell(grid, hp, tx, ty, PUNCH_TERRAIN_DAMAGE) {
                    CellDamageResult::Destroyed(raw) => {
                        if let Some(d) = fb.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        if let Some(pending) = fb.bridges.as_deref_mut() {
                            schedule_bridge_crumble(grid, pending, tx, ty, raw == 4);
                        }
                        if let Some(pending) = fb.collapses.as_deref_mut() {
                            schedule_collapse_above(grid, pending, tx, ty, raw, 0.55);
                        }
                        let wood = matches!(raw, 4 | 18);
                        emit_sfx(
                            &mut fb.sfx,
                            if wood {
                                Sfx::TileBreakWood
                            } else {
                                Sfx::TileBreakDirt
                            },
                        );
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: tile_hit,
                                wood,
                                count: 6,
                            },
                        );
                    }
                    CellDamageResult::Chipped(raw) => {
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: tile_hit,
                                wood: matches!(raw, 4 | 18),
                                count: 3,
                            },
                        );
                    }
                    CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                }
            }
        }
    }

    if b.broracus_melee_frame >= 7 {
        if b.broracus_melee_followup {
            b.broracus_melee_frame = 1;
            b.broracus_melee_counter = -0.05;
            b.broracus_melee_hit = false;
            b.broracus_melee_followup = false;
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        } else {
            b.broracus_melee_active = false;
            b.broracus_melee_frame = 0;
        }
    }
}

/// Body sprite frame for B.A. Broracus's Mr. T Dash-Punch (`cols 25..=31`,
/// `row 8` ground, `row 9` airborne).
pub(crate) fn melee_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (
        25 + b.broracus_melee_frame.clamp(0, 6) as usize,
        if b.broracus_melee_air { 9 } else { 8 },
    )
}
