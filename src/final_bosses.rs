//! Remaining iconic Broforce campaign bosses:
//! - **`MammothKopterBoss`** (`Miniboss(3)` — Sky Fortress twin-rotor gunship)
//! - **`GoliathMechBoss`** (`Miniboss(4)` — Terrorbot / Goliath Mech)
//! - **`AlienQueenBoss`** (`DoodadType::AlienBoss` = `67` — `AlienSlugBoss`)
//! - **`BeefySatanBoss`** (`DoodadType::HellBoss(0)` = `73` — 2-phase transforming Satan)
//! - **`MegaSatanBoss`** (`DoodadType::HellBoss(1)` = `73` — towering multi-part Final Boss)

#![allow(clippy::type_complexity, clippy::too_many_arguments)]

use std::path::Path;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::{HudSprites, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::bosses::{BossFightRes, BossIo};
use crate::doodads::{
    EnemyBullet, MookKind, Z_ENEMY, Z_ENEMY_BULLET, frame_rect, spawn_mook_entity,
};
use crate::enemies::{BossHpBarFill, BossHpBarRoot, EnemyBomb, EnemyRocket};
use crate::extraction::{ExtractionPhase, ExtractionSprites};
use crate::flame_worm::WormCall;
use crate::hanging::chance;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, end_shot,
};
use crate::save::GameSettings;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vfx::{DistortionWaves, VfxEvent, emit_vfx};

const Z_FINAL_BOSS: f32 = Z_ENEMY + 4.8;
const _: () = assert!(Z_FINAL_BOSS < crate::player::Z_PLAYER - 0.5);
const GRAVITY: f32 = 1100.0;

#[derive(Resource, Clone, Default)]
pub struct FinalBossSprites {
    pub goliath_mech: Handle<Image>,
    pub goliath_gun: Handle<Image>,
    pub alien_queen_pristine: Handle<Image>,
    pub alien_queen_damaged: Handle<Image>,
    pub alien_queen_arm: Handle<Image>,
    pub satan_stage1: Handle<Image>,
    pub satan_stage2: Handle<Image>,
    pub mega_satan_head: Handle<Image>,
    pub mega_satan_head_damaged: Handle<Image>,
    pub mega_satan_body: Handle<Image>,
    pub mega_satan_arms: Handle<Image>,
    pub satan_laser: Handle<Image>,
}

impl FinalBossSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let opt = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            match read_rgba_file(&root.join(rel)) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [200, 60, 60, 255].repeat(4), false)),
            }
        };
        Self {
            goliath_mech: opt("biomes/interactive/goliath_mech.rgba", images),
            goliath_gun: opt("biomes/interactive/goliath_gun.rgba", images),
            alien_queen_pristine: opt("biomes/interactive/alien_queen_pristine.rgba", images),
            alien_queen_damaged: opt("biomes/interactive/alien_queen_damaged.rgba", images),
            alien_queen_arm: opt("biomes/interactive/alien_queen_arm.rgba", images),
            satan_stage1: opt("biomes/interactive/satan_stage1.rgba", images),
            satan_stage2: opt("biomes/interactive/satan_stage2.rgba", images),
            mega_satan_head: opt("biomes/interactive/mega_satan_head.rgba", images),
            mega_satan_head_damaged: opt("biomes/interactive/mega_satan_head_damaged.rgba", images),
            mega_satan_body: opt("biomes/interactive/mega_satan_body.rgba", images),
            mega_satan_arms: opt("biomes/interactive/mega_satan_arms.rgba", images),
            satan_laser: opt("biomes/interactive/satan_laser.rgba", images),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FinalBossKind {
    MammothKopter,
    GoliathMech,
    AlienQueen,
    BeefySatan,
    MegaSatan,
}

impl FinalBossKind {
    pub fn title(self) -> &'static str {
        match self {
            Self::MammothKopter => "MAMMOTH KOPTER",
            Self::GoliathMech => "GOLIATH MECH",
            Self::AlienQueen => "ALIEN QUEEN",
            Self::BeefySatan => "SATAN TRUE FORM",
            Self::MegaSatan => "MEGA SATAN",
        }
    }

    pub fn hit_half(self) -> Vec2 {
        match self {
            Self::MammothKopter => Vec2::new(62.0, 36.0),
            Self::GoliathMech => Vec2::new(50.0, 38.0),
            Self::AlienQueen => Vec2::new(96.0, 36.0),
            Self::BeefySatan => Vec2::new(26.0, 30.0),
            Self::MegaSatan => Vec2::new(68.0, 74.0),
        }
    }
}

/// Unified state component for the 5 endgame Broforce campaign bosses.
#[derive(Component, Debug, Clone)]
pub struct FinalBoss {
    pub kind: FinalBossKind,
    pub hp: i32,
    pub max_hp: i32,
    pub phase2: bool,
    pub dead: bool,
    pub alerted: bool,
    pub home: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub attack_timer: f32,
    pub attack_cycle: u8,
    pub anim_timer: f32,
    pub hp_bar_spawned: bool,
    pub death_blasts: u8,
    pub death_timer: f32,
}

#[derive(Component)]
pub struct FinalBossRotor;

#[derive(Component)]
pub struct FinalBossArm {
    pub side: f32,
}

#[derive(Component)]
pub struct FinalBossJaw;

#[derive(Component)]
pub struct FinalBossHeadSprite;

