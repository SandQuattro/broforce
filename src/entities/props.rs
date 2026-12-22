use bevy::audio::{PlaybackMode, Volume};
use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::assets::rescue::{FLAG_HEIGHT, FLAG_WIDTH, POLE_X};
use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    BARREL_BLAST_DAMAGE, BARREL_BLAST_RADIUS, BARREL_CHAIN_DELAY, BARREL_HALF_H, BARREL_HALF_W,
    GRAVITY, MAX_FALL_SPEED, PLAYER_HALF_H, PLAYER_HALF_W, TILE_SIZE, Z_ENEMIES, Z_HELICOPTER,
    Z_PROPS,
};
use crate::entities::boss::ArmoredBoss;
use crate::entities::bro::Player;
use crate::entities::combat::{MeleeSlash, Projectile, ProjectileKind};
use crate::entities::enemy::Enemy;
use crate::game_state::{ExplosionEvent, GameProgress, GameState, LevelEntity};
use crate::juice::{
    Hitstop, PhysicsDebris, ScreenShake, spawn_blood_splatter, spawn_burst_particles,
    spawn_leaf_burst, spawn_smoke_puff, spawn_tile_debris,
};
use crate::world::LevelWorld;
use crate::world::levels::{DecorKind, EnemySpawnKind};
use crate::world::physics::{aabb_overlaps, move_and_collide};
use crate::world::tilemap::{TileKind, TileMap};

pub const GENERATOR_HALF_W: f32 = 8.0;
pub const GENERATOR_HALF_H: f32 = 8.0;
pub const GENERATOR_POWER_RADIUS: f32 = 15.0 * TILE_SIZE;

#[derive(Component)]
pub struct PowerGenerator {
    pub hp: i32,
    pub destroyed: bool,
    pub hurt_flash: f32,
    pub power_radius: f32,
}

