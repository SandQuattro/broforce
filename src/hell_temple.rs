//! Hell Mission 5 (`Temple`) interactive hazards and set-pieces:
//! - `HellCrushingWall` (`DoodadType.Trap = 21`, `variation = 6`, `CrushingWall.cs`)
//! - `Blood Altar` (`DoodadType.Switch = 24`, `variation = 1`, `AltarBase.cs`)
//! - `Brazier` (`DoodadType.HangingDoodads = 29`, `variation = 1`, `BrazierBlock.cs`)
//! - `Hell Chandelier 1` chain anchor (`DoodadType.Boulder = 63`, `variation = 4`, `ChainAnchor.cs`)

use std::collections::HashSet;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::DoodadBlow;
use crate::chains::{Bouncy, Chain, ChainLink};
use crate::doodads::{
    Blaze, DoodadSprites, EnemyBullet, EnemyClock, Mook, MookExtra, MookKind, Z_DOODAD, crush,
    feet_of, unit_in_reach,
};
use crate::flame_worm::{CRUSH_DAMAGE, strike_hero};
use crate::hanging::{cell_of, is_frozen};
use crate::hell_air::Emitter;
use crate::input::PlayerInput;
use crate::level::{BiomeTheme, LevelData};
use crate::parallax::TILE;
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    TERRAIN_HALF, spares_doodads,
};
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx, next_unit};

pub const CRUSH_WALL_TRAP: u16 = 21;
pub const BLOOD_ALTAR_SWITCH: u16 = 24;
pub const BRAZIER_DOODAD: u16 = 29;
pub const CHANDELIER_BOULDER: u16 = 63;

const Z_WALL: f32 = Z_DOODAD + 0.14;
const Z_ALTAR: f32 = Z_DOODAD + 0.15;
const Z_BRAZIER: f32 = Z_DOODAD + 0.21;

/// `CrushingWall.cs` constants.
const WALL_SPEED: f32 = 40.0;
const WALL_CRUSH_DELAY: f32 = 0.4;
const WALL_RESET_DELAY: f32 = 3.0;
const WALL_HP: i32 = 25;
const WALL_SHAKE_INTERVAL: f32 = 0.05;
const WALL_GRIND_INTERVAL: f32 = 0.55;

/// `AltarBase.cs` constants (`bloodAmountRequiredToTrigger = 30` on `Blood Altar` prefab).
pub const ALTAR_BLOOD_REQUIRED: u32 = 30;
const ALTAR_HP: i32 = 40;
const ALTAR_ANIM_STEP: f32 = 0.065;
const ALTAR_BLOOD_FRAME_TIME: f32 = 0.05;
const ALTAR_BLOOD_FRAMES: usize = 32;

/// `BrazierBlock.cs` constants (`Brazier` prefab).
const BRAZIER_HP: i32 = 4;
const BRAZIER_SHAKE_TIME: f32 = 0.5;
const BRAZIER_GRAVITY: f32 = 1000.0;
const BRAZIER_MAX_FALL: f32 = 1200.0;
const BRAZIER_BURN_RADIUS: f32 = 40.0;
const BRAZIER_FIRE_DAMAGE: i32 = 15;

