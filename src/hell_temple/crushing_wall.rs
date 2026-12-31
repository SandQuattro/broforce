//! `HellCrushingWall` (`DoodadType.Trap = 21`, `variation = 6`, `CrushingWall.cs`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{EnemyClock, Mook, MookExtra, MookKind, crush, feet_of, unit_in_reach};
use crate::flame_worm::{CRUSH_DAMAGE, strike_hero};
use crate::hanging::{cell_of, is_frozen};
use crate::parallax::TILE;
use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, TERRAIN_HALF};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::*;

/// `DirectionEnum` of a `CrushingWall`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrushDir {
    Left,
    Right,
    Up,
    Down,
}

impl CrushDir {
    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }

    pub fn delta(self) -> Vec2 {
        match self {
            Self::Left => Vec2::NEG_X,
            Self::Right => Vec2::X,
            Self::Up => Vec2::Y,
            Self::Down => Vec2::NEG_Y,
        }
    }
}

/// `HellCrushingWall` (`CrushingWall.cs`): 2×2 stone crusher block that detects the
/// hero along its open corridor, shakes for `0.4 s`, notifies neighboring walls,
/// advances at `40 px/s` crushing units against solid terrain, waits `3.0 s`, and
/// returns to its starting recess.
#[derive(Component, Debug)]
pub struct CrushingWall {
    /// Lower-left cell world center (`CrushingWall.X, Y`).
    pub pos: Vec2,
    pub col: i32,
    pub row: i32,
    pub dir: Option<CrushDir>,
    pub crush_distance: f32,
    pub original_crush_distance: f32,
    pub crushing: bool,
    pub can_crush: bool,
    pub returning: bool,
    pub crush_delay: f32,
    pub reset_delay: f32,
    pub shake_delay: f32,
    pub shake_counter: f32,
    pub grind_timer: f32,
    pub hp: i32,
    pub destroyed: bool,
}

impl CrushingWall {
    pub(super) fn new(col: i32, row: i32) -> Self {
        Self {
            pos: Vec2::new(col as f32, row as f32) * TILE,
            col,
            row,
            dir: None,
            crush_distance: 128.0,
            original_crush_distance: 128.0,
            crushing: false,
            can_crush: true,
            returning: false,
            crush_delay: WALL_CRUSH_DELAY,
            reset_delay: 0.0,
            shake_delay: 0.0,
            shake_counter: 0.0,
            grind_timer: 0.0,
            hp: WALL_HP,
            destroyed: false,
        }
    }

    pub fn center(&self) -> Vec2 {
        self.pos + Vec2::splat(8.0)
    }

    pub fn cells(&self) -> [(i32, i32); 4] {
        [
            (self.col, self.row),
            (self.col + 1, self.row),
            (self.col, self.row + 1),
            (self.col + 1, self.row + 1),
        ]
    }

    pub fn occupies(&self, col: i32, row: i32) -> bool {
        (self.col..=self.col + 1).contains(&col) && (self.row..=self.row + 1).contains(&row)
    }

    /// `CrushingWall.FindDirection`.
    pub(super) fn find_direction(&mut self, grid: &TerrainGrid) {
        let (c, r) = (self.col, self.row);
        if !grid.is_solid(c - 1, r) && !grid.is_solid(c - 1, r + 1) {
            self.dir = Some(CrushDir::Left);
            let mut i = 1;
            while c - i > 0 && !grid.is_solid(c - i, r) && !grid.is_solid(c - i, r + 1) {
                i += 1;
            }
            self.crush_distance = (i - 1) as f32 * TILE;
        } else if !grid.is_solid(c + 2, r) && !grid.is_solid(c + 2, r + 1) {
            self.dir = Some(CrushDir::Right);
            let mut j = 1;
            while c + j < grid.width as i32
                && !grid.is_solid(c + 1 + j, r)
                && !grid.is_solid(c + 1 + j, r + 1)
            {
                j += 1;
            }
            self.crush_distance = (j - 1) as f32 * TILE;
        } else if !grid.is_solid(c, r + 2) && !grid.is_solid(c + 1, r + 2) {
            self.dir = Some(CrushDir::Up);
            let mut k = 1;
            while r + 1 + k < grid.height as i32
                && !grid.is_solid(c, r + 1 + k)
                && !grid.is_solid(c + 1, r + 1 + k)
            {
                k += 1;
            }
            self.crush_distance = (k - 1) as f32 * TILE;
        } else if !grid.is_solid(c, r - 1) && !grid.is_solid(c + 1, r - 1) {
            self.dir = Some(CrushDir::Down);
            let mut l = 1;
            while r - l > 0 && !grid.is_solid(c, r - l) && !grid.is_solid(c + 1, r - l) {
                l += 1;
            }
            self.crush_distance = (l - 1) as f32 * TILE;
        }
        self.original_crush_distance = self.crush_distance;
    }