/// Crimson sweeping Hell laser (`Laser Satan Ray`) fired by `BeefySatan` & `MegaSatan`.
#[derive(Component, Debug, Clone)]
pub struct SatanLaserBeam {
    pub vel: Vec2,
    pub life: f32,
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

fn spawn_boss_bar(commands: &mut Commands, cam: Entity, hud: Option<&HudSprites>, title: &str) {
    let Some(hud) = hud else {
        return;
    };
    let bar_w = 200.0;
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
                    color: Color::srgba(0.04, 0.04, 0.06, 0.92),
                    custom_size: Some(Vec2::new(bar_w + 6.0, bar_h + 5.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 0.01),
            ));
            b.spawn((
                Sprite {
                    image: hud.white.clone(),
                    color: Color::srgb(0.92, 0.12, 0.12),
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

/// Spawns `MammothKopter` (`Miniboss(3)`), `GoliathMech` (`Miniboss(4)` or
/// `Goliath Test` summit), `AlienQueen` (`AlienBoss = 67`), `BeefySatan`
/// (`HellBoss(0) = 73`), and `MegaSatan` (`HellBoss(1) = 73`).
pub fn spawn_final_bosses(
    commands: &mut Commands,
    sprites: &FinalBossSprites,
    doodad_sprites: &crate::doodads::DoodadSprites,
    heli_sprites: Option<&ExtractionSprites>,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let mut seq = 0u32;
    let mut next_z = || -> f32 {
        let z = Z_FINAL_BOSS + (seq as f32) * 0.01;
        seq += 1;
        z
    };
    let mut spawned_any = false;

    for d in &level.doodads {
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        match (d.dtype, d.variation) {
            // `MammothKopter` (`Miniboss(3)` — Sky Fortress twin-rotor gunship!)
            (9, 3) => {
                spawned_any = true;
                let z = next_z();
                // Lift above any overhead fortress deck in this column so the
                // gunship patrols cleanly over the playable Sky Fortress arena.
                let col = ((pos.x + TILE * 0.5) / TILE).floor() as i32;
                let mut highest_y = ground_top_at(grid, pos);
                for r in 0..grid.height as i32 {
                    if grid.is_solid(col, r) {
                        highest_y = highest_y.max(r as f32 * TILE + 8.0);
                    }
                }
                let start = Vec2::new(pos.x, pos.y.max(highest_y + 76.0));
                let rotor_img = heli_sprites.map(|h| h.rotor.clone()).unwrap_or_default();
                commands
                    .spawn((
                        Sprite {
                            image: doodad_sprites.mook_kopter.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 80.0, 64.0)),
                            color: Color::srgb(0.86, 0.88, 0.94),
                            custom_size: Some(Vec2::new(132.0, 82.0)),
                            ..default()
                        },
                        Transform::from_xyz(start.x, start.y, z),
                        FinalBoss {
                            kind: FinalBossKind::MammothKopter,
                            hp: 260,
                            max_hp: 260,
                            phase2: false,
                            dead: false,
                            alerted: false,
                            home: start,
                            vel: Vec2::ZERO,
                            facing: -1.0,
                            attack_timer: 1.0,
                            attack_cycle: 0,
                            anim_timer: 0.0,
                            hp_bar_spawned: false,
                            death_blasts: 16,
                            death_timer: 0.0,
                        },
                    ))
                    .with_children(|p| {
                        for dx in [-26.0, 26.0] {
                            p.spawn((
                                Sprite {
                                    image: rotor_img.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, 96.0, 16.0)),
                                    custom_size: Some(Vec2::new(84.0, 14.0)),
                                    ..default()
                                },
                                Transform::from_xyz(dx, 32.0, 0.2 + dx * 1e-4),
                                FinalBossRotor,
                            ));
                        }
                    });
            }
            // `GoliathMech` (`Miniboss(4)` — Terrorbot!)
            (9, 4) => {
                spawned_any = true;
                spawn_goliath_mech(commands, sprites, grid, pos, next_z());
            }
            // `AlienQueen` (`DoodadType::AlienBoss` = `67`)
            (67, _) => {
                spawned_any = true;
                let gy = ground_top_at(grid, pos);
                let center = Vec2::new(pos.x, gy + 36.0);
                let z = next_z();
                commands
                    .spawn((
                        Sprite {
                            image: sprites.alien_queen_pristine.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 512.0, 148.0)),
                            custom_size: Some(Vec2::new(206.0, 62.0)),
                            ..default()
                        },
                        Transform::from_xyz(center.x, center.y, z),
                        FinalBoss {
                            kind: FinalBossKind::AlienQueen,
                            hp: 280,
                            max_hp: 280,
                            phase2: false,
                            dead: false,
                            alerted: false,
                            home: center,
                            vel: Vec2::ZERO,
                            facing: -1.0,
                            attack_timer: 1.1,
                            attack_cycle: 0,
                            anim_timer: 0.0,
                            hp_bar_spawned: false,
                            death_blasts: 14,
                            death_timer: 0.0,
                        },
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Sprite {
                                image: sprites.alien_queen_arm.clone(),
                                rect: Some(Rect::new(0.0, 0.0, 256.0, 128.0)),
                                custom_size: Some(Vec2::new(86.0, 44.0)),
                                ..default()
                            },
                            Transform::from_xyz(-68.0, -4.0, 0.15),
                            FinalBossArm { side: -1.0 },
                        ));
                    });
            }
            // `BeefySatan` (`DoodadType::HellBoss(0)` = `73`)
            (73, 0) => {
                spawned_any = true;
                let gy = ground_top_at(grid, pos);
                let start = Vec2::new(pos.x, gy + 32.0);
                let z = next_z();
                commands.spawn((
                    Sprite {
                        image: sprites.satan_stage1.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                        custom_size: Some(Vec2::splat(64.0)),
                        ..default()
                    },
                    Transform::from_xyz(start.x, start.y, z),
                    FinalBoss {
                        kind: FinalBossKind::BeefySatan,
                        hp: 300,
                        max_hp: 300,
                        phase2: false,
                        dead: false,
                        alerted: false,
                        home: start,
                        vel: Vec2::ZERO,
                        facing: -1.0,
                        attack_timer: 0.9,
                        attack_cycle: 0,
                        anim_timer: 0.0,
                        hp_bar_spawned: false,
                        death_blasts: 16,
                        death_timer: 0.0,
                    },
                ));
            }
            // `MegaSatan` (`DoodadType::HellBoss(1)` = `73` — Final Boss of Broforce!)
            (73, _) => {
                spawned_any = true;
                let gy = ground_top_at(grid, pos);
                let center = Vec2::new(pos.x, gy + 74.0);
                let z = next_z();
                commands
                    .spawn((
                        Sprite {
                            image: sprites.mega_satan_body.clone(),
                            rect: Some(Rect::new(142.0, 286.0, 243.0, 420.0)),
                            custom_size: Some(Vec2::new(104.0, 138.0)),
                            ..default()
                        },
                        Transform::from_xyz(center.x, center.y, z),
                        FinalBoss {
                            kind: FinalBossKind::MegaSatan,
                            hp: 420,
                            max_hp: 420,
                            phase2: false,
                            dead: false,
                            alerted: false,
                            home: center,
                            vel: Vec2::ZERO,
                            facing: -1.0,
                            attack_timer: 1.0,
                            attack_cycle: 0,
                            anim_timer: 0.0,
                            hp_bar_spawned: false,
                            death_blasts: 20,
                            death_timer: 0.0,
                        },
                    ))
                    .with_children(|p| {
                        // Exposed pulsing biomechanical demon heart core inside the ribcage.
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_body.clone(),
                                rect: Some(Rect::new(158.0, 151.0, 226.0, 260.0)),
                                custom_size: Some(Vec2::new(58.0, 88.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, -6.0, 0.03),
                        ));
                        // Armored upper collar / shoulder plate.
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_body.clone(),
                                rect: Some(Rect::new(0.0, 126.0, 134.0, 165.0)),
                                custom_size: Some(Vec2::new(124.0, 36.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 30.0, 0.04),
                        ));
                        // Twin giant curved demon horns.
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_head.clone(),
                                rect: Some(Rect::new(0.0, 198.0, 142.0, 286.0)),
                                custom_size: Some(Vec2::new(66.0, 42.0)),
                                ..default()
                            },
                            Transform::from_xyz(-54.0, 74.0, 0.05),
                        ));
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_head.clone(),
                                rect: Some(Rect::new(0.0, 198.0, 142.0, 286.0)),
                                flip_x: true,
                                custom_size: Some(Vec2::new(66.0, 42.0)),
                                ..default()
                            },
                            Transform::from_xyz(54.0, 74.0, 0.06),
                        ));
                        // Glowing third-eye horned demon skull (`SatanHead`).
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_head.clone(),
                                rect: Some(Rect::new(128.0, 0.0, 256.0, 118.0)),
                                custom_size: Some(Vec2::new(72.0, 66.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 56.0, 0.12),
                            FinalBossHeadSprite,
                        ));
                        // Chomping lower jaw.
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_head.clone(),
                                rect: Some(Rect::new(36.0, 144.0, 96.0, 198.0)),
                                custom_size: Some(Vec2::new(34.0, 30.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 22.0, 0.14),
                            FinalBossJaw,
                        ));
                        // Twin crimson demon forearms (`SatanArms`).
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_arms.clone(),
                                rect: Some(Rect::new(141.0, 19.0, 182.0, 97.0)),
                                custom_size: Some(Vec2::new(36.0, 70.0)),
                                ..default()
                            },
                            Transform::from_xyz(-68.0, -4.0, 0.18),
                            FinalBossArm { side: -1.0 },
                        ));
                        p.spawn((
                            Sprite {
                                image: sprites.mega_satan_arms.clone(),
                                rect: Some(Rect::new(141.0, 19.0, 182.0, 97.0)),
                                flip_x: true,
                                custom_size: Some(Vec2::new(36.0, 70.0)),
                                ..default()
                            },
                            Transform::from_xyz(68.0, -4.0, 0.19),
                            FinalBossArm { side: 1.0 },
                        ));
                    });
            }
            _ => {}
        }
    }

    // `WM_KazakhstanRainy [3] Goliath Test` (156x197 fortress):
    // spawn `GoliathMech` on the summit boss plateau (`cols 74..91, row 45`)
    // if not already placed by doodad!
    if !spawned_any && level.width == 156 && level.height == 197 {
        let arena = Vec2::new(88.0 * TILE, 47.0 * TILE);
        spawn_goliath_mech(commands, sprites, grid, arena, next_z());
    }
}

