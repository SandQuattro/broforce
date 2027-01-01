//! The machines that a level places and three of its bosses, one file for each.

mod alien_heart;
mod alien_turrets;
mod boss_tank;
mod brood_worm;
mod dolf;
mod elevators;
mod giant_elevator;
mod hawaii_worms;
mod mammoth;
mod mech;
mod rail_boss;
mod sandworm;
mod wall_of_guns;

use std::path::Path;

use bevy::ecs::query::QueryFilter;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::FontSize;

#[cfg(test)]
pub use alien_heart::HEART_MAX_HP;
pub use alien_heart::{AlienHeartBoss, strike_alien_heart, update_alien_heart};
#[cfg(test)]
pub use alien_turrets::{AlienMosquitoHive, AlienMouthDoor};
pub use alien_turrets::{strike_alien_turrets, update_alien_turrets};
#[cfg(test)]
pub use boss_tank::{
    BossAirstrikeRocket, BossTankPart, BossTankPartKind, BossTankPattern, CENTER_MAX_HP,
    LEFT_SIDE_MAX_HP, RIGHT_SIDE_MAX_HP,
};
pub use boss_tank::{
    BossTankBoss, spawn_boss_tank, strike_boss_tank, update_boss_airstrike_rockets,
    update_boss_tank,
};
#[cfg(test)]
pub use brood_worm::BROOD_WORM_HEALTH;
pub use brood_worm::{BroodWorm, draw_brood_worms, strike_brood_worms, update_brood_worms};
#[cfg(test)]
pub use dolf::{DOLF_INITIAL_HP, DOLF_REVIVE_HP};
pub use dolf::{DolfBoss, strike_dolf, update_dolf};
#[cfg(test)]
pub use elevators::Wires;
pub use elevators::{Elevator, press_elevator_buttons, run_elevators};
pub use giant_elevator::{
    GiantElevator, floor_top_at as giant_elevator_floor_top, press_elevator, run_giant_elevator,
};
#[cfg(test)]
pub use hawaii_worms::GIANT_BOSS_MAX_HP;
pub use hawaii_worms::{
    AlienGiantBossSandworm, AlienGiantSandWorm, strike_giant_boss_worms, update_giant_boss_worms,
    update_giant_sandworms,
};
pub use mammoth::{MammothTankBoss, update_mammoth_tank};
pub use mech::{MechState, MookMech, PilotedMech, spawn_dropped_mech, update_pilotable_mechs};
#[cfg(test)]
pub use rail_boss::{BossRailSegment, WEAK_SPOT_MAX_HP};
pub use rail_boss::{RailBoss, strike_rail_boss, update_rail_boss};
pub use sandworm::{AlienSandwormBoss, SandwormPhase, sync_sandworm_segments, update_sandworm};
pub use wall_of_guns::{WallOfGunsTurret, update_walls_of_guns};

use crate::assets::{HudSprites, read_rgba_file, rgba_to_image};
use crate::audio::Sfx;
use crate::doodads::{DoodadSprites, Z_DOODAD, Z_ENEMY};
use crate::enemies::{BossHpBarFill, BossHpBarRoot};
use crate::extraction::ExtractionState;
use crate::level::LevelData;
use crate::parallax::TILE;
use crate::player::{EnemyExplosion, Explosion};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::vfx::VfxEvent;
use mech::Z_MECH;

const Z_GADGET: f32 = Z_DOODAD + 0.35;
const Z_BOSS_BIG: f32 = Z_ENEMY + 4.5;
const GRAVITY: f32 = 1100.0;

