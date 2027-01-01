use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::HudSprites;
use crate::beefy_satan::spawn_satan;
use crate::enemies::{BossHpBarFill, BossHpBarRoot};
use crate::extraction::ExtractionSprites;
use crate::level::LevelData;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;

use super::{
    FinalBoss, FinalBossArm, FinalBossHeadSprite, FinalBossJaw, FinalBossKind, FinalBossRotor,
    FinalBossSprites, Z_FINAL_BOSS,
};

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

pub(super) fn spawn_boss_bar(
    commands: &mut Commands,
    cam: Entity,
    hud: Option<&HudSprites>,
    title: &str,
) {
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
/// `Goliath Test` summit), `AlienQueen` (`AlienBoss = 67`), Satan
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
                            damage_cooldown: 0.0,
                            damaged_this_frame: false,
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
            // `AlienQueen` (`DoodadType::AlienBoss` = `67`, variation `0` -> `alienSlugBoss`)
            (67, 0) => {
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
                            // `SLUG _ FACE ^_^` (`BossSlugFace`) prefab `health = 450`.
                            hp: 450,
                            max_hp: 450,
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
                            damage_cooldown: 0.0,
                            damaged_this_frame: false,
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
            // `SatanMiniboss` (`DoodadType::HellBoss(0)` = `73`)
            (73, 0) => spawn_satan(commands, sprites.satan_stage1.clone(), pos),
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
                            // `BossSatanFloatingHead` prefab `health = 450`.
                            hp: 450,
                            max_hp: 450,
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
                            damage_cooldown: 0.0,
                            damaged_this_frame: false,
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
                damage_cooldown: 0.0,
                damaged_this_frame: false,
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
