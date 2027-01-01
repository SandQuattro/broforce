//! Rolling boulders (`RollingBoulder`, `DoodadType.Trap = 21`, variations `13` Left & `14` Right).
//!
//! Ported 1-to-1 from `RollingBoulder.cs` and `DoodadDestroyable.cs`:
//! - Waits until damaged while visible or triggered via `ExecuteFunction` `"Launch"` (`Call::Launch`).
//! - Rolls horizontally (`200 px/s` Left / `250 px/s` Right), smashing destructible blocks in its
//!   3-row path (`15` crush damage, slowing by `20` or `40 px/s` per block) and bouncing off
//!   indestructible (`health > 100`) blocks.
//! - Crushes units (`18` damage, gibs mooks, crushes hero) while `|xI| > minSpeed (30)`.
//! - Falls under gravity (`800 px/s²`), bounces (`bounceThreshold = -90`, `bounciness = 0.3`),
//!   animates through 24 rolling frames (`48x48`, `distancePerFrame = 8`), and shatters after
//!   `maxRollTime = 6.0 s` or when `hp <= 0`.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::blows::{Blows, Shell};
use crate::doodads::{DoodadSprites, Mook, MookExtra, MookKind, crush, feet_of, unit_in_reach};
use crate::parallax::{ParallaxCamera, TILE};
use crate::pathing::Cell;
use crate::player::{EnemyExplosion, Player, SPRITE_OFFSET_Y};
use crate::scenes::Role;
use crate::terrain::{TerrainGrid, TerrainHealth, crush_terrain_cell};
use crate::triggers::view_half;
use crate::vfx::{DustKind, VfxEvent, emit_vfx};

/// `RollingBoulder Left` prefab (`Trap` variation `13`).
pub const LAUNCH_SPEED_LEFT: f32 = 200.0;
/// `RollingBoulder Right` prefab (`Trap` variation `14`).
pub const LAUNCH_SPEED_RIGHT: f32 = 250.0;
/// `RollingBoulder.minSpeed` (both prefabs).
pub const MIN_SPEED: f32 = 30.0;
/// `RollingBoulder.collisionSlowdownPerBlock`.
pub const SLOWDOWN_PER_BLOCK: f32 = 20.0;
/// `RollingBoulder.bounceThreshold`.
pub const BOUNCE_THRESHOLD: f32 = -90.0;
/// `RollingBoulder.bounciness`.
pub const BOUNCINESS: f32 = 0.3;
/// `DoodadDestroyable.Update`: `yI -= 800f * dt`.
pub const GRAVITY: f32 = 800.0;
/// `RollingBoulder.distancePerFrame` (both prefabs).
pub const DISTANCE_PER_FRAME: f32 = 8.0;
/// `RollingBoulder.maxRollTime`.
pub const MAX_ROLL_TIME: f32 = 6.0;
/// `RollingBoulder.width` / `height` (`48x48`, 24 frames).
pub const WIDTH: f32 = 48.0;
pub const HEIGHT: f32 = 48.0;
pub const HALF_WIDTH: f32 = WIDTH * 0.5;
pub const HALF_HEIGHT: f32 = HEIGHT * 0.5;
/// `SpriteSM.offset.y` on `RollingBoulder Left/Right`.
pub const SPRITE_OFFSET_Y_BOULDER: f32 = 16.0;
pub const FRAMES: i32 = 24;
/// Prefab `health = 50`.
pub const HEALTH: i32 = 50;
/// `CollideWithBlocks` crush damage to blocks.
pub const BLOCK_CRUSH_DAMAGE: i32 = 15;
/// `RollingBoulder.Update` crush damage to units (`playerNum = -15`).
pub const UNIT_CRUSH_DAMAGE: i32 = 18;
/// `Mathf.Clamp(Time.deltaTime, 0, 0.0334)` of `DoodadDestroyable`.
const MAX_DT: f32 = 0.0334;

#[derive(Component, Debug, Clone)]
pub struct RollingBoulder {
    /// Bottom-center world position `(X, Y)` matching `RollingBoulder.cs`;
    /// the 48x48 sprite is drawn centered at `(X, Y + 16.0)`.
    pub pos: Vec2,
    pub vel: Vec2,
    /// `-1.0` for `RollingBoulder Left` (`Trap(13)`), `+1.0` for `RollingBoulder Right` (`Trap(14)`).
    pub launch_direction: f32,
    pub launch_speed: f32,
    pub has_launched: bool,
    pub has_been_damaged: bool,
    pub hp: i32,
    pub falling: bool,
    pub settled: bool,
    pub ground_height: f32,
    pub roll_timer: f32,
    pub rolling_frame: i32,
    pub last_x_frame_pos: f32,
    pub last_puff_x: f32,
    pub last_dust_x: f32,
    pub dead: bool,
}