#[derive(Resource, Clone, Default)]
pub struct InteractiveSprites {
    pub mook_armoured: Handle<Image>,
    pub city_elevator: Handle<Image>,
    pub giant_elevator: Handle<Image>,
    pub elevator_wires: Handle<Image>,
    pub up_bubble: Handle<Image>,
    pub down_bubble: Handle<Image>,
    pub wall_of_guns: Handle<Image>,
    pub wall_of_guns_destroyed: Handle<Image>,
    pub sandworm_face: Handle<Image>,
    pub sandworm_body: Handle<Image>,
    pub brood_worm_head: Handle<Image>,
    pub brood_worm_body: Handle<Image>,
    pub brood_worm_destroyed: Handle<Image>,
    pub sandworm_body_destroyed: Handle<Image>,
    pub mammoth_tank: Handle<Image>,
    pub dolf_body: Handle<Image>,
    pub dolf_gun: Handle<Image>,
    pub dolf_glow: Handle<Image>,
    pub alien_heart_elevator: Handle<Image>,
    pub alien_heart_elevator_damaged: Handle<Image>,
    pub alien_heart_bottom: Handle<Image>,
    pub alien_heart_bottom_death: Handle<Image>,
    pub alien_heart_pipes: Handle<Image>,
    pub alien_hive_top: Handle<Image>,
    pub alien_hive_extra: Handle<Image>,
    pub alien_hive_downward: Handle<Image>,
    pub alien_hive_extra_downward: Handle<Image>,
    pub alien_mouth_large: Handle<Image>,
    pub alien_mouth_large_damaged: Handle<Image>,
    pub alien_mouth_small: Handle<Image>,
    pub alien_mouth_small_damaged: Handle<Image>,
    pub boss_tank_center: Handle<Image>,
    pub boss_tank_left_side: Handle<Image>,
    pub boss_tank_right_side: Handle<Image>,
    pub boss_tank_left_cannon: Handle<Image>,
    pub boss_tank_right_cannon: Handle<Image>,
    pub boss_tank_tread_left: Handle<Image>,
    pub boss_tank_tread_right: Handle<Image>,
    pub boss_rail_vertical: Handle<Image>,
    pub boss_rail_circles: Handle<Image>,
    pub rail_boss_blocks: Handle<Image>,
    pub rail_boss_blocks_destroyed: Handle<Image>,
    pub rail_boss_sheathed: Handle<Image>,
    pub rail_boss_sheathed_destroyed: Handle<Image>,
    pub rail_boss_rocket_battery: Handle<Image>,
    pub rail_boss_brovil_tv: Handle<Image>,
    pub rail_boss_screen: Handle<Image>,
    pub saw_blade: Handle<Image>,
}

