//! Interactive level gadgets, pilotable `MookMech` (`MookArmouredGuy`), and
//! iconic campaign bosses (`AlienGiantSandWorm` and `Mook_Tank_Mammoth`).
//!
//! Ported from `Elevator.cs`, `AlarmSystem.cs`, `WallOfGuns.cs`,
//! `MookArmouredGuy.cs`, `AlienGiantSandWorm.cs`, and `TankMammoth.cs`.

#![allow(clippy::type_complexity, clippy::too_many_arguments)]

use std::collections::VecDeque;
use std::path::Path;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::{HudSprites, read_rgba_file, rgba_to_image};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, EnemyBullet, EnemyClock, Mook, MookKind, Z_DOODAD, Z_ENEMY, Z_ENEMY_BULLET,
    spawn_mook_entity,
};
use crate::enemies::{BossHpBarFill, BossHpBarRoot, EnemyRocket};
use crate::extraction::{ExtractionPhase, ExtractionState};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    emit_shot_end,
};
use crate::terrain::{TerrainDirty, TerrainGrid, carve_terrain_circle, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};

const Z_GADGET: f32 = Z_DOODAD + 0.35;
const Z_MECH: f32 = Z_ENEMY + 1.2;
const Z_BOSS_BIG: f32 = Z_ENEMY + 4.5;
const GRAVITY: f32 = 1100.0;

#[derive(Resource, Clone, Default)]
pub struct InteractiveSprites {
    pub mook_armoured: Handle<Image>,
    pub city_elevator: Handle<Image>,
    pub giant_elevator: Handle<Image>,
    pub elevator_wires: Handle<Image>,
    pub alarm_system: Handle<Image>,
    pub alarm_tower: Handle<Image>,
    pub alarm_pulse: Handle<Image>,
    pub wall_of_guns: Handle<Image>,
    pub wall_of_guns_destroyed: Handle<Image>,
    pub sandworm_body: Handle<Image>,
    pub mammoth_tank: Handle<Image>,
}

impl InteractiveSprites {
    pub fn load(root: &Path, images: &mut Assets<Image>) -> Self {
        let opt = |rel: &str, images: &mut Assets<Image>| -> Handle<Image> {
            match read_rgba_file(&root.join(rel)) {
                Ok((w, h, px)) => images.add(rgba_to_image(w, h, px, false)),
                Err(_) => images.add(rgba_to_image(2, 2, [180, 140, 100, 255].repeat(4), false)),
            }
        };
        Self {
            mook_armoured: opt("biomes/interactive/mook_armoured.rgba", images),
            city_elevator: opt("biomes/interactive/city_elevator.rgba", images),
            giant_elevator: opt("biomes/interactive/giant_elevator.rgba", images),
            elevator_wires: opt("biomes/interactive/elevator_wires.rgba", images),
            alarm_system: opt("biomes/interactive/alarm_system.rgba", images),
            alarm_tower: opt("biomes/interactive/alarm_tower.rgba", images),
            alarm_pulse: opt("biomes/interactive/alarm_pulse.rgba", images),
            wall_of_guns: opt("biomes/interactive/wall_of_guns.rgba", images),
            wall_of_guns_destroyed: opt("biomes/interactive/wall_of_guns_destroyed.rgba", images),
            sandworm_body: opt("biomes/interactive/sandworm_body.rgba", images),
            mammoth_tank: opt("biomes/interactive/mammoth_tank.rgba", images),
        }
    }
}

/// Tracks whether the player is currently inside a hijacked `MookMech`.
#[derive(Resource, Default, Debug, Clone)]
pub struct PilotedMech {
    pub entity: Option<Entity>,
    pub cooldown: f32,
}

#[derive(Component, Debug, Clone)]
pub struct ElevatorEntity {
    pub x: f32,
    pub y: f32,
    pub half_w: f32,
    pub floor_y: f32,
    pub ceiling_y: f32,
    pub target_y: f32,
    pub moving: bool,
    pub sprite_offset_y: f32,
}

#[derive(Component, Debug, Clone)]
pub struct AlarmEntity {
    pub hp: i32,
    pub destroyed: bool,
    pub alarm_timer: f32,
    pub para_timer: f32,
    pub para_spawned: u8,
}

#[derive(Component, Debug, Clone)]
pub struct AlarmPulseFx {
    pub timer: f32,
    pub life: f32,
}