pub fn spawn_generator(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    commands.spawn((
        LevelEntity,
        PowerGenerator {
            hp: 45,
            destroyed: false,
            hurt_flash: 0.0,
            power_radius: GENERATOR_POWER_RADIUS,
        },
        Sprite {
            image: sprites.generator_active.clone(),
            custom_size: Some(Vec2::new(16.0, 16.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_PROPS),
    ));
}

#[allow(clippy::too_many_arguments)]
pub fn damage_generator(
    commands: &mut Commands,
    power_gen: &mut PowerGenerator,
    gen_sprite: &mut Sprite,
    gen_pos: Vec2,
    raw_dmg: i32,
    is_electric: bool,
    progress: &mut GameProgress,
    shake: &mut ScreenShake,
    mut explosions: Option<&mut MessageWriter<ExplosionEvent>>,
    sprites: &GameSprites,
    sounds: &SoundBank,
) {
    if power_gen.destroyed || raw_dmg <= 0 {
        return;
    }
    let effective = if is_electric { raw_dmg * 2 } else { raw_dmg };
    power_gen.hp = (power_gen.hp - effective).max(0);
    power_gen.hurt_flash = 0.14;
    spawn_burst_particles(
        commands,
        sprites,
        progress,
        gen_pos,
        6,
        Color::srgb(0.32, 0.92, 1.0),
        110.0,
        0.26,
    );
    if power_gen.hp <= 0 {
        power_gen.destroyed = true;
        gen_sprite.image = sprites.generator_broken.clone();
        gen_sprite.color = Color::WHITE;
        progress.score += 300;
        progress.show_banner(
            "POWER CUT!",
            "NEARBY TURRETS OFFLINE",
            Color::srgb(0.35, 0.92, 1.0),
        );
        if let Some(ref mut writer) = explosions {
            writer.write(ExplosionEvent {
                center: gen_pos,
                radius: 26.0,
                damage: 0,
                damages_actors: false,
                stun: 0.0,
                shake_intensity: 0.52,
            });
        }
        spawn_burst_particles(
            commands,
            sprites,
            progress,
            gen_pos,
            18,
            Color::srgb(0.32, 0.95, 1.0),
            165.0,
            0.45,
        );
        sounds.play(commands, sounds.explosion.clone(), 0.55);
        shake.add_trauma(0.5);
    }
}

/// Links nearby turrets to PowerGenerators: destroying every generator covering a turret cuts its power.
pub fn sync_turret_power(
    time: Res<Time>,
    mut gen_q: Query<(&mut PowerGenerator, &Transform, &mut Sprite)>,
    mut enemy_q: Query<(&mut Enemy, &Transform), Without<PowerGenerator>>,
) {
    let dt = time.delta_secs();
    let mut generators = Vec::new();
    for (mut power_gen, tf, mut sprite) in &mut gen_q {
        if !power_gen.destroyed {
            power_gen.hurt_flash = (power_gen.hurt_flash - dt).max(0.0);
            sprite.color = if power_gen.hurt_flash > 0.0 {
                Color::srgb(1.0, 0.5, 0.4)
            } else {
                Color::WHITE
            };
        }
        generators.push((
            tf.translation.truncate(),
            power_gen.power_radius,
            !power_gen.destroyed,
        ));
    }

    for (mut enemy, etf) in &mut enemy_q {
        if enemy.kind != EnemySpawnKind::Turret {
            continue;
        }
        let pos = etf.translation.truncate();
        let mut covered = false;
        let mut any_live = false;
        for &(gpos, radius, alive) in &generators {
            if pos.distance(gpos) <= radius {
                covered = true;
                if alive {
                    any_live = true;
                }
            }
        }
        enemy.powered = !covered || any_live;
    }
}

#[derive(Component)]
pub struct ExplosiveBarrel {
    pub vel: Vec2,
    pub fuse: Option<f32>,
}

impl ExplosiveBarrel {
    pub fn ignite_now(&mut self) {
        self.fuse = Some(0.0);
    }

    pub fn ignite_with_delay(&mut self, delay: f32) {
        if self.fuse.is_none() {
            self.fuse = Some(delay.max(0.0));
        }
    }

    /// Launches a shot barrel spinning through the air like an unguided Broforce fire-rocket!
    pub fn ignite_launch(&mut self, dir_x: f32) {
        let dir = if dir_x.abs() > 0.1 {
            dir_x.signum()
        } else {
            1.0
        };
        if self.fuse.is_none() {
            self.fuse = Some(0.28);
            self.vel.x = dir * 168.0;
            self.vel.y = 148.0;
        } else {
            self.fuse = Some(0.0);
        }
    }
}

/// Interactive decorative world prop (palms, bushes, background crates/drums, banners,
/// opening cliff skull transport truck) that shreds, burns, or shatters under fire & blasts!
#[derive(Component)]
pub struct DestructibleProp {
    pub kind: DecorKind,
    pub hp: i32,
    pub damaged: bool,
}

impl DestructibleProp {
    pub fn new(kind: DecorKind) -> Self {
        let hp = match kind {
            DecorKind::SpawnTruck => 85,
            DecorKind::PalmTall | DecorKind::PalmShort => 35,
            DecorKind::BgDrums | DecorKind::BgCrate => 24,
            DecorKind::Bush
            | DecorKind::OutpostBanner
            | DecorKind::SignPost
            | DecorKind::SkullSpike => 16,
        };
        Self {
            kind,
            hp,
            damaged: false,
        }
    }

    pub fn half_extents(&self) -> Vec2 {
        match self.kind {
            DecorKind::SpawnTruck => Vec2::new(28.0, 18.0),
            DecorKind::PalmTall => Vec2::new(14.0, 36.0),
            DecorKind::PalmShort => Vec2::new(12.0, 28.0),
            DecorKind::Bush => Vec2::new(11.0, 8.0),
            DecorKind::OutpostBanner => Vec2::new(8.0, 12.0),
            DecorKind::SignPost | DecorKind::SkullSpike => Vec2::new(7.0, 10.0),
            DecorKind::BgDrums | DecorKind::BgCrate => Vec2::new(8.0, 8.0),
        }
    }
}

#[derive(Component)]
pub struct BroCage {
    pub freed: bool,
}

impl BroCage {
    pub const HALF_SIZE: Vec2 = Vec2::splat(TILE_SIZE);
}

#[derive(Component)]
pub struct CheckpointFlag {
    pub activated: bool,
    /// Prefab placement point in world space (original DoodadList coordinate).
    pub origin: Vec2,
    /// Flag raising progress, 0 = tucked at the pole base, 1 = fully raised.
    pub rise: f32,
    pub frame: usize,
    pub frame_t: f32,
}

/// Iconic rooftop Devil / Evil General target (`DoodadType::PureEvil`) guarding extraction on
/// original Broforce levels. Slaying him unlocks the rescue helicopter!
#[derive(Component)]
pub struct PureEvilTarget {
    pub hp: i32,
    pub alive: bool,
    pub laughed: bool,
    pub anim_t: f32,
}

#[derive(Component)]
pub struct HelicopterRotorAudio;

#[derive(Component)]
pub struct ExtractionHelicopter {
    pub base_pos: Vec2,
    pub time: f32,
    pub escape_timer: f32,
    pub finale_boom_timer: f32,
}

#[derive(Component)]
pub struct HelicopterRotor;

#[derive(Component)]
pub struct HelicopterRopeLadder;

pub fn spawn_barrel(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    commands.spawn((
        LevelEntity,
        ExplosiveBarrel {
            vel: Vec2::ZERO,
            fuse: None,
        },
        Sprite {
            image: sprites.barrel.clone(),
            custom_size: Some(Vec2::new(16.0, 16.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y, Z_PROPS),
    ));
}

pub fn spawn_bro_cage(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    // `pos` is the centre of the 2x2 cage footprint; the prefab origin sits at
    // upper-left (pos + (8,-8)). The composed prefab includes prisoner + bubble.
    let cage_center = Vec2::new(8.0, -8.0);
    let (image, offset, size) = match &sprites.l1.cage {
        Some(p) => (
            p.image.clone(),
            p.offset - cage_center,
            Vec2::new(33.0, 49.0),
        ),
        None => (
            sprites.cage_closed.clone(),
            Vec2::ZERO,
            Vec2::splat(TILE_SIZE * 2.0),
        ),
    };
    commands.spawn((
        LevelEntity,
        BroCage { freed: false },
        Sprite::from_image(image),
        // Keep the gameplay centre at `pos` and shift only the composed sprite
        // (prisoner + bubble extend above the 2x2 cage footprint).
        Anchor(-offset / size),
        Transform::from_xyz(pos.x, pos.y, Z_PROPS),
    ));
}

pub fn spawn_pure_evil(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    commands.spawn((
        LevelEntity,
        PureEvilTarget {
            hp: 18,
            alive: true,
            laughed: false,
            anim_t: 0.0,
        },
        Sprite {
            image: sprites.pure_evil_idle.clone(),
            flip_x: true,
            custom_size: Some(Vec2::new(24.0, 22.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y + 3.0, Z_ENEMIES + 0.5),
    ));
}

pub fn spawn_checkpoint(commands: &mut Commands, sprites: &GameSprites, map: &TileMap, pos: Vec2) {
    if let Some(pole) = &sprites.l1.flagpole {
        commands.spawn((
            LevelEntity,
            Sprite::from_image(pole.image.clone()),
            Transform::from_xyz(pos.x + pole.offset.x, pos.y + pole.offset.y, Z_PROPS),
        ));
        commands.spawn((
            LevelEntity,
            CheckpointFlag {
                activated: false,
                origin: pos,
                rise: 0.0,
                frame: 0,
                frame_t: 0.0,
            },
            Sprite {
                image: sprites.l1.flag_sheet.clone(),
                rect: Some(Rect::new(0.0, 0.0, 26.0, 32.0)),
                custom_size: Some(Vec2::new(26.0, 32.0)),
                ..default()
            },
            Transform::from_xyz(pos.x + 13.0, pos.y + 26.0 - 32.0, Z_PROPS + 0.1),
            Visibility::Hidden,
        ));
        return;
    }
    // Synthetic fallback when extracted prefab sprites are unavailable.
    let _ = map;
    let size = Vec2::new(FLAG_WIDTH as f32, FLAG_HEIGHT as f32);
    commands.spawn((
        LevelEntity,
        CheckpointFlag {
            activated: false,
            origin: pos,
            rise: 0.0,
            frame: 0,
            frame_t: 0.0,
        },
        Sprite {
            image: sprites.flag_down[0].clone(),
            custom_size: Some(size),
            ..default()
        },
        Anchor(Vec2::new(POLE_X as f32 / FLAG_WIDTH as f32 - 0.5, -0.5)),
        Transform::from_xyz(pos.x, pos.y - TILE_SIZE * 0.5, Z_PROPS),
    ));
}

pub fn spawn_helicopter(commands: &mut Commands, sprites: &GameSprites, lz_pos: Vec2) {
    let hover_pos = lz_pos + Vec2::new(0.0, 80.0);
    commands
        .spawn((
            LevelEntity,
            ExtractionHelicopter {
                base_pos: hover_pos,
                time: 0.0,
                escape_timer: 0.0,
                finale_boom_timer: 0.0,
            },
            Sprite {
                image: sprites.helicopter.clone(),
                custom_size: Some(Vec2::new(48.0, 24.0)),
                ..default()
            },
            Transform::from_xyz(hover_pos.x, hover_pos.y, Z_HELICOPTER),
        ))
        .with_children(|parent| {
            // Spinning top rotor blade
            parent.spawn((
                HelicopterRotor,
                Sprite {
                    image: sprites.rotor.clone(),
                    custom_size: Some(Vec2::new(48.0, 4.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 12.0, 0.5),
            ));
            // Hanging rope ladder the player jumps onto to win!
            parent.spawn((
                HelicopterRopeLadder,
                Sprite {
                    image: sprites.rope_ladder.clone(),
                    custom_size: Some(Vec2::new(12.0, 48.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, -32.0, -0.5),
            ));
        });
}

/// Updates barrel physics (falls if floor blown out, flies & tumbles when lit like a rocket),
/// fuses, smoke/fire trails, and chain-reaction explosions.
#[allow(clippy::too_many_arguments)]
pub fn update_barrels(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    level_world: Res<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    sprites: Res<GameSprites>,
    mut explosion_writer: MessageWriter<ExplosionEvent>,
    mut barrel_q: Query<(Entity, &mut ExplosiveBarrel, &mut Transform, &mut Sprite)>,
) {
    if hitstop.is_active() {
        return;
    }

    // Step barrel physics and fuse countdowns
    let dt = time.delta_secs().min(0.05);
    let half = Vec2::new(BARREL_HALF_W, BARREL_HALF_H);

    for (ent, mut barrel, mut tf, mut sprite) in &mut barrel_q {
        // Gravity & tilemap collision (so barrels fall into craters and fly across the map!)
        barrel.vel.y = (barrel.vel.y - GRAVITY * dt).max(-MAX_FALL_SPEED);
        let prev_vy = barrel.vel.y;
        let prev_vx = barrel.vel.x;
        let res = move_and_collide(
            &level_world.map,
            tf.translation.truncate(),
            barrel.vel,
            half,
            dt,
        );
        tf.translation.x = res.pos.x;
        tf.translation.y = res.pos.y;
        barrel.vel = res.vel;
        if res.on_ground {
            barrel.vel.x *= 0.82;
            // Hard drop or fast kick impact ignites barrel!
            if prev_vy < -220.0 {
                barrel.ignite_now();
            }
        }
        // Tumbling rotation & rocket smoke/spark trail when flying or burning!
        if barrel.vel.length() > 35.0 {
            tf.rotate_z(-barrel.vel.x.signum() * 11.0 * dt);
        }
        // Slamming a lit flying barrel into a fortress wall detonates it violently on impact!
        if barrel.fuse.is_some()
            && (res.hit_wall_left || res.hit_wall_right)
            && prev_vx.abs() > 80.0
        {
            barrel.fuse = Some(0.0);
        }
        if tf.translation.y < -32.0 {
            commands.entity(ent).despawn();
            continue;
        }

        if let Some(ref mut fuse) = barrel.fuse {
            let prev_tick = (*fuse * 28.0) as i32;
            *fuse -= dt;
            let cur_tick = (*fuse * 28.0) as i32;
            sprite.image = sprites.barrel_lit.clone();
            if cur_tick != prev_tick && *fuse > 0.0 {
                let bpos = tf.translation.truncate();
                spawn_smoke_puff(&mut commands, &sprites, bpos);
                spawn_burst_particles(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    bpos + Vec2::Y * 4.0,
                    3,
                    Color::srgb(1.0, 0.72, 0.18),
                    95.0,
                    0.22,
                );
            }
            if *fuse <= 0.0 {
                explosion_writer.write(ExplosionEvent {
                    center: tf.translation.truncate(),
                    radius: BARREL_BLAST_RADIUS,
                    damage: BARREL_BLAST_DAMAGE,
                    damages_actors: true,
                    stun: 0.0,
                    shake_intensity: 0.72,
                });
                commands.entity(ent).despawn();
            }
        }
    }
}

// Read every frame, even during hitstop. The fuse only ticks in update_barrels.
pub fn ignite_nearby_barrels(
    mut events: MessageReader<ExplosionEvent>,
    mut barrels: Query<(&mut ExplosiveBarrel, &Transform)>,
) {
    for blast in events.read() {
        for (mut barrel, transform) in &mut barrels {
            let bpos = transform.translation.truncate();
            let dist = bpos.distance(blast.center);
            if dist <= blast.radius + BARREL_HALF_W {
                let was_unlit = barrel.fuse.is_none();
                barrel.ignite_with_delay(BARREL_CHAIN_DELAY);
                // Blast wave kicks chain-ignited barrels spinning through the air!
                if was_unlit && dist > 2.0 {
                    let dir = (bpos - blast.center) / dist;
                    barrel.vel += Vec2::new(dir.x * 135.0, (dir.y * 80.0 + 115.0).max(90.0));
                }
            }
        }
    }
}

/// Reacts when explosions or stray gunfire hit decorative palms, bushes, background crates/drums,
/// rooftop banners, or the opening skull transport truck — turning the whole level into living chaos!
#[allow(clippy::too_many_arguments)]
pub fn update_destructible_props(
    mut commands: Commands,
    sprites: Res<GameSprites>,
    mut progress: ResMut<GameProgress>,
    mut explosions: MessageReader<ExplosionEvent>,
    proj_q: Query<(&Projectile, &Transform)>,
    mut prop_q: Query<(Entity, &mut DestructibleProp, &Transform, &mut Sprite)>,
) {
    let blasts: Vec<(Vec2, f32, i32)> = explosions
        .read()
        .filter(|e| e.damage > 0)
        .map(|e| (e.center, e.radius, e.damage))
        .collect();

    let shots: Vec<(Vec2, i32)> = proj_q
        .iter()
        .filter(|(p, _)| {
            !matches!(
                p.kind,
                ProjectileKind::Beacon | ProjectileKind::Tnt | ProjectileKind::TurkeyBomb
            )
        })
        .map(|(p, t)| (t.translation.truncate(), p.damage))
        .collect();

    if blasts.is_empty() && shots.is_empty() {
        return;
    }

    for (ent, mut prop, tf, mut sprite) in &mut prop_q {
        let pos = tf.translation.truncate();
        let half = prop.half_extents();
        let mut dmg_taken = 0;

        for &(center, radius, dmg) in &blasts {
            if pos.distance(center) <= radius + half.x.max(half.y) * 0.75 {
                dmg_taken += dmg.max(30);
            }
        }
        if dmg_taken == 0 {
            for &(spos, sdmg) in &shots {
                if aabb_overlaps(pos, half * 0.7, spos, Vec2::splat(3.0)) {
                    dmg_taken += (sdmg / 2).max(4);
                    break;
                }
            }
        }

        if dmg_taken == 0 {
            continue;
        }
        prop.hp -= dmg_taken;

        match prop.kind {
            DecorKind::PalmTall | DecorKind::PalmShort => {
                spawn_leaf_burst(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    pos + Vec2::Y * 14.0,
                    12,
                );
                if prop.hp <= 0 {
                    spawn_tile_debris(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        pos,
                        TileKind::Wood,
                        3,
                    );
                    commands.entity(ent).despawn();
                } else if !prop.damaged {
                    prop.damaged = true;
                    sprite.image = sprites.env.palm_burnt.clone();
                    sprite.rect = None;
                }
            }
            DecorKind::Bush => {
                spawn_leaf_burst(&mut commands, &sprites, &mut progress, pos, 8);
                if prop.hp <= 0 {
                    commands.entity(ent).despawn();
                } else if !prop.damaged {
                    prop.damaged = true;
                    sprite.image = sprites.env.bush_damaged.clone();
                    sprite.rect = None;
                }
            }
            DecorKind::SpawnTruck => {
                // Shower of metallic sparks & shrapnel off the armored transport truck
                for _ in 0..4 {
                    commands.spawn((
                        LevelEntity,
                        PhysicsDebris {
                            vel: Vec2::new(
                                progress.range_f32(-140.0, 140.0),
                                progress.range_f32(80.0, 210.0),
                            ),
                            gravity_scale: 0.9,
                            restitution: 0.45,
                            friction: 0.65,
                            angular_vel: progress.range_f32(-16.0, 16.0),
                            age: 0.0,
                            max_age: 4.5,
                            settled: false,
                            leaves_blood: false,
                            half_h: 2.0,
                        },
                        Sprite {
                            image: sprites.vfx.shrapnel_metal.clone(),
                            custom_size: Some(Vec2::splat(4.5)),
                            ..default()
                        },
                        Transform::from_translation(pos.extend(crate::constants::Z_FX + 0.5)),
                    ));
                }
                if !prop.damaged && prop.hp <= 45 {
                    prop.damaged = true;
                    sprite.image = sprites.env.spawn_truck_wrecked.clone();
                    spawn_smoke_puff(&mut commands, &sprites, pos + Vec2::Y * 10.0);
                }
            }
            DecorKind::BgCrate
            | DecorKind::OutpostBanner
            | DecorKind::SignPost
            | DecorKind::SkullSpike => {
                if prop.hp <= 0 {
                    spawn_tile_debris(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        pos,
                        TileKind::Wood,
                        2,
                    );
                    commands.entity(ent).despawn();
                }
            }
            DecorKind::BgDrums => {
                if prop.hp <= 0 {
                    spawn_tile_debris(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        pos,
                        TileKind::Stone,
                        2,
                    );
                    commands.entity(ent).despawn();
                }
            }
        }
    }
}

/// Frees a Bro Cage: +1 life, immediately switches player to another random bro, fanfare & banner!
#[allow(clippy::too_many_arguments)]
pub fn rescue_bro_cage(
    commands: &mut Commands,
    cage: &mut BroCage,
    cage_sprite: &mut Sprite,
    cage_pos: Vec2,
    progress: &mut GameProgress,
    shake: &mut ScreenShake,
    sprites: &GameSprites,
    sounds: &SoundBank,
) {
    if cage.freed || progress.lives == 0 {
        return;
    }
    cage.freed = true;
    cage_sprite.image = match &sprites.l1.cage_broken {
        Some(p) => p.image.clone(),
        None => sprites.cage_broken.clone(),
    };

    progress.lives += 1;
    progress.bros_rescued += 1;
    progress.score += 500;

    // Immediately switch to a different random bro!
    let new_bro = progress.switch_bro();
    progress.show_banner(
        format!("{} JOINED!", new_bro.name()),
        format!("+1 LIFE  |  {}", new_bro.subtitle()),
        Color::srgb(0.35, 1.0, 0.55),
    );

    // Patriotic confetti/sparks burst
    spawn_burst_particles(
        commands,
        sprites,
        progress,
        cage_pos,
        14,
        Color::srgb(1.0, 0.9, 0.25),
        125.0,
        0.55,
    );
    spawn_burst_particles(
        commands,
        sprites,
        progress,
        cage_pos,
        10,
        Color::srgb(0.3, 0.75, 1.0),
        115.0,
        0.5,
    );
    sounds.play(commands, sounds.rescue.clone(), 0.58);
    shake.add_trauma(0.25);
}

/// Activates checkpoint flag when the player runs past it.
pub fn update_checkpoints(
    mut commands: Commands,
    time: Res<Time>,
    mut progress: ResMut<GameProgress>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
    player_q: Query<&Transform, With<Player>>,
    mut flag_q: Query<
        (
            &mut CheckpointFlag,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        Without<Player>,
    >,
) {
    let Ok(ptf) = player_q.single() else {
        return;
    };
    let ppos = ptf.translation.truncate();
    let dt = time.delta_secs().min(0.0334);

    for (mut flag, mut tf, mut sprite, mut vis) in &mut flag_q {
        let origin = flag.origin;
        if !flag.activated
            && aabb_overlaps(
                ppos,
                Vec2::new(PLAYER_HALF_W, PLAYER_HALF_H),
                origin + Vec2::Y * 4.0,
                Vec2::new(12.0, 16.0),
            )
        {
            flag.activated = true;
            flag.rise = 0.0;
            flag.frame = 0;
            flag.frame_t = 0.0;
            *vis = Visibility::Visible;
            progress.checkpoint_pos = origin;
            progress.checkpoint_reached = true;
            progress.special_charges = (progress.special_charges + 1).min(3);
            progress.score += 250;
            progress.show_banner(
                "CHECKPOINT!",
                "RESPAWN POINT SAVED",
                Color::srgb(0.45, 0.85, 1.0),
            );
            spawn_burst_particles(
                &mut commands,
                &sprites,
                &mut progress,
                origin + Vec2::Y * 20.0,
                14,
                Color::srgb(1.0, 0.3, 0.3),
                100.0,
                0.45,
            );
            sounds.play(&mut commands, sounds.checkpoint.clone(), 0.5);
        }
        if flag.activated {
            flag.frame_t += dt;
            while flag.frame_t > 0.027 {
                flag.frame_t -= 0.027;
                flag.frame = (flag.frame + 1) % 33;
            }
            sprite.rect = Some(Rect::new(
                (flag.frame * 26) as f32,
                0.0,
                ((flag.frame + 1) * 26) as f32,
                32.0,
            ));
            flag.rise = (flag.rise + 130.0 * dt / 32.0).min(1.0);
            tf.translation.x = origin.x + 13.0;
            tf.translation.y = origin.y + 26.0 - 32.0 * (1.0 - flag.rise);
        }
    }
}

/// Updates the iconic rooftop Devil / Evil General (`PureEvilTarget`):
/// taunts the player when nearby, takes damage from player shots/melee/explosions, and unlocks
/// the rescue helicopter on death!
#[allow(clippy::too_many_arguments)]
pub fn update_pure_evil(
    mut commands: Commands,
    time: Res<Time>,
    mut progress: ResMut<GameProgress>,
    mut shake: ResMut<ScreenShake>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
    mut explosions: MessageReader<ExplosionEvent>,
    player_q: Query<&Transform, With<Player>>,
    mut evil_q: Query<(Entity, &mut PureEvilTarget, &Transform, &mut Sprite)>,
    proj_q: Query<(Entity, &Projectile, &Transform)>,
    slash_q: Query<&MeleeSlash>,
) {
    let dt = time.delta_secs().min(0.05);
    let blasts: Vec<(Vec2, f32, i32)> = explosions
        .read()
        .filter(|e| e.damages_actors)
        .map(|e| (e.center, e.radius, e.damage))
        .collect();
    let player_pos = player_q.single().ok().map(|t| t.translation.truncate());

    for (ent, mut evil, tf, mut sprite) in &mut evil_q {
        if !evil.alive {
            continue;
        }
        evil.anim_t += dt;
        let pos = tf.translation.truncate();

        // Face player & cackle when player climbs up near the rooftop objective
        if let Some(ppos) = player_pos {
            sprite.flip_x = ppos.x < pos.x;
            if !evil.laughed && ppos.distance(pos) <= 155.0 {
                evil.laughed = true;
                sounds.play(&mut commands, sounds.satan_laugh.clone(), 0.58);
            }
        }
        let taunt_frame = ((evil.anim_t * 4.5) as usize).is_multiple_of(2);
        sprite.image = if taunt_frame {
            sprites.pure_evil_idle.clone()
        } else {
            sprites.pure_evil_taunt.clone()
        };

        // 1. Check friendly projectile hits
        let half = Vec2::new(10.0, 12.0);
        for (pent, proj, ptf) in &proj_q {
            if matches!(
                proj.kind,
                ProjectileKind::EnemyBullet | ProjectileKind::EnemyGrenade
            ) {
                continue;
            }
            if aabb_overlaps(pos, half, ptf.translation.truncate(), Vec2::splat(6.0)) {
                evil.hp -= proj.damage.max(10);
                if proj.bounces == 0
                    && !matches!(
                        proj.kind,
                        ProjectileKind::Flame
                            | ProjectileKind::Shockwave
                            | ProjectileKind::BrotildaWave
                            | ProjectileKind::Chakram
                            | ProjectileKind::Bomerang
                    )
                {
                    commands.entity(pent).despawn();
                }
            }
        }

        // 2. Check active melee slashes
        for slash in &slash_q {
            if aabb_overlaps(pos, half, slash.pos, slash.half_extents + Vec2::splat(4.0)) {
                evil.hp -= slash.damage.max(20);
            }
        }

        // 3. Check explosions
        for &(center, radius, dmg) in &blasts {
            if pos.distance(center) <= radius + 16.0 {
                evil.hp -= dmg.max(40);
            }
        }

        if evil.hp <= 0 {
            evil.alive = false;
            commands.entity(ent).despawn();
            progress.kills += 1;
            progress.score += 750;
            progress.show_banner(
                "DEVIL SLAIN!",
                "CHOPPER INBOUND  |  GET TO THE LADDER!",
                Color::srgb(1.0, 0.35, 0.25),
            );
            spawn_blood_splatter(&mut commands, &sprites, &mut progress, pos);
            spawn_burst_particles(
                &mut commands,
                &sprites,
                &mut progress,
                pos,
                16,
                Color::srgb(1.0, 0.42, 0.16),
                165.0,
                0.48,
            );
            sounds.play(&mut commands, sounds.satan_death.clone(), 0.7);
            sounds.play(&mut commands, sounds.gib_splat.clone(), 0.55);
            shake.add_trauma(0.55);
        }
    }
}

pub fn spin_rotor(time: Res<Time>, mut rotor: Single<&mut Transform, With<HelicopterRotor>>) {
    rotor.scale.x = (time.elapsed_secs() * 34.0).sin().abs().max(0.18);
}

/// Animates the extraction helicopter, detects rope-ladder grab, and plays the explosive escape finale!
#[allow(clippy::too_many_arguments)]
pub fn update_helicopter(
    mut commands: Commands,
    time: Res<Time>,
    state: Res<State<GameState>>,
    mut next_state: ResMut<NextState<GameState>>,
    mut progress: ResMut<GameProgress>,
    mut explosion_writer: MessageWriter<ExplosionEvent>,
    sounds: Res<SoundBank>,
    mut heli_q: Query<(&mut ExtractionHelicopter, &mut Transform)>,
    boss_q: Query<&ArmoredBoss>,
    evil_q: Query<&PureEvilTarget>,
    mut rotor_audio_q: Query<(Entity, Option<&mut AudioSink>), With<HelicopterRotorAudio>>,
    mut player_q: Query<(&mut Player, &mut Transform), Without<ExtractionHelicopter>>,
) {
    let dt = time.delta_secs().min(0.05);

    let Ok((mut heli, mut htf)) = heli_q.single_mut() else {
        return;
    };
    heli.time += dt;

    let objective_locked = boss_q.iter().any(|b| !b.is_dead()) || evil_q.iter().any(|e| e.alive);

    // Compute rotor hum volume based on distance to player (or full during VictorySequence)
    let master_sfx = sounds.sfx_volume();
    let rotor_vol = if master_sfx <= 0.005 || objective_locked {
        0.0
    } else if *state.get() == GameState::VictorySequence {
        0.34 * master_sfx
    } else if let Ok((_, ptf)) = player_q.single() {
        let dist = ptf
            .translation
            .truncate()
            .distance(htf.translation.truncate());
        (1.0 - dist / 260.0).clamp(0.0, 1.0) * 0.28 * master_sfx
    } else {
        0.0
    };

    if rotor_vol > 0.01 {
        if let Ok((_, sink)) = rotor_audio_q.single_mut() {
            if let Some(mut s) = sink {
                s.set_volume(Volume::Linear(rotor_vol));
            }
        } else {
            commands.spawn((
                LevelEntity,
                HelicopterRotorAudio,
                AudioPlayer::new(sounds.heli_loop.clone()),
                PlaybackSettings {
                    mode: PlaybackMode::Loop,
                    volume: Volume::Linear(rotor_vol),
                    ..default()
                },
            ));
        }
    } else {
        for (ent, _) in &rotor_audio_q {
            commands.entity(ent).despawn();
        }
    }

    if *state.get() == GameState::Playing {
        // Stay safely high above the battlefield while the boss or rooftop Devil still guards the LZ;
        // once destroyed, swoop smoothly into extraction hover!
        let target_y = if objective_locked {
            heli.base_pos.y + 84.0
        } else {
            heli.base_pos.y
        } + (heli.time * 3.2).sin() * 4.0;
        htf.translation.y = htf.translation.y.lerp(target_y, (6.0 * dt).min(1.0));

        if !objective_locked && let Ok((mut player, ptf)) = player_q.single_mut() {
            let rope_center = htf.translation.truncate() + Vec2::new(0.0, -32.0);
            if !player.on_ground
                && progress.lives > 0
                && aabb_overlaps(
                    ptf.translation.truncate(),
                    Vec2::new(PLAYER_HALF_W, PLAYER_HALF_H),
                    rope_center,
                    Vec2::new(12.0, 26.0),
                )
            {
                // Grabbed the rope ladder! Start epic extraction escape!
                heli.escape_timer = 2.6;
                heli.finale_boom_timer = 0.05;
                player.climbing_rope = true;
                player.vel = Vec2::ZERO;
                progress.score += 1000;
                progress.show_banner(
                    "LIFT OFF!",
                    "LEAVING THE DROP ZONE",
                    Color::srgb(1.0, 0.9, 0.3),
                );
                sounds.play(&mut commands, sounds.victory.clone(), 0.65);
                next_state.set(GameState::VictorySequence);
            }
        }
    } else if *state.get() == GameState::VictorySequence {
        // Chopper climbs away into the sky while celebratory explosions erupt behind the base!
        htf.translation.x += 92.0 * dt;
        htf.translation.y += 58.0 * dt;
        htf.rotation = Quat::from_rotation_z(-0.08);

        if let Ok((_player, mut ptf)) = player_q.single_mut() {
            ptf.translation.x = htf.translation.x;
            ptf.translation.y = htf.translation.y - 34.0;
        }

        heli.finale_boom_timer -= dt;
        if heli.finale_boom_timer <= 0.0 {
            heli.finale_boom_timer = 0.22;
            let ox = progress.range_f32(-150.0, -25.0);
            let oy = progress.range_f32(-65.0, -15.0);
            let boom_pos = heli.base_pos + Vec2::new(ox, oy);
            explosion_writer.write(ExplosionEvent {
                center: boom_pos,
                radius: 42.0,
                damage: 100,
                damages_actors: false,
                stun: 0.0,
                shake_intensity: 0.55,
            });
        }

        heli.escape_timer -= dt;
        if heli.escape_timer <= 0.0 {
            next_state.set(GameState::Victory);
        }
    }
}