impl InteractiveSprites {
    #[cfg(test)]
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        Self::load_filtered(root, images, InteractiveNeed::ALL)
    }

    /// Loads only the interactive gadget and boss sprite sheets referenced by
    /// `level` and `grid`, leaving unused slots as `Handle::default()`.
    pub fn load_for_level(
        root: &Path,
        level: &LevelData,
        grid: &TerrainGrid,
        images: &mut Assets<Image>,
    ) -> Self {
        Self::load_filtered(root, images, InteractiveNeed::for_level(level, grid))
    }

    fn load_filtered(root: &Path, images: &mut Assets<Image>, need: InteractiveNeed) -> Self {
        let opt = |cond: bool, rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            if !cond {
                return Handle::default();
            }
            match read_rgba_file(&root.join(rel)) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [180, 140, 100, 255].repeat(4), false)),
            }
        };
        Self {
            mook_armoured: opt(need.mech, "biomes/interactive/mook_armoured.rgba", images),
            city_elevator: opt(
                need.city_elevator,
                "biomes/interactive/city_elevator.rgba",
                images,
            ),
            giant_elevator: opt(
                need.giant_elevator,
                "biomes/interactive/giant_elevator.rgba",
                images,
            ),
            elevator_wires: opt(
                need.city_elevator || need.giant_elevator,
                "biomes/interactive/elevator_wires.rgba",
                images,
            ),
            up_bubble: opt(
                need.city_elevator || need.giant_elevator,
                "biomes/interactive/up_bubble.rgba",
                images,
            ),
            down_bubble: opt(
                need.city_elevator || need.giant_elevator,
                "biomes/interactive/down_bubble.rgba",
                images,
            ),
            wall_of_guns: opt(
                need.wall_of_guns,
                "biomes/interactive/wall_of_guns.rgba",
                images,
            ),
            wall_of_guns_destroyed: opt(
                need.wall_of_guns,
                "biomes/interactive/wall_of_guns_destroyed.rgba",
                images,
            ),
            sandworm_face: opt(
                need.sandworm,
                "biomes/interactive/sandworm_face.rgba",
                images,
            ),
            sandworm_body: opt(
                need.sandworm,
                "biomes/interactive/sandworm_body.rgba",
                images,
            ),
            brood_worm_head: opt(
                need.brood_worm,
                "biomes/interactive/brood_worm_head.rgba",
                images,
            ),
            brood_worm_body: opt(
                need.brood_worm,
                "biomes/interactive/brood_worm_body.rgba",
                images,
            ),
            brood_worm_destroyed: opt(
                need.brood_worm,
                "biomes/interactive/brood_worm_destroyed.rgba",
                images,
            ),
            sandworm_body_destroyed: opt(
                need.sandworm,
                "biomes/interactive/sandworm_body_destroyed.rgba",
                images,
            ),
            mammoth_tank: opt(need.mammoth, "biomes/interactive/mammoth_tank.rgba", images),
            dolf_body: opt(need.dolf, "biomes/interactive/dolf_body.rgba", images),
            dolf_gun: opt(need.dolf, "biomes/interactive/dolf_gun.rgba", images),
            dolf_glow: opt(need.dolf, "biomes/interactive/dolf_glow.rgba", images),
            alien_heart_elevator: opt(
                need.alien_heart,
                "biomes/interactive/alien_heart_elevator.rgba",
                images,
            ),
            alien_heart_elevator_damaged: opt(
                need.alien_heart,
                "biomes/interactive/alien_heart_elevator_damaged.rgba",
                images,
            ),
            alien_heart_bottom: opt(
                need.alien_heart,
                "biomes/interactive/alien_heart_bottom.rgba",
                images,
            ),
            alien_heart_bottom_death: opt(
                need.alien_heart,
                "biomes/interactive/alien_heart_bottom_death.rgba",
                images,
            ),
            alien_heart_pipes: opt(
                need.alien_heart,
                "biomes/interactive/alien_heart_pipes.rgba",
                images,
            ),
            alien_hive_top: opt(
                need.alien_turrets,
                "biomes/interactive/alien_hive_top.rgba",
                images,
            ),
            alien_hive_extra: opt(
                need.alien_turrets,
                "biomes/interactive/alien_hive_extra.rgba",
                images,
            ),
            alien_hive_downward: opt(
                need.alien_turrets,
                "biomes/interactive/alien_hive_downward.rgba",
                images,
            ),
            alien_hive_extra_downward: opt(
                need.alien_turrets,
                "biomes/interactive/alien_hive_extra_downward.rgba",
                images,
            ),
            alien_mouth_large: opt(
                need.alien_turrets,
                "biomes/interactive/alien_mouth_large.rgba",
                images,
            ),
            alien_mouth_large_damaged: opt(
                need.alien_turrets,
                "biomes/interactive/alien_mouth_large_damaged.rgba",
                images,
            ),
            alien_mouth_small: opt(
                need.alien_turrets,
                "biomes/interactive/alien_mouth_small.rgba",
                images,
            ),
            alien_mouth_small_damaged: opt(
                need.alien_turrets,
                "biomes/interactive/alien_mouth_small_damaged.rgba",
                images,
            ),
            boss_tank_center: opt(
                need.boss_tank,
                "biomes/interactive/boss_tank_center.rgba",
                images,
            ),
            boss_tank_left_side: opt(
                need.boss_tank,
                "biomes/interactive/boss_tank_left_side.rgba",
                images,
            ),
            boss_tank_right_side: opt(
                need.boss_tank,
                "biomes/interactive/boss_tank_right_side.rgba",
                images,
            ),
            boss_tank_left_cannon: opt(
                need.boss_tank,
                "biomes/interactive/boss_tank_left_cannon.rgba",
                images,
            ),
            boss_tank_right_cannon: opt(
                need.boss_tank,
                "biomes/interactive/boss_tank_right_cannon.rgba",
                images,
            ),
            boss_tank_tread_left: opt(
                need.boss_tank,
                "biomes/interactive/boss_tank_tread_left.rgba",
                images,
            ),
            boss_tank_tread_right: opt(
                need.boss_tank,
                "biomes/interactive/boss_tank_tread_right.rgba",
                images,
            ),
            boss_rail_vertical: opt(
                need.rail_boss,
                "biomes/interactive/boss_rail_vertical.rgba",
                images,
            ),
            boss_rail_circles: opt(
                need.rail_boss,
                "biomes/interactive/boss_rail_circles.rgba",
                images,
            ),
            rail_boss_blocks: opt(
                need.rail_boss,
                "biomes/interactive/rail_boss_blocks.rgba",
                images,
            ),
            rail_boss_blocks_destroyed: opt(
                need.rail_boss,
                "biomes/interactive/rail_boss_blocks_destroyed.rgba",
                images,
            ),
            rail_boss_sheathed: opt(
                need.rail_boss,
                "biomes/interactive/rail_boss_sheathed.rgba",
                images,
            ),
            rail_boss_sheathed_destroyed: opt(
                need.rail_boss,
                "biomes/interactive/rail_boss_sheathed_destroyed.rgba",
                images,
            ),
            rail_boss_rocket_battery: opt(
                need.rail_boss || need.sandworm,
                "biomes/interactive/rail_boss_rocket_battery.rgba",
                images,
            ),
            rail_boss_brovil_tv: opt(
                need.rail_boss,
                "biomes/interactive/rail_boss_brovil_tv.rgba",
                images,
            ),
            rail_boss_screen: opt(
                need.rail_boss,
                "biomes/interactive/rail_boss_screen.rgba",
                images,
            ),
            saw_blade: opt(need.rail_boss, "biomes/interactive/saw_blade.rgba", images),
        }
    }
}