#[derive(Component, Debug, Clone)]
pub struct WallOfGunsTurret {
    pub hp: i32,
    pub destroyed: bool,
    pub base_y: f32,
    pub open_y: f32,
    pub opened: bool,
    pub opening: bool,
    pub shake: f32,
    pub fire_timer: f32,
    pub burst_left: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MechState {
    EnemyPiloted,
    Empty,
    PlayerPiloted,
    SelfDestruct,
}

/// `MookArmouredGuy` (`Mook` variation `6` / `22`): armored jetpack walking
/// mech that drops an empty hijackable shell when its enemy pilot dies, or
/// lets the hero walk, fly with jetpack, shred enemies with minigun, eject
/// (`Melee`), or trigger kamikaze self-destruct (`Special`)!
#[derive(Component, Debug, Clone)]
pub struct MookMech {
    pub state: MechState,
    pub hp: i32,
    pub vel: Vec2,
    pub grounded: bool,
    pub facing: f32,
    pub fuel: f32,
    pub fire_timer: f32,
    pub anim_timer: f32,
    pub anim_frame: usize,
    pub self_destruct_timer: f32,
    pub flash_timer: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SandwormPhase {
    Burrowing,
    Leaping,
    Dying,
}

/// `AlienGiantSandWorm` (`DoodadType::AlienGiantSandWorm = 44`): giant
/// burrowing segmented worm boss that erupts from underground carving tunnels,
/// arcs overhead, and explodes segment-by-segment on death!
#[derive(Component, Debug, Clone)]
pub struct AlienSandwormBoss {
    pub hp: i32,
    pub max_hp: i32,
    pub phase: SandwormPhase,
    pub pos: Vec2,
    pub vel: Vec2,
    pub anchor_y: f32,
    pub timer: f32,
    pub anim_timer: f32,
    pub carve_timer: f32,
    pub trail: VecDeque<Vec2>,
    pub segments: Vec<Entity>,
    pub hp_bar_spawned: bool,
    pub death_blasts: u8,
}

#[derive(Component)]
pub struct SandwormSegment {
    pub index: usize,
}

/// `Mook_Tank_Mammoth` (`DoodadType::Miniboss = 9, variation = 0`): massive
/// `128×64` armored boss tank with dual rocket salvos and heavy minigun sweeps!
#[derive(Component, Debug, Clone)]
pub struct MammothTankBoss {
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
    pub alerted: bool,
    pub vel: Vec2,
    pub facing: f32,
    pub fire_timer: f32,
    pub salvo_left: u8,
    pub salvo_tick: f32,
    pub use_rockets: bool,
    pub hp_bar_spawned: bool,
    pub death_blasts: u8,
    pub death_timer: f32,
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

fn rect_hit(center: Vec2, half: Vec2, p: Vec2) -> bool {
    (p.x - center.x).abs() <= half.x && (p.y - center.y).abs() <= half.y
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

/// Spawns Elevators (`48`), Alarms (`25`), WallOfGuns turrets (`47`),
/// pilotable `MookMech`s (`Mook` var `6`/`22`), `AlienGiantSandWorm` (`44`),
/// and `MammothTankBoss` (`Miniboss` var `0`).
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
            // `Elevator` (`dtype == 48`): `0` = CityElevator (`64×92`), `1` = GiantElevator (`160×96`).
            48 => {
                let giant = d.variation == 1;
                let half_w = if giant { 68.0 } else { 28.0 };
                let sprite_offset_y = if giant { 22.0 } else { 28.0 };
                let floor_y = ground_top_at(grid, Vec2::new(pos.x, pos.y + 8.0));
                // Scan upward for ceiling tile (`Elevator.CheckPosition`).
                let col = d.x.clamp(0, (grid.width as i32) - 1);
                let mut ceiling_y = (grid.height as f32 - 3.0) * TILE;
                for row in (d.y + 3)..(grid.height as i32) {
                    if grid.is_solid(col, row) {
                        ceiling_y = (row as f32 - 2.0) * TILE;
                        break;
                    }
                }
                let start_y = pos.y.clamp(floor_y, ceiling_y.max(floor_y));
                let z = next_z(Z_GADGET, &mut seq);
                let (img, rect, size) = if giant {
                    (
                        sprites.giant_elevator.clone(),
                        Rect::new(0.0, 0.0, 160.0, 96.0),
                        Vec2::new(144.0, 86.0),
                    )
                } else {
                    (
                        sprites.city_elevator.clone(),
                        Rect::new(0.0, 0.0, 64.0, 92.0),
                        Vec2::new(64.0, 92.0),
                    )
                };
                let cable_h = (ceiling_y - start_y + 48.0).clamp(32.0, 260.0);
                commands
                    .spawn((
                        Sprite {
                            image: img,
                            rect: Some(rect),
                            custom_size: Some(size),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, start_y + sprite_offset_y, z),
                        ElevatorEntity {
                            x: pos.x,
                            y: start_y,
                            half_w,
                            floor_y,
                            ceiling_y: ceiling_y.max(floor_y + 16.0),
                            target_y: start_y,
                            moving: false,
                            sprite_offset_y,
                        },
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Sprite {
                                image: sprites.elevator_wires.clone(),
                                custom_size: Some(Vec2::new(16.0, cable_h)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, size.y * 0.5 + cable_h * 0.5 - 6.0, -0.05),
                        ));
                    });
            }
            // `Alarm` (`dtype == 25`): pulsing red siren calling in paratroopers until destroyed.
            25 => {
                let gy = ground_top_at(grid, pos);
                let tower = d.variation >= 1;
                let (img, rect, size, off_y) = if tower {
                    (
                        sprites.alarm_tower.clone(),
                        Rect::new(0.0, 0.0, 32.0, 70.0),
                        Vec2::new(32.0, 70.0),
                        35.0,
                    )
                } else {
                    (
                        sprites.alarm_system.clone(),
                        Rect::new(0.0, 0.0, 32.0, 16.0),
                        Vec2::new(32.0, 16.0),
                        8.0,
                    )
                };
                let z = next_z(Z_GADGET + 0.1, &mut seq);
                commands.spawn((
                    Sprite {
                        image: img,
                        rect: Some(rect),
                        custom_size: Some(size),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, gy + off_y, z),
                    AlarmEntity {
                        hp: 8,
                        destroyed: false,
                        alarm_timer: 1.4,
                        para_timer: 4.5,
                        para_spawned: 0,
                    },
                ));
            }
            // `WallOfGuns` (`dtype == 47`): sliding armored bunker turret.
            47 => {
                let z = next_z(Z_GADGET + 0.2, &mut seq);
                commands.spawn((
                    Sprite {
                        image: sprites.wall_of_guns.clone(),
                        custom_size: Some(Vec2::new(56.0, 28.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y + 8.0, z),
                    WallOfGunsTurret {
                        hp: 26,
                        destroyed: false,
                        base_y: pos.y + 8.0,
                        open_y: 0.0,
                        opened: false,
                        opening: false,
                        shake: 0.0,
                        fire_timer: 0.9,
                        burst_left: 0,
                    },
                ));
            }
            // `MookArmouredGuy` (`dtype == 5, variation == 6 | 22`): pilotable armored mech!
            5 if d.variation == 6 || d.variation == 22 => {
                let gy = ground_top_at(grid, pos);
                let z = next_z(Z_MECH, &mut seq);
                commands.spawn((
                    Sprite {
                        image: sprites.mook_armoured.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 48.0, 48.0)),
                        custom_size: Some(Vec2::splat(48.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, gy + 24.0, z),
                    MookMech {
                        state: MechState::EnemyPiloted,
                        hp: 25,
                        vel: Vec2::ZERO,
                        grounded: true,
                        facing: -1.0,
                        fuel: 1.0,
                        fire_timer: 0.7,
                        anim_timer: 0.0,
                        anim_frame: 0,
                        self_destruct_timer: 0.0,
                        flash_timer: 0.0,
                    },
                ));
            }
            // `AlienGiantSandWorm` (`dtype == 44`): segmented burrowing boss!
            44 => {
                let anchor_y = ground_top_at(grid, pos);
                let start = Vec2::new(pos.x, anchor_y - 44.0);
                let z_head = next_z(Z_BOSS_BIG, &mut seq);
                let mut segments = Vec::with_capacity(8);
                for i in 0..8 {
                    let is_tail = i == 7;
                    let (rect, sz) = if is_tail {
                        (Rect::new(0.0, 232.0, 104.0, 318.0), Vec2::new(42.0, 36.0))
                    } else {
                        let s = 1.0 - (i as f32) * 0.035;
                        (Rect::new(12.0, 134.0, 82.0, 206.0), Vec2::splat(38.0 * s))
                    };
                    let seg_ent = commands
                        .spawn((
                            Sprite {
                                image: sprites.sandworm_body.clone(),
                                rect: Some(rect),
                                custom_size: Some(sz),
                                ..default()
                            },
                            Transform::from_xyz(
                                start.x,
                                start.y - (i as f32 + 1.0) * 18.0,
                                z_head - 0.05 - (i as f32) * 0.004,
                            ),
                            SandwormSegment { index: i },
                        ))
                        .id();
                    segments.push(seg_ent);
                }
                let mut trail = VecDeque::with_capacity(128);
                for i in 0..48 {
                    trail.push_back(Vec2::new(start.x, start.y - (i as f32) * 4.0));
                }
                commands.spawn((
                    Sprite {
                        image: sprites.sandworm_body.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 144.0, 128.0)),
                        custom_size: Some(Vec2::new(62.0, 56.0)),
                        ..default()
                    },
                    Transform::from_xyz(start.x, start.y, z_head),
                    AlienSandwormBoss {
                        hp: 180,
                        max_hp: 180,
                        phase: SandwormPhase::Burrowing,
                        pos: start,
                        vel: Vec2::new(0.0, 180.0),
                        anchor_y,
                        timer: 0.75,
                        anim_timer: 0.0,
                        carve_timer: 0.0,
                        trail,
                        segments,
                        hp_bar_spawned: false,
                        death_blasts: 10,
                    },
                ));
            }
            // `Mook_Tank_Mammoth` (`dtype == 9, variation == 0`): 128x64 armored boss tank!
            9 if d.variation == 0 => {
                let gy = ground_top_at(grid, pos);
                let z = next_z(Z_BOSS_BIG, &mut seq);
                commands.spawn((
                    Sprite {
                        image: sprites.mammoth_tank.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 128.0, 64.0)),
                        custom_size: Some(Vec2::new(128.0, 64.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, gy + 31.0, z),
                    MammothTankBoss {
                        hp: 220,
                        max_hp: 220,
                        dead: false,
                        alerted: false,
                        vel: Vec2::ZERO,
                        facing: -1.0,
                        fire_timer: 1.0,
                        salvo_left: 0,
                        salvo_tick: 0.0,
                        use_rockets: true,
                        hp_bar_spawned: false,
                        death_blasts: 12,
                        death_timer: 0.0,
                    },
                ));
            }
            _ => {}
        }
    }
}