    /// `CrushingWall.CheckStartCrushing`.
    pub(super) fn sees_hero(&self, grid: &TerrainGrid, feet: Vec2) -> bool {
        let Some(dir) = self.dir else {
            return false;
        };
        let (x, y) = (self.pos.x, self.pos.y);
        let reach = self.crush_distance + TILE;
        let hero_mid = feet + Vec2::new(0.0, 6.0);
        let (origin, in_box) = match dir {
            CrushDir::Left => {
                let origin = Vec2::new(x - 4.0, y - 4.0 + 6.0);
                let ok = feet.x < x + 1.0
                    && x - 4.0 - feet.x <= reach
                    && (feet.y - (y + 6.0)).abs() <= 20.0;
                (origin, ok)
            }
            CrushDir::Right => {
                let origin = Vec2::new(x + 16.0, y - 4.0 + 6.0);
                let ok = feet.x > x + 11.0
                    && feet.x - (x + 16.0) <= reach
                    && (feet.y - (y + 6.0)).abs() <= 20.0;
                (origin, ok)
            }
            CrushDir::Up => {
                let origin = Vec2::new(x + 8.0, y + 18.0);
                let ok = feet.y > y + 12.0
                    && feet.y - (y + 12.0) <= reach
                    && (feet.x - (x + 8.0)).abs() <= 24.0;
                (origin, ok)
            }
            CrushDir::Down => {
                let origin = Vec2::new(x + 8.0, y - 4.0);
                let ok = feet.y < y - 2.0
                    && y - 4.0 - feet.y <= reach
                    && (feet.x - (x + 8.0)).abs() <= 24.0;
                (origin, ok)
            }
        };
        if !in_box {
            return false;
        }
        let way = hero_mid - origin;
        let dist = way.length();
        if dist <= 6.0 {
            return true;
        }
        self.ray_ahead(grid, origin, way / dist, dist - 6.0)
            .is_none()
    }

    pub(super) fn stop_crushing(
        &mut self,
        shake: &mut Option<ResMut<CameraShake>>,
        sfx: &mut Option<ResMut<Messages<Sfx>>>,
    ) {
        self.crushing = false;
        self.can_crush = false;
        self.reset_delay = WALL_RESET_DELAY;
        if let Some(shake) = shake.as_deref_mut() {
            shake.add(0.3);
        }
        emit_sfx(sfx, Sfx::CrushWallHit);
    }

    /// Distance from `origin` along `dir` (up to `max_dist`) to the first solid cell
    /// NOT occupied by this wall.
    pub(super) fn ray_ahead(
        &self,
        grid: &TerrainGrid,
        origin: Vec2,
        dir: Vec2,
        max_dist: f32,
    ) -> Option<f32> {
        let steps = max_dist.ceil() as i32;
        for step in 0..=steps {
            let d = (step as f32).min(max_dist);
            let at = origin + dir * d;
            let (col, row) = (cell_of(at.x), cell_of(at.y));
            if !self.occupies(col, row) && grid.is_solid(col, row) {
                return Some(d);
            }
        }
        None
    }
}

