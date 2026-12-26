//! Interactive world hazards, doors, reinforcement bunkers, armored enemy
//! vehicles, and the Terrorcopter (`Mookopter`) miniboss.
//!
//! Ported from `DoorDoodad.cs`, `MookDoor.cs`, `Spikes.cs`, `MineFieldSign.cs`,
//! `Mine.cs`, `MookTruck.cs`, `Mookopter.cs`, `MookopterPolyAI.cs`, and
//! `MinibossEndCheck.cs`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::HudSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, EnemyBullet, EnemyClock, Mook, MookKind, Z_DOODAD, Z_ENEMY, Z_ENEMY_BULLET,
    spawn_mook_entity, spawn_mook_with_vel,
};
use crate::extraction::{ExtractionPhase, ExtractionSprites, ExtractionState};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    ActiveBroDef, Bullet, EnemyExplosion, Explosion, MissileHit, Player, PlayerIntro, PlayerLife,
    SPRITE_OFFSET_Y, StrikeBox, StrikeHits, emit_missile_hit, emit_shot_end, starting_ammo,
};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};

const Z_HAZARD: f32 = Z_DOODAD + 0.3;
const Z_DOOR: f32 = Z_DOODAD + 0.5;
const Z_VEHICLE: f32 = Z_ENEMY - 1.5;
const Z_BOSS: f32 = Z_ENEMY + 4.0;
const GRAVITY: f32 = 1100.0;

#[derive(Component, Debug, Clone)]
pub struct InteractiveDoor {
    pub opened: bool,
    pub broken: bool,
    pub hp: i32,
}

#[derive(Component, Debug, Clone)]
pub struct AmmoCrateSensor {
    pub doodad_idx: usize,
    pub collected: bool,
    pub hp: i32,
}

#[derive(Component, Debug, Clone)]
pub struct MookDoorEntity {
    pub hp: i32,
    pub destroyed: bool,
    pub spawned: u32,
    pub max_mooks: u32,
    pub timer: f32,
}

#[derive(Component, Debug, Clone)]
pub struct SpikeTrap {
    pub hp: i32,
    pub bloody: bool,
}

#[derive(Component, Debug, Clone)]
pub struct LandMine {
    pub detonating: bool,
    pub exploded: bool,
    pub fuse: f32,
}