const SHOT_REACH: f32 = 8.0;
const MELEE_DAMAGE: i32 = 3;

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
    fn new(col: i32, row: i32) -> Self {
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
    fn find_direction(&mut self, grid: &TerrainGrid) {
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
    fn sees_hero(&self, grid: &TerrainGrid, feet: Vec2) -> bool {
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

    fn stop_crushing(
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
    fn ray_ahead(&self, grid: &TerrainGrid, origin: Vec2, dir: Vec2, max_dist: f32) -> Option<f32> {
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

/// `Blood Altar` (`AltarBase.cs`): 2×2 Hell altar with a `32×64` skull monument above it.
/// Collecting `30` blood splatters fills the skull ritual progress, animates the base
/// (`0 -> 27`), shakes the camera, and fires its attached `TriggerKind::Altar` event.
#[derive(Component, Debug)]
pub struct BloodAltar {
    pub cell: (i32, i32),
    pub pos: Vec2,
    pub hp: i32,
    pub blood_amount: u32,
    pub required: u32,
    pub skull_progress: Entity,
    pub base_frame: usize,
    pub head_frame: usize,
    pub anim_delay: f32,
    pub ping: bool,
    pub triggered: bool,
    /// Queued `(anim_entity, progress_after_anim)` matching `AltarBase.bloodAnimations`.
    pub pending_anims: Vec<(Entity, f32)>,
}

/// `AltarBloodAnimation` (`AnimatedTextureRandomRow.cs`): `32×64`, 32 frames at `0.05 s`.
#[derive(Component, Debug)]
pub struct AltarBloodAnim {
    row: usize,
    frame: usize,
    counter: f32,
    done: bool,
}

impl BloodAltar {
    pub fn progress(&self) -> f32 {
        self.blood_amount as f32 / self.required.max(1) as f32
    }

    pub fn center(&self) -> Vec2 {
        self.pos + Vec2::splat(8.0)
    }

    pub fn skull_pos(&self) -> Vec2 {
        self.pos + Vec2::new(8.0, 56.0)
    }

    pub fn cells(&self) -> [(i32, i32); 4] {
        let (c, r) = self.cell;
        [(c, r), (c + 1, r), (c, r + 1), (c + 1, r + 1)]
    }

    /// `AltarBase.Bloody`: records one blood splatter and queues its skull animation.
    pub fn feed_blood(
        &mut self,
        commands: &mut Commands,
        sprites: Option<&DoodadSprites>,
        rng: &mut u32,
    ) {
        if self.blood_amount >= self.required {
            return;
        }
        self.blood_amount += 1;
        let row = (next_unit(rng) * 4.0).floor() as usize % 4;
        let anim_entity = commands
            .spawn((
                AltarBloodAnim {
                    row,
                    frame: 0,
                    counter: 0.0,
                    done: false,
                },
                Sprite {
                    image: sprites
                        .map(|s| s.blood_altar_anim.clone())
                        .unwrap_or_default(),
                    rect: Some(Rect::new(
                        0.0,
                        row as f32 * 64.0,
                        32.0,
                        (row + 1) as f32 * 64.0,
                    )),
                    ..default()
                },
                Transform::from_translation(
                    self.skull_pos()
                        .extend(Z_ALTAR + 0.04 + (self.blood_amount as f32) * 1e-4),
                ),
            ))
            .id();
        self.pending_anims.push((anim_entity, self.progress()));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum BrazierMotion {
    Hangs,
    Shakes(f32),
    Falls(f32),
    Gone,
}

/// `Brazier` (`BrazierBlock.cs`, `hangingDoodads[1]` in Hell): 1×1 burning hanging pot
/// suspended by a `ChainAnchor` + `Bouncy`. When its chain snaps or it takes fatal
/// damage, it falls and bursts into a `40 px` fire blast that burns units and ground.
#[derive(Component)]
pub struct Brazier {
    pub pos: Vec2,
    pub cell: (i32, i32),
    pub hp: i32,
    pub lit: bool,
    motion: BrazierMotion,
    chain: Chain,
    bouncy: Bouncy,
}

impl Brazier {
    pub fn is_whole(&self) -> bool {
        self.motion != BrazierMotion::Gone
    }

    fn let_go(&mut self) {
        if self.motion == BrazierMotion::Hangs {
            self.motion = BrazierMotion::Shakes(BRAZIER_SHAKE_TIME);
        }
        self.chain.let_go();
    }
}

/// `ChainAnchor` + `Bouncy` attachment for `Hell Chandelier 1` (`Boulder(4)` in Hell),
/// keeping its 3×1 `WideCrate` suspended until its chain breaks or is stepped on 3 times.
#[derive(Component)]
pub struct ChandelierChain {
    pub doodad: usize,
    pub col: usize,
    pub row: usize,
    pub pos: Vec2,
    pub released: bool,
    chain: Chain,
    bouncy: Bouncy,
}

/// Cells occupied at level start by `HellCrushingWall`, `BloodAltar`, and `Brazier`
/// so `TerrainGrid::from_level` treats them as solid immediately.
pub fn covered_cells(level: &LevelData) -> HashSet<(i32, i32)> {
    let mut cells = HashSet::new();
    let theme = level.biome_theme();
    if !matches!(theme, BiomeTheme::Hell | BiomeTheme::Desert) {
        return cells;
    }
    for d in &level.doodads {
        match (theme, d.dtype, d.variation) {
            (BiomeTheme::Hell, CRUSH_WALL_TRAP, 6) | (BiomeTheme::Hell, BLOOD_ALTAR_SWITCH, 1) => {
                for dx in 0..=1 {
                    for dy in 0..=1 {
                        cells.insert((d.x + dx, d.y + dy));
                    }
                }
            }
            (BiomeTheme::Hell, BRAZIER_DOODAD, 1) | (BiomeTheme::Desert, BRAZIER_DOODAD, 6) => {
                cells.insert((d.x, d.y));
            }
            _ => {}
        }
    }
    cells
}

/// Spawns `HellCrushingWall`, `BloodAltar`, `Brazier`, and `ChandelierChain` entities
/// for Hell missions.
pub fn spawn_hell_temple_doodads(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let theme = level.biome_theme();
    if !matches!(theme, BiomeTheme::Hell | BiomeTheme::Desert) {
        return;
    }
    let mut z_seq = 0u32;
    for (idx, d) in level.doodads.iter().enumerate() {
        let pos = Vec2::new(d.x as f32, d.y as f32) * TILE;
        match (theme, d.dtype, d.variation) {
            (BiomeTheme::Hell, CRUSH_WALL_TRAP, 6) => {
                let wall = CrushingWall::new(d.x, d.y);
                let z = Z_WALL + z_seq as f32 * 1e-4;
                z_seq += 1;
                commands.spawn((
                    wall,
                    Sprite {
                        image: sprites.crushing_wall.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + 8.0, pos.y + 8.0, z),
                ));
            }
            (BiomeTheme::Hell, BLOOD_ALTAR_SWITCH, 1) => {
                let z = Z_ALTAR + z_seq as f32 * 1e-4;
                z_seq += 1;
                let skull_progress = commands
                    .spawn((
                        Sprite {
                            image: sprites.blood_altar_progress.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 32.0, 64.0)),
                            custom_size: Some(Vec2::new(32.0, 64.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x + 8.0, pos.y + 56.0, z - 0.01),
                    ))
                    .id();
                commands.spawn((
                    Sprite {
                        image: sprites.blood_altar_skull.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 64.0)),
                        custom_size: Some(Vec2::new(32.0, 64.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + 8.0, pos.y + 56.0, z - 0.02),
                ));
                commands.spawn((
                    BloodAltar {
                        cell: (d.x, d.y),
                        pos,
                        hp: ALTAR_HP,
                        blood_amount: 0,
                        required: ALTAR_BLOOD_REQUIRED,
                        skull_progress,
                        base_frame: 0,
                        head_frame: 0,
                        anim_delay: 0.0,
                        ping: false,
                        triggered: false,
                        pending_anims: Vec::new(),
                    },
                    Sprite {
                        image: sprites.blood_altar_base.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                        custom_size: Some(Vec2::splat(32.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x + 8.0, pos.y + 8.0, z),
                ));
            }
            (BiomeTheme::Hell, BRAZIER_DOODAD, 1) | (BiomeTheme::Desert, BRAZIER_DOODAD, 6) => {
                let foot = pos + Vec2::new(0.0, 8.0);
                let z = Z_BRAZIER + z_seq as f32 * 1e-4;
                z_seq += 1;
                let chain = if grid.raw(d.x, d.y - 1) == 0 && !grid.is_solid(d.x, d.y - 1) {
                    Chain::hang(commands, &sprites.chain, grid, foot, [z - 0.01, z - 0.02])
                } else {
                    Chain::default()
                };
                commands.spawn((
                    Brazier {
                        pos,
                        cell: (d.x, d.y),
                        hp: BRAZIER_HP,
                        lit: true,
                        motion: BrazierMotion::Hangs,
                        chain,
                        bouncy: Bouncy::default(),
                    },
                    Emitter::brazier_flame(),
                    Sprite {
                        image: sprites.corpse_cages.clone(),
                        rect: Some(Rect::new(0.0, 80.0, 16.0, 96.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        ..default()
                    },
                    Transform::from_translation(pos.extend(z)),
                ));
            }
            (BiomeTheme::Hell, CHANDELIER_BOULDER, 4) => {
                let Ok(col) = usize::try_from(d.x) else {
                    continue;
                };
                let Ok(row) = usize::try_from(d.y) else {
                    continue;
                };
                let foot = pos + Vec2::new(16.0, 8.0);
                let z = Z_BRAZIER + z_seq as f32 * 1e-4;
                z_seq += 1;
                let on_ground = grid.is_solid(d.x + 1, d.y - 1);
                let chain = if !on_ground {
                    Chain::hang(commands, &sprites.chain, grid, foot, [z - 0.01, z - 0.02])
                } else {
                    Chain::default()
                };
                commands.spawn(ChandelierChain {
                    doodad: idx,
                    col,
                    row,
                    pos,
                    released: on_ground,
                    chain,
                    bouncy: Bouncy::default(),
                });
            }
            _ => {}
        }
    }
}

fn strains_box(
    (center, half): (Vec2, Vec2),
    player: &Player,
    feet: Vec2,
    landed: bool,
    holds_up: bool,
) -> bool {
    let gap = (feet.x - center.x).abs() - half.x;
    let (top, bottom) = (center.y + half.y, center.y - half.y);
    let height = TERRAIN_HALF.y * 2.0;
    if landed {
        return gap < 6.0 && (feet.y - top).abs() < 3.0;
    }
    if player.wall_dir != 0 {
        let ahead = (center.x - feet.x) * player.wall_dir as f32 > 0.0;
        return ahead && gap < 10.0 && feet.y < top && feet.y + height > bottom;
    }
    let bumps = !player.grounded && player.vel.y == 0.0 && (feet.y + height - bottom).abs() < 1.0;
    holds_up && bumps && gap < 5.0
}

type MessageIo<'w, 's, T> =
    ParamSet<'w, 's, (MessageReader<'w, 's, T>, Option<ResMut<'w, Messages<T>>>)>;

/// Shared message/feedback resources for Hell Temple hazard systems.
#[derive(SystemParam)]
pub struct TempleFeedback<'w, 's> {
    pub enemy_booms: MessageIo<'w, 's, EnemyExplosion>,
    pub shake: Option<ResMut<'w, CameraShake>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: MessageIo<'w, 's, VfxEvent>,
}

/// Incoming damage events read by Hell Temple hazard systems.
#[derive(SystemParam)]
pub struct TempleHits<'w, 's> {
    pub booms: MessageReader<'w, 's, Explosion>,
    pub blows: MessageReader<'w, 's, DoodadBlow>,
}

impl TempleHits<'_, '_> {
    fn collect(&mut self, fb: &mut TempleFeedback) -> (Vec<(Vec2, f32, i32)>, Vec<Vec2>) {
        let mut blasts: Vec<(Vec2, f32, i32)> = self
            .booms
            .read()
            .map(|b| (b.pos, b.radius, b.damage))
            .collect();
        blasts.extend(
            fb.enemy_booms
                .p0()
                .read()
                // Ignore synthetic 9 px `strike_hero` unit-crush carriers (`flame_worm.rs:283`).
                .filter(|b| b.radius > 10.0)
                .map(|b| (b.pos, b.radius, b.damage)),
        );
        let blows = self.blows.read().map(|b| b.0).collect();
        (blasts, blows)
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
    let hero_feet = hero_q.single().ok().and_then(|(_, tf, intro, life)| {
        (!intro.is_some_and(|i| i.pending) && !life.dead).then(|| feet_of(tf, SPRITE_OFFSET_Y))
    });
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

    // 4) Push hero ahead of moving walls and crush hero/mooks caught against terrain.
    if let Ok((_, mut htf, intro, life)) = hero_q.single_mut()
        && !intro.is_some_and(|i| i.pending)
        && !life.dead
    {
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

/// Feeds blood splatters into `BloodAltar`, ticks its `AltarBloodAnim` progress overlays,
/// and runs its ritual animation & trigger activation (`AltarBase.cs`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_blood_altars(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut booms: MessageReader<Explosion>,
    mut fb: TempleFeedback,
    mut rng: Local<u32>,
    mut altars: Query<(Entity, &mut BloodAltar, &mut Sprite)>,
    mut anims: Query<(&mut AltarBloodAnim, &mut Sprite), Without<BloodAltar>>,
    mut progress_sprites: Query<&mut Sprite, (Without<BloodAltar>, Without<AltarBloodAnim>)>,
) {
    if altars.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    // 1) Collect blood events and feed matching altars (`AltarBase.Bloody`).
    let events: Vec<VfxEvent> = fb.vfx.p0().read().copied().collect();
    let blasts: Vec<(Vec2, f32, i32)> = booms.read().map(|b| (b.pos, b.radius, b.damage)).collect();

    for (_, mut altar, _) in &mut altars {
        let center = altar.center();
        for &(pos, radius, damage) in &blasts {
            if (center - pos).abs().cmplt(Vec2::splat(16.0 + radius)).all() {
                altar.hp -= damage;
            }
        }
        if altar.blood_amount >= altar.required {
            continue;
        }
        let cells = altar.cells();
        let mut drops = 0u32;
        for &ev in &events {
            match ev {
                VfxEvent::StainBlock { cell, .. } if cells.contains(&cell) => {
                    drops += 1;
                }
                VfxEvent::Gibs { feet, .. } if feet.distance(center) <= 56.0 => {
                    drops += 2;
                }
                VfxEvent::BloodBlast { feet, .. } if feet.distance(center) <= 56.0 => {
                    drops += 6;
                }
                VfxEvent::Blood { pos, count, .. } if pos.distance(center) <= 56.0 => {
                    drops += ((count as f32 * 0.25).ceil() as u32).max(1);
                }
                _ => {}
            }
        }
        for _ in 0..drops {
            altar.feed_blood(&mut commands, sprites.as_deref(), &mut rng);
        }
    }

    // 2) Tick `AnimatedTextureRandomRow` blood ritual animations.
    for (mut anim, mut sprite) in &mut anims {
        if anim.done {
            continue;
        }
        anim.counter += dt;
        while anim.counter > ALTAR_BLOOD_FRAME_TIME {
            anim.counter -= ALTAR_BLOOD_FRAME_TIME;
            anim.frame += 1;
            if anim.frame < ALTAR_BLOOD_FRAMES {
                let x = anim.frame as f32 * 32.0;
                let y = anim.row as f32 * 64.0;
                sprite.rect = Some(Rect::new(x, y, x + 32.0, y + 64.0));
            } else {
                anim.done = true;
                break;
            }
        }
    }

    // 3) Advance altar progress, ritual trigger sequence, and destruction.
    for (entity, mut altar, mut base_sprite) in &mut altars {
        if altar.hp <= 0 {
            for cell in altar.cells() {
                grid.caged.remove(&cell);
            }
            for (ae, _) in altar.pending_anims.drain(..) {
                commands.entity(ae).try_despawn();
            }
            commands.entity(altar.skull_progress).try_despawn();
            emit_sfx(&mut fb.sfx, Sfx::TileBreakStone);
            emit_vfx(
                &mut fb.vfx.p1(),
                VfxEvent::CeilingDebris {
                    pos: altar.center(),
                    stone: true,
                },
            );
            commands.entity(entity).try_despawn();
            continue;
        }

        // Complete front queued blood animation (`AltarBase.Update:104-109`).
        while let Some(&(anim_ent, progress)) = altar.pending_anims.first() {
            let Ok((a, _)) = anims.get(anim_ent) else {
                // Newly spawned `AltarBloodAnim` entities materialize on the next sync point.
                break;
            };
            if !a.done {
                break;
            }
            commands.entity(anim_ent).try_despawn();
            altar.pending_anims.remove(0);
            if altar.blood_amount > 0 && progress < 1.0 {
                altar.head_frame = (progress * 13.0).clamp(1.0, 13.0) as usize;
            } else if progress >= 1.0 {
                altar.head_frame = 13;
            }
            if let Ok(mut skull) = progress_sprites.get_mut(altar.skull_progress) {
                let x = altar.head_frame as f32 * 32.0;
                skull.rect = Some(Rect::new(x, 0.0, x + 32.0, 64.0));
            }
        }

        // Ritual completion animation (`AltarBase.Update:57-102`).
        if altar.progress() >= 1.0 && altar.pending_anims.is_empty() {
            altar.anim_delay -= dt;
            if altar.anim_delay < 0.0 {
                altar.anim_delay += ALTAR_ANIM_STEP;
                altar.head_frame = altar.head_frame.saturating_sub(1);
                if let Ok(mut skull) = progress_sprites.get_mut(altar.skull_progress) {
                    let x = altar.head_frame as f32 * 32.0;
                    skull.rect = Some(Rect::new(x, 0.0, x + 32.0, 64.0));
                }
                if altar.base_frame < 27 {
                    if let Some(shake) = fb.shake.as_deref_mut() {
                        shake.add(0.1);
                    }
                    altar.base_frame += 1;
                    let row = usize::from(altar.base_frame > 15);
                    let col = altar.base_frame % 16;
                    let x = col as f32 * 32.0;
                    let y = row as f32 * 32.0;
                    base_sprite.rect = Some(Rect::new(x, y, x + 32.0, y + 32.0));
                } else {
                    if !altar.triggered {
                        altar.triggered = true;
                        if let Some(shake) = fb.shake.as_deref_mut() {
                            shake.add(0.7);
                        }
                    }
                    if altar.ping {
                        altar.base_frame += 1;
                        if altar.base_frame > 31 {
                            altar.base_frame = 31;
                            altar.ping = false;
                        }
                    } else {
                        altar.base_frame = altar.base_frame.saturating_sub(1);
                        if altar.base_frame < 28 {
                            altar.base_frame = 28;
                            altar.ping = true;
                        }
                    }
                    let col = altar.base_frame.saturating_sub(16);
                    let x = col as f32 * 32.0;
                    base_sprite.rect = Some(Rect::new(x, 32.0, x + 32.0, 64.0));
                }
            }
        }
    }
}

/// Updates hanging `Brazier`s (`BrazierBlock.cs`): chain/bouncy strain, flame sparks,
/// blood extinguishing, falling crush, and `40 px` fire explosion on impact or break.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_braziers(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    input: Option<Res<PlayerInput>>,
    mut last_hero: Local<(bool, f32)>,
    mut grid: ResMut<TerrainGrid>,
    mut hits: TempleHits,
    mut fb: TempleFeedback,
    hero: Query<(
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mut shots: Query<
        (&mut Bullet, &Transform, Option<&StrikeBox>),
        (Without<Brazier>, Without<ChainLink>),
    >,
    enemy_shots: Query<(&EnemyBullet, &Transform), (Without<Brazier>, Without<ChainLink>)>,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<Brazier>, Without<Player>, Without<ChainLink>),
    >,
    mut braziers: Query<
        (Entity, &mut Brazier, &mut Transform, &mut Visibility),
        (Without<ChainLink>, Without<Player>),
    >,
    mut links: ParamSet<(
        Query<&mut Sprite, With<ChainLink>>,
        Query<&mut Transform, (With<ChainLink>, Without<Player>)>,
    )>,
) {
    if braziers.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let (blasts, doodad_blows) = hits.collect(&mut fb);

    // Blood hitting a brazier extinguishes its flame (`BrazierBlock.Bloody`).
    let stains: Vec<(i32, i32)> = fb
        .vfx
        .p0()
        .read()
        .filter_map(|&ev| match ev {
            VfxEvent::StainBlock { cell, .. } => Some(cell),
            _ => None,
        })
        .collect();
    for cell in stains {
        for (ent, mut b, _, _) in &mut braziers {
            if b.cell == cell && b.lit {
                b.lit = false;
                commands.entity(ent).remove::<Emitter>();
            }
        }
    }

    // Hero stepping / clinging / bumping triggers `Bouncy.StepOn`.
    let present = |intro: Option<&PlayerIntro>, life: Option<&PlayerLife>| {
        !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
    };
    if let Ok((player, tf, intro, life)) = hero.single() {
        let (stood, speed) = std::mem::replace(&mut *last_hero, (player.grounded, player.vel.y));
        let landed = player.grounded && !stood && speed < -50.0;
        let holds_up = input.is_some_and(|i| i.jump_held || i.move_y > 0.0);
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if present(intro, life) {
            let mut link_sprites = links.p0();
            for (_, mut b, _, _) in &mut braziers {
                if b.is_whole()
                    && strains_box((b.pos, Vec2::splat(8.0)), player, feet, landed, holds_up)
                {
                    let Brazier { chain, bouncy, .. } = &mut *b;
                    bouncy.step(std::slice::from_mut(chain), &mut link_sprites, &mut fb.sfx);
                }
            }
        }
    }

    // Bullets / explosions / blows hitting brazier body or chain.
    let way = |from: Vec2, vel: Vec2| {
        let steps = (vel.length() * dt / 4.0).ceil().max(1.0);
        let mut path = Vec::new();
        for i in 0..=steps as usize {
            let at = from + vel * dt * (i as f32 / steps);
            path.push(at);
            if collides_solid_centered(&grid, at, Vec2::splat(3.0)) {
                break;
            }
        }
        path
    };
    let mut hit = |path: &[Vec2], reach: Vec2, damage: i32| -> bool {
        let near = |center: Vec2, half: Vec2| {
            path.iter()
                .any(|at| (*at - center).abs().cmplt(half + reach).all())
        };
        let mut stopped = false;
        for (_, mut b, _, _) in &mut braziers {
            b.chain.strike(near);
            if b.is_whole() && near(b.pos, Vec2::splat(8.0)) {
                stopped |= matches!(b.motion, BrazierMotion::Falls(_));
                b.hp -= damage;
                if b.hp > 0 {
                    b.let_go();
                }
            }
        }
        stopped
    };
    for (pos, radius, damage) in blasts {
        hit(&[pos], Vec2::splat(radius), damage);
    }
    for at in doodad_blows {
        hit(&[at], Vec2::splat(DoodadBlow::REACH), DoodadBlow::DAMAGE);
    }
    for (mut shot, tf, strike) in &mut shots {
        if spares_doodads(&shot.def, strike) {
            continue;
        }
        let from = tf.translation.truncate();
        if let Some(strike) = strike {
            hit(&[from], strike.half, shot.def.damage.min(MELEE_DAMAGE));
        } else if shot.def.sprite.is_none() {
            hit(
                &way(from, shot.vel),
                Vec2::splat(10.0),
                shot.def.damage.min(MELEE_DAMAGE),
            );
        } else if hit(
            &way(from, shot.vel),
            Vec2::splat(SHOT_REACH),
            shot.def.damage,
        ) {
            shot.life = shot.life.min(dt * 2.0);
        }
    }
    for (shot, tf) in &enemy_shots {
        hit(
            &way(tf.translation.truncate(), shot.vel),
            Vec2::splat(SHOT_REACH),
            1,
        );
    }

    let chain_sheet = sprites
        .as_ref()
        .map(|s| s.chain.clone())
        .unwrap_or_default();
    let hero_feet = hero.single().ok().and_then(|(_, tf, intro, life)| {
        present(intro, life).then(|| feet_of(tf, SPRITE_OFFSET_Y))
    });

    let mut link_tfs = links.p1();
    for (entity, mut b, mut tf, mut vis) in &mut braziers {
        let lift = b.bouncy.lift(dt);
        if b.chain
            .update(&mut commands, &chain_sheet, &grid, &mut link_tfs, lift, dt)
        {
            b.let_go();
        }

        let mut burst = b.is_whole() && b.hp <= 0;
        let mut sway = 0.0;
        match &mut b.motion {
            BrazierMotion::Hangs => {}
            BrazierMotion::Shakes(left) => {
                *left -= dt;
                sway = (*left * 60.0).sin() * 1.5;
                if *left <= 0.0 {
                    grid.caged.remove(&b.cell);
                    b.motion = BrazierMotion::Falls(0.0);
                }
            }
            BrazierMotion::Falls(vel_y) => {
                *vel_y = (*vel_y - BRAZIER_GRAVITY * dt).max(-BRAZIER_MAX_FALL);
                b.pos.y += *vel_y * dt;
                let col = cell_of(b.pos.x);
                let below_row = cell_of(b.pos.y - 8.0);
                if b.pos.y < -64.0 {
                    b.motion = BrazierMotion::Gone;
                    *vis = Visibility::Hidden;
                    commands.entity(entity).remove::<Emitter>();
                } else if grid.is_solid(col, below_row) {
                    b.pos.y = (below_row + 1) as f32 * TILE;
                    burst = true;
                } else {
                    // Crush units directly underneath while falling.
                    let below = b.pos - Vec2::new(0.0, 10.0);
                    if let Some(feet) = hero_feet
                        && unit_in_reach(
                            below,
                            Vec2::splat(6.0),
                            feet,
                            MookKind::Regular.unit_size(),
                        )
                    {
                        strike_hero(&mut fb.enemy_booms.p1(), feet, CRUSH_DAMAGE);
                    }
                    for (me, mut mook, extra, mtf) in &mut mooks {
                        if !mook.alive {
                            continue;
                        }
                        let who = crate::beheading::Victim::of(extra.as_deref());
                        let feet = feet_of(mtf, who.kind.frame_dims().2);
                        if unit_in_reach(below, Vec2::splat(6.0), feet, who.kind.unit_size()) {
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
            BrazierMotion::Gone => {}
        }

        if burst {
            grid.caged.remove(&b.cell);
            b.motion = BrazierMotion::Gone;
            b.lit = false;
            *vis = Visibility::Hidden;
            commands.entity(entity).remove::<Emitter>();
            b.chain.let_go();
            // `BrazierBlock.DestroyBlockInternal`: burn living units & ground within 40 px!
            let center = b.pos;
            commands.spawn(Blaze::of_mooks(BRAZIER_BURN_RADIUS * 2.0).at(center));
            for (_, mut mook, extra, mtf) in &mut mooks {
                if !mook.alive {
                    continue;
                }
                let kind = extra.as_deref().map_or(MookKind::Regular, |e| e.kind);
                let feet = feet_of(mtf, kind.frame_dims().2);
                if feet.distance(center) <= BRAZIER_BURN_RADIUS {
                    if let Some(mut ex) = extra {
                        ex.hp -= BRAZIER_FIRE_DAMAGE;
                        ex.burning = ex.burning.max(4.0);
                        if ex.hp <= 0 {
                            mook.alive = false;
                        }
                    } else {
                        mook.alive = false;
                    }
                }
            }
            if let Some(feet) = hero_feet
                && feet.distance(center) <= BRAZIER_BURN_RADIUS
            {
                strike_hero(&mut fb.enemy_booms.p1(), feet, BRAZIER_FIRE_DAMAGE);
            }
            crate::block_fires::light_blocks(&mut grid, center, BRAZIER_BURN_RADIUS);
            emit_vfx(
                &mut fb.vfx.p1(),
                VfxEvent::Explosion {
                    pos: center,
                    radius: BRAZIER_BURN_RADIUS,
                },
            );
            emit_sfx(&mut fb.sfx, Sfx::TileBreakWood);
            if let Some(shake) = fb.shake.as_deref_mut() {
                shake.add(0.2);
            }
        }

        if b.motion == BrazierMotion::Gone && b.chain.is_gone() {
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation = (b.pos + Vec2::new(sway, lift)).extend(tf.translation.z);
    }
}

/// Manages `ChainAnchor` + `Bouncy` on `Hell Chandelier 1` (`Boulder(4)` in Hell).
/// Keeps the 3×1 `WideCrate` suspended in `grid.chained_crates` until its chain snaps
/// (via shots, blasts, ceiling destruction, or 3 steps), then releases it to fall!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_chandelier_chains(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    input: Option<Res<PlayerInput>>,
    mut last_hero: Local<(bool, f32)>,
    mut grid: ResMut<TerrainGrid>,
    mut hits: TempleHits,
    mut fb: TempleFeedback,
    hero: Query<(
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    shots: Query<(&Bullet, &Transform, Option<&StrikeBox>), Without<ChainLink>>,
    enemy_shots: Query<(&EnemyBullet, &Transform), Without<ChainLink>>,
    mut chains: Query<(Entity, &mut ChandelierChain)>,
    mut links: ParamSet<(
        Query<&mut Sprite, With<ChainLink>>,
        Query<&mut Transform, (With<ChainLink>, Without<Player>)>,
    )>,
) {
    if chains.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let (blasts, doodad_blows) = hits.collect(&mut fb);

    // Hero stepping / clinging / bumping on the 3×1 chandelier strains its chain.
    let present = |intro: Option<&PlayerIntro>, life: Option<&PlayerLife>| {
        !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
    };
    if let Ok((player, tf, intro, life)) = hero.single() {
        let (stood, speed) = std::mem::replace(&mut *last_hero, (player.grounded, player.vel.y));
        let landed = player.grounded && !stood && speed < -50.0;
        let holds_up = input.is_some_and(|i| i.jump_held || i.move_y > 0.0);
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if present(intro, life) {
            let mut link_sprites = links.p0();
            for (_, mut ch) in &mut chains {
                if !ch.released {
                    let bounds = (ch.pos + Vec2::new(16.0, 0.0), Vec2::new(24.0, 8.0));
                    if strains_box(bounds, player, feet, landed, holds_up) {
                        let ChandelierChain { chain, bouncy, .. } = &mut *ch;
                        bouncy.step(std::slice::from_mut(chain), &mut link_sprites, &mut fb.sfx);
                    }
                }
            }
        }
    }

    // Bullets / explosions / blows hitting chain links snap the chandelier free.
    let mut strike_chains = |path: &[Vec2], reach: Vec2| {
        let near = |center: Vec2, half: Vec2| {
            path.iter()
                .any(|at| (*at - center).abs().cmplt(half + reach).all())
        };
        for (_, mut ch) in &mut chains {
            ch.chain.strike(near);
        }
    };
    for (pos, radius, _) in blasts {
        strike_chains(&[pos], Vec2::splat(radius));
    }
    for at in doodad_blows {
        strike_chains(&[at], Vec2::splat(DoodadBlow::REACH));
    }
    for (shot, tf, strike) in &shots {
        if spares_doodads(&shot.def, strike) {
            continue;
        }
        let from = tf.translation.truncate();
        let reach = strike.map_or(Vec2::splat(SHOT_REACH), |s| s.half);
        strike_chains(&[from, from + shot.vel * dt], reach);
    }
    for (shot, tf) in &enemy_shots {
        let from = tf.translation.truncate();
        strike_chains(&[from, from + shot.vel * dt], Vec2::splat(SHOT_REACH));
    }

    let chain_sheet = sprites
        .as_ref()
        .map(|s| s.chain.clone())
        .unwrap_or_default();
    let mut link_tfs = links.p1();
    for (entity, mut ch) in &mut chains {
        let lift = ch.bouncy.lift(dt);
        let snapped = ch
            .chain
            .update(&mut commands, &chain_sheet, &grid, &mut link_tfs, lift, dt);
        let still_stands = grid.crates.iter().any(|c| c.doodad == ch.doodad);
        if !ch.released && (snapped || !still_stands || ch.chain.is_empty()) {
            ch.released = true;
            grid.chained_crates.remove(&ch.doodad);
            if still_stands {
                grid.disturb(ch.col as i32, ch.row as i32);
            } else {
                ch.chain.let_go();
            }
        }
        if ch.released && ch.chain.is_gone() {
            commands.entity(entity).try_despawn();
        }
    }
}