/// Moves, triggers, crushes, returns, and damages `HellCrushingWall`s (`CrushingWall.cs`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_crushing_walls(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    mut grid: ResMut<TerrainGrid>,
    mut hits: TempleHits,
    mut fb: TempleFeedback,
    mut shots: Query<
        (&mut Bullet, &Transform, Option<&StrikeBox>),
        (Without<CrushingWall>, Without<Player>),
    >,
    mut hero_q: Query<
        (&Player, &mut Transform, Option<&PlayerIntro>, &PlayerLife),
        (Without<CrushingWall>, Without<Bullet>, Without<Mook>),
    >,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&MookExtra>, &Transform),
        (Without<CrushingWall>, Without<Bullet>, Without<Player>),
    >,
    mut walls: Query<(Entity, &mut CrushingWall, &mut Transform)>,
) {
    if walls.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let (blasts, doodad_blows) = hits.collect(&mut fb);

    // 1) Resolve weapon/blast damage on CrushingWalls (`hp = 25`).
    let half = Vec2::splat(16.0);
    for (pos, radius, damage) in &blasts {
        for (_, mut wall, _) in &mut walls {
            if !wall.destroyed
                && (wall.center() - *pos)
                    .abs()
                    .cmplt(half + Vec2::splat(*radius))
                    .all()
            {
                wall.hp -= *damage;
            }
        }
    }
    for &at in &doodad_blows {
        for (_, mut wall, _) in &mut walls {
            if !wall.destroyed
                && (wall.center() - at)
                    .abs()
                    .cmplt(half + Vec2::splat(DoodadBlow::REACH))
                    .all()
            {
                wall.hp -= DoodadBlow::DAMAGE;
            }
        }
    }
    for (mut shot, stf, strike) in &mut shots {
        if spares_doodads(&shot.def, strike) {
            continue;
        }
        let from = stf.translation.truncate();
        let reach = strike.map_or(Vec2::splat(SHOT_REACH), |s| s.half);
        let dmg = if strike.is_some() {
            shot.def.damage.min(MELEE_DAMAGE)
        } else {
            shot.def.damage
        };
        for (_, mut wall, _) in &mut walls {
            if !wall.destroyed && (wall.center() - from).abs().cmplt(half + reach).all() {
                wall.hp -= dmg;
                if strike.is_none() && shot.def.sprite.is_some() {
                    shot.life = shot.life.min(dt * 2.0);
                }
            }
        }
    }

    // 2) Initialize directions & handle destruction, movement, crushing, and neighbor wakeup.
    let hero_positions: Vec<Vec2> = hero_q
        .iter()
        .filter(|(_, _, intro, life)| !intro.is_some_and(|i| i.pending) && !life.dead)
        .map(|(_, tf, ..)| feet_of(tf, SPRITE_OFFSET_Y))
        .collect();
    let hero_feet = hero_positions.first().copied();
    let mut notify_cells: Vec<(i32, i32)> = Vec::new();
    let mut crush_zones: Vec<(Vec2, Vec2)> = Vec::new();
    let mut push_steps: Vec<(Vec2, Vec2, Vec2)> = Vec::new();

    for (entity, mut wall, mut tf) in &mut walls {
        if wall.destroyed {
            continue;
        }
        if wall.hp <= 0 {
            wall.destroyed = true;
            for cell in wall.cells() {
                grid.caged.remove(&cell);
            }
            emit_sfx(&mut fb.sfx, Sfx::BeehiveBurst);
            emit_vfx(
                &mut fb.vfx.p1(),
                VfxEvent::CeilingDebris {
                    pos: wall.center(),
                    stone: true,
                },
            );
            commands.entity(entity).try_despawn();
            continue;
        }
        if wall.dir.is_none() {
            wall.find_direction(&grid);
        }

        if !wall.crushing {
            if wall.can_crush {
                if let Some(feet) = hero_feet
                    && wall.sees_hero(&grid, feet)
                {
                    wall.crushing = true;
                }
            } else if wall.reset_delay > 0.0 {
                wall.reset_delay -= dt;
                if wall.reset_delay <= 0.0 {
                    wall.dir = wall.dir.map(CrushDir::opposite);
                    if !wall.returning {
                        wall.returning = true;
                        wall.can_crush = true;
                        wall.crushing = true;
                        wall.crush_delay = WALL_CRUSH_DELAY;
                        wall.crush_distance =
                            (wall.original_crush_distance - wall.crush_distance).max(0.0);
                    } else {
                        wall.returning = false;
                        wall.can_crush = true;
                        wall.crush_delay = WALL_CRUSH_DELAY;
                        wall.crush_distance = wall.original_crush_distance;
                    }
                }
            }
            tf.translation.x = wall.pos.x + 8.0;
            tf.translation.y = wall.pos.y + 8.0;
            continue;
        }

        // Active crushing movement (`CrushingWall.RunMovement`).
        wall.shake_delay -= dt;
        wall.grind_timer -= dt;
        if wall.grind_timer <= 0.0 {
            wall.grind_timer = WALL_GRIND_INTERVAL;
            emit_sfx(&mut fb.sfx, Sfx::CrushWallGrind);
        }
        if wall.shake_delay < 0.0 {
            wall.shake_delay += WALL_SHAKE_INTERVAL;
            if let Some(shake) = fb.shake.as_deref_mut() {
                shake.add(0.15);
            }
        }
        if wall.crush_delay > 0.0 {
            wall.crush_delay -= dt;
            let jitter = wall.shake_counter.sin().round();
            wall.shake_counter += dt * 60.0;
            tf.translation.x = wall.pos.x + 8.0 + jitter;
            tf.translation.y = wall.pos.y + 8.0;
            if wall.crush_delay <= 0.0 {
                let (c, r) = (wall.col, wall.row);
                notify_cells.extend([(c, r + 2), (c - 1, r), (c + 2, r), (c, r - 2)]);
            }
            continue;
        }

        let Some(dir) = wall.dir else {
            continue;
        };
        let step = dir.delta() * (WALL_SPEED * dt);
        wall.crush_distance -= WALL_SPEED * dt;
        wall.pos += step;
        push_steps.push((wall.center(), half, step));

        let mut hit_stop = wall.crush_distance < 0.0;
        let (x, y) = (wall.pos.x, wall.pos.y);
        let probes: [(Vec2, Vec2, Vec2); 2] = match dir {
            CrushDir::Left => [
                (
                    Vec2::new(x - 4.0, y),
                    Vec2::new(x - 8.0, y),
                    Vec2::splat(6.0),
                ),
                (
                    Vec2::new(x - 4.0, y + 16.0),
                    Vec2::new(x - 4.0, y + 16.0),
                    Vec2::splat(6.0),
                ),
            ],
            CrushDir::Right => [
                (
                    Vec2::new(x + 20.0, y),
                    Vec2::new(x + 28.0, y),
                    Vec2::splat(6.0),
                ),
                (
                    Vec2::new(x + 20.0, y + 16.0),
                    Vec2::new(x + 28.0, y + 16.0),
                    Vec2::splat(6.0),
                ),
            ],
            CrushDir::Up => [
                (
                    Vec2::new(x, y + 20.0),
                    Vec2::new(x, y + 24.0),
                    Vec2::splat(6.0),
                ),
                (
                    Vec2::new(x + 16.0, y + 20.0),
                    Vec2::new(x + 16.0, y + 24.0),
                    Vec2::splat(6.0),
                ),
            ],
            CrushDir::Down => [
                (
                    Vec2::new(x, y - 4.0),
                    Vec2::new(x, y - 4.0),
                    Vec2::splat(6.0),
                ),
                (
                    Vec2::new(x + 16.0, y - 4.0),
                    Vec2::new(x + 16.0, y - 4.0),
                    Vec2::splat(6.0),
                ),
            ],
        };
        for (ray_origin, crush_at, crush_half) in probes {
            if let Some(dist) = wall.ray_ahead(&grid, ray_origin, dir.delta(), 16.0) {
                if dist < 14.0 {
                    crush_zones.push((crush_at, crush_half));
                }
                if dist <= 4.0 {
                    hit_stop = true;
                }
            }
        }
        if hit_stop {
            wall.stop_crushing(&mut fb.shake, &mut fb.sfx);
        }

        // `CrushingWall.ReassignBlocks`.
        let (new_col, new_row) = (cell_of(wall.pos.x), cell_of(wall.pos.y));
        if (new_col, new_row) != (wall.col, wall.row) {
            for cell in wall.cells() {
                grid.caged.remove(&cell);
            }
            wall.col = new_col;
            wall.row = new_row;
            for cell in wall.cells() {
                grid.caged.insert(cell);
            }
        }
        tf.translation.x = wall.pos.x + 8.0;
        tf.translation.y = wall.pos.y + 8.0;
    }

    // 3) Wake adjacent CrushingWalls (`NotifyNearbyWalls`).
    if !notify_cells.is_empty() {
        for (_, mut wall, _) in &mut walls {
            if !wall.destroyed
                && wall.can_crush
                && !wall.crushing
                && notify_cells.iter().any(|&(c, r)| wall.occupies(c, r))
            {
                wall.crushing = true;
            }
        }
    }

    // 4) Push heroes ahead of moving walls and crush heroes/mooks caught against terrain.
    for (_, mut htf, intro, life) in &mut hero_q {
        if intro.is_some_and(|i| i.pending) || life.dead {
            continue;
        }
        let mut feet = feet_of(&htf, SPRITE_OFFSET_Y);
        let hero_center = feet + Vec2::new(0.0, TERRAIN_HALF.y);
        for &(wcenter, whalf, step) in &push_steps {
            if (hero_center - wcenter)
                .abs()
                .cmplt(whalf + TERRAIN_HALF)
                .all()
            {
                feet += step;
                htf.translation.x = feet.x;
                htf.translation.y = feet.y + SPRITE_OFFSET_Y;
            }
        }
        for &(at, reach) in &crush_zones {
            if unit_in_reach(at, reach, feet, MookKind::Regular.unit_size()) {
                strike_hero(&mut fb.enemy_booms.p1(), feet, CRUSH_DAMAGE);
                break;
            }
        }
    }

    if !crush_zones.is_empty() {
        for (me, mut mook, extra, mtf) in &mut mooks {
            if !mook.alive {
                continue;
            }
            let who = crate::beheading::Victim::of(extra);
            let feet = feet_of(mtf, who.kind.frame_dims().2);
            if crush_zones
                .iter()
                .any(|&(at, reach)| unit_in_reach(at, reach, feet, who.kind.unit_size()))
            {
                mook.alive = false;
                commands.entity(me).try_despawn();
                commands.entity(mook.gun).try_despawn();
                crush(&mut commands, &mut fb.vfx.p1(), who, feet);
                emit_sfx(&mut fb.sfx, Sfx::MookDeath);
                emit_sfx(&mut fb.sfx, Sfx::GibSplat);
            }
        }
    }
}