impl RollingBoulder {
    pub fn new(cell: Cell, right: bool) -> Self {
        let pos = Vec2::new(cell.0 as f32 * TILE, cell.1 as f32 * TILE);
        Self {
            pos,
            vel: Vec2::ZERO,
            launch_direction: if right { 1.0 } else { -1.0 },
            launch_speed: if right {
                LAUNCH_SPEED_RIGHT
            } else {
                LAUNCH_SPEED_LEFT
            },
            has_launched: false,
            has_been_damaged: false,
            hp: HEALTH,
            falling: false,
            settled: true,
            ground_height: pos.y - 8.0,
            roll_timer: 0.0,
            rolling_frame: 0,
            last_x_frame_pos: pos.x,
            last_puff_x: pos.x,
            last_dust_x: pos.x,
            dead: false,
        }
    }

    /// `RollingBoulder.Launch()` (`RollingBoulder.cs:164-171`).
    pub fn launch(&mut self) {
        self.has_launched = true;
        self.vel.x = self.launch_speed * self.launch_direction;
        self.last_x_frame_pos = self.pos.x;
    }

    /// `RollingBoulder.Damage` (`RollingBoulder.cs:317-321`).
    pub fn damage(&mut self, amount: i32) {
        self.has_been_damaged = true;
        self.hp -= amount;
    }

    /// `(centerX, centerY)` from `Doodad.cs:111-113` (`offsetY = 16`).
    pub fn center(&self) -> Vec2 {
        self.pos + Vec2::new(0.0, SPRITE_OFFSET_Y_BOULDER)
    }

    fn frame_rect(&self) -> Rect {
        let x = self.rolling_frame.rem_euclid(FRAMES) as f32 * WIDTH;
        Rect::new(x, 0.0, x + WIDTH, HEIGHT)
    }
}

/// Spawns a `RollingBoulder` at grid `cell` (`right == false` -> `Trap(13)` Left,
/// `right == true` -> `Trap(14)` Right) with [`Role(cell)`] so `ExecuteFunction`
/// `"Launch"` (`Call::Launch`) can target it by cell.
pub fn spawn_rolling_boulder(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    cell: Cell,
    right: bool,
    z: f32,
) -> Entity {
    let boulder = RollingBoulder::new(cell, right);
    let center = boulder.center();
    let sprite = Sprite {
        image: sprites
            .map(|s| s.rolling_boulder.clone())
            .unwrap_or_default(),
        rect: Some(boulder.frame_rect()),
        custom_size: Some(Vec2::new(WIDTH, HEIGHT)),
        ..default()
    };
    commands
        .spawn((
            boulder,
            Role(cell),
            sprite,
            Transform::from_xyz(center.x, center.y, z),
        ))
        .id()
}

fn is_sort_of_visible(cam: Option<&Transform>, pos: Vec2, pad_x: f32, pad_y: f32) -> bool {
    let Some(cam) = cam else {
        return true;
    };
    let mid = cam.translation.truncate();
    let half = view_half(cam);
    (pos.x - mid.x).abs() <= half.x + pad_x && (pos.y - mid.y).abs() <= half.y + pad_y
}

/// Downward raycast over the 3 support columns `(X - 16, X, X + 16)` (`DoodadDestroyable.GetGroundHeight`).
fn probe_ground(grid: &TerrainGrid, pos: Vec2) -> (f32, Vec<(usize, usize)>) {
    let mut highest = -200.0_f32;
    let mut support_cells = Vec::with_capacity(3);
    let start_row = ((pos.y + TILE * 0.5) / TILE).floor() as i32;
    for dx in [-TILE, 0.0, TILE] {
        let col = ((pos.x + dx + TILE * 0.5) / TILE).floor() as i32;
        if col < 0 || col as usize >= grid.width {
            continue;
        }
        // Up to 64 px (4 rows) below `pos.y`.
        for row in ((start_row - 4).max(0)..=start_row.min(grid.height as i32 - 1)).rev() {
            if grid.is_solid(col, row) {
                let top = row as f32 * TILE + TILE * 0.5;
                if top <= pos.y + 0.5 {
                    if top > highest {
                        highest = top;
                    }
                    if top > pos.y - 9.0 {
                        support_cells.push((col as usize, row as usize));
                    }
                    break;
                }
            }
        }
    }
    (highest, support_cells)
}