#[derive(SystemParam)]
pub struct BossIo<'w> {
    pub grid: ResMut<'w, TerrainGrid>,
    pub dirty: Option<ResMut<'w, TerrainDirty>>,
    pub level: Option<Res<'w, LevelData>>,
    pub booms: ResMut<'w, Messages<Explosion>>,
    pub enemy_booms: Option<ResMut<'w, Messages<EnemyExplosion>>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
}

/// Steps interactive `ElevatorEntity`, `AlarmEntity`, `AlarmPulseFx`, and
/// `WallOfGunsTurret` systems.
pub fn update_elevators_alarms_and_turrets(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    input: Option<Res<PlayerInput>>,
    sprites: Option<Res<InteractiveSprites>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    mut player_q: Query<
        (
            &mut Player,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        (
            Without<ElevatorEntity>,
            Without<AlarmEntity>,
            Without<WallOfGunsTurret>,
            Without<Bullet>,
            Without<AlarmPulseFx>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform, Option<&StrikeBox>),
        (
            Without<ElevatorEntity>,
            Without<AlarmEntity>,
            Without<WallOfGunsTurret>,
            Without<AlarmPulseFx>,
        ),
    >,
    mut elevators: Query<
        (&mut ElevatorEntity, &mut Transform),
        (
            Without<AlarmEntity>,
            Without<WallOfGunsTurret>,
            Without<AlarmPulseFx>,
        ),
    >,
    mut alarms: Query<
        (Entity, &mut AlarmEntity, &Transform),
        (Without<WallOfGunsTurret>, Without<AlarmPulseFx>),
    >,
    mut pulses: Query<(Entity, &mut AlarmPulseFx, &mut Sprite)>,
    mut turrets: Query<(&mut WallOfGunsTurret, &mut Transform, &mut Sprite), Without<AlarmPulseFx>>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();

    // Animate red alarm waves.
    for (pe, mut pf, mut sp) in &mut pulses {
        pf.timer += dt;
        if pf.timer >= pf.life {
            commands.entity(pe).try_despawn();
            continue;
        }
        let frame = ((pf.timer / pf.life) * 8.0).min(7.0) as usize;
        sp.rect = Some(Rect::new(
            frame as f32 * 64.0,
            0.0,
            (frame + 1) as f32 * 64.0,
            64.0,
        ));
        sp.color.set_alpha(1.0 - (pf.timer / pf.life));
    }

    // 1) Interactive Elevators (`Elevator.cs`): rideable moving one-way platform!
    let mut hero_feet: Option<Vec2> = None;
    if let Ok((mut p, mut ptf, intro, life)) = player_q.single_mut()
        && !intro.is_some_and(|i| i.pending)
        && !life.is_some_and(|l| l.dead)
    {
        let mut feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let move_y = input.as_deref().map(|i| i.move_y).unwrap_or(0.0);
        for (mut elev, mut etf) in &mut elevators {
            let on_x = (feet.x - elev.x).abs() <= elev.half_w;
            let on_y = feet.y >= elev.y - 6.0 && feet.y <= elev.y + 8.0 && p.vel.y <= 20.0;
            if on_x && on_y && !elev.moving {
                if move_y > 0.5 && elev.y + 16.0 <= elev.ceiling_y {
                    elev.target_y = (elev.y + 96.0).min(elev.ceiling_y);
                    elev.moving = true;
                    emit_sfx(&mut io.sfx, Sfx::Checkpoint);
                } else if move_y < -0.5 && elev.y - 16.0 >= elev.floor_y {
                    elev.target_y = (elev.y - 96.0).max(elev.floor_y);
                    elev.moving = true;
                    emit_sfx(&mut io.sfx, Sfx::Checkpoint);
                }
            }
            let prev_y = elev.y;
            if elev.moving {
                let step = 120.0 * dt;
                if (elev.target_y - elev.y).abs() <= step {
                    elev.y = elev.target_y;
                    elev.moving = false;
                } else {
                    elev.y += (elev.target_y - elev.y).signum() * step;
                }
                etf.translation.y = elev.y + elev.sprite_offset_y;
            }
            if on_x && (feet.y >= prev_y - 6.0 && feet.y <= prev_y + 10.0) && p.vel.y <= 140.0 {
                feet.y = elev.y;
                p.vel.y = 0.0;
                p.grounded = true;
                ptf.translation.y = feet.y + SPRITE_OFFSET_Y;
            }
        }
        hero_feet = Some(feet);
    } else {
        for (mut elev, mut etf) in &mut elevators {
            if elev.moving {
                let step = 120.0 * dt;
                if (elev.target_y - elev.y).abs() <= step {
                    elev.y = elev.target_y;
                    elev.moving = false;
                } else {
                    elev.y += (elev.target_y - elev.y).signum() * step;
                }
                etf.translation.y = elev.y + elev.sprite_offset_y;
            }
        }
    }

    // 2) Bullets & blasts vs Alarms and WallOfGuns turrets.
    for (be, mut b, btf, _) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = b.def.damage.max(1);
        let mut consumed = false;
        for (ae, mut al, atf) in &mut alarms {
            if al.destroyed {
                continue;
            }
            if rect_hit(atf.translation.truncate(), Vec2::new(18.0, 26.0), bp) {
                al.hp -= dmg;
                if al.hp <= 0 {
                    al.destroyed = true;
                    let pos = atf.translation.truncate();
                    commands.entity(ae).try_despawn();
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 28.0 });
                }
                b.pierce_left -= 1;
                if b.pierce_left <= 0 {
                    consumed = true;
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, b.def.class, bp);
            commands.entity(be).try_despawn();
            continue;
        }
        for (mut tur, ttf, mut tsp) in &mut turrets {
            if tur.destroyed {
                continue;
            }
            if rect_hit(ttf.translation.truncate(), Vec2::new(28.0, 16.0), bp) {
                tur.hp -= dmg;
                if tur.hp <= 0 {
                    tur.destroyed = true;
                    let pos = ttf.translation.truncate();
                    if let Some(sp) = sprites.as_deref() {
                        tsp.image = sp.wall_of_guns_destroyed.clone();
                    }
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 42.0 });
                }
                b.pierce_left -= 1;
                if b.pierce_left <= 0 {
                    consumed = true;
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, b.def.class, bp);
            commands.entity(be).try_despawn();
        }
    }

    for blast in &blasts {
        for (ae, mut al, atf) in &mut alarms {
            if !al.destroyed
                && atf.translation.truncate().distance(blast.pos) <= blast.radius + 16.0
            {
                al.destroyed = true;
                let pos = atf.translation.truncate();
                commands.entity(ae).try_despawn();
                emit_vfx(&mut io.vfx, VfxEvent::WoodDebris { pos });
            }
        }
        for (mut tur, ttf, mut tsp) in &mut turrets {
            if !tur.destroyed
                && ttf.translation.truncate().distance(blast.pos) <= blast.radius + 22.0
            {
                tur.hp -= blast.damage.max(12);
                if tur.hp <= 0 {
                    tur.destroyed = true;
                    if let Some(sp) = sprites.as_deref() {
                        tsp.image = sp.wall_of_guns_destroyed.clone();
                    }
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                }
            }
        }
    }

    // 3) Alarm pulses & paratrooper call-ins (`AlarmSystem.cs`).
    if let Some(hf) = hero_feet {
        for (_, mut al, atf) in &mut alarms {
            if al.destroyed {
                continue;
            }
            let pos = atf.translation.truncate();
            if pos.distance(hf) > 260.0 {
                continue;
            }
            al.alarm_timer -= dt;
            if al.alarm_timer <= 0.0 {
                al.alarm_timer = 3.0;
                emit_sfx(&mut io.sfx, Sfx::TargetBeep);
                if let Some(sp) = sprites.as_deref() {
                    commands.spawn((
                        Sprite {
                            image: sp.alarm_pulse.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                            custom_size: Some(Vec2::splat(64.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, pos.y + 16.0, Z_GADGET + 1.5),
                        AlarmPulseFx {
                            timer: 0.0,
                            life: 0.48,
                        },
                    ));
                }
            }
            al.para_timer -= dt;
            if al.para_timer <= 0.0 && al.para_spawned < 4 {
                al.para_timer = 9.0;
                al.para_spawned += 1;
                if let Some(dsp) = doodad_sprites.as_deref() {
                    let drop_pos =
                        Vec2::new(pos.x + (al.para_spawned as f32 - 2.0) * 18.0, pos.y + 140.0);
                    spawn_mook_entity(&mut commands, dsp, drop_pos, MookKind::Regular, true, true);
                }
            }
        }

        // 4) `WallOfGuns` sliding turrets (`WallOfGuns.cs`).
        for (mut tur, mut ttf, _) in &mut turrets {
            if tur.destroyed {
                continue;
            }
            let pos = ttf.translation.truncate();
            let d = hf - pos;
            if !tur.opened && !tur.opening && d.x.abs() <= 190.0 && d.y.abs() <= 130.0 {
                tur.opening = true;
                tur.shake = 0.28;
                emit_sfx(&mut io.sfx, Sfx::TargetLock);
            }
            if tur.opening {
                if tur.shake > 0.0 {
                    tur.shake -= dt;
                    ttf.translation.x += (tur.shake * 80.0).sin() * 0.6;
                } else {
                    tur.open_y = (tur.open_y + 120.0 * dt).min(16.0);
                    ttf.translation.y = tur.base_y + tur.open_y;
                    if tur.open_y >= 16.0 {
                        tur.opening = false;
                        tur.opened = true;
                    }
                }
            }
            if tur.opened && d.x.abs() <= 230.0 && d.y.abs() <= 150.0 {
                tur.fire_timer -= dt;
                if tur.fire_timer <= 0.0 {
                    if tur.burst_left == 0 {
                        tur.burst_left = 3;
                    }
                    tur.burst_left -= 1;
                    tur.fire_timer = if tur.burst_left > 0 { 0.14 } else { 1.45 };
                    let dir = d.normalize_or_zero();
                    let muzzle = pos + dir * 20.0;
                    let bullet_img = doodad_sprites
                        .as_deref()
                        .map(|s| s.bullet.clone())
                        .unwrap_or_default();
                    commands.spawn((
                        EnemyBullet {
                            vel: dir * 240.0,
                            life: 1.5,
                        },
                        Sprite {
                            image: bullet_img,
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(13.0)),
                            color: Color::srgb(1.0, 0.45, 0.20),
                            ..default()
                        },
                        Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET + 0.2),
                    ));
                    emit_sfx(&mut io.sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: dir.x.signum(),
                        },
                    );
                }
            }
        }
    }
}