#[derive(Default, Clone, Copy)]
struct InteractiveNeed {
    mech: bool,
    city_elevator: bool,
    giant_elevator: bool,
    wall_of_guns: bool,
    sandworm: bool,
    brood_worm: bool,
    mammoth: bool,
    dolf: bool,
    alien_heart: bool,
    alien_turrets: bool,
    boss_tank: bool,
    rail_boss: bool,
}

impl InteractiveNeed {
    #[cfg(test)]
    const ALL: Self = Self {
        mech: true,
        city_elevator: true,
        giant_elevator: true,
        wall_of_guns: true,
        sandworm: true,
        brood_worm: true,
        mammoth: true,
        dolf: true,
        alien_heart: true,
        alien_turrets: true,
        boss_tank: true,
        rail_boss: true,
    };

    fn for_level(level: &LevelData, grid: &TerrainGrid) -> Self {
        let mut need = Self::default();
        let mech_variant = crate::ammo_box::SupplyDrop::MechDrop.crate_variant();
        if grid.rolled.values().any(|r| r.variant == mech_variant) {
            need.mech = true;
        }
        for d in &level.doodads {
            match d.dtype {
                5 if d.variation == 6 || d.variation == 22 => need.mech = true,
                46 if d.variation == 4 => need.mech = true,
                75 => need.mech = true,
                48 if d.variation == 1 => need.giant_elevator = true,
                48 => need.city_elevator = true,
                47 => need.wall_of_guns = true,
                44 if matches!(d.variation, 0 | 3 | 4 | 5) => need.sandworm = true,
                44 if matches!(d.variation, 1 | 2) => need.brood_worm = true,
                9 if d.variation == 0 => need.mammoth = true,
                9 if d.variation == 2 => need.dolf = true,
                65 => need.alien_turrets = true,
                67 if d.variation != 0 => need.alien_heart = true,
                49 if d.variation == 4 => need.rail_boss = true,
                54 if d.variation == 0 => need.rail_boss = true,
                _ => {}
            }
        }
        for tr in &level.triggers {
            for act in &tr.actions {
                match act {
                    crate::level::TriggerActionDef::SpawnBossTank { .. } => need.boss_tank = true,
                    crate::level::TriggerActionDef::CallSandworm { .. } => need.sandworm = true,
                    crate::level::TriggerActionDef::AmmoCrate { .. } => need.mech = true,
                    _ => {}
                }
            }
        }
        need
    }
}