/// Horizontal raycast from `origin` in direction `dir` (`-1` or `+1`) for distance
/// `HALF_WIDTH + |x_it|` (`RollingBoulder.CollideWithBlocks`).
fn collide_row_blocks(
    grid: &mut TerrainGrid,
    terrain_hp: &mut Option<ResMut<TerrainHealth>>,
    dirty: &mut Option<ResMut<crate::terrain::TerrainDirty>>,
    origin: Vec2,
    vel_x: &mut f32,
    x_it: &mut f32,
) {
    if *x_it == 0.0 {
        return;
    }
    let dir = x_it.signum();
    let row = ((origin.y + TILE * 0.5) / TILE).floor() as i32;
    if row < 0 || row as usize >= grid.height {
        return;
    }
    let reach = HALF_WIDTH + x_it.abs();
    let start_col = ((origin.x + TILE * 0.5) / TILE).floor() as i32;
    let end_col = ((origin.x + dir * reach + TILE * 0.5) / TILE).floor() as i32;
    let cols: Vec<i32> = if dir > 0.0 {
        (start_col..=end_col).collect()
    } else {
        (end_col..=start_col).rev().collect()
    };
    for col in cols {
        if col < 0 || col as usize >= grid.width {
            continue;
        }
        if !grid.is_solid(col, row) {
            continue;
        }
        let face_x = col as f32 * TILE - dir * (TILE * 0.5);
        let dist = (face_x - origin.x) * dir;
        if dist < 0.0 || dist > reach {
            continue;
        }
        let (ux, uy) = (col as usize, row as usize);
        let raw = grid.cells[uy][ux];
        let hp = terrain_hp
            .as_deref()
            .map(|th| grid.strength(th, (ux, uy)))
            .unwrap_or_else(|| grid.health_of(raw));
        let is_indestructible = matches!(raw, 13 | 39 | 63 | 64 | 65) || hp > 100;
        // Indestructible / high-health block (`component.health > 100`): bounce back.
        if is_indestructible {
            if *x_it != 0.0 && x_it.signum() == vel_x.signum() {
                *vel_x *= -1.0;
                *x_it = (dist - HALF_WIDTH).max(0.0) * dir;
            }
            return;
        }
        if vel_x.abs() - SLOWDOWN_PER_BLOCK > MIN_SPEED {
            let dec = if hp > 10 && vel_x.abs() - SLOWDOWN_PER_BLOCK * 2.0 >= MIN_SPEED {
                SLOWDOWN_PER_BLOCK * 2.0
            } else {
                SLOWDOWN_PER_BLOCK
            };
            if *vel_x < 0.0 {
                *vel_x += dec;
            } else {
                *vel_x -= dec;
            }
            if let Some(th) = terrain_hp.as_deref_mut() {
                crush_terrain_cell(grid, th, ux, uy, BLOCK_CRUSH_DAMAGE);
            } else {
                grid.cells[uy][ux] = 0;
            }
            if let Some(d) = dirty.as_deref_mut() {
                d.0 = true;
            }
        } else {
            *x_it = (dist - HALF_WIDTH).max(0.0) * dir;
            *vel_x = 0.0;
        }
        return;
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rolling_boulders(
    mut blows: Blows,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    cam_q: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<RollingBoulder>,
            Without<Player>,
        ),
    >,
    heroes: Query<&Transform, (With<Player>, Without<RollingBoulder>)>,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&MookExtra>, &Transform),
        (Without<RollingBoulder>, Without<Player>),
    >,
    mut boulders: Query<
        (Entity, &mut RollingBoulder, &mut Transform, &mut Sprite),
        (
            Without<crate::player::Bullet>,
            Without<crate::doodads::EnemyBullet>,
        ),
    >,
) {
    if blows.fb.cutscene.as_deref().is_some_and(|c| c.active)
        || blows.fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let cam = cam_q.single().ok();

    // 1) Collect shells for bullets/explosions/melee hitting boulders (`RollingBoulder.Damage`).
    let entries: Vec<(Entity, Shell)> = boulders
        .iter()
        .map(|(e, b, ..)| {
            (
                e,
                Shell {
                    center: b.center(),
                    half: Vec2::new(HALF_WIDTH, HALF_HEIGHT),
                    round: 0.0,
                },
            )
        })
        .collect();
    let shells: Vec<Shell> = entries.iter().map(|(_, s)| *s).collect();
    let hits = blows.places(&shells);
    for (idx, dmg, _) in hits {
        if let Ok((_, mut b, ..)) = boulders.get_mut(entries[idx].0) {
            b.damage(dmg);
        }
    }

    // 2) Step each boulder (`RollingBoulder.Update` + `DoodadDestroyable.Update`).
    for (ent, mut b, mut tf, mut sprite) in &mut boulders {
        if b.dead {
            continue;
        }
        // Check `hp <= 0` from damage.
        if b.hp <= 0 {
            kill_boulder(&mut blows, &mut grid, ent, &mut b);
            continue;
        }

        // Auto-launch if damaged while visible (`RollingBoulder.cs:96-99`).
        if !b.has_launched && b.has_been_damaged && is_sort_of_visible(cam, b.pos, 128.0, 80.0) {
            b.launch();
            emit_sfx(&mut blows.fb.sfx, Sfx::SlabHit);
        }

        // Gravity & ground support (`DoodadDestroyable.Update` / `GetGroundHeight`).
        if is_sort_of_visible(cam, b.pos, 160.0, 128.0) {
            let (gh, support) = probe_ground(&grid, b.pos);
            b.ground_height = gh;
            let hit_ratio = support.len() as f32 / 3.0;
            // `RollingBoulder.GroundBelowInadiquate`: while rolling, only 0 support is inadequate.
            let inadequate = if b.vel.x.abs() < MIN_SPEED {
                hit_ratio <= 0.5
            } else {
                hit_ratio == 0.0
            };
            if inadequate {
                for (col, row) in support {
                    if let Some(th) = blows.fb.terrain_hp.as_deref_mut() {
                        crush_terrain_cell(&mut grid, th, col, row, 5);
                    }
                    if let Some(d) = blows.fb.dirty.as_deref_mut() {
                        d.0 = true;
                    }
                }
            }
            if hit_ratio == 0.0 {
                b.falling = true;
            }
            if b.falling && (b.pos.y > b.ground_height + 8.0 || b.vel.y > 0.0) {
                b.settled = false;
                b.vel.y -= GRAVITY * dt;
                let dy = b.vel.y * dt;
                if b.pos.y + dy <= b.ground_height + 8.0 {
                    b.pos.y = b.ground_height + 8.0;
                    // `DoodadDestroyable.Land` + `RollingBoulder.Bounce`.
                    if let Some(shake) = blows.fb.shake.as_deref_mut() {
                        shake.trauma = shake.trauma.max(0.3);
                    }
                    emit_sfx(&mut blows.fb.sfx, Sfx::SlabHit);
                    if b.has_launched {
                        platformer_core::hazards::apply_vertical_bounce(
                            &mut b.vel.y,
                            BOUNCE_THRESHOLD,
                            BOUNCINESS,
                        );
                    } else {
                        b.vel.y = 0.0;
                        b.settled = true;
                        b.falling = false;
                    }
                } else {
                    b.pos.y += dy;
                }
            }
        }

        // Horizontal movement & block smashing (`RollingBoulder.RunXMovement`).
        if b.vel.x != 0.0 {
            let mut x_it = b.vel.x * dt;
            let origin = b.pos;
            collide_row_blocks(
                &mut grid,
                &mut blows.fb.terrain_hp,
                &mut blows.fb.dirty,
                origin,
                &mut b.vel.x,
                &mut x_it,
            );
            if b.vel.x.abs() > MIN_SPEED {
                collide_row_blocks(
                    &mut grid,
                    &mut blows.fb.terrain_hp,
                    &mut blows.fb.dirty,
                    origin + Vec2::new(0.0, TILE),
                    &mut b.vel.x,
                    &mut x_it,
                );
            }
            if b.vel.x.abs() > MIN_SPEED {
                collide_row_blocks(
                    &mut grid,
                    &mut blows.fb.terrain_hp,
                    &mut blows.fb.dirty,
                    origin + Vec2::new(0.0, TILE * 2.0),
                    &mut b.vel.x,
                    &mut x_it,
                );
            }
            b.pos.x += x_it;

            // 24-frame rolling animation (`RollingBoulder.cs:204-221`).
            let dist = (b.pos.x - b.last_x_frame_pos).abs();
            let steps = (dist / DISTANCE_PER_FRAME).floor() as i32;
            if steps != 0 {
                let sign = if b.vel.x >= 0.0 { 1 } else { -1 };
                b.rolling_frame = (b.rolling_frame + steps * -sign).rem_euclid(FRAMES);
                b.last_x_frame_pos = b.pos.x;
                sprite.rect = Some(b.frame_rect());
            }
        }

        // Sync visual transform (`center = pos + (0, 16)`).
        let center = b.center();
        tf.translation.x = center.x;
        tf.translation.y = center.y;

        if !b.has_launched {
            continue;
        }

        // Crush units while rolling above `minSpeed` (`RollingBoulder.cs:100-107`).
        if b.vel.x.abs() > MIN_SPEED {
            let reach = Vec2::new(HALF_WIDTH + 1.0, HALF_HEIGHT);
            for (me, mut mook, extra, mtf) in &mut mooks {
                if !mook.alive {
                    continue;
                }
                let who = Victim::of(extra);
                let feet = feet_of(mtf, who.kind.frame_dims().2);
                if unit_in_reach(center, reach, feet, who.kind.unit_size()) {
                    mook.alive = false;
                    blows.commands.entity(me).try_despawn();
                    blows.commands.entity(mook.gun).try_despawn();
                    crush(&mut blows.commands, &mut blows.fb.vfx, who, feet);
                    emit_sfx(&mut blows.fb.sfx, Sfx::MookDeath);
                    emit_sfx(&mut blows.fb.sfx, Sfx::GibSplat);
                }
            }
            for htf in &heroes {
                let feet = feet_of(htf, SPRITE_OFFSET_Y);
                if unit_in_reach(center, reach, feet, MookKind::Regular.unit_size()) {
                    crate::flame_worm::strike_hero(&mut enemy_booms, feet, UNIT_CRUSH_DAMAGE);
                }
            }
        }

        // Dust, puffs & screen shake while rolling on ground (`RollingBoulder.cs:129-149`).
        if b.vel.x.abs() >= 10.0 && b.pos.y <= b.ground_height + 9.0 {
            if (b.last_puff_x - b.pos.x).abs() > 24.0 {
                b.last_puff_x = b.pos.x;
                emit_vfx(
                    &mut blows.fb.vfx,
                    VfxEvent::Dust {
                        kind: DustKind::Land,
                        pos: Vec2::new(b.pos.x, b.ground_height),
                        vel: Vec2::ZERO,
                        flip: b.vel.x > 0.0,
                        bloody: false,
                    },
                );
            }
            if (b.last_dust_x - b.pos.x).abs() > 4.0 {
                b.last_dust_x = b.pos.x;
                emit_vfx(
                    &mut blows.fb.vfx,
                    VfxEvent::TileChip {
                        pos: b.pos,
                        wood: false,
                        count: 2,
                    },
                );
                if let Some(shake) = blows.fb.shake.as_deref_mut() {
                    shake.trauma = shake.trauma.max(0.3);
                }
            }
        }

        // Roll lifetime (`RollingBoulder.cs:111-118`): shatter after `maxRollTime` (6 s) or if fallen off map.
        if b.roll_timer <= MAX_ROLL_TIME && b.pos.y >= -64.0 {
            b.roll_timer += dt;
        } else {
            kill_boulder(&mut blows, &mut grid, ent, &mut b);
        }
    }
}

/// `RollingBoulder.Death()` (`RollingBoulder.cs:224-252`).
fn kill_boulder(blows: &mut Blows, grid: &mut TerrainGrid, ent: Entity, b: &mut RollingBoulder) {
    if b.dead {
        return;
    }
    b.dead = true;
    // Disturb blocks directly above `(X - 8, Y + 16)` and `(X + 8, Y + 16)`.
    for dx in [-8.0_f32, 8.0] {
        let col = ((b.pos.x + dx + TILE * 0.5) / TILE).floor() as i32;
        let row = ((b.pos.y + TILE * 2.5) / TILE).floor() as i32;
        grid.disturb(col, row);
    }
    emit_sfx(&mut blows.fb.sfx, Sfx::TileBreakStone);
    emit_vfx(
        &mut blows.fb.vfx,
        VfxEvent::TileChip {
            pos: b.center(),
            wood: false,
            count: 16,
        },
    );
    blows.commands.entity(ent).try_despawn();
}