/// Steps pilotable `MookMech` (`MookArmouredGuy.cs`): enemy AI, dropping an
/// empty hijackable mech shell on pilot death, player hijack via `Melee`,
/// walking + Jetpack (`Jump`) + minigun (`Fire`), eject (`Melee`), and
/// kamikaze self-destruct (`Special`)!
pub fn update_pilotable_mechs(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    input: Option<Res<PlayerInput>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut piloted: ResMut<PilotedMech>,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    mut player_q: Query<
        (
            &mut Player,
            &mut Transform,
            &mut Visibility,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
        ),
        (Without<MookMech>, Without<Mook>, Without<Bullet>),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform, Option<&StrikeBox>),
        (Without<MookMech>, Without<Mook>),
    >,
    mut mechs: Query<(Entity, &mut MookMech, &mut Transform, &mut Sprite), Without<Mook>>,
    mut mooks: Query<(Entity, &mut Mook, &Transform)>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    if piloted.cooldown > 0.0 {
        piloted.cooldown = (piloted.cooldown - dt).max(0.0);
    }
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();

    // Damage to EnemyPiloted / Empty mechs from player bullets & blasts.
    for (be, mut b, btf, _) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = b.def.damage.max(1);
        for (_, mut mech, mtf, _) in &mut mechs {
            if mech.state != MechState::EnemyPiloted {
                continue;
            }
            if rect_hit(mtf.translation.truncate(), Vec2::new(20.0, 24.0), bp) {
                mech.hp -= dmg;
                if mech.hp <= 0 {
                    // Pilot knocked out -> Mech drops into hijackable `Empty` shell!
                    mech.state = MechState::Empty;
                    mech.hp = 35;
                    let pos = mtf.translation.truncate();
                    emit_sfx(&mut io.sfx, Sfx::MookDeath);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::GibSplat {
                            pos: pos + Vec2::new(0.0, 12.0),
                            vel: Vec2::new(-mech.facing * 60.0, 140.0),
                        },
                    );
                }
                b.pierce_left -= 1;
                if b.pierce_left <= 0 {
                    emit_shot_end(&mut io.vfx, b.def.class, bp);
                    commands.entity(be).try_despawn();
                }
                break;
            }
        }
    }
    for blast in &blasts {
        for (_, mut mech, mtf, _) in &mut mechs {
            if mech.state == MechState::EnemyPiloted
                && mtf.translation.truncate().distance(blast.pos) <= blast.radius + 20.0
            {
                mech.hp -= blast.damage.max(15);
                if mech.hp <= 0 {
                    mech.state = MechState::Empty;
                    mech.hp = 35;
                    emit_sfx(&mut io.sfx, Sfx::MookDeath);
                }
            }
        }
    }

    let inp = input.as_deref().cloned().unwrap_or_default();
    let Ok((mut player, mut ptf, mut pvis, pintro, plife)) = player_q.single_mut() else {
        return;
    };
    let hero_alive =
        !pintro.is_some_and(|i| i.pending) && !plife.as_deref().is_some_and(|l| l.dead);
    let hero_feet = ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);

    // Hijack an `Empty` mech when pressing Melee nearby!
    if hero_alive && piloted.entity.is_none() && piloted.cooldown <= 0.0 && inp.melee_just_pressed {
        for (me, mut mech, mtf, _) in &mut mechs {
            if mech.state == MechState::Empty {
                let mfeet = mtf.translation.truncate() - Vec2::new(0.0, 24.0);
                if mfeet.distance(hero_feet) <= 34.0 {
                    mech.state = MechState::PlayerPiloted;
                    piloted.entity = Some(me);
                    piloted.cooldown = 0.25;
                    *pvis = Visibility::Hidden;
                    emit_sfx(&mut io.sfx, Sfx::Checkpoint);
                    break;
                }
            }
        }
    }

    let mech_half = Vec2::new(14.0, 22.0);
    for (me, mut mech, mut mtf, mut msp) in &mut mechs {
        let mut feet = mtf.translation.truncate() - Vec2::new(0.0, 24.0);
        match mech.state {
            MechState::EnemyPiloted => {
                let d = hero_feet - feet;
                let alert = hero_alive && d.x.abs() <= 210.0 && d.y.abs() <= 110.0;
                let mut move_dir = 0.0;
                if alert {
                    if d.x.abs() > 4.0 {
                        mech.facing = d.x.signum();
                    }
                    if d.x.abs() > 92.0 {
                        move_dir = mech.facing;
                    }
                    mech.fire_timer -= dt;
                    if mech.fire_timer <= 0.0 {
                        mech.fire_timer = 0.11;
                        let muzzle = feet + Vec2::new(mech.facing * 20.0, 22.0);
                        let img = doodad_sprites
                            .as_deref()
                            .map(|s| s.bullet.clone())
                            .unwrap_or_default();
                        commands.spawn((
                            EnemyBullet {
                                vel: Vec2::new(
                                    mech.facing * 360.0,
                                    (mech.anim_timer * 31.0).sin() * 18.0,
                                ),
                                life: 1.0,
                            },
                            Sprite {
                                image: img,
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(13.0)),
                                color: Color::srgb(1.0, 0.72, 0.25),
                                ..default()
                            },
                            Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                        ));
                        emit_sfx(&mut io.sfx, Sfx::Rifle);
                    }
                }
                mech.vel.x = move_dir * 42.0;
                mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                msp.color = Color::WHITE;
            }
            MechState::Empty => {
                mech.vel.x *= (1.0 - dt * 10.0).max(0.0);
                mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                // Subtle golden pulse indicating hijackable Mech!
                mech.flash_timer += dt;
                let g = 0.85 + (mech.flash_timer * 6.0).sin() * 0.15;
                msp.color = Color::srgb(1.0, g, 0.65);
            }
            MechState::PlayerPiloted => {
                if !hero_alive {
                    mech.state = MechState::Empty;
                    piloted.entity = None;
                    continue;
                }
                if inp.move_x.abs() > 0.1 {
                    mech.facing = inp.move_x.signum();
                }
                mech.vel.x = inp.move_x * 115.0;
                // Hold Jump -> Jetpack (`jetPackForce = 1200`, `jetPackFuelConsumption = 0.2`).
                if inp.jump_held && mech.fuel > 0.0 {
                    mech.vel.y = (mech.vel.y + 1200.0 * dt).min(210.0);
                    mech.fuel = (mech.fuel - 0.35 * dt).max(0.0);
                    mech.grounded = false;
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::FlamePuff {
                            pos: feet + Vec2::new(-mech.facing * 8.0, 6.0),
                        },
                    );
                } else {
                    mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                    if mech.grounded {
                        mech.fuel = (mech.fuel + 0.65 * dt).min(1.0);
                    }
                }
                // Fire -> heavy Mech minigun!
                mech.fire_timer = (mech.fire_timer - dt).max(0.0);
                if inp.fire_held && mech.fire_timer <= 0.0 {
                    mech.fire_timer = 0.075;
                    let muzzle = feet + Vec2::new(mech.facing * 22.0, 22.0);
                    let img = doodad_sprites
                        .as_deref()
                        .map(|s| s.bullet.clone())
                        .unwrap_or_default();
                    let mut def = crate::assets::bro_defs::BROS[0].projectile;
                    def.damage = 4;
                    def.life = 0.45;
                    commands.spawn((
                        Bullet {
                            vel: Vec2::new(
                                mech.facing * 480.0,
                                (mech.anim_timer * 41.0).sin() * 20.0,
                            ),
                            life: 0.45,
                            anim_time: 0.0,
                            def,
                            pierce_left: 1,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(14.0)),
                            color: Color::srgb(1.0, 0.90, 0.35),
                            flip_x: mech.facing < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(muzzle.x, muzzle.y, Z_MECH + 0.5),
                    ));
                    emit_sfx(&mut io.sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: mech.facing,
                        },
                    );
                }
                // Crush enemy Mooks walked over by the piloted Mech!
                for (mke, mut mk, mktf) in &mut mooks {
                    if mk.alive
                        && mktf
                            .translation
                            .truncate()
                            .distance(feet + Vec2::new(0.0, 16.0))
                            <= 24.0
                    {
                        mk.alive = false;
                        let pos = mktf.translation.truncate();
                        commands.entity(mke).try_despawn();
                        commands.entity(mk.gun).try_despawn();
                        emit_sfx(&mut io.sfx, Sfx::GibSplat);
                        emit_vfx(&mut io.vfx, VfxEvent::GibSplat { pos, vel: mech.vel });
                    }
                }
                // Eject (`Melee`) or Kamikaze Self-Destruct (`Special`)!
                if piloted.cooldown <= 0.0 && (inp.melee_just_pressed || inp.special_just_pressed) {
                    let kamikaze = inp.special_just_pressed;
                    mech.state = if kamikaze {
                        mech.self_destruct_timer = 1.15;
                        MechState::SelfDestruct
                    } else {
                        MechState::Empty
                    };
                    piloted.entity = None;
                    piloted.cooldown = 0.30;
                    *pvis = Visibility::Inherited;
                    ptf.translation.x = feet.x;
                    ptf.translation.y = feet.y + 32.0 + SPRITE_OFFSET_Y;
                    player.vel = Vec2::new(-mech.facing * 50.0, 185.0);
                    player.grounded = false;
                    emit_sfx(&mut io.sfx, Sfx::Jump);
                    if kamikaze {
                        emit_sfx(&mut io.sfx, Sfx::TargetBeep);
                    }
                } else {
                    // Keep hidden hero glued to Mech so camera follows smoothly.
                    ptf.translation.x = feet.x;
                    ptf.translation.y = feet.y + 16.0 + SPRITE_OFFSET_Y;
                    player.vel = Vec2::ZERO;
                    player.grounded = mech.grounded;
                    *pvis = Visibility::Hidden;
                }
                msp.color = Color::srgb(0.95, 1.0, 0.95);
            }
            MechState::SelfDestruct => {
                mech.self_destruct_timer -= dt;
                mech.flash_timer += dt;
                mech.vel.x = mech.facing * 155.0;
                mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                msp.color = if ((mech.flash_timer * 18.0) as i32) % 2 == 0 {
                    Color::srgb(1.0, 0.25, 0.20)
                } else {
                    Color::WHITE
                };
                if mech.self_destruct_timer <= 0.0 {
                    let pos = feet + Vec2::new(0.0, 20.0);
                    commands.entity(me).try_despawn();
                    io.booms.write(Explosion {
                        pos,
                        radius: 72.0,
                        damage: 45,
                    });
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 72.0 });
                    continue;
                }
            }
        }

        let (moved, hit_x, hit_y) = move_and_collide(&io.grid, feet, mech_half, mech.vel * dt);
        if hit_x {
            mech.vel.x = 0.0;
        }
        if hit_y {
            if mech.vel.y < 0.0 {
                mech.grounded = true;
            }
            mech.vel.y = 0.0;
        } else {
            mech.grounded = false;
        }
        feet = moved;
        mtf.translation.x = feet.x;
        mtf.translation.y = feet.y + 24.0;
        msp.flip_x = mech.facing < 0.0;

        mech.anim_timer += dt;
        let moving = mech.vel.x.abs() > 8.0;
        if moving {
            if mech.anim_timer >= 0.08 {
                mech.anim_timer = 0.0;
                mech.anim_frame = (mech.anim_frame + 1) % 6;
            }
        } else {
            mech.anim_frame = 0;
        }
        let row = if !mech.grounded {
            2
        } else if moving {
            1
        } else {
            0
        };
        msp.rect = Some(Rect::new(
            mech.anim_frame as f32 * 48.0,
            row as f32 * 48.0,
            (mech.anim_frame + 1) as f32 * 48.0,
            (row + 1) as f32 * 48.0,
        ));
    }
}