#[derive(Component, Debug, Clone)]
pub struct MookTruck {
    pub hp: i32,
    pub dead: bool,
    pub vel: Vec2,
    pub grounded: bool,
    pub facing: f32,
    pub mooks_spawned: u32,
    pub max_mooks: u32,
    pub spawn_timer: f32,
    pub anim_timer: f32,
    pub anim_frame: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KopterPhase {
    #[default]
    Hovering,
    MovingLeft,
    StrafingLeft,
    MovingRight,
    StrafingRight,
}

#[derive(Component, Debug, Clone)]
pub struct Terrorcopter {
    pub hp: i32,
    pub max_hp: i32,
    pub dead: bool,
    pub crashed: bool,
    pub alerted: bool,
    pub vel: Vec2,
    pub target: Vec2,
    pub home: Vec2,
    pub facing: f32,
    pub phase: KopterPhase,
    pub phase_timer: f32,
    pub fire_timer: f32,
    pub burst_left: u8,
    pub bomb_timer: f32,
    pub rotor_time: f32,
    pub smoke_timer: f32,
    pub death_blasts_left: u8,
    pub death_blast_timer: f32,
    pub hp_bar_spawned: bool,
}

#[derive(Component)]
pub struct TerrorcopterMainRotor;

#[derive(Component)]
pub struct TerrorcopterTailRotor;

#[derive(Component)]
pub struct BossHpBarRoot;

#[derive(Component)]
pub struct BossHpBarFill {
    pub full_w: f32,
}

#[derive(Component, Debug, Clone)]
pub struct EnemyBomb {
    pub vel: Vec2,
    pub life: f32,
}

/// `projectileSize` and `health` of `Rocket Mook Bazooka` and `Rocket Tank Battery`.
pub(crate) const MISSILE_SIZE: f32 = 8.0;
const MISSILE_HEALTH: i32 = 4;

#[derive(Component, Debug, Clone)]
pub struct EnemyRocket {
    pub vel: Vec2,
    pub life: f32,
    pub smoke_tick: f32,
    /// Without health the missile belongs to the hero, who shot it down: it
    /// explodes after `fuse` or at a wall and does not hurt him.
    pub health: i32,
    pub fuse: f32,
    /// Time left of the red flash of a hit.
    pub hurt: f32,
}

impl EnemyRocket {
    pub fn new(vel: Vec2, life: f32) -> Self {
        Self {
            vel,
            life,
            smoke_tick: 0.0,
            health: MISSILE_HEALTH,
            fuse: 0.0,
            hurt: 0.0,
        }
    }
}

/// `Map.HitProjectiles`: the bullets of the hero and his [`MissileHit`]s damage
/// the missiles of the enemies. No other shot of theirs can be damaged.
pub fn hit_missiles(
    clock: BossClock,
    mut hits: MessageReader<MissileHit>,
    mut bullets: Query<(&mut Bullet, &Transform), Without<StrikeBox>>,
    mut rockets: Query<(&mut EnemyRocket, &Transform)>,
    mut strikes: Option<ResMut<StrikeHits>>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let mut damage_missiles = |hit: MissileHit| {
        let mut any = false;
        for (mut rk, tf) in &mut rockets {
            let gap = (tf.translation.truncate() - hit.pos).abs() - hit.reach;
            if rk.health <= 0 || gap.max_element() >= MISSILE_SIZE {
                continue;
            }
            any = true;
            rk.hurt = 0.0334;
            rk.health -= hit.damage;
            rk.fuse = if hit.damage > 100 { 0.0 } else { hit.delay };
        }
        any
    };
    for (mut bullet, tf) in &mut bullets {
        let Some(spent) = spent_on_missile(bullet.def.class) else {
            continue;
        };
        let hit = MissileHit {
            pos: tf.translation.truncate(),
            reach: Vec2::splat(bullet.def.size),
            damage: bullet.def.damage.max(1),
            delay: 0.1,
        };
        if bullet.life > 0.0 && damage_missiles(hit) && spent {
            // `update_bullets` ends it with its own effects.
            bullet.life = 0.0;
        }
    }
    for &hit in hits.read() {
        damage_missiles(hit);
    }
    if let Some(sh) = strikes.as_deref_mut() {
        sh.missiles.clear();
        let alive = rockets.iter().filter(|(rk, _)| rk.health > 0);
        sh.missiles
            .extend(alive.map(|(_, tf)| tf.translation.truncate()));
    }
}

/// `Projectile.HitProjectiles`: whether a shot ends at the missile that it hits.
/// `None` for the strikes that are bullets only here.
fn spent_on_missile(class: &str) -> Option<bool> {
    match class {
        "Boomerang"
        | "BulletGuidedRobrocop"
        | "BulletShockWave"
        | "BulletSnakeBroskin"
        | "Chakram"
        | "DemolitionBroBomb"
        | "GrenadeStickyPrimary"
        | "PredabroSpear"
        | "SachelPack"
        | "SachelPackTurkey" => Some(false),
        "BrocheteMachete"
        | "BroxmasSpecialKnife"
        | "BulletBroHard"
        | "BulletDesperabro"
        | "BulletPredabroShoulderCannon"
        | "BulletRambro"
        | "BulletSeeking"
        | "BulletTimeBro"
        | "DrunkRocket"
        | "FlameBullet"
        | "FlameShotgunProjectile"
        | "HeavyShell"
        | "NoisyCricket"
        | "PlasmaBullet"
        | "Projectile"
        | "RemoteRocket"
        | "Rocket"
        | "RocketBombardment"
        | "RocketMassive"
        | "RocketTankbro"
        | "ThrowingKnife" => Some(true),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TankKind {
    Rocket,
    MookLauncher,
}

#[derive(Component, Debug, Clone)]
pub struct MookTank {
    pub kind: TankKind,
    pub hp: i32,
    pub dead: bool,
    pub vel: Vec2,
    pub facing: f32,
    pub fire_timer: f32,
    pub wave_left: u8,
    pub wave_tick: f32,
    pub anim_timer: f32,
    pub anim_frame: usize,
}

#[derive(Component, Debug, Clone)]
pub struct ZipLineCable {
    pub start: Vec2,
    pub end: Vec2,
}

#[derive(Resource, Default, Debug, Clone)]
pub struct ZiplineRide {
    pub cable: Option<Entity>,
    pub t: f32,
    pub dir: f32,
    pub cooldown: f32,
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

/// Spawns interactive doors (`26`), ammo crate sensors (`46`), reinforcement
/// `MookDoor`s (`10`), `Spikes`/`MineFieldSign` traps (`21`), `MookTruck`s
/// (`7`), and the `Mookopter` Terrorcopter miniboss (`9`).
pub fn spawn_world_hazards_and_bosses(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain_art: Option<&crate::assets::L1TerrainSprites>,
    heli_sprites: Option<&ExtractionSprites>,
    hud_sprites: Option<&HudSprites>,
    grid: &TerrainGrid,
    level: &LevelData,
) {
    let mut seq = 0u32;
    let next_z = |base: f32, s: &mut u32| -> f32 {
        let z = base + (*s as f32) * 0.005;
        *s += 1;
        z
    };
    let door_size = terrain_art
        .and_then(|a| a.sets.doors.first())
        .map(|p| p.size)
        .unwrap_or(Vec2::new(16.0, 32.0));
    let mut zipline_anchors: Vec<Vec2> = Vec::new();

    for (doodad_idx, d) in level.doodads.iter().enumerate() {
        let pos = Vec2::new(d.x as f32 * TILE, d.y as f32 * TILE);
        match d.dtype {
            // `DoorDoodad` (`dtype == 26`): 16x32 kickable/destructible wooden door.
            26 => {
                let gy = ground_top_at(grid, pos);
                let z = next_z(Z_DOOR, &mut seq);
                commands.spawn((
                    Sprite {
                        image: sprites.door.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 32.0)),
                        custom_size: Some(door_size),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, gy + 16.0, z),
                    InteractiveDoor {
                        opened: false,
                        broken: false,
                        hp: 3,
                    },
                ));
            }
            // `Crate` (`dtype == 46`): refills +1 special ammo when broken/collapsed.
            46 => {
                commands.spawn((
                    Transform::from_xyz(pos.x, pos.y + 4.0, next_z(Z_HAZARD, &mut seq)),
                    AmmoCrateSensor {
                        doodad_idx,
                        collected: false,
                        hp: 2,
                    },
                ));
            }
            // `MookDoor` (`dtype == 10`): enemy reinforcement bunker door (`64x64`).
            10 => {
                let gy = ground_top_at(grid, pos);
                let z = next_z(Z_DOOR - 0.8, &mut seq);
                commands.spawn((
                    Sprite {
                        image: sprites.mook_door.clone(),
                        custom_size: Some(Vec2::splat(48.0)),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, gy + 24.0, z),
                    MookDoorEntity {
                        hp: 6,
                        destroyed: false,
                        spawned: 0,
                        max_mooks: 3,
                        timer: 1.0,
                    },
                ));
            }
            // `Trap` (`dtype == 21`): `var == 0` -> `Spikes`, `var == 1` -> `MineFieldSign` + `LandMine`.
            21 => {
                let gy = ground_top_at(grid, pos);
                if d.variation == 0 {
                    let z = next_z(Z_HAZARD, &mut seq);
                    commands.spawn((
                        Sprite {
                            image: sprites.spikes.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(16.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, gy + 8.0, z),
                        SpikeTrap {
                            hp: 3,
                            bloody: false,
                        },
                    ));
                } else {
                    // `MineFieldSign` + buried `LandMine` on the ground surface.
                    let z_sign = next_z(Z_HAZARD - 0.1, &mut seq);
                    commands.spawn((
                        Sprite {
                            image: sprites.mine_sign.clone(),
                            custom_size: Some(Vec2::splat(16.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, gy + 8.0, z_sign),
                    ));
                    let z_mine = next_z(Z_HAZARD + 0.1, &mut seq);
                    commands.spawn((
                        Sprite {
                            image: sprites.land_mine.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(16.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, gy + 3.0, z_mine),
                        LandMine {
                            detonating: false,
                            exploded: false,
                            fuse: 0.30,
                        },
                    ));
                }
            }
            // `Vehicle` (`dtype == 7`): `0` = Rocket Tank, `1` = Mook Launcher Tank, `2+` = MookTruck.
            7 => {
                let gy = ground_top_at(grid, pos);
                let z = next_z(Z_VEHICLE, &mut seq);
                if d.variation == 0 || d.variation == 1 {
                    let kind = if d.variation == 1 {
                        TankKind::MookLauncher
                    } else {
                        TankKind::Rocket
                    };
                    let hp = if kind == TankKind::MookLauncher {
                        80
                    } else {
                        48
                    };
                    let mut ent = commands.spawn((
                        Sprite {
                            image: sprites.mook_tank_chassis.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                            custom_size: Some(Vec2::splat(64.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, gy + 24.0, z),
                        MookTank {
                            kind,
                            hp,
                            dead: false,
                            vel: Vec2::ZERO,
                            facing: -1.0,
                            fire_timer: 1.2,
                            wave_left: 0,
                            wave_tick: 0.0,
                            anim_timer: 0.0,
                            anim_frame: 0,
                        },
                    ));
                    if kind == TankKind::MookLauncher {
                        ent.with_children(|p| {
                            p.spawn((
                                Sprite {
                                    image: sprites.mook_tank_mortar.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, 64.0, 64.0)),
                                    custom_size: Some(Vec2::splat(64.0)),
                                    ..default()
                                },
                                Transform::from_xyz(0.0, 12.0, 0.15),
                            ));
                        });
                    }
                } else {
                    commands.spawn((
                        Sprite {
                            image: sprites.mook_truck.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 74.0, 64.0)),
                            custom_size: Some(Vec2::new(74.0, 64.0)),
                            ..default()
                        },
                        Transform::from_xyz(pos.x, gy + 32.0, z),
                        MookTruck {
                            hp: 20,
                            dead: false,
                            vel: Vec2::ZERO,
                            grounded: true,
                            facing: -1.0,
                            mooks_spawned: 0,
                            max_mooks: 7,
                            spawn_timer: 0.6,
                            anim_timer: 0.0,
                            anim_frame: 0,
                        },
                    ));
                }
            }
            // `Zipline` (`dtype == 43`): collect anchor poles and pair into steel cables below.
            43 => {
                let gy = ground_top_at(grid, pos);
                zipline_anchors.push(Vec2::new(pos.x, gy));
            }
            // `Miniboss` (`dtype == 9`): `var == 0` -> `MammothTankBoss`,
            // `var == 1 | 2` -> `Mookopter` Terrorcopter, `var == 3` -> `MammothKopterBoss`,
            // `var == 4` -> `GoliathMechBoss`.
            9 if d.variation == 1 || d.variation == 2 => {
                let z = next_z(Z_BOSS, &mut seq);
                let rotor_img = heli_sprites.map(|h| h.rotor.clone()).unwrap_or_default();
                let tail_img = heli_sprites
                    .map(|h| h.tail_blade.clone())
                    .unwrap_or_default();
                let start = Vec2::new(pos.x, pos.y.max(ground_top_at(grid, pos) + 72.0));
                commands
                    .spawn((
                        Sprite {
                            image: sprites.mook_kopter.clone(),
                            rect: Some(Rect::new(0.0, 0.0, 80.0, 64.0)),
                            custom_size: Some(Vec2::new(80.0, 64.0)),
                            ..default()
                        },
                        Transform::from_xyz(start.x, start.y, z),
                    ))
                    .with_children(|p| {
                        p.spawn((
                            Sprite {
                                image: rotor_img,
                                rect: Some(Rect::new(0.0, 0.0, 96.0, 16.0)),
                                custom_size: Some(Vec2::new(96.0, 16.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 21.0, 0.2),
                            TerrorcopterMainRotor,
                        ));
                        p.spawn((
                            Sprite {
                                image: tail_img,
                                custom_size: Some(Vec2::splat(26.0)),
                                ..default()
                            },
                            Transform::from_xyz(34.0, 11.0, 0.25),
                            TerrorcopterTailRotor,
                        ));
                    })
                    .insert(Terrorcopter {
                        hp: 100,
                        max_hp: 100,
                        dead: false,
                        crashed: false,
                        alerted: false,
                        vel: Vec2::ZERO,
                        target: start,
                        home: start,
                        facing: -1.0,
                        phase: KopterPhase::Hovering,
                        phase_timer: 0.6,
                        fire_timer: 0.5,
                        burst_left: 0,
                        bomb_timer: 0.45,
                        rotor_time: 0.0,
                        smoke_timer: 0.0,
                        death_blasts_left: 15,
                        death_blast_timer: 0.0,
                        hp_bar_spawned: false,
                    });
            }
            _ => {}
        }
    }

    // Pair consecutive `Zipline` anchor poles (`ZiplinePoint.SetupZipline`) into
    // rideable steel cables with end posts.
    zipline_anchors.sort_by(|a, b| a.x.total_cmp(&b.x));
    let cable_img = hud_sprites.map(|h| h.white.clone()).unwrap_or_default();
    for &[a, b] in zipline_anchors.as_chunks::<2>().0 {
        let (start, end) = if a.y >= b.y { (a, b) } else { (b, a) };
        let z_a = next_z(Z_HAZARD, &mut seq);
        commands.spawn((
            Sprite {
                image: sprites.zipline_point.clone(),
                custom_size: Some(Vec2::new(16.0, 32.0)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y + 16.0, z_a),
        ));
        let z_b = next_z(Z_HAZARD, &mut seq);
        commands.spawn((
            Sprite {
                image: sprites.zipline_point.clone(),
                custom_size: Some(Vec2::new(16.0, 32.0)),
                flip_x: true,
                ..default()
            },
            Transform::from_xyz(end.x, end.y + 16.0, z_b),
        ));
        let p0 = start + Vec2::new(0.0, 24.0);
        let p1 = end + Vec2::new(0.0, 24.0);
        let diff = p1 - p0;
        let len = diff.length().max(1.0);
        let mid = (p0 + p1) * 0.5;
        let angle = diff.y.atan2(diff.x);
        let z_cable = next_z(Z_HAZARD + 0.15, &mut seq);
        commands.spawn((
            Sprite {
                image: cable_img.clone(),
                color: Color::srgb(0.24, 0.27, 0.32),
                custom_size: Some(Vec2::new(len, 2.2)),
                ..default()
            },
            Transform::from_xyz(mid.x, mid.y, z_cable).with_rotation(Quat::from_rotation_z(angle)),
            ZipLineCable { start: p0, end: p1 },
        ));
    }
}

#[derive(SystemParam)]
pub struct HazardIo<'w> {
    pub grid: Res<'w, TerrainGrid>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub active_bro: Option<Res<'w, ActiveBroDef>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub booms: ResMut<'w, Messages<Explosion>>,
    pub enemy_booms: MessageWriter<'w, EnemyExplosion>,
}

/// Updates interactive doors (`DoorDoodad`), ammo crates, `MookDoor`s,
/// `SpikeTrap`s, and `LandMine`s against player movement, bullets, and blasts.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_hazards_and_doors(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    mut io: HazardIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    mut player_q: Query<
        (
            &mut Player,
            &Transform,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
        ),
        (
            Without<InteractiveDoor>,
            Without<LandMine>,
            Without<SpikeTrap>,
            Without<MookDoorEntity>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform, Option<&StrikeBox>),
        Without<InteractiveDoor>,
    >,
    mut doors: Query<(Entity, &mut InteractiveDoor, &mut Transform, &mut Sprite)>,
    mut crates: Query<(Entity, &mut AmmoCrateSensor, &Transform), Without<InteractiveDoor>>,
    mut mook_doors: Query<
        (Entity, &mut MookDoorEntity, &Transform, &mut Sprite),
        Without<InteractiveDoor>,
    >,
    mut spikes: Query<
        (Entity, &mut SpikeTrap, &Transform, &mut Sprite),
        (Without<InteractiveDoor>, Without<MookDoorEntity>),
    >,
    mut mines: Query<
        (Entity, &mut LandMine, &Transform, &mut Sprite),
        (
            Without<InteractiveDoor>,
            Without<MookDoorEntity>,
            Without<SpikeTrap>,
        ),
    >,
    mut mooks: Query<(&mut Mook, &Transform), (Without<InteractiveDoor>, Without<Player>)>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();
    let piloted_tank = clock
        .buffs
        .as_deref()
        .and_then(|b| b.tank_bro.piloting)
        .is_some();
    let hero_invuln = clock.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
    let hero_feet = player_q
        .single()
        .ok()
        .filter(|(_, _, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.as_deref().is_some_and(|l| l.dead)
        })
        .map(|(_, tf, _, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));
    let mut ammo_granted = 0u8;
    let mut kill_hero = false;

    // 1) Bullets & melee vs doors, ammo crates, MookDoors, spikes, mines.
    for (be, mut bullet, btf, strike) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = bullet.def.damage.max(1);
        let is_melee = strike.is_some();
        let hit_dir = if bullet.vel.x.abs() > 1.0 {
            bullet.vel.x.signum()
        } else if let Some(sb) = strike {
            if sb.force.x.abs() > 1.0 {
                sb.force.x.signum()
            } else {
                1.0
            }
        } else {
            1.0
        };
        let mut consumed = false;

        for (de, mut door, mut dtf, mut sp) in &mut doors {
            if door.broken || door.opened {
                continue;
            }
            if rect_hit(dtf.translation.truncate(), Vec2::new(10.0, 17.0), bp) {
                if is_melee {
                    // `DoorDoodad.Open(dir)`: kick open and knock back Mooks behind it!
                    door.opened = true;
                    sp.rect = Some(Rect::new(16.0, 0.0, 32.0, 32.0));
                    sp.flip_x = hit_dir > 0.0;
                    dtf.translation.x += hit_dir * 6.0;
                    emit_sfx(&mut io.sfx, Sfx::TileBreakWood);
                    for (mut m, mtf) in &mut mooks {
                        if m.alive
                            && mtf
                                .translation
                                .truncate()
                                .distance(dtf.translation.truncate())
                                <= 24.0
                        {
                            m.vel = Vec2::new(hit_dir * 110.0, 60.0);
                            m.stun = m.stun.max(0.5);
                        }
                    }
                } else {
                    door.hp -= dmg;
                    if door.hp <= 0 {
                        door.broken = true;
                        let pos = dtf.translation.truncate();
                        commands.entity(de).try_despawn();
                        emit_sfx(&mut io.sfx, Sfx::TileBreakWood);
                        emit_vfx(&mut io.vfx, VfxEvent::WoodDebris { pos });
                    }
                    bullet.pierce_left -= 1;
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
            continue;
        }

        for (ce, mut cr, ctf) in &mut crates {
            if cr.collected {
                continue;
            }
            if rect_hit(ctf.translation.truncate(), Vec2::new(12.0, 12.0), bp) {
                cr.hp -= dmg;
                if cr.hp <= 0 {
                    cr.collected = true;
                    ammo_granted += 1;
                    commands.entity(ce).try_despawn();
                    emit_sfx(&mut io.sfx, Sfx::Reload);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::WoodDebris {
                            pos: ctf.translation.truncate(),
                        },
                    );
                }
                if !is_melee {
                    consumed = true;
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
            continue;
        }

        for (_, mut md, mdtf, mut sp) in &mut mook_doors {
            if md.destroyed {
                continue;
            }
            if rect_hit(mdtf.translation.truncate(), Vec2::new(22.0, 22.0), bp) {
                md.hp -= dmg;
                if md.hp <= 0 {
                    md.destroyed = true;
                    if let Some(ds) = io.sprites.as_deref() {
                        sp.image = ds.mook_door_destroyed.clone();
                    }
                    emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::BlockDestroyed {
                            pos: mdtf.translation.truncate(),
                            kind: crate::vfx::BlockDebrisKind::Stone,
                            blast_origin: mdtf.translation.truncate(),
                        },
                    );
                }
                if !is_melee {
                    consumed = true;
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
            continue;
        }

        for (se, mut spike, stf, _) in &mut spikes {
            if rect_hit(stf.translation.truncate(), Vec2::new(10.0, 9.0), bp) {
                spike.hp -= dmg;
                if spike.hp <= 0 {
                    commands.entity(se).try_despawn();
                    emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
                }
                if !is_melee {
                    consumed = true;
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
            continue;
        }

        for (_, mut mine, mtf, mut sp) in &mut mines {
            if mine.exploded || mine.detonating {
                continue;
            }
            if rect_hit(mtf.translation.truncate(), Vec2::new(10.0, 8.0), bp) {
                mine.detonating = true;
                mine.fuse = 0.05;
                sp.rect = Some(Rect::new(16.0, 0.0, 32.0, 16.0));
                emit_sfx(&mut io.sfx, Sfx::TargetBeep);
                if !is_melee {
                    consumed = true;
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
        }
    }

    // 2) Explosions shatter doors, crates, MookDoors, spikes, and chain-detonate mines.
    for boom in &blasts {
        for (de, mut door, dtf, _) in &mut doors {
            if !door.broken && dtf.translation.truncate().distance(boom.pos) <= boom.radius + 14.0 {
                door.broken = true;
                commands.entity(de).try_despawn();
                emit_sfx(&mut io.sfx, Sfx::TileBreakWood);
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::WoodDebris {
                        pos: dtf.translation.truncate(),
                    },
                );
            }
        }
        for (_, mut md, mdtf, mut sp) in &mut mook_doors {
            if !md.destroyed && mdtf.translation.truncate().distance(boom.pos) <= boom.radius + 20.0
            {
                md.destroyed = true;
                if let Some(ds) = io.sprites.as_deref() {
                    sp.image = ds.mook_door_destroyed.clone();
                }
                emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
            }
        }
        for (se, _, stf, _) in &mut spikes {
            if stf.translation.truncate().distance(boom.pos) <= boom.radius + 10.0 {
                commands.entity(se).try_despawn();
            }
        }
        for (_, mut mine, mtf, mut sp) in &mut mines {
            if !mine.exploded
                && !mine.detonating
                && mtf.translation.truncate().distance(boom.pos) <= boom.radius + 10.0
            {
                mine.detonating = true;
                mine.fuse = 0.08;
                sp.rect = Some(Rect::new(16.0, 0.0, 32.0, 16.0));
            }
        }
    }

    // 3) Crates collapsed by terrain destruction also grant +1 special ammo!
    for (ce, mut cr, _) in &mut crates {
        if !cr.collected && io.grid.collapsed_doodads.contains(&cr.doodad_idx) {
            cr.collected = true;
            ammo_granted += 1;
            commands.entity(ce).try_despawn();
            emit_sfx(&mut io.sfx, Sfx::Reload);
        }
    }
    if ammo_granted > 0
        && let Ok((mut player, _, _, _)) = player_q.single_mut()
    {
        let cap = io
            .active_bro
            .as_deref()
            .map(|a| starting_ammo(&a.0).max(3))
            .unwrap_or(6);
        player.special_ammo = (player.special_ammo + ammo_granted).min(cap);
    }

    // 4) `MookDoor` reinforcement spawns while hero is in range.
    if let (Some(hf), Some(ds)) = (hero_feet, io.sprites.as_deref()) {
        for (_, mut md, mdtf, _) in &mut mook_doors {
            if md.destroyed || md.spawned >= md.max_mooks {
                continue;
            }
            let pos = mdtf.translation.truncate();
            if (hf.x - pos.x).abs() <= 220.0 && (hf.y - pos.y).abs() <= 110.0 {
                md.timer -= dt;
                if md.timer <= 0.0 {
                    md.timer = 2.6;
                    md.spawned += 1;
                    let kind = if md.spawned % 3 == 0 {
                        MookKind::Suicide
                    } else {
                        MookKind::Regular
                    };
                    let feet = Vec2::new(pos.x, ground_top_at(&io.grid, pos));
                    spawn_mook_entity(&mut commands, ds, feet, kind, false, true);
                    emit_sfx(&mut io.sfx, Sfx::MookAlert);
                }
            }
        }
    }

    // 5) `SpikeTrap` impalement on hero contact.
    if let Some(hf) = hero_feet
        && !piloted_tank
        && !hero_invuln
    {
        for (_, mut spike, stf, mut sp) in &mut spikes {
            let sp_pos = stf.translation.truncate();
            if (hf.x - sp_pos.x).abs() <= 9.0 && (hf.y - (sp_pos.y - 6.0)).abs() <= 8.0 {
                if !spike.bloody {
                    spike.bloody = true;
                    sp.rect = Some(Rect::new(0.0, 16.0, 16.0, 32.0));
                }
                kill_hero = true;
                emit_sfx(&mut io.sfx, Sfx::GibSplat);
            }
        }
    }

    // 6) `LandMine` proximity trigger & `0.30 s` detonation (`Mine.cs`).
    for (me, mut mine, mtf, mut sp) in &mut mines {
        if mine.exploded {
            continue;
        }
        let mpos = mtf.translation.truncate();
        if !mine.detonating {
            let hero_step = hero_feet
                .is_some_and(|hf| (hf.x - mpos.x).abs() <= 11.0 && (hf.y - mpos.y).abs() <= 10.0);
            let mook_step = mooks.iter().any(|(m, tf)| {
                let mf = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
                m.alive && (mf.x - mpos.x).abs() <= 10.0 && (mf.y - mpos.y).abs() <= 10.0
            });
            if hero_step || mook_step {
                mine.detonating = true;
                sp.rect = Some(Rect::new(16.0, 0.0, 32.0, 16.0));
                emit_sfx(&mut io.sfx, Sfx::TargetBeep);
            }
        } else {
            mine.fuse -= dt;
            if mine.fuse <= 0.0 {
                mine.exploded = true;
                commands.entity(me).try_despawn();
                io.booms.write(Explosion {
                    pos: mpos,
                    radius: 26.0,
                    damage: 25,
                });
                io.enemy_booms.write(EnemyExplosion {
                    pos: mpos,
                    radius: 26.0,
                    damage: 25,
                });
                emit_sfx(&mut io.sfx, Sfx::Explosion);
            }
        }
    }

    if kill_hero
        && let Ok((_, _, intro, Some(mut life))) = player_q.single_mut()
        && !intro.is_some_and(|i| i.pending)
        && !life.dead
        && life.invuln <= 0.0
    {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
}

#[derive(SystemParam)]
pub struct BossClock<'w> {
    pub cutscene: Option<Res<'w, crate::cutscene::CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub time_slow: Option<Res<'w, crate::player::TimeSlow>>,
    pub buffs: Option<Res<'w, crate::player::ActiveSpecialBuffs>>,
    pub hitstop: Option<Res<'w, crate::vfx::HitStop>>,
    pub settings: Option<Res<'w, crate::save::GameSettings>>,
}

#[derive(SystemParam)]
pub struct BossIo<'w> {
    pub grid: Res<'w, TerrainGrid>,
    pub sprites: Option<Res<'w, DoodadSprites>>,
    pub hud: Option<Res<'w, HudSprites>>,
    pub extraction: Option<ResMut<'w, ExtractionState>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub booms: ResMut<'w, Messages<Explosion>>,
    pub enemy_booms: MessageWriter<'w, EnemyExplosion>,
    pub missile_hits: Option<ResMut<'w, Messages<MissileHit>>>,
}

/// Updates armored `MookTruck`s, `Terrorcopter` (`Mookopter`) boss AI/weapons/death
/// sequence, top-of-screen boss HP bar, and falling `EnemyBomb` projectiles.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_vehicles_and_bosses(
    mut commands: Commands,
    time: Res<Time>,
    clock: BossClock,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    cam_q: Query<Entity, With<ParallaxCamera>>,
    mut player_q: Query<
        (&Transform, Option<&PlayerIntro>, Option<&mut PlayerLife>),
        (
            With<Player>,
            Without<MookTruck>,
            Without<Terrorcopter>,
            Without<EnemyBomb>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform, Option<&StrikeBox>),
        (
            Without<MookTruck>,
            Without<Terrorcopter>,
            Without<EnemyBomb>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut trucks: Query<
        (&mut MookTruck, &mut Transform, &mut Sprite),
        (
            Without<Terrorcopter>,
            Without<EnemyBomb>,
            Without<TerrorcopterMainRotor>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut bosses: Query<
        (&mut Terrorcopter, &mut Transform, &mut Sprite),
        (
            Without<MookTruck>,
            Without<EnemyBomb>,
            Without<TerrorcopterMainRotor>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
    mut rotors: ParamSet<(
        Query<
            (&mut Sprite, &mut Visibility),
            (
                With<TerrorcopterMainRotor>,
                Without<MookTruck>,
                Without<Terrorcopter>,
            ),
        >,
        Query<
            (&mut Transform, &mut Visibility),
            (
                With<TerrorcopterTailRotor>,
                Without<MookTruck>,
                Without<Terrorcopter>,
                Without<EnemyBomb>,
            ),
        >,
        Query<
            (&BossHpBarFill, &mut Sprite, &mut Transform),
            (
                Without<MookTruck>,
                Without<Terrorcopter>,
                Without<EnemyBomb>,
            ),
        >,
        Query<Entity, With<BossHpBarRoot>>,
    )>,
    mut bombs: Query<
        (Entity, &mut EnemyBomb, &mut Transform),
        (
            Without<MookTruck>,
            Without<Terrorcopter>,
            Without<TerrorcopterTailRotor>,
            Without<BossHpBarFill>,
        ),
    >,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let piloted_tank = clock
        .buffs
        .as_deref()
        .and_then(|b| b.tank_bro.piloting)
        .is_some();
    let hero_invuln = clock.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
    let hero_feet = player_q
        .single()
        .ok()
        .filter(|(_, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.as_deref().is_some_and(|l| l.dead)
        })
        .map(|(tf, _, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));
    let mut rotor_kill_hero = false;

    // 1) Bullets & explosions vs `MookTruck` and `Terrorcopter`.
    for (be, mut bullet, btf, strike) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = bullet.def.damage.max(1);
        let mut consumed = false;
        for (mut tr, ttf, _) in &mut trucks {
            if tr.dead {
                continue;
            }
            if rect_hit(
                ttf.translation.truncate() - Vec2::new(0.0, 6.0),
                Vec2::new(34.0, 24.0),
                bp,
            ) {
                tr.hp -= dmg;
                emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
                emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: bp });
                if strike.is_none() {
                    bullet.pierce_left -= 1;
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
            continue;
        }
        for (mut boss, bpos_tf, _) in &mut bosses {
            if boss.dead {
                continue;
            }
            if rect_hit(bpos_tf.translation.truncate(), Vec2::new(36.0, 24.0), bp) {
                boss.hp -= dmg;
                boss.alerted = true;
                emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
                emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: bp });
                if strike.is_none() {
                    bullet.pierce_left -= 1;
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
        }
    }

    for boom in &blasts {
        for (mut tr, ttf, _) in &mut trucks {
            if !tr.dead && ttf.translation.truncate().distance(boom.pos) <= boom.radius + 32.0 {
                tr.hp -= (boom.damage / 2).max(4);
            }
        }
        for (mut boss, btf, _) in &mut bosses {
            if !boss.dead && btf.translation.truncate().distance(boom.pos) <= boom.radius + 36.0 {
                boss.hp -= (boom.damage / 2).max(6);
                boss.alerted = true;
            }
        }
    }

    // 2) `MookTruck` AI, movement, troop deployment, and death bounce (`MookTruck.cs`).
    for (mut tr, mut tf, mut sp) in &mut trucks {
        let feet = tf.translation.truncate() - Vec2::new(0.0, 32.0);
        if !tr.dead && tr.hp <= 0 {
            tr.dead = true;
            tr.vel = Vec2::new(0.0, 250.0);
            tr.grounded = false;
            sp.rect = Some(Rect::new(2.0 * 74.0, 0.0, 3.0 * 74.0, 64.0));
            io.booms.write(Explosion {
                pos: tf.translation.truncate(),
                radius: 48.0,
                damage: 25,
            });
            emit_sfx(&mut io.sfx, Sfx::Explosion);
        }
        if tr.dead {
            tr.vel.y = (tr.vel.y - GRAVITY * dt).max(-380.0);
            let (moved, _, hit_y) =
                move_and_collide(&io.grid, feet, Vec2::new(28.0, 14.0), tr.vel * dt);
            tf.translation.x = moved.x;
            tf.translation.y = moved.y + 32.0;
            if hit_y && tr.vel.y < 0.0 {
                tr.vel = Vec2::ZERO;
                tr.grounded = true;
            }
            continue;
        }
        let mut rolling = false;
        if let Some(hf) = hero_feet {
            let dx = hf.x - feet.x;
            let dy = (hf.y - feet.y).abs();
            if dx.abs() <= 230.0 && dy <= 110.0 {
                if dx.abs() > 96.0 {
                    let dir = dx.signum();
                    let lead_col = ((feet.x + dir * 32.0 + TILE * 0.5) / TILE).floor() as i32;
                    let below_row = ((feet.y - 1.0 + TILE * 0.5) / TILE).floor() as i32;
                    if io.grid.is_solid(lead_col, below_row) {
                        tr.facing = dir;
                        tr.vel.x = dir * 80.0;
                        rolling = true;
                    } else {
                        tr.vel.x = 0.0;
                    }
                } else {
                    tr.vel.x = 0.0;
                }
                // Deploy up to `mooksToSpawn = 7` Mooks out the back every `0.6 s`.
                if tr.mooks_spawned < tr.max_mooks {
                    tr.spawn_timer -= dt;
                    if tr.spawn_timer <= 0.0 {
                        tr.spawn_timer = if hard { 0.45 } else { 0.65 };
                        tr.mooks_spawned += 1;
                        if let Some(ds) = io.sprites.as_deref() {
                            let spawn_pos = Vec2::new(feet.x - tr.facing * 24.0, feet.y + 18.0);
                            spawn_mook_entity(
                                &mut commands,
                                ds,
                                spawn_pos,
                                MookKind::Regular,
                                false,
                                true,
                            );
                            emit_sfx(&mut io.sfx, Sfx::MookAlert);
                        }
                    }
                }
            } else {
                tr.vel.x = 0.0;
            }
        }
        tr.vel.y = (tr.vel.y - GRAVITY * dt).max(-380.0);
        let (moved, hit_x, hit_y) =
            move_and_collide(&io.grid, feet, Vec2::new(28.0, 14.0), tr.vel * dt);
        if hit_x {
            tr.vel.x = 0.0;
        }
        if hit_y && tr.vel.y < 0.0 {
            tr.vel.y = 0.0;
            tr.grounded = true;
        } else if !standing_on_solid(&io.grid, moved, 24.0) {
            tr.grounded = false;
        }
        tf.translation.x = moved.x;
        tf.translation.y = moved.y + 32.0;
        sp.flip_x = tr.facing > 0.0;
        if rolling {
            tr.anim_timer += dt;
            if tr.anim_timer >= 0.05 {
                tr.anim_timer -= 0.05;
                tr.anim_frame = (tr.anim_frame + 1) % 2;
            }
            sp.rect = Some(Rect::new(
                tr.anim_frame as f32 * 74.0,
                0.0,
                (tr.anim_frame + 1) as f32 * 74.0,
                64.0,
            ));
        }
    }

    // 3) `Terrorcopter` (`Mookopter`) boss AI, minigun, carpet bombs, HP bar & crash finale.
    let world_size = io.grid.world_size();
    for (mut boss, mut tf, mut sp) in &mut bosses {
        boss.rotor_time += dt;
        let pos = tf.translation.truncate();

        // Spawn top-of-screen Boss HP bar once alerted or within view.
        if !boss.alerted && hero_feet.is_some_and(|hf| (hf.x - pos.x).abs() <= 260.0) {
            boss.alerted = true;
        }
        if boss.alerted && !boss.hp_bar_spawned && !boss.dead {
            boss.hp_bar_spawned = true;
            if let (Ok(cam), Some(hud)) = (cam_q.single(), io.hud.as_deref()) {
                let bar_w = 180.0;
                commands.entity(cam).with_children(|p| {
                    p.spawn((
                        Transform::from_xyz(0.0, 108.0, 520.0),
                        Visibility::Inherited,
                        BossHpBarRoot,
                    ))
                    .with_children(|bar| {
                        bar.spawn((
                            Sprite {
                                image: hud.white.clone(),
                                color: Color::srgba(0.04, 0.04, 0.08, 0.88),
                                custom_size: Some(Vec2::new(bar_w + 6.0, 12.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.0, 0.0),
                        ));
                        bar.spawn((
                            Sprite {
                                image: hud.white.clone(),
                                color: Color::srgb(0.92, 0.12, 0.14),
                                custom_size: Some(Vec2::new(bar_w, 7.0)),
                                ..default()
                            },
                            Transform::from_xyz(0.0, 0.0, 0.2),
                            BossHpBarFill { full_w: bar_w },
                        ));
                        bar.spawn((
                            Text2d::new("TERRORCOPTER"),
                            TextFont {
                                font_size: FontSize::Px(15.0),
                                ..default()
                            },
                            TextColor(Color::srgb(1.0, 0.90, 0.25)),
                            Transform::from_xyz(0.0, 11.0, 0.4).with_scale(Vec3::splat(0.45)),
                        ));
                    });
                });
            }
        }

        // Sync Boss HP bar fill width.
        let frac = (boss.hp.max(0) as f32 / boss.max_hp.max(1) as f32).clamp(0.0, 1.0);
        for (fill, mut fsp, mut ftf) in &mut rotors.p2() {
            let w = (fill.full_w * frac).max(0.0);
            fsp.custom_size = Some(Vec2::new(w, 7.0));
            ftf.translation.x = -fill.full_w * 0.5 + w * 0.5;
        }

        // Death transition (`Mookopter.Death` + `MinibossEndCheck`).
        if !boss.dead && boss.hp <= 0 {
            boss.dead = true;
            boss.vel = Vec2::new(boss.facing * 45.0, -40.0);
            sp.rect = Some(Rect::new(9.0 * 80.0, 0.0, 10.0 * 80.0, 64.0));
            for (_, mut vis) in &mut rotors.p0() {
                *vis = Visibility::Hidden;
            }
            for (_, mut vis) in &mut rotors.p1() {
                *vis = Visibility::Hidden;
            }
            for bar_e in &rotors.p3() {
                commands.entity(bar_e).try_despawn();
            }
            emit_sfx(&mut io.sfx, Sfx::SatanDeath);
            emit_sfx(&mut io.sfx, Sfx::Explosion);
        }

        if boss.dead {
            // Fall to ground smoking, then fire 15 dramatic blasts -> victory!
            if !boss.crashed {
                boss.vel.y = (boss.vel.y - GRAVITY * 0.5 * dt).max(-260.0);
                let (moved, _, hit_y) = move_and_collide(
                    &io.grid,
                    pos - Vec2::new(0.0, 20.0),
                    Vec2::new(28.0, 16.0),
                    boss.vel * dt,
                );
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + 20.0;
                if hit_y && boss.vel.y < 0.0 {
                    boss.crashed = true;
                    boss.vel = Vec2::ZERO;
                }
            }
            boss.death_blast_timer += dt;
            if boss.death_blasts_left > 0 && boss.death_blast_timer >= 0.22 {
                boss.death_blast_timer = 0.0;
                boss.death_blasts_left -= 1;
                let idx = boss.death_blasts_left as f32;
                let off = Vec2::new((idx * 2.3).sin() * 28.0, (idx * 3.1).cos() * 18.0);
                io.booms.write(Explosion {
                    pos: tf.translation.truncate() + off,
                    radius: 36.0,
                    damage: 25,
                });
                emit_sfx(&mut io.sfx, Sfx::Explosion);
                if boss.death_blasts_left == 0
                    && let Some(ext) = io.extraction.as_deref_mut()
                    && ext.phase == ExtractionPhase::Inactive
                {
                    ext.call(tf.translation.truncate(), world_size);
                    ext.phase = ExtractionPhase::Leaving;
                    ext.timer = 0.6;
                }
            }
            continue;
        }

        // Spin main & tail rotors.
        let rframe = ((boss.rotor_time / 0.02) as usize) % 4;
        for (mut rsp, _) in &mut rotors.p0() {
            rsp.rect = Some(Rect::new(
                rframe as f32 * 96.0,
                0.0,
                (rframe + 1) as f32 * 96.0,
                16.0,
            ));
        }
        for (mut ttf, _) in &mut rotors.p1() {
            ttf.rotate_z(3000.0_f32.to_radians() * dt);
            ttf.translation.x = if boss.facing < 0.0 { 34.0 } else { -34.0 };
        }

        // Damage smoke below 50% HP.
        if boss.hp * 2 < boss.max_hp {
            boss.smoke_timer += dt;
            if boss.smoke_timer >= 0.14 {
                boss.smoke_timer = 0.0;
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::RocketSmoke {
                        pos: pos + Vec2::new(0.0, 18.0),
                    },
                );
            }
        }

        // `RotorHitUnits`: overhead spinning blades kill hero on contact.
        if let Some(hf) = hero_feet
            && !piloted_tank
            && !hero_invuln
            && (hf.x - pos.x).abs() <= 20.0
            && (hf.y + 10.0 - (pos.y + 32.0)).abs() <= 10.0
        {
            rotor_kill_hero = true;
        }

        if !boss.alerted {
            continue;
        }

        // Authentic `MookopterPolyAI` sweeping pattern!
        let min_x = (boss.home.x - 140.0).max(64.0);
        let max_x = (boss.home.x + 140.0).min((world_size.x - 64.0).max(64.0));
        let high_y = (boss.home.y + 24.0).min(world_size.y - 48.0);
        let low_y = (ground_top_at(&io.grid, pos) + 46.0).min(high_y - 16.0);
        boss.phase_timer -= dt;
        match boss.phase {
            KopterPhase::Hovering => {
                boss.target = Vec2::new(boss.home.x, high_y);
                if boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::MovingLeft;
                    boss.phase_timer = 2.6;
                    boss.bomb_timer = 0.4;
                }
            }
            KopterPhase::MovingLeft => {
                boss.facing = -1.0;
                boss.target = Vec2::new(min_x, high_y);
                // Carpet-bomb pass (`UseSpecial` every `0.45 s`).
                boss.bomb_timer -= dt;
                if boss.bomb_timer <= 0.0 {
                    boss.bomb_timer = if hard { 0.36 } else { 0.50 };
                    spawn_enemy_bomb(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos + Vec2::new(-14.0, -8.0),
                        -60.0,
                    );
                    emit_sfx(&mut io.sfx, Sfx::Cannon);
                }
                if (pos.x - min_x).abs() <= 16.0 || boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::StrafingLeft;
                    boss.phase_timer = 2.1;
                    boss.burst_left = 8;
                    boss.fire_timer = 0.35;
                }
            }
            KopterPhase::StrafingLeft => {
                boss.facing = 1.0;
                let aim_y = hero_feet
                    .map(|hf| (hf.y + 26.0).clamp(low_y, high_y))
                    .unwrap_or(low_y);
                boss.target = Vec2::new(min_x, aim_y);
                boss.fire_timer -= dt;
                if boss.burst_left > 0 && boss.fire_timer <= 0.0 {
                    boss.burst_left -= 1;
                    boss.fire_timer = if hard { 0.075 } else { 0.10 };
                    fire_boss_bullet(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos,
                        hero_feet,
                        1.0,
                        &mut io.sfx,
                        &mut io.vfx,
                    );
                }
                if boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::MovingRight;
                    boss.phase_timer = 2.6;
                    boss.bomb_timer = 0.4;
                }
            }
            KopterPhase::MovingRight => {
                boss.facing = 1.0;
                boss.target = Vec2::new(max_x, high_y);
                boss.bomb_timer -= dt;
                if boss.bomb_timer <= 0.0 {
                    boss.bomb_timer = if hard { 0.36 } else { 0.50 };
                    spawn_enemy_bomb(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos + Vec2::new(14.0, -8.0),
                        60.0,
                    );
                    emit_sfx(&mut io.sfx, Sfx::Cannon);
                }
                if (pos.x - max_x).abs() <= 16.0 || boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::StrafingRight;
                    boss.phase_timer = 2.1;
                    boss.burst_left = 8;
                    boss.fire_timer = 0.35;
                }
            }
            KopterPhase::StrafingRight => {
                boss.facing = -1.0;
                let aim_y = hero_feet
                    .map(|hf| (hf.y + 26.0).clamp(low_y, high_y))
                    .unwrap_or(low_y);
                boss.target = Vec2::new(max_x, aim_y);
                boss.fire_timer -= dt;
                if boss.burst_left > 0 && boss.fire_timer <= 0.0 {
                    boss.burst_left -= 1;
                    boss.fire_timer = if hard { 0.075 } else { 0.10 };
                    fire_boss_bullet(
                        &mut commands,
                        io.sprites.as_deref(),
                        pos,
                        hero_feet,
                        -1.0,
                        &mut io.sfx,
                        &mut io.vfx,
                    );
                }
                if boss.phase_timer <= 0.0 {
                    boss.phase = KopterPhase::MovingLeft;
                    boss.phase_timer = 2.6;
                    boss.bomb_timer = 0.4;
                }
            }
        }

        // Exact `Mookopter.RunMovement` spring-damped flight (`* 20`, `* (1 - 5*dt)`).
        let diff = boss.target - pos;
        boss.vel += diff * (dt * 12.0);
        boss.vel *= (1.0 - dt * 5.0).clamp(0.0, 1.0);
        let max_spd = 135.0;
        boss.vel.x = boss.vel.x.clamp(-max_spd, max_spd);
        boss.vel.y = boss.vel.y.clamp(-95.0, 95.0);
        let next = pos + boss.vel * dt;
        let floor_y = ground_top_at(&io.grid, next) + 28.0;
        tf.translation.x = next.x.clamp(48.0, (world_size.x - 48.0).max(48.0));
        tf.translation.y = next.y.max(floor_y).min((world_size.y - 40.0).max(floor_y));
        sp.flip_x = boss.facing > 0.0;
    }

    // 4) Falling `EnemyBomb` projectiles from Terrorcopter carpet runs.
    for (be, mut bomb, mut tf) in &mut bombs {
        bomb.life -= dt;
        bomb.vel.y = (bomb.vel.y - GRAVITY * 0.45 * dt).max(-260.0);
        let next = tf.translation.truncate() + bomb.vel * dt;
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        let tx = ((next.x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((next.y + TILE * 0.5) / TILE).floor() as i32;
        let hit_hero = hero_feet.is_some_and(|hf| hf.distance(next) <= 14.0);
        if bomb.life <= 0.0 || io.grid.is_solid(tx, ty) || hit_hero || next.y < -32.0 {
            commands.entity(be).try_despawn();
            io.booms.write(Explosion {
                pos: next,
                radius: 26.0,
                damage: 25,
            });
            io.enemy_booms.write(EnemyExplosion {
                pos: next,
                radius: 26.0,
                damage: 25,
            });
            emit_sfx(&mut io.sfx, Sfx::Explosion);
        }
    }

    if rotor_kill_hero
        && let Ok((_, intro, Some(mut life))) = player_q.single_mut()
        && !intro.is_some_and(|i| i.pending)
        && !life.dead
        && life.invuln <= 0.0
    {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
    }
}

/// Updates armored `MookTank`s (`Rocket` & `MookLauncher`), flying `EnemyRocket`s,
/// and interactive `ZipLineCable` rides (`ZipLine.cs`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_tanks_and_ziplines(
    mut commands: Commands,
    time: Res<Time>,
    clock: BossClock,
    input: Option<Res<PlayerInput>>,
    mut ride: Option<ResMut<ZiplineRide>>,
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
            Without<MookTank>,
            Without<EnemyRocket>,
            Without<ZipLineCable>,
        ),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform, Option<&StrikeBox>),
        (Without<MookTank>, Without<EnemyRocket>, Without<Player>),
    >,
    mut tanks: Query<
        (&mut MookTank, &mut Transform, &mut Sprite),
        (Without<Player>, Without<EnemyRocket>, Without<ZipLineCable>),
    >,
    mut rockets: Query<
        (Entity, &mut EnemyRocket, &mut Transform, &mut Sprite),
        (Without<Player>, Without<MookTank>, Without<ZipLineCable>),
    >,
    cables: Query<(Entity, &ZipLineCable)>,
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let raw_dt = time.delta_secs().clamp(0.0, 0.0334);
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let hero_feet = player_q
        .single()
        .ok()
        .filter(|(_, _, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
        })
        .map(|(_, tf, _, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y));

    // 1) Bullets & explosions vs `MookTank`.
    for (be, mut bullet, btf, strike) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = bullet.def.damage.max(1);
        let mut consumed = false;
        for (mut tk, ttf, _) in &mut tanks {
            if tk.dead {
                continue;
            }
            if rect_hit(ttf.translation.truncate(), Vec2::new(30.0, 24.0), bp) {
                tk.hp -= dmg;
                emit_sfx(&mut io.sfx, Sfx::TileBreakStone);
                emit_vfx(&mut io.vfx, VfxEvent::BarrelSparks { pos: bp });
                if strike.is_none() {
                    bullet.pierce_left -= 1;
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
                break;
            }
        }
        if consumed {
            emit_shot_end(&mut io.vfx, bullet.def.class, bp);
            commands.entity(be).try_despawn();
        }
    }
    for boom in &blasts {
        for (mut tk, ttf, _) in &mut tanks {
            if !tk.dead && ttf.translation.truncate().distance(boom.pos) <= boom.radius + 32.0 {
                tk.hp -= (boom.damage / 2).max(5);
            }
        }
    }

    // 2) `MookTank` AI: roll toward hero + fire rocket salvos or Mook waves!
    for (mut tk, mut tf, mut sp) in &mut tanks {
        let feet = tf.translation.truncate() - Vec2::new(0.0, 24.0);
        if !tk.dead && tk.hp <= 0 {
            tk.dead = true;
            tk.vel = Vec2::new(0.0, 220.0);
            sp.rect = Some(Rect::new(9.0 * 64.0, 0.0, 10.0 * 64.0, 64.0));
            io.booms.write(Explosion {
                pos: tf.translation.truncate(),
                radius: 56.0,
                damage: 30,
            });
            emit_sfx(&mut io.sfx, Sfx::Explosion);
        }
        if tk.dead {
            tk.vel.y = (tk.vel.y - GRAVITY * dt).max(-360.0);
            let (moved, _, hit_y) =
                move_and_collide(&io.grid, feet, Vec2::new(26.0, 14.0), tk.vel * dt);
            tf.translation.x = moved.x;
            tf.translation.y = moved.y + 24.0;
            if hit_y && tk.vel.y < 0.0 {
                tk.vel = Vec2::ZERO;
            }
            continue;
        }
        let mut rolling = false;
        if let Some(hf) = hero_feet {
            let dx = hf.x - feet.x;
            let dy = (hf.y - feet.y).abs();
            if dx.abs() <= 280.0 && dy <= 140.0 {
                if dx.abs() > 4.0 {
                    tk.facing = dx.signum();
                }
                if dx.abs() > 115.0 {
                    let lead_col = ((feet.x + tk.facing * 30.0 + TILE * 0.5) / TILE).floor() as i32;
                    let below_row = ((feet.y - 1.0 + TILE * 0.5) / TILE).floor() as i32;
                    if io.grid.is_solid(lead_col, below_row) {
                        tk.vel.x = tk.facing * 75.0;
                        rolling = true;
                    } else {
                        tk.vel.x = 0.0;
                    }
                } else {
                    tk.vel.x = 0.0;
                }
                if tk.wave_left == 0 {
                    tk.fire_timer -= dt;
                    if tk.fire_timer <= 0.0 {
                        tk.wave_left = match tk.kind {
                            TankKind::Rocket => 3,
                            TankKind::MookLauncher => {
                                if hard {
                                    5
                                } else {
                                    3
                                }
                            }
                        };
                        tk.wave_tick = 0.0;
                        tk.fire_timer = if hard { 1.7 } else { 2.2 };
                    }
                }
                if tk.wave_left > 0 {
                    tk.wave_tick -= dt;
                    if tk.wave_tick <= 0.0 {
                        tk.wave_left -= 1;
                        tk.wave_tick = match tk.kind {
                            TankKind::Rocket => 0.24,
                            TankKind::MookLauncher => 0.34,
                        };
                        match tk.kind {
                            TankKind::Rocket => {
                                let muzzle = feet + Vec2::new(tk.facing * 26.0, 22.0);
                                let spd = if hard { 195.0 } else { 155.0 };
                                let img = io
                                    .sprites
                                    .as_deref()
                                    .map(|s| s.enemy_rocket.clone())
                                    .unwrap_or_default();
                                commands.spawn((
                                    EnemyRocket::new(Vec2::new(tk.facing * spd, 0.0), 2.6),
                                    Sprite {
                                        image: img,
                                        rect: Some(Rect::new(0.0, 0.0, 32.0, 16.0)),
                                        custom_size: Some(Vec2::new(22.0, 11.0)),
                                        flip_x: tk.facing < 0.0,
                                        ..default()
                                    },
                                    Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET + 0.1),
                                ));
                                emit_sfx(&mut io.sfx, Sfx::Rocket);
                                emit_vfx(
                                    &mut io.vfx,
                                    VfxEvent::MuzzleFlash {
                                        pos: muzzle,
                                        facing: tk.facing,
                                    },
                                );
                            }
                            TankKind::MookLauncher => {
                                // `TankMookLauncher.FireWeapon`: catapults tumbling Mooks in a high arc!
                                if let Some(ds) = io.sprites.as_deref() {
                                    let scale = (0.25 + dx.abs() / 220.0).clamp(0.45, 1.25);
                                    let spawn_p = feet + Vec2::new(tk.facing * 12.0, 36.0);
                                    let launch_v =
                                        Vec2::new(tk.facing * 200.0 * scale, 240.0 * scale);
                                    spawn_mook_with_vel(
                                        &mut commands,
                                        ds,
                                        spawn_p,
                                        launch_v,
                                        MookKind::Regular,
                                        false,
                                        true,
                                    );
                                    emit_sfx(&mut io.sfx, Sfx::Cannon);
                                }
                            }
                        }
                    }
                }
            } else {
                tk.vel.x = 0.0;
            }
        }
        tk.vel.y = (tk.vel.y - GRAVITY * dt).max(-360.0);
        let (moved, hit_x, hit_y) =
            move_and_collide(&io.grid, feet, Vec2::new(26.0, 14.0), tk.vel * dt);
        if hit_x {
            tk.vel.x = 0.0;
        }
        if hit_y && tk.vel.y < 0.0 {
            tk.vel.y = 0.0;
        }
        tf.translation.x = moved.x;
        tf.translation.y = moved.y + 24.0;
        sp.flip_x = tk.facing > 0.0;
        if rolling {
            tk.anim_timer += dt;
            if tk.anim_timer >= 0.05 {
                tk.anim_timer -= 0.05;
                tk.anim_frame = (tk.anim_frame + 1) % 2;
            }
            sp.rect = Some(Rect::new(
                tk.anim_frame as f32 * 64.0,
                0.0,
                (tk.anim_frame + 1) as f32 * 64.0,
                64.0,
            ));
        }
    }

    // 3) Flying `EnemyRocket` projectiles (`MookBazooka` & `MookTankRockets`).
    let world_size = io.grid.world_size();
    for (re, mut rk, mut tf, mut sp) in &mut rockets {
        let shot_down = rk.health <= 0;
        if shot_down {
            rk.fuse -= dt;
        }
        rk.life -= dt;
        rk.smoke_tick -= dt;
        rk.hurt -= dt;
        sp.color = if rk.hurt > 0.0 {
            Color::srgb(1.0, 0.0, 0.0)
        } else {
            Color::WHITE
        };
        let next = tf.translation.truncate() + rk.vel * dt;
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if rk.smoke_tick <= 0.0 {
            rk.smoke_tick = 0.05;
            emit_vfx(&mut io.vfx, VfxEvent::RocketSmoke { pos: next });
        }
        let tx = ((next.x + TILE * 0.5) / TILE).floor() as i32;
        let ty = ((next.y + TILE * 0.5) / TILE).floor() as i32;
        let hit_hero = !shot_down && hero_feet.is_some_and(|hf| hf.distance(next) <= 13.0);
        let out = next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        let timed_out = rk.life <= 0.0 || shot_down && rk.fuse <= 0.0;
        if timed_out || out || io.grid.is_solid(tx, ty) || hit_hero {
            commands.entity(re).try_despawn();
            io.booms.write(Explosion {
                pos: next,
                radius: 30.0,
                damage: 25,
            });
            if shot_down {
                emit_missile_hit(&mut io.missile_hits, next, Vec2::splat(30.0), 25, 0.25);
            } else {
                io.enemy_booms.write(EnemyExplosion {
                    pos: next,
                    radius: 30.0,
                    damage: 25,
                });
            }
            emit_sfx(&mut io.sfx, Sfx::Explosion);
        }
    }

    // 4) Interactive `ZipLineCable` latching & riding (`ZipLine.cs`: `200 px/s` downhill, `60 px/s` uphill).
    if let (Some(ride), Some(inp)) = (ride.as_deref_mut(), input.as_deref()) {
        if ride.cooldown > 0.0 {
            ride.cooldown = (ride.cooldown - raw_dt).max(0.0);
        }
        if let Ok((mut player, mut ptf, intro, life)) = player_q.single_mut() {
            let alive = !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead);
            if !alive {
                ride.cable = None;
            } else if let Some(cable_e) = ride.cable {
                if let Ok((_, cable)) = cables.get(cable_e) {
                    let seg = cable.end - cable.start;
                    let len = seg.length().max(1.0);
                    let going_down = ride.dir >= 0.0;
                    let spd = if going_down { 200.0 } else { 60.0 };
                    ride.t += ride.dir * (spd / len) * raw_dt;
                    if inp.move_x.abs() > 0.2 {
                        let want_dir = if seg.x >= 0.0 {
                            inp.move_x.signum()
                        } else {
                            -inp.move_x.signum()
                        };
                        ride.dir = want_dir;
                    }
                    let cable_pt = cable.start.lerp(cable.end, ride.t.clamp(0.0, 1.0));
                    ptf.translation.x = cable_pt.x;
                    ptf.translation.y = cable_pt.y - 18.0 + SPRITE_OFFSET_Y;
                    player.vel = Vec2::ZERO;
                    player.grounded = false;
                    if inp.jump_button_just_pressed {
                        ride.cable = None;
                        ride.cooldown = 0.35;
                        player.vel.y = 220.0;
                        emit_sfx(&mut io.sfx, Sfx::Jump);
                    } else if inp.move_y < -0.5 || ride.t <= 0.0 || ride.t >= 1.0 {
                        ride.cable = None;
                        ride.cooldown = 0.35;
                        player.vel = seg.normalize_or_zero() * (ride.dir * 120.0);
                    }
                } else {
                    ride.cable = None;
                }
            } else if ride.cooldown <= 0.0 && (!player.grounded || inp.move_y > 0.5) {
                let hands = ptf.translation.truncate() + Vec2::new(0.0, 4.0);
                for (ce, cable) in &cables {
                    let seg = cable.end - cable.start;
                    let len_sq = seg.length_squared().max(1.0);
                    let t = ((hands - cable.start).dot(seg) / len_sq).clamp(0.0, 1.0);
                    let closest = cable.start + seg * t;
                    if closest.distance(hands) <= 14.0 {
                        ride.cable = Some(ce);
                        ride.t = t;
                        ride.dir = 1.0;
                        player.vel = Vec2::ZERO;
                        emit_sfx(&mut io.sfx, Sfx::TargetBeep);
                        break;
                    }
                }
            }
        }
    }
}

fn spawn_enemy_bomb(commands: &mut Commands, sprites: Option<&DoodadSprites>, pos: Vec2, vx: f32) {
    let img = sprites.map(|s| s.bullet.clone()).unwrap_or_default();
    commands.spawn((
        EnemyBomb {
            vel: Vec2::new(vx, -20.0),
            life: 3.0,
        },
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            custom_size: Some(Vec2::splat(14.0)),
            color: Color::srgb(1.0, 0.35, 0.15),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_ENEMY_BULLET + 0.15),
    ));
}

fn fire_boss_bullet(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    boss_pos: Vec2,
    hero_feet: Option<Vec2>,
    facing: f32,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    let muzzle = boss_pos + Vec2::new(facing * 26.0, -6.0);
    let dir = hero_feet
        .map(|hf| (hf + Vec2::new(0.0, 10.0) - muzzle).normalize_or_zero())
        .filter(|d| d.length_squared() > 0.1)
        .unwrap_or(Vec2::new(facing, -0.15).normalize());
    let img = sprites.map(|s| s.bullet.clone()).unwrap_or_default();
    commands.spawn((
        EnemyBullet {
            vel: dir * 320.0,
            life: 1.5,
        },
        Sprite {
            image: img,
            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
            custom_size: Some(Vec2::splat(13.0)),
            color: Color::srgb(1.0, 0.65, 0.25),
            flip_x: dir.x < 0.0,
            ..default()
        },
        Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET + 0.05),
    ));
    emit_sfx(sfx, Sfx::Rifle);
    emit_vfx(
        vfx,
        VfxEvent::MuzzleFlash {
            pos: muzzle,
            facing,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn flat_grid() -> TerrainGrid {
        let mut cells = vec![vec![0u8; 32]; 16];
        cells[1].fill(1);
        TerrainGrid {
            width: 32,
            height: 16,
            cells,
            back: vec![vec![0u8; 32]; 16],
            steel_on_collapse: Default::default(),
            collapsed_doodads: Default::default(),
            pending_doodad_gibs: Vec::new(),
            barrel_overrides: Default::default(),
            lit_barrels: Default::default(),
            caged: Default::default(),
        }
    }

    #[test]
    fn land_mine_triggers_on_step_and_detonates_with_lethal_enemy_explosion() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<EnemyExplosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(DoodadSprites::default());
        app.world_mut().spawn((
            Sprite::default(),
            Transform::from_xyz(80.0, 27.0, Z_HAZARD),
            LandMine {
                detonating: false,
                exploded: false,
                fuse: 0.30,
            },
        ));
        app.world_mut().spawn((
            Player {
                spawn: Vec2::new(80.0, 24.0),
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: crate::player::Action::Idle,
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
                special_ammo: 3,
                using_special: false,
                special_thrown: false,
            },
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 0.0,
                hit_applied: false,
            },
            Transform::from_xyz(80.0, 24.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_hazards_and_doors,
            )
                .chain(),
        );

        let mut enemy_blasts = 0usize;
        for _ in 0..30 {
            app.update();
            enemy_blasts += app
                .world_mut()
                .resource_mut::<Messages<EnemyExplosion>>()
                .drain()
                .count();
        }
        assert_eq!(enemy_blasts, 1, "land mine detonated after 0.30 s fuse");
    }

    #[test]
    fn door_opens_on_melee_and_mook_truck_deploys_and_explodes_on_death() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<EnemyExplosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(DoodadSprites::default());
        let door_e = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(120.0, 40.0, Z_DOOR),
                InteractiveDoor {
                    opened: false,
                    broken: false,
                    hp: 3,
                },
            ))
            .id();
        // Spawn a melee StrikeBox hitting the door.
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::new(100.0, 0.0),
                life: 0.1,
                anim_time: 0.0,
                hit_cooldown: 0.0,
                pierce_left: 1,
                def: crate::assets::bro_defs::BROS[0].projectile,
            },
            StrikeBox {
                tag: "melee",
                half: Vec2::splat(10.0),
                force: Vec2::new(150.0, 0.0),
            },
            Transform::from_xyz(120.0, 40.0, 0.0),
        ));
        let truck_e = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(200.0, 56.0, Z_VEHICLE),
                MookTruck {
                    hp: 20,
                    dead: false,
                    vel: Vec2::ZERO,
                    grounded: true,
                    facing: -1.0,
                    mooks_spawned: 0,
                    max_mooks: 7,
                    spawn_timer: 0.05,
                    anim_timer: 0.0,
                    anim_frame: 0,
                },
            ))
            .id();
        app.world_mut().spawn((
            Player {
                spawn: Vec2::new(140.0, 24.0),
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: crate::player::Action::Idle,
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
                special_ammo: 3,
                using_special: false,
                special_thrown: false,
            },
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 0.0,
                hit_applied: false,
            },
            Transform::from_xyz(140.0, 24.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_hazards_and_doors,
                update_vehicles_and_bosses,
            )
                .chain(),
        );

        for _ in 0..10 {
            app.update();
        }
        assert!(
            app.world().get::<InteractiveDoor>(door_e).unwrap().opened,
            "melee strike kicked door open"
        );
        assert!(
            app.world().get::<MookTruck>(truck_e).unwrap().mooks_spawned >= 1,
            "alerted MookTruck deployed Mook reinforcements"
        );

        // Destroy truck -> bounces and emits fiery Explosion.
        app.world_mut().get_mut::<MookTruck>(truck_e).unwrap().hp = 0;
        app.update();
        let tr = app.world().get::<MookTruck>(truck_e).unwrap();
        assert!(tr.dead, "truck entered dead wreck state");
        assert!(tr.vel.y > 150.0, "destroyed truck bounced upward");
    }

    #[test]
    fn terrorcopter_boss_fires_carpet_bombs_and_triggers_victory_after_15_blasts() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<EnemyExplosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(DoodadSprites::default());
        app.insert_resource(ExtractionState::default());
        app.world_mut()
            .spawn((ParallaxCamera, Transform::default()));
        app.world_mut().spawn((
            Sprite::default(),
            Visibility::Inherited,
            TerrorcopterMainRotor,
        ));
        app.world_mut().spawn((
            Transform::default(),
            Visibility::Inherited,
            TerrorcopterTailRotor,
        ));
        let boss_e = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(240.0, 120.0, Z_BOSS),
                Terrorcopter {
                    hp: 100,
                    max_hp: 100,
                    dead: false,
                    crashed: false,
                    alerted: true,
                    vel: Vec2::ZERO,
                    target: Vec2::new(240.0, 120.0),
                    home: Vec2::new(240.0, 120.0),
                    facing: -1.0,
                    phase: KopterPhase::MovingLeft,
                    phase_timer: 2.0,
                    fire_timer: 0.2,
                    burst_left: 0,
                    bomb_timer: 0.05,
                    rotor_time: 0.0,
                    smoke_timer: 0.0,
                    death_blasts_left: 15,
                    death_blast_timer: 0.0,
                    hp_bar_spawned: true,
                },
            ))
            .id();
        app.world_mut().spawn((
            Player {
                spawn: Vec2::new(160.0, 24.0),
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: crate::player::Action::Idle,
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
                special_ammo: 3,
                using_special: false,
                special_thrown: false,
            },
            PlayerLife {
                dead: false,
                timer: 0.0,
                invuln: 0.0,
                hit_applied: false,
            },
            Transform::from_xyz(160.0, 24.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_vehicles_and_bosses,
            )
                .chain(),
        );

        // MovingLeft pass drops an EnemyBomb!
        for _ in 0..8 {
            app.update();
        }
        let bombs = app
            .world_mut()
            .query::<&EnemyBomb>()
            .iter(app.world())
            .count();
        assert!(bombs >= 1, "Terrorcopter dropped carpet bomb");

        // Kill Terrorcopter -> 15 dramatic blasts -> triggers Extraction victory!
        app.world_mut().get_mut::<Terrorcopter>(boss_e).unwrap().hp = 0;
        let mut death_booms = 0usize;
        for _ in 0..240 {
            app.update();
            death_booms += app
                .world_mut()
                .resource_mut::<Messages<Explosion>>()
                .drain()
                .count();
        }
        assert!(
            death_booms >= 15,
            "Terrorcopter fired 15 death explosions: {death_booms}"
        );
        assert_eq!(
            app.world().resource::<ExtractionState>().phase,
            ExtractionPhase::Leaving,
            "destroying Terrorcopter triggers AREA LIBERATED finale"
        );
    }

    #[test]
    fn rocket_tank_fires_rockets_and_zipline_carries_hero_along_cable() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<EnemyExplosion>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(DoodadSprites::default());
        app.insert_resource(PlayerInput {
            move_y: 1.0,
            ..Default::default()
        });
        app.insert_resource(ZiplineRide::default());
        app.world_mut().spawn((
            Sprite::default(),
            Transform::from_xyz(240.0, 48.0, Z_VEHICLE),
            MookTank {
                kind: TankKind::Rocket,
                hp: 48,
                dead: false,
                vel: Vec2::ZERO,
                facing: -1.0,
                fire_timer: 0.02,
                wave_left: 0,
                wave_tick: 0.0,
                anim_timer: 0.0,
                anim_frame: 0,
            },
        ));
        app.world_mut().spawn(ZipLineCable {
            start: Vec2::new(60.0, 80.0),
            end: Vec2::new(220.0, 40.0),
        });
        let player_e = app
            .world_mut()
            .spawn((
                Player {
                    spawn: Vec2::new(64.0, 62.0),
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: false,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: crate::player::Action::Air,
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
                    special_ammo: 3,
                    using_special: false,
                    special_thrown: false,
                },
                PlayerLife {
                    dead: false,
                    timer: 0.0,
                    invuln: 0.0,
                    hit_applied: false,
                },
                Transform::from_xyz(64.0, 76.0, 0.0),
            ))
            .id();
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_tanks_and_ziplines,
            )
                .chain(),
        );

        for _ in 0..15 {
            app.update();
        }
        let rockets = app
            .world_mut()
            .query::<&EnemyRocket>()
            .iter(app.world())
            .count();
        assert!(rockets >= 1, "Rocket Tank fired EnemyRocket salvo");
        assert!(
            app.world().resource::<ZiplineRide>().cable.is_some(),
            "hero latched onto zipline cable"
        );
        let x_now = app
            .world()
            .get::<Transform>(player_e)
            .unwrap()
            .translation
            .x;
        assert!(x_now > 90.0, "zipline carried hero downhill: x={x_now}");
    }
}