fn ground_top_at(grid: &TerrainGrid, pos: Vec2) -> f32 {
    let tx = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
    let mut ty = ((pos.y + TILE * 0.5) / TILE).floor() as i32;
    while ty >= 0 {
        if grid.is_solid(tx, ty) {
            return ty as f32 * TILE + TILE * 0.5;
        }
        ty -= 1;
    }
    pos.y
}

fn spawn_named_boss_bar(
    commands: &mut Commands,
    cam: Entity,
    hud: Option<&HudSprites>,
    title: &str,
) {
    let Some(hud) = hud else {
        return;
    };
    let bar_w = 188.0;
    let bar_h = 8.0;
    commands.entity(cam).with_children(|p| {
        p.spawn((
            Transform::from_xyz(0.0, 114.0, 520.0),
            Visibility::Inherited,
            BossHpBarRoot,
        ))
        .with_children(|b| {
            b.spawn((
                Sprite {
                    image: hud.white.clone(),
                    color: Color::srgba(0.05, 0.05, 0.06, 0.92),
                    custom_size: Some(Vec2::new(bar_w + 4.0, bar_h + 4.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 0.01),
            ));
            b.spawn((
                Sprite {
                    image: hud.white.clone(),
                    color: Color::srgb(0.92, 0.14, 0.12),
                    custom_size: Some(Vec2::new(bar_w, bar_h)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 0.02),
                BossHpBarFill { full_w: bar_w },
            ));
            b.spawn((
                Text2d::new(title),
                TextFont {
                    font_size: FontSize::Px(15.0),
                    ..default()
                },
                TextColor(Color::srgb(1.0, 0.90, 0.25)),
                Transform::from_xyz(0.0, 12.0, 0.03).with_scale(Vec3::splat(0.55)),
            ));
        });
    });
}

fn fill_boss_bar(
    bars: &mut Query<(&BossHpBarFill, &mut Sprite, &mut Transform), impl QueryFilter>,
    ratio: f32,
) {
    for (fill, mut sp, mut tf) in bars {
        let w = (fill.full_w * ratio).max(0.0);
        sp.custom_size = Some(Vec2::new(w, 8.0));
        tf.translation.x = -(fill.full_w - w) * 0.5;
    }
}

/// Elevators (`48`), walls of guns (`47`), mechs (`Mook` `6` and `22`), the
/// sandworm (`44`), and the mammoth tank (`Miniboss` `0`).
pub fn spawn_interactive_and_bosses(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let mut seq = 0u32;
    let next_z = |base: f32, s: &mut u32| -> f32 {
        let z = base + (*s as f32) * 0.005;
        *s += 1;
        z
    };

    for d in &level.doodads {
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        match d.dtype {
            48 if d.variation == 1 => giant_elevator::spawn(commands, sprites, grid, (d.x, d.y)),
            48 => elevators::spawn(commands, sprites, grid, (d.x, d.y)),
            49 if d.variation == 4 => {
                rail_boss::spawn_rail_segment(commands, sprites, (d.x, d.y), seq);
                seq += 1;
            }
            54 if d.variation == 0 => {
                rail_boss::spawn(commands, sprites, pos);
            }
            47 => {
                let z = next_z(Z_GADGET + 0.2, &mut seq);
                wall_of_guns::spawn(commands, sprites, (d.x, d.y), pos, z, d.variation);
            }
            5 if d.variation == 6 || d.variation == 22 => {
                let z = next_z(Z_MECH, &mut seq);
                mech::spawn(commands, sprites, grid, pos, z);
            }
            44 if d.variation == 0 => {
                let z = next_z(Z_BOSS_BIG, &mut seq);
                sandworm::spawn(commands, sprites, grid, pos, z);
            }
            44 if d.variation == 1 || d.variation == 2 => {
                brood_worm::spawn(
                    commands,
                    sprites,
                    grid,
                    (d.x, d.y),
                    pos,
                    d.variation == 2,
                    seq,
                );
                seq += 1;
            }
            44 if d.variation == 3 || d.variation == 4 => {
                let z_off = (seq as f32) * 0.005;
                seq += 1;
                hawaii_worms::spawn_giant_worm(commands, sprites, pos, d.variation, z_off);
            }
            44 if d.variation == 5 => {
                let z_off = (seq as f32) * 0.005;
                seq += 1;
                hawaii_worms::spawn_giant_boss_worm(
                    commands,
                    sprites,
                    grid,
                    (d.x, d.y),
                    pos,
                    z_off,
                );
            }
            9 if d.variation == 0 => {
                let z = next_z(Z_BOSS_BIG, &mut seq);
                mammoth::spawn(commands, sprites, grid, pos, z);
            }
            9 if d.variation == 2 => {
                let z = next_z(Z_BOSS_BIG, &mut seq);
                dolf::spawn(commands, sprites, grid, (d.x, d.y), pos, z);
            }
            65 => {
                let z_off = (seq as f32) * 0.004;
                seq += 1;
                alien_turrets::spawn_turret(commands, sprites, pos, d.variation, z_off);
            }
            67 if d.variation != 0 => {
                alien_heart::spawn(commands, sprites, pos);
            }
            _ => {}
        }
    }
}

#[derive(SystemParam)]
pub struct BossIo<'w> {
    pub grid: ResMut<'w, TerrainGrid>,
    pub terrain_hp: Option<ResMut<'w, TerrainHealth>>,
    pub dirty: Option<ResMut<'w, TerrainDirty>>,
    pub booms: ResMut<'w, Messages<Explosion>>,
    pub enemy_booms: Option<ResMut<'w, Messages<EnemyExplosion>>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
}

#[derive(SystemParam)]
pub struct BossFightRes<'w> {
    pub cutscene: Option<Res<'w, crate::cutscene::CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub buffs: Option<Res<'w, crate::player::ActiveSpecialBuffs>>,
    pub hud: Option<Res<'w, HudSprites>>,
    pub doodad_sprites: Option<Res<'w, DoodadSprites>>,
    pub piloted: Option<Res<'w, PilotedMech>>,
    pub roster: Option<Res<'w, crate::coop::CoopRoster>>,
    pub extraction: Option<ResMut<'w, ExtractionState>>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::{Action, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};

    pub fn flat_grid() -> TerrainGrid {
        let mut grid = TerrainGrid {
            width: 30,
            height: 20,
            cells: vec![vec![0; 30]; 20],
            back: vec![vec![0; 30]; 20],
            ..Default::default()
        };
        grid.cells[2].fill(1);
        grid
    }

    pub fn test_player(feet: Vec2) -> (Transform, Visibility, PlayerIntro, PlayerLife, Player) {
        (
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, 0.0),
            Visibility::Inherited,
            PlayerIntro { pending: false },
            PlayerLife::default(),
            Player {
                spawn: feet,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: 0.0667,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
        )
    }
}