#[derive(SystemParam)]
pub struct BossFightRes<'w> {
    pub cutscene: Option<Res<'w, crate::cutscene::CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub hitstop: Option<Res<'w, crate::vfx::HitStop>>,
    pub buffs: Option<Res<'w, crate::player::ActiveSpecialBuffs>>,
    pub hud: Option<Res<'w, HudSprites>>,
    pub doodad_sprites: Option<Res<'w, DoodadSprites>>,
    pub piloted: Option<Res<'w, PilotedMech>>,
    pub extraction: Option<ResMut<'w, ExtractionState>>,
}

/// Steps the **`AlienSandwormBoss`** (`AlienGiantSandWorm.cs`) and
/// **`MammothTankBoss`** (`Mook_Tank_Mammoth`) boss fights, updating their
/// top-of-screen HP bars and triggering extraction victory on defeat!
pub fn update_sandworm_and_mammoth_bosses(
    mut commands: Commands,
    time: Res<Time>,
    mut res: BossFightRes,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut player_q: Query<
        (&Transform, Option<&PlayerIntro>, Option<&mut PlayerLife>),
        (
            With<Player>,
            Without<AlienSandwormBoss>,
            Without<SandwormSegment>,
            Without<MammothTankBoss>,
            Without<Bullet>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (
            Without<AlienSandwormBoss>,
            Without<SandwormSegment>,
            Without<MammothTankBoss>,
            Without<BossHpBarFill>,
        ),
    >,
    mut worms: Query<
        (Entity, &mut AlienSandwormBoss, &mut Transform, &mut Sprite),
        (
            Without<SandwormSegment>,
            Without<MammothTankBoss>,
            Without<BossHpBarFill>,
        ),
    >,
    mut worm_segs: Query<
        (&SandwormSegment, &mut Transform),
        (Without<MammothTankBoss>, Without<BossHpBarFill>),
    >,
    mut mammoths: Query<
        (Entity, &mut MammothTankBoss, &mut Transform, &mut Sprite),
        Without<BossHpBarFill>,
    >,
    mut bar_fill: Query<(&BossHpBarFill, &mut Sprite, &mut Transform), Without<MammothTankBoss>>,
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

    // 1) Bullets & blasts vs Sandworm and Mammoth Boss.
    for (be, mut b, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = b.def.damage.max(1);
        let mut hit = false;
        for (_, mut w, wtf, _) in &mut worms {
            if w.phase == SandwormPhase::Dying {
                continue;
            }
            if wtf.translation.truncate().distance(bp) <= 36.0 {
                w.hp = (w.hp - dmg).max(0);
                hit = true;
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::BloodDrop {
                        pos: bp,
                        vel: Vec2::new(0.0, 60.0),
                    },
                );
                break;
            }
        }
        if !hit {
            for (_, mut m, mtf, _) in &mut mammoths {
                if m.dead {
                    continue;
                }
                if rect_hit(mtf.translation.truncate(), Vec2::new(56.0, 28.0), bp) {
                    m.hp = (m.hp - dmg).max(0);
                    m.alerted = true;
                    hit = true;
                    emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: bp });
                    break;
                }
            }
        }
        if hit {
            b.pierce_left -= 1;
            if b.pierce_left <= 0 {
                emit_shot_end(&mut io.vfx, b.def.class, bp);
                commands.entity(be).try_despawn();
            }
        }
    }

    for blast in &blasts {
        for (_, mut w, wtf, _) in &mut worms {
            if w.phase != SandwormPhase::Dying
                && wtf.translation.truncate().distance(blast.pos) <= blast.radius + 36.0
            {
                w.hp = (w.hp - blast.damage.max(14)).max(0);
            }
        }
        for (_, mut m, mtf, _) in &mut mammoths {
            if !m.dead && mtf.translation.truncate().distance(blast.pos) <= blast.radius + 54.0 {
                m.hp = (m.hp - blast.damage.max(16)).max(0);
                m.alerted = true;
            }
        }
    }

    let mut active_boss_ratio: Option<f32> = None;

    // 2) `AlienSandwormBoss` burrowing & parabolic terrain-carving leaps!
    for (we, mut w, mut wtf, mut wsp) in &mut worms {
        if !w.hp_bar_spawned
            && let Some(hf) = hero_feet
            && (hf.x - w.pos.x).abs() <= 260.0
            && let Ok(cam) = cam_q.single()
        {
            w.hp_bar_spawned = true;
            spawn_named_boss_bar(&mut commands, cam, res.hud.as_deref(), "ALIEN SANDWORM");
        }
        if w.hp <= 0 && w.phase != SandwormPhase::Dying {
            w.phase = SandwormPhase::Dying;
            w.timer = 0.0;
        }
        match w.phase {
            SandwormPhase::Burrowing => {
                w.timer -= dt;
                if let Some(hf) = hero_feet {
                    let target_x = hf.x
                        + if (hf.x - w.pos.x).abs() < 40.0 {
                            48.0
                        } else {
                            0.0
                        };
                    w.pos.x += (target_x - w.pos.x).clamp(-90.0 * dt, 90.0 * dt);
                }
                w.pos.y = w.anchor_y - 42.0;
                if w.timer <= 0.0 {
                    w.phase = SandwormPhase::Leaping;
                    let dir = hero_feet
                        .map(|hf| if hf.x >= w.pos.x { 1.0 } else { -1.0 })
                        .unwrap_or(-1.0);
                    w.vel = Vec2::new(dir * 125.0, 295.0);
                    w.timer = 2.4;
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::CeilingDebris {
                            pos: Vec2::new(w.pos.x, w.anchor_y),
                            stone: false,
                        },
                    );
                }
            }
            SandwormPhase::Leaping => {
                w.vel.y -= 390.0 * dt;
                let step = w.vel * dt;
                w.pos += step;
                w.carve_timer -= dt;
                if w.carve_timer <= 0.0 {
                    w.carve_timer = 0.07;
                    let carved =
                        carve_terrain_circle(&mut io.grid, io.level.as_deref(), w.pos, 26.0);
                    if carved.changed
                        && let Some(dirty) = io.dirty.as_deref_mut()
                    {
                        dirty.0 = true;
                    }
                }
                if let Some(hf) = hero_feet
                    && !hero_invuln
                    && (hf + Vec2::new(0.0, 12.0)).distance(w.pos) <= 28.0
                {
                    kill_hero = true;
                }
                if w.vel.y < 0.0 && w.pos.y <= w.anchor_y - 46.0 {
                    w.phase = SandwormPhase::Burrowing;
                    w.timer = 1.15;
                }
            }
            SandwormPhase::Dying => {
                w.timer -= dt;
                if w.timer <= 0.0 {
                    w.timer = 0.10;
                    if w.death_blasts > 0 {
                        w.death_blasts -= 1;
                        let idx = (w.death_blasts as usize).min(w.trail.len().saturating_sub(1));
                        let bpos = w.trail.get(idx * 4).copied().unwrap_or(w.pos);
                        emit_sfx(&mut io.sfx, Sfx::Explosion);
                        emit_vfx(
                            &mut io.vfx,
                            VfxEvent::Explosion {
                                pos: bpos,
                                radius: 46.0,
                            },
                        );
                    } else {
                        for seg in w.segments.drain(..) {
                            commands.entity(seg).try_despawn();
                        }
                        commands.entity(we).try_despawn();
                        for r in &bar_root {
                            commands.entity(r).try_despawn();
                        }
                        if let Some(ext) = res.extraction.as_deref_mut()
                            && ext.phase == ExtractionPhase::Inactive
                        {
                            let ws = io.grid.world_size();
                            ext.call(Vec2::new(w.pos.x, w.anchor_y), ws);
                        }
                        continue;
                    }
                }
            }
        }
        // Record trail & follow trailing armored segments at 20 px spacing!
        let cur_pos = w.pos;
        if w.trail
            .front()
            .is_none_or(|&front| front.distance(cur_pos) >= 4.0)
        {
            w.trail.push_front(cur_pos);
            while w.trail.len() > 96 {
                w.trail.pop_back();
            }
        }
        for &seg_e in &w.segments {
            if let Ok((seg, mut stf)) = worm_segs.get_mut(seg_e) {
                let sample_idx = ((seg.index + 1) * 5).min(w.trail.len().saturating_sub(1));
                if let Some(&sp) = w.trail.get(sample_idx) {
                    stf.translation.x = sp.x;
                    stf.translation.y = sp.y;
                    let ahead = w
                        .trail
                        .get(sample_idx.saturating_sub(2))
                        .copied()
                        .unwrap_or(w.pos);
                    let dir = ahead - sp;
                    if dir.length_squared() > 1.0 {
                        stf.rotation = Quat::from_rotation_z(dir.y.atan2(dir.x));
                    }
                }
            }
        }
        wtf.translation.x = w.pos.x;
        wtf.translation.y = w.pos.y;
        let angle = w.vel.y.atan2(w.vel.x);
        wtf.rotation = Quat::from_rotation_z(angle);
        w.anim_timer += dt;
        let jaw_open = ((w.anim_timer / 0.14) as usize).is_multiple_of(2);
        wsp.rect = Some(if jaw_open {
            Rect::new(0.0, 0.0, 144.0, 128.0)
        } else {
            Rect::new(152.0, 0.0, 296.0, 128.0)
        });
        if w.hp_bar_spawned {
            active_boss_ratio = Some((w.hp as f32 / w.max_hp.max(1) as f32).clamp(0.0, 1.0));
        }
    }

    // 3) `MammothTankBoss` armored boss tank!
    for (me, mut m, mut mtf, mut msp) in &mut mammoths {
        let mut feet = mtf.translation.truncate() - Vec2::new(0.0, 31.0);
        if !m.hp_bar_spawned
            && let Some(hf) = hero_feet
            && (hf.x - feet.x).abs() <= 260.0
            && let Ok(cam) = cam_q.single()
        {
            m.alerted = true;
            m.hp_bar_spawned = true;
            spawn_named_boss_bar(&mut commands, cam, res.hud.as_deref(), "MAMMOTH TANK");
        }
        if m.hp <= 0 && !m.dead {
            m.dead = true;
            m.death_timer = 0.0;
        }
        if m.dead {
            m.death_timer -= dt;
            if m.death_timer <= 0.0 {
                m.death_timer = 0.11;
                if m.death_blasts > 0 {
                    m.death_blasts -= 1;
                    let off = Vec2::new(
                        ((m.death_blasts as f32 * 37.0).sin()) * 42.0,
                        16.0 + ((m.death_blasts as f32 * 19.0).cos()) * 20.0,
                    );
                    let pos = feet + off;
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 48.0 });
                } else {
                    commands.entity(me).try_despawn();
                    for r in &bar_root {
                        commands.entity(r).try_despawn();
                    }
                    if let Some(ext) = res.extraction.as_deref_mut()
                        && ext.phase == ExtractionPhase::Inactive
                    {
                        let ws = io.grid.world_size();
                        ext.call(feet, ws);
                    }
                    continue;
                }
            }
        } else if m.alerted
            && let Some(hf) = hero_feet
        {
            let dx = hf.x - feet.x;
            if dx.abs() > 16.0 {
                m.facing = dx.signum();
            }
            m.vel.x = if dx.abs() > 115.0 {
                m.facing * 32.0
            } else {
                0.0
            };
            m.vel.y = (m.vel.y - GRAVITY * dt).max(-380.0);
            let (moved, _, hit_y) =
                move_and_collide(&io.grid, feet, Vec2::new(50.0, 26.0), m.vel * dt);
            if hit_y {
                m.vel.y = 0.0;
            }
            feet = moved;
            mtf.translation.x = feet.x;
            mtf.translation.y = feet.y + 31.0;
            msp.flip_x = m.facing > 0.0;

            m.fire_timer -= dt;
            if m.salvo_left > 0 {
                m.salvo_tick -= dt;
                if m.salvo_tick <= 0.0 {
                    m.salvo_left -= 1;
                    m.salvo_tick = if m.use_rockets { 0.24 } else { 0.09 };
                    let muzzle = feet + Vec2::new(m.facing * 52.0, 34.0);
                    if m.use_rockets {
                        let rimg = res
                            .doodad_sprites
                            .as_deref()
                            .map(|s| s.enemy_rocket.clone())
                            .unwrap_or_default();
                        commands.spawn((
                            EnemyRocket::new(
                                Vec2::new(m.facing * 155.0, (m.salvo_left as f32 - 1.0) * 14.0),
                                2.5,
                            ),
                            Sprite {
                                image: rimg,
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 16.0)),
                                custom_size: Some(Vec2::new(24.0, 12.0)),
                                flip_x: m.facing < 0.0,
                                ..default()
                            },
                            Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET + 0.1),
                        ));
                        emit_sfx(&mut io.sfx, Sfx::Rocket);
                    } else {
                        let bimg = res
                            .doodad_sprites
                            .as_deref()
                            .map(|s| s.bullet.clone())
                            .unwrap_or_default();
                        commands.spawn((
                            EnemyBullet {
                                vel: Vec2::new(
                                    m.facing * 320.0,
                                    (m.salvo_left as f32 - 2.5) * 16.0,
                                ),
                                life: 1.4,
                            },
                            Sprite {
                                image: bimg,
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(13.0)),
                                color: Color::srgb(1.0, 0.65, 0.20),
                                ..default()
                            },
                            Transform::from_xyz(muzzle.x, muzzle.y - 6.0, Z_ENEMY_BULLET),
                        ));
                        emit_sfx(&mut io.sfx, Sfx::Rifle);
                    }
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: m.facing,
                        },
                    );
                }
            } else if m.fire_timer <= 0.0 {
                m.use_rockets = !m.use_rockets;
                m.salvo_left = if m.use_rockets { 3 } else { 6 };
                m.salvo_tick = 0.0;
                m.fire_timer = 1.65;
            }
        }
        if m.hp_bar_spawned {
            active_boss_ratio = Some((m.hp as f32 / m.max_hp.max(1) as f32).clamp(0.0, 1.0));
        }
    }

    if let Some(ratio) = active_boss_ratio {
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

    fn test_player(feet: Vec2) -> (Transform, Visibility, PlayerIntro, PlayerLife, Player) {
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

    #[test]
    fn elevator_rides_up_and_carries_hero_smoothly() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(PlayerInput {
            move_y: 1.0,
            ..Default::default()
        });
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_elevators_alarms_and_turrets,
            )
                .chain(),
        );
        let elev = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(120.0, 68.0, Z_GADGET),
                ElevatorEntity {
                    x: 120.0,
                    y: 40.0,
                    half_w: 28.0,
                    floor_y: 40.0,
                    ceiling_y: 220.0,
                    target_y: 40.0,
                    moving: false,
                    sprite_offset_y: 28.0,
                },
            ))
            .id();
        let player = app
            .world_mut()
            .spawn(test_player(Vec2::new(120.0, 40.0)))
            .id();
        for _ in 0..60 {
            app.update();
        }
        let ey = app.world().entity(elev).get::<ElevatorEntity>().unwrap().y;
        let py = app
            .world()
            .entity(player)
            .get::<Transform>()
            .unwrap()
            .translation
            .y
            - SPRITE_OFFSET_Y;
        assert!(ey > 120.0, "elevator should climb upward, got {ey}");
        assert!(
            (py - ey).abs() < 1.5,
            "hero should ride smoothly with elevator"
        );
    }

    #[test]
    fn pilotable_mech_hijack_jetpack_minigun_and_self_destruct() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(PilotedMech::default());
        app.insert_resource(PlayerInput::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_pilotable_mechs,
            )
                .chain(),
        );
        let mech = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(140.0, 40.0 + 24.0, Z_MECH),
                MookMech {
                    state: MechState::Empty,
                    hp: 35,
                    vel: Vec2::ZERO,
                    grounded: true,
                    facing: 1.0,
                    fuel: 1.0,
                    fire_timer: 0.0,
                    anim_timer: 0.0,
                    anim_frame: 0,
                    self_destruct_timer: 0.0,
                    flash_timer: 0.0,
                },
            ))
            .id();
        let player = app
            .world_mut()
            .spawn(test_player(Vec2::new(136.0, 40.0)))
            .id();

        // 1) Press Melee -> hijack Empty Mech!
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .melee_just_pressed = true;
        app.update();
        assert_eq!(app.world().resource::<PilotedMech>().entity, Some(mech));
        assert_eq!(
            app.world().entity(mech).get::<MookMech>().unwrap().state,
            MechState::PlayerPiloted
        );

        // 2) Hold Jump + Fire -> Jetpack lifts Mech & fires minigun bullets!
        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.melee_just_pressed = false;
            inp.jump_held = true;
            inp.fire_held = true;
        }
        for _ in 0..20 {
            app.update();
        }
        let my = app
            .world()
            .entity(mech)
            .get::<Transform>()
            .unwrap()
            .translation
            .y;
        assert!(my > 70.0, "mech jetpack should lift off ground, y={my}");
        assert!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count() >= 2,
            "piloted mech should fire minigun rounds"
        );

        // 3) Press Special -> eject hero & arm kamikaze self-destruct!
        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.jump_held = false;
            inp.fire_held = false;
            inp.special_just_pressed = true;
        }
        app.update();
        assert_eq!(app.world().resource::<PilotedMech>().entity, None);
        assert_eq!(
            *app.world().entity(player).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert_eq!(
            app.world().entity(mech).get::<MookMech>().unwrap().state,
            MechState::SelfDestruct
        );
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .special_just_pressed = false;
        for _ in 0..85 {
            app.update();
        }
        assert!(
            app.world().get_entity(mech).is_err(),
            "self-destructing mech should detonate and despawn"
        );
    }

    #[test]
    fn sandworm_boss_leaps_carves_terrain_and_triggers_extraction_on_death() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(TerrainDirty(false));
        app.insert_resource(ExtractionState::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_sandworm_and_mammoth_bosses,
            )
                .chain(),
        );
        let worm = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(160.0, 0.0, Z_BOSS_BIG),
                AlienSandwormBoss {
                    hp: 20,
                    max_hp: 180,
                    phase: SandwormPhase::Burrowing,
                    pos: Vec2::new(160.0, 0.0),
                    vel: Vec2::new(0.0, 200.0),
                    anchor_y: 40.0,
                    timer: 0.05,
                    anim_timer: 0.0,
                    carve_timer: 0.0,
                    trail: VecDeque::new(),
                    segments: vec![],
                    hp_bar_spawned: false,
                    death_blasts: 2,
                },
            ))
            .id();
        app.world_mut().spawn(test_player(Vec2::new(80.0, 40.0)));
        for _ in 0..25 {
            app.update();
        }
        assert_eq!(
            app.world()
                .entity(worm)
                .get::<AlienSandwormBoss>()
                .unwrap()
                .phase,
            SandwormPhase::Leaping
        );
        // Kill the Sandworm via explosion -> triggers extraction chopper!
        let wpos = app
            .world()
            .entity(worm)
            .get::<AlienSandwormBoss>()
            .unwrap()
            .pos;
        app.world_mut()
            .resource_mut::<Messages<Explosion>>()
            .write(Explosion {
                pos: wpos,
                radius: 40.0,
                damage: 50,
            });
        for _ in 0..40 {
            app.update();
        }
        assert!(app.world().get_entity(worm).is_err());
        assert_eq!(
            app.world().resource::<ExtractionState>().phase,
            ExtractionPhase::Approaching
        );
    }
}