fn spawn_goliath_mech(
    commands: &mut Commands,
    sprites: &FinalBossSprites,
    grid: &TerrainGrid,
    pos: Vec2,
    z: f32,
) {
    let gy = ground_top_at(grid, pos);
    let start = Vec2::new(pos.x, gy + 38.0);
    commands
        .spawn((
            Sprite {
                image: sprites.goliath_mech.clone(),
                rect: Some(Rect::new(0.0, 0.0, 128.0, 84.0)),
                custom_size: Some(Vec2::new(118.0, 78.0)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y, z),
            FinalBoss {
                kind: FinalBossKind::GoliathMech,
                hp: 300,
                max_hp: 300,
                phase2: false,
                dead: false,
                alerted: false,
                home: start,
                vel: Vec2::ZERO,
                facing: -1.0,
                attack_timer: 1.0,
                attack_cycle: 0,
                anim_timer: 0.0,
                hp_bar_spawned: false,
                death_blasts: 16,
                death_timer: 0.0,
            },
        ))
        .with_children(|p| {
            p.spawn((
                Sprite {
                    image: sprites.goliath_gun.clone(),
                    rect: Some(Rect::new(0.0, 32.0, 64.0, 64.0)),
                    custom_size: Some(Vec2::new(48.0, 24.0)),
                    ..default()
                },
                Transform::from_xyz(-34.0, 22.0, 0.15),
                FinalBossArm { side: -1.0 },
            ));
        });
}

#[derive(SystemParam)]
pub struct FinalBossExtras<'w> {
    pub sprites: Option<Res<'w, FinalBossSprites>>,
    pub distortion: Option<ResMut<'w, DistortionWaves>>,
    pub settings: Option<Res<'w, GameSettings>>,
}

/// Steps all 5 endgame campaign bosses (`MammothKopter`, `GoliathMech`,
/// `AlienQueen`, `BeefySatan`, `MegaSatan`) and their `SatanLaserBeam` projectiles.
pub fn update_final_bosses(
    mut commands: Commands,
    time: Res<Time>,
    mut res: BossFightRes,
    mut extras: FinalBossExtras,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut player_q: Query<
        (&Transform, Option<&PlayerIntro>, Option<&mut PlayerLife>),
        (
            With<Player>,
            Without<FinalBoss>,
            Without<SatanLaserBeam>,
            Without<Bullet>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (
            Without<FinalBoss>,
            Without<SatanLaserBeam>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bosses: Query<
        (
            Entity,
            &mut FinalBoss,
            &mut Transform,
            &mut Sprite,
            Option<&mut WormCall>,
        ),
        (
            Without<SatanLaserBeam>,
            Without<BossHpBarFill>,
            Without<FinalBossArm>,
            Without<FinalBossJaw>,
            Without<FinalBossHeadSprite>,
            Without<FinalBossRotor>,
        ),
    >,
    mut sub_anim: ParamSet<(
        Query<
            &mut Sprite,
            (
                With<FinalBossRotor>,
                Without<FinalBoss>,
                Without<BossHpBarFill>,
            ),
        >,
        Query<
            (&FinalBossArm, &mut Transform),
            (
                Without<Player>,
                Without<Bullet>,
                Without<FinalBoss>,
                Without<SatanLaserBeam>,
                Without<BossHpBarFill>,
            ),
        >,
        Query<
            &mut Transform,
            (
                With<FinalBossJaw>,
                Without<Player>,
                Without<Bullet>,
                Without<FinalBoss>,
                Without<SatanLaserBeam>,
                Without<BossHpBarFill>,
            ),
        >,
        Query<
            &mut Sprite,
            (
                With<FinalBossHeadSprite>,
                Without<FinalBoss>,
                Without<BossHpBarFill>,
            ),
        >,
    )>,
    mut lasers: Query<
        (Entity, &mut SatanLaserBeam, &mut Transform),
        (
            Without<Player>,
            Without<Bullet>,
            Without<BossHpBarFill>,
            Without<FinalBoss>,
        ),
    >,
    mut bar_fill: Query<
        (&BossHpBarFill, &mut Sprite, &mut Transform),
        (
            Without<Player>,
            Without<Bullet>,
            Without<SatanLaserBeam>,
            Without<FinalBoss>,
        ),
    >,
    bar_root: Query<Entity, With<BossHpBarRoot>>,
) {
    if res.cutscene.as_deref().is_some_and(|c| c.active)
        || res.fail.as_deref().is_some_and(|f| f.active)
        || res.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();
    let in_mech = res.piloted.as_deref().and_then(|p| p.entity).is_some();
    let hero_invuln = in_mech || res.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
    let hero_feet = player_q
        .single()
        .ok()
        .filter(|(_, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.as_deref().is_some_and(|l| l.dead)
        })
        .map(|(tf, _, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));
    let mut kill_hero = false;

    // 1) Step crimson `SatanLaserBeam` projectiles.
    for (le, mut beam, mut ltf) in &mut lasers {
        beam.life -= dt;
        let next = ltf.translation.truncate() + beam.vel * dt;
        ltf.translation.x = next.x;
        ltf.translation.y = next.y;
        let col = ((next.x + TILE * 0.5) / TILE).floor() as i32;
        let row = ((next.y + TILE * 0.5) / TILE).floor() as i32;
        if beam.life <= 0.0 || io.grid.is_solid(col, row) {
            commands.entity(le).try_despawn();
            emit_vfx(&mut io.vfx, VfxEvent::FlamePuff { pos: next });
            continue;
        }
        if let Some(hf) = hero_feet
            && !hero_invuln
            && (hf + Vec2::new(0.0, 10.0)).distance(next) <= 14.0
        {
            kill_hero = true;
            commands.entity(le).try_despawn();
        }
    }

    // 2) Player bullets & explosions vs FinalBosses.
    for (be, mut b, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = b.def.damage.max(1);
        for (_, mut boss, bosstf, _, call) in &mut bosses {
            if boss.dead || call.is_some_and(|call| call.is_out_of_reach()) {
                continue;
            }
            let half = boss.kind.hit_half();
            let c = bosstf.translation.truncate();
            if (bp.x - c.x).abs() <= half.x && (bp.y - c.y).abs() <= half.y {
                boss.hp = (boss.hp - dmg).max(0);
                boss.alerted = true;
                emit_vfx(
                    &mut io.vfx,
                    if matches!(
                        boss.kind,
                        FinalBossKind::AlienQueen
                            | FinalBossKind::BeefySatan
                            | FinalBossKind::MegaSatan
                    ) {
                        VfxEvent::BloodDrop {
                            pos: bp,
                            vel: Vec2::new(0.0, 75.0),
                        }
                    } else {
                        VfxEvent::BarrelSparks { pos: bp }
                    },
                );
                b.pierce_left -= 1;
                if b.pierce_left <= 0 {
                    end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &b.def, bp);
                }
                break;
            }
        }
    }

    for blast in &blasts {
        for (_, mut boss, bosstf, _, call) in &mut bosses {
            if !boss.dead
                && !call.is_some_and(|call| call.is_out_of_reach())
                && bosstf.translation.truncate().distance(blast.pos)
                    <= blast.radius + boss.kind.hit_half().x
            {
                boss.hp = (boss.hp - blast.damage.max(16)).max(0);
                boss.alerted = true;
            }
        }
    }

    // 3) Boss AI, Phase-2 transformations, attacks, and death sequences!
    let mut active_ratio: Option<f32> = None;
    let mut any_mega_damaged = false;
    let elapsed = time.elapsed_secs();

    for (be, mut boss, mut tf, mut sp, call) in &mut bosses {
        let pos = tf.translation.truncate();
        if !boss.hp_bar_spawned
            && let Some(hf) = hero_feet
            && (hf.x - pos.x).abs() <= 270.0
            && (hf.y - pos.y).abs() <= 190.0
            && let Ok(cam) = cam_q.single()
        {
            boss.alerted = true;
            boss.hp_bar_spawned = true;
            spawn_boss_bar(&mut commands, cam, res.hud.as_deref(), boss.kind.title());
        }

        // Phase-2 transformation at <= 50% HP!
        if !boss.phase2 && boss.hp * 2 <= boss.max_hp && boss.hp > 0 {
            boss.phase2 = true;
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            if let Some(dw) = extras.distortion.as_deref_mut() {
                dw.spawn_noisy_wobble(pos);
            }
            if let Some(fbs) = extras.sprites.as_deref() {
                match boss.kind {
                    FinalBossKind::BeefySatan => sp.image = fbs.satan_stage2.clone(),
                    FinalBossKind::AlienQueen => sp.image = fbs.alien_queen_damaged.clone(),
                    _ => {}
                }
            }
        }
        if boss.kind == FinalBossKind::MegaSatan && boss.phase2 {
            any_mega_damaged = true;
        }

        if boss.hp <= 0 && !boss.dead {
            boss.dead = true;
            boss.death_timer = 0.0;
        }

        if boss.dead {
            boss.death_timer -= dt;
            if boss.death_timer <= 0.0 {
                boss.death_timer = 0.10;
                if boss.death_blasts > 0 {
                    boss.death_blasts -= 1;
                    let h = boss.kind.hit_half();
                    let bpos = pos
                        + Vec2::new(
                            (boss.death_blasts as f32 * 43.0).sin() * h.x * 0.8,
                            (boss.death_blasts as f32 * 29.0).cos() * h.y * 0.8,
                        );
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::Explosion {
                            pos: bpos,
                            radius: 52.0,
                        },
                    );
                } else {
                    commands.entity(be).try_despawn();
                    for r in &bar_root {
                        commands.entity(r).try_despawn();
                    }
                    if let Some(ext) = res.extraction.as_deref_mut()
                        && ext.phase == ExtractionPhase::Inactive
                    {
                        let ws = io.grid.world_size();
                        ext.call(Vec2::new(pos.x, pos.y - boss.kind.hit_half().y + 12.0), ws);
                    }
                    continue;
                }
            }
        } else if boss.alerted
            && let Some(hf) = hero_feet
        {
            boss.anim_timer += dt;
            boss.attack_timer -= dt;
            let dx = hf.x - pos.x;
            if dx.abs() > 14.0 {
                boss.facing = dx.signum();
            }

            match boss.kind {
                FinalBossKind::MammothKopter => {
                    let target = Vec2::new(
                        boss.home.x + (elapsed * 0.85).sin() * 130.0,
                        boss.home.y + (elapsed * 1.9).sin() * 18.0,
                    );
                    let to = target - pos;
                    let cur_vel = boss.vel;
                    boss.vel += (to * 2.5 - cur_vel) * (dt * 3.0).min(1.0);
                    tf.translation.x += boss.vel.x * dt;
                    tf.translation.y += boss.vel.y * dt;
                    sp.flip_x = boss.facing > 0.0;
                    if boss.attack_timer <= 0.0 {
                        boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                        boss.attack_timer = if boss.phase2 { 0.85 } else { 1.15 };
                        let dir = (hf - pos).normalize_or_zero();
                        if boss.attack_cycle.is_multiple_of(3) {
                            // 3-rocket volley!
                            let rimg = res
                                .doodad_sprites
                                .as_deref()
                                .map(|s| s.enemy_rocket.clone())
                                .unwrap_or_default();
                            for spread in [-16.0, 0.0, 16.0] {
                                EnemyRocket::new(dir * 165.0 + Vec2::new(0.0, spread), 2.4).launch(
                                    &mut commands,
                                    rimg.clone(),
                                    Vec3::new(pos.x, pos.y - 14.0, Z_ENEMY_BULLET + 0.2),
                                );
                            }
                            emit_sfx(&mut io.sfx, Sfx::Rocket);
                        } else {
                            // Twin minigun sweep!
                            let bimg = res
                                .doodad_sprites
                                .as_deref()
                                .map(|s| s.bullet.clone())
                                .unwrap_or_default();
                            for off in [-14.0, 14.0] {
                                commands.spawn((
                                    EnemyBullet {
                                        vel: dir * 280.0 + Vec2::new(off, 0.0),
                                        life: 1.5,
                                    },
                                    Sprite {
                                        image: bimg.clone(),
                                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                        custom_size: Some(Vec2::splat(13.0)),
                                        color: Color::srgb(1.0, 0.72, 0.25),
                                        ..default()
                                    },
                                    Transform::from_xyz(pos.x + off, pos.y - 18.0, Z_ENEMY_BULLET),
                                ));
                            }
                            emit_sfx(&mut io.sfx, Sfx::Rifle);
                        }
                    }
                }
                FinalBossKind::GoliathMech => {
                    let mut feet = pos - Vec2::new(0.0, 38.0);
                    boss.vel.x = if dx.abs() > 110.0 {
                        boss.facing * 44.0
                    } else {
                        0.0
                    };
                    boss.vel.y = (boss.vel.y - GRAVITY * dt).max(-420.0);
                    let (moved, _, hit_y) =
                        move_and_collide(&io.grid, feet, Vec2::new(42.0, 34.0), boss.vel * dt);
                    if hit_y {
                        boss.vel.y = 0.0;
                    }
                    feet = moved;
                    tf.translation.x = feet.x;
                    tf.translation.y = feet.y + 38.0;
                    sp.flip_x = boss.facing > 0.0;
                    if boss.attack_timer <= 0.0 {
                        boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                        boss.attack_timer = if boss.phase2 { 0.75 } else { 1.05 };
                        if boss.attack_cycle.is_multiple_of(3) && hit_y {
                            // Leaping shockwave stomp!
                            boss.vel.y = 260.0;
                            emit_sfx(&mut io.sfx, Sfx::Explosion);
                        } else {
                            let rimg = res
                                .doodad_sprites
                                .as_deref()
                                .map(|s| s.enemy_rocket.clone())
                                .unwrap_or_default();
                            for dy in [-12.0, 12.0] {
                                let vel = Vec2::new(boss.facing * 90.0, 0.0);
                                EnemyRocket::seeking(vel, chance(elapsed + dy)).launch(
                                    &mut commands,
                                    rimg.clone(),
                                    Vec3::new(
                                        feet.x + boss.facing * 42.0,
                                        feet.y + 42.0 + dy * 0.5,
                                        Z_ENEMY_BULLET + 0.1,
                                    ),
                                );
                            }
                            emit_sfx(&mut io.sfx, Sfx::Rocket);
                        }
                    }
                }
                FinalBossKind::AlienQueen => {
                    // Subtle organic breathing pulse.
                    tf.translation.y = boss.home.y + (elapsed * 3.0).sin() * 2.5;
                    if boss.attack_timer <= 0.0 {
                        boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                        boss.attack_timer = if boss.phase2 { 1.15 } else { 1.55 };
                        if boss.attack_cycle.is_multiple_of(3)
                            && let Some(dsp) = res.doodad_sprites.as_deref()
                        {
                            // Spawn leaping Facehugger or Xenomorph!
                            let kind = if boss.phase2 {
                                MookKind::AlienXenomorph
                            } else {
                                MookKind::AlienFaceHugger
                            };
                            spawn_mook_entity(
                                &mut commands,
                                dsp,
                                Vec2::new(pos.x - 86.0, pos.y - 20.0),
                                kind,
                                false,
                                true,
                            );
                            emit_sfx(&mut io.sfx, Sfx::MookAlert);
                        } else {
                            // Arcing green acid glob barrage!
                            let bimg = res
                                .doodad_sprites
                                .as_deref()
                                .map(|s| s.bullet.clone())
                                .unwrap_or_default();
                            for vx in [-110.0, -165.0, -220.0] {
                                commands.spawn((
                                    EnemyBomb {
                                        vel: Vec2::new(vx, 195.0),
                                        life: 2.3,
                                    },
                                    Sprite {
                                        image: bimg.clone(),
                                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                        custom_size: Some(Vec2::splat(14.0)),
                                        color: Color::srgb(0.32, 1.0, 0.22),
                                        ..default()
                                    },
                                    Transform::from_xyz(
                                        pos.x - 92.0,
                                        pos.y + 4.0,
                                        Z_ENEMY_BULLET + 0.1,
                                    ),
                                ));
                            }
                            emit_sfx(&mut io.sfx, Sfx::BroThrow);
                        }
                    }
                }
                FinalBossKind::BeefySatan if call.is_some() => {
                    boss.vel = Vec2::ZERO;
                    let sprites = res.doodad_sprites.as_deref();
                    let col = call.and_then(|mut c| c.step(&mut commands, sprites, hf, dt));
                    if let Some(col) = col {
                        sp.rect = Some(frame_rect(col, 10, 64.0));
                    } else {
                        commands.entity(be).remove::<WormCall>();
                        // `SatanMinibossAI`: he waits 3.5 s, and 0.6 of them pass
                        // while he comes back.
                        boss.attack_timer = 2.9;
                    }
                }
                FinalBossKind::BeefySatan => {
                    let mut feet = pos - Vec2::new(0.0, 32.0);
                    let speed = if boss.phase2 { 74.0 } else { 52.0 };
                    boss.vel.x = if dx.abs() > 70.0 {
                        boss.facing * speed
                    } else {
                        0.0
                    };
                    boss.vel.y = (boss.vel.y - GRAVITY * dt).max(-420.0);
                    let (moved, _, hit_y) =
                        move_and_collide(&io.grid, feet, Vec2::new(18.0, 28.0), boss.vel * dt);
                    if hit_y {
                        boss.vel.y = 0.0;
                    }
                    feet = moved;
                    tf.translation.x = feet.x;
                    tf.translation.y = feet.y + 32.0;
                    sp.flip_x = boss.facing < 0.0;
                    let frame = ((boss.anim_timer / 0.12) as usize) % 4;
                    let row = if boss.vel.x.abs() > 5.0 { 1 } else { 3 };
                    sp.rect = Some(Rect::new(
                        frame as f32 * 64.0,
                        row as f32 * 64.0,
                        (frame + 1) as f32 * 64.0,
                        (row + 1) as f32 * 64.0,
                    ));
                    if boss.attack_timer <= 0.0 {
                        boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                        boss.attack_timer = if boss.phase2 { 0.90 } else { 1.25 };
                        let dir = (hf + Vec2::new(0.0, 10.0) - pos).normalize_or_zero();
                        if boss.phase2 && boss.attack_cycle.is_multiple_of(8) {
                            let mode = extras.settings.as_deref().map(|s| s.mode);
                            let is_hard = mode.is_some_and(|mode| mode.is_hard());
                            commands.entity(be).insert(WormCall::new(hf, is_hard));
                            emit_sfx(&mut io.sfx, Sfx::SatanLaugh);
                        } else if boss.phase2 {
                            // Fiery Stage-2 sweeping crimson `Laser Satan Ray`!
                            if let Some(fbs) = extras.sprites.as_deref() {
                                for ang in [-0.14_f32, 0.0, 0.14] {
                                    let v = Vec2::from_angle(ang).rotate(dir) * 290.0;
                                    commands.spawn((
                                        SatanLaserBeam { vel: v, life: 1.6 },
                                        Sprite {
                                            image: fbs.satan_laser.clone(),
                                            custom_size: Some(Vec2::new(34.0, 12.0)),
                                            ..default()
                                        },
                                        Transform::from_xyz(
                                            pos.x + boss.facing * 20.0,
                                            pos.y + 6.0,
                                            Z_ENEMY_BULLET + 0.3,
                                        )
                                        .with_rotation(Quat::from_rotation_z(v.y.atan2(v.x))),
                                    ));
                                }
                            }
                            emit_sfx(&mut io.sfx, Sfx::LaserBeam);
                        } else {
                            // Stage-1 hellfire spread + demonic leap!
                            if boss.attack_cycle.is_multiple_of(2) && hit_y {
                                boss.vel.y = 280.0;
                            }
                            let bimg = res
                                .doodad_sprites
                                .as_deref()
                                .map(|s| s.bullet.clone())
                                .unwrap_or_default();
                            for ang in [-0.22_f32, 0.0, 0.22] {
                                let v = Vec2::from_angle(ang).rotate(dir) * 220.0;
                                commands.spawn((
                                    EnemyBullet { vel: v, life: 1.6 },
                                    Sprite {
                                        image: bimg.clone(),
                                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                        custom_size: Some(Vec2::splat(14.0)),
                                        color: Color::srgb(1.0, 0.25, 0.12),
                                        ..default()
                                    },
                                    Transform::from_xyz(pos.x, pos.y + 8.0, Z_ENEMY_BULLET),
                                ));
                            }
                            emit_sfx(&mut io.sfx, Sfx::Flame);
                        }
                    }
                }
                FinalBossKind::MegaSatan => {
                    // Towering final boss hovers/looms ominously over Hell!
                    tf.translation.y = boss.home.y + (elapsed * 1.8).sin() * 6.0;
                    if boss.attack_timer <= 0.0 {
                        boss.attack_cycle = boss.attack_cycle.wrapping_add(1);
                        boss.attack_timer = if boss.phase2 { 0.95 } else { 1.35 };
                        let eye_pos = pos + Vec2::new(0.0, 56.0);
                        let dir = (hf + Vec2::new(0.0, 10.0) - eye_pos).normalize_or_zero();
                        if boss.attack_cycle.is_multiple_of(2) {
                            // Third-eye sweeping `Laser Satan Ray` fan!
                            if let Some(fbs) = extras.sprites.as_deref() {
                                let count: &[f32] = if boss.phase2 {
                                    &[-0.24, -0.12, 0.0, 0.12, 0.24]
                                } else {
                                    &[-0.16, 0.0, 0.16]
                                };
                                for &ang in count {
                                    let v = Vec2::from_angle(ang).rotate(dir) * 285.0;
                                    commands.spawn((
                                        SatanLaserBeam { vel: v, life: 1.8 },
                                        Sprite {
                                            image: fbs.satan_laser.clone(),
                                            custom_size: Some(Vec2::new(40.0, 14.0)),
                                            ..default()
                                        },
                                        Transform::from_xyz(
                                            eye_pos.x,
                                            eye_pos.y,
                                            Z_ENEMY_BULLET + 0.35,
                                        )
                                        .with_rotation(Quat::from_rotation_z(v.y.atan2(v.x))),
                                    ));
                                }
                            }
                            emit_sfx(&mut io.sfx, Sfx::LaserBeam);
                        } else {
                            // `BossSatanRainOfFire`: fiery meteors arcing toward hero!
                            let bimg = res
                                .doodad_sprites
                                .as_deref()
                                .map(|s| s.bullet.clone())
                                .unwrap_or_default();
                            for offset in [-110.0, -45.0, 20.0, 85.0] {
                                commands.spawn((
                                    EnemyBomb {
                                        vel: Vec2::new(
                                            (hf.x + offset - pos.x).clamp(-220.0, 220.0),
                                            210.0,
                                        ),
                                        life: 2.6,
                                    },
                                    Sprite {
                                        image: bimg.clone(),
                                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                        custom_size: Some(Vec2::splat(16.0)),
                                        color: Color::srgb(1.0, 0.38, 0.10),
                                        ..default()
                                    },
                                    Transform::from_xyz(
                                        pos.x + offset * 0.4,
                                        pos.y + 72.0,
                                        Z_ENEMY_BULLET + 0.2,
                                    ),
                                ));
                            }
                            emit_sfx(&mut io.sfx, Sfx::SatanLaugh);
                        }
                    }
                }
            }
        }
        if boss.hp_bar_spawned {
            active_ratio = Some((boss.hp as f32 / boss.max_hp.max(1) as f32).clamp(0.0, 1.0));
        }
    }

    // Animate child rotors, slamming arms, chomping jaw, and damaged MegaSatan head!
    let rotor_frame = ((elapsed / 0.02) as usize) % 4;
    for mut rsp in &mut sub_anim.p0() {
        rsp.rect = Some(Rect::new(
            rotor_frame as f32 * 96.0,
            0.0,
            (rotor_frame + 1) as f32 * 96.0,
            16.0,
        ));
    }
    for (arm, mut atf) in &mut sub_anim.p1() {
        atf.rotation = Quat::from_rotation_z((elapsed * 3.2 * arm.side).sin() * 0.22);
    }
    for mut jtf in &mut sub_anim.p2() {
        jtf.translation.y = 22.0 + (elapsed * 5.5).sin() * 4.5;
    }
    if any_mega_damaged && let Some(fbs) = extras.sprites.as_deref() {
        for mut hsp in &mut sub_anim.p3() {
            hsp.image = fbs.mega_satan_head_damaged.clone();
        }
    }

    if let Some(ratio) = active_ratio {
        for (fill, mut sp, mut tf) in &mut bar_fill {
            let w = (fill.full_w * ratio).max(0.0);
            sp.custom_size = Some(Vec2::new(w, 8.0));
            tf.translation.x = -(fill.full_w - w) * 0.5;
        }
    }

    if kill_hero
        && let Ok((_, _, Some(mut life))) = player_q.single_mut()
        && !life.dead
    {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
        if let Some(eb) = io.enemy_booms.as_deref_mut() {
            eb.write(EnemyExplosion {
                pos: hero_feet.unwrap_or_default(),
                radius: 20.0,
                damage: 20,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extraction::ExtractionState;
    use crate::player::Action;
    use std::time::Duration;

    fn flat_grid() -> TerrainGrid {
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

    fn test_player(feet: Vec2) -> (Transform, PlayerIntro, PlayerLife, Player) {
        (
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, 0.0),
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

    #[test]
    fn beefy_satan_transforms_to_phase2_fires_lasers_and_triggers_extraction() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(FinalBossSprites::default());
        app.insert_resource(ExtractionState::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_final_bosses,
            )
                .chain(),
        );
        let boss = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(220.0, 40.0 + 32.0, Z_FINAL_BOSS),
                FinalBoss {
                    kind: FinalBossKind::BeefySatan,
                    hp: 100,
                    max_hp: 300,
                    phase2: false,
                    dead: false,
                    alerted: true,
                    home: Vec2::new(220.0, 72.0),
                    vel: Vec2::ZERO,
                    facing: -1.0,
                    attack_timer: 0.05,
                    attack_cycle: 0,
                    anim_timer: 0.0,
                    hp_bar_spawned: false,
                    death_blasts: 2,
                    death_timer: 0.0,
                },
            ))
            .id();
        app.world_mut().spawn(test_player(Vec2::new(110.0, 40.0)));
        for _ in 0..10 {
            app.update();
        }
        assert!(
            app.world().entity(boss).get::<FinalBoss>().unwrap().phase2,
            "BeefySatan at <= 50% HP must enter Phase 2"
        );
        assert!(
            app.world_mut()
                .query::<&SatanLaserBeam>()
                .iter(app.world())
                .count()
                >= 3,
            "Stage-2 BeefySatan must fire crimson SatanLaserBeams"
        );

        // Defeat boss -> triggers extraction chopper!
        let bpos = app
            .world()
            .entity(boss)
            .get::<Transform>()
            .unwrap()
            .translation
            .truncate();
        app.world_mut()
            .resource_mut::<Messages<Explosion>>()
            .write(Explosion {
                pos: bpos,
                radius: 60.0,
                damage: 200,
            });
        for _ in 0..30 {
            app.update();
        }
        assert!(app.world().get_entity(boss).is_err());
        assert_eq!(
            app.world().resource::<ExtractionState>().phase,
            ExtractionPhase::Approaching
        );
    }

    #[test]
    fn satan_vanishes_and_calls_four_worms() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(FinalBossSprites::default());
        app.insert_resource(crate::doodads::DoodadSprites::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_final_bosses,
            )
                .chain(),
        );
        let boss = app.world_mut().spawn((
            Sprite::default(),
            Transform::from_xyz(300.0, 40.0 + 32.0, Z_FINAL_BOSS),
            FinalBoss {
                kind: FinalBossKind::BeefySatan,
                hp: 100,
                max_hp: 300,
                phase2: true,
                dead: false,
                alerted: true,
                home: Vec2::new(300.0, 72.0),
                vel: Vec2::ZERO,
                facing: -1.0,
                attack_timer: 0.0,
                attack_cycle: 7,
                anim_timer: 0.0,
                hp_bar_spawned: false,
                death_blasts: 2,
                death_timer: 0.0,
            },
        ));
        let boss = boss.id();
        app.world_mut().spawn(test_player(Vec2::new(120.0, 40.0)));
        let mut calls = vec![];
        let mut seen = std::collections::HashSet::new();
        let mut lasers = 0;
        for frame in 0..(13 * 60) {
            // A blast in the middle of him, once in a second.
            if frame % 60 == 59 {
                let pos = Vec2::new(300.0, 72.0);
                let (radius, damage) = (10.0, 16);
                app.world_mut().write_message(Explosion {
                    pos,
                    radius,
                    damage,
                });
            }
            app.update();
            let world = app.world_mut();
            let mut worms = world.query::<(Entity, &crate::flame_worm::FlameWorm)>();
            for (entity, worm) in worms.iter(world) {
                if seen.insert(entity) {
                    calls.push((frame as f32 / 60.0, worm.landing() - 120.0));
                }
            }
            let mut beams = world.query::<&SatanLaserBeam>();
            lasers = beams.iter(world).count();
            let hp = world.get::<FinalBoss>(boss).unwrap().hp;
            let sprite = world.get::<Sprite>(boss).unwrap();
            let cell = sprite.rect.map(|rect| rect.min / 64.0);
            match frame {
                // The last but one frame of him in the smoke, and nothing.
                25 => assert_eq!(cell, Some(Vec2::new(13.0, 10.0))),
                120 | 540 => assert_eq!((cell, hp), (Some(Vec2::new(15.0, 10.0)), 100)),
                // He comes back where he was.
                565 => assert_eq!(cell, Some(Vec2::new(7.0, 10.0))),
                600 => assert_eq!(hp, 84),
                _ => {}
            }
            if frame < 740 {
                assert_eq!(lasers, 0, "{frame}");
            }
        }
        assert!(lasers > 0);
        let start = calls[0].0;
        assert!((1.0..1.2).contains(&start), "{start}");
        let calls: Vec<(i32, i32)> = calls
            .iter()
            .map(|(time, x)| (((time - start) * 10.0).round() as i32, *x as i32))
            .collect();
        // The arcs start in the middles of blocks: -236, 236, -212, and 212 px
        // away, and then 160 px back.
        assert_eq!(calls, [(0, -64), (3, 80), (13, -48), (18, 64)]);
    }

    #[test]
    fn mega_satan_and_goliath_mech_attack_and_die_cleanly() {
        for kind in [
            FinalBossKind::MegaSatan,
            FinalBossKind::AlienQueen,
            FinalBossKind::GoliathMech,
            FinalBossKind::MammothKopter,
        ] {
            let mut app = App::new();
            app.add_message::<Explosion>();
            app.insert_resource(Time::<()>::default());
            app.insert_resource(flat_grid());
            app.insert_resource(FinalBossSprites::default());
            app.insert_resource(ExtractionState::default());
            app.add_systems(
                Update,
                (
                    |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                    update_final_bosses,
                )
                    .chain(),
            );
            let boss = app
                .world_mut()
                .spawn((
                    Sprite::default(),
                    Transform::from_xyz(220.0, 90.0, Z_FINAL_BOSS),
                    FinalBoss {
                        kind,
                        hp: 20,
                        max_hp: 300,
                        phase2: false,
                        dead: false,
                        alerted: true,
                        home: Vec2::new(220.0, 90.0),
                        vel: Vec2::ZERO,
                        facing: -1.0,
                        attack_timer: 0.05,
                        attack_cycle: 0,
                        anim_timer: 0.0,
                        hp_bar_spawned: false,
                        death_blasts: 1,
                        death_timer: 0.0,
                    },
                ))
                .id();
            app.world_mut().spawn(test_player(Vec2::new(110.0, 40.0)));
            for _ in 0..8 {
                app.update();
            }
            assert!(app.world().entity(boss).get::<FinalBoss>().unwrap().phase2);
            let bpos = app
                .world()
                .entity(boss)
                .get::<Transform>()
                .unwrap()
                .translation
                .truncate();
            app.world_mut()
                .resource_mut::<Messages<Explosion>>()
                .write(Explosion {
                    pos: bpos,
                    radius: 80.0,
                    damage: 100,
                });
            for _ in 0..25 {
                app.update();
            }
            assert!(
                app.world().get_entity(boss).is_err(),
                "{kind:?} should despawn cleanly on defeat"
            );
            assert_eq!(
                app.world().resource::<ExtractionState>().phase,
                ExtractionPhase::Approaching,
                "{kind:?} defeat must trigger extraction victory"
            );
        }
    }
}
