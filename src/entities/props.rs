use bevy::prelude::*;

use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    BARREL_BLAST_DAMAGE, BARREL_BLAST_RADIUS, BARREL_CHAIN_DELAY, BARREL_HALF_H, BARREL_HALF_W,
    GRAVITY, MAX_FALL_SPEED, PLAYER_HALF_H, PLAYER_HALF_W, TILE_SIZE, Z_HELICOPTER, Z_PROPS,
};
use crate::entities::boss::ArmoredBoss;
use crate::entities::bro::Player;
use crate::entities::enemy::Enemy;
use crate::game_state::{ExplosionEvent, GameProgress, GameState, LevelEntity};
use crate::juice::{Hitstop, ScreenShake, spawn_burst_particles};
use crate::world::LevelWorld;
use crate::world::levels::EnemySpawnKind;
use crate::world::physics::{aabb_overlaps, move_and_collide};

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
}

#[derive(Component)]
pub struct BroCage {
    pub freed: bool,
}

#[derive(Component)]
pub struct CheckpointFlag {
    pub activated: bool,
}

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
    commands.spawn((
        LevelEntity,
        BroCage { freed: false },
        Sprite {
            image: sprites.cage_closed.clone(),
            custom_size: Some(Vec2::new(18.0, 18.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y + 1.0, Z_PROPS),
    ));
}

pub fn spawn_checkpoint(commands: &mut Commands, sprites: &GameSprites, pos: Vec2) {
    commands.spawn((
        LevelEntity,
        CheckpointFlag { activated: false },
        Sprite {
            image: sprites.flag_down.clone(),
            custom_size: Some(Vec2::new(16.0, 24.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y + 4.0, Z_PROPS),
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

/// Updates barrel physics (falls if floor blown out), fuses, and chain-reaction explosions.
pub fn update_barrels(
    mut commands: Commands,
    time: Res<Time>,
    hitstop: Res<Hitstop>,
    level_world: Res<LevelWorld>,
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
        // Gravity & tilemap collision (so barrels fall into craters!)
        barrel.vel.y = (barrel.vel.y - GRAVITY * dt).max(-MAX_FALL_SPEED);
        let prev_vy = barrel.vel.y;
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
            barrel.vel.x *= 0.8;
            // Hard drop or fast kick impact ignites barrel!
            if prev_vy < -220.0 {
                barrel.ignite_now();
            }
        }
        if tf.translation.y < -32.0 {
            commands.entity(ent).despawn();
            continue;
        }

        if let Some(ref mut fuse) = barrel.fuse {
            *fuse -= dt;
            sprite.image = sprites.barrel_lit.clone();
            if *fuse <= 0.0 {
                explosion_writer.write(ExplosionEvent {
                    center: tf.translation.truncate(),
                    radius: BARREL_BLAST_RADIUS,
                    damage: BARREL_BLAST_DAMAGE,
                    damages_actors: true,
                    stun: 0.0,
                    shake_intensity: 0.68,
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
            if transform.translation.truncate().distance(blast.center)
                <= blast.radius + BARREL_HALF_W
            {
                barrel.ignite_with_delay(BARREL_CHAIN_DELAY);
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
    cage_sprite.image = sprites.cage_broken.clone();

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
    mut progress: ResMut<GameProgress>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
    player_q: Query<&Transform, With<Player>>,
    mut flag_q: Query<(&mut CheckpointFlag, &Transform, &mut Sprite)>,
) {
    let Ok(ptf) = player_q.single() else {
        return;
    };
    let ppos = ptf.translation.truncate();

    for (mut flag, ftf, mut sprite) in &mut flag_q {
        if flag.activated {
            continue;
        }
        if aabb_overlaps(
            ppos,
            Vec2::new(PLAYER_HALF_W, PLAYER_HALF_H),
            ftf.translation.truncate(),
            Vec2::new(12.0, 16.0),
        ) {
            flag.activated = true;
            sprite.image = sprites.flag_up.clone();
            progress.checkpoint_pos = ftf.translation.truncate() + Vec2::new(0.0, 4.0);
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
                ftf.translation.truncate() + Vec2::new(0.0, 8.0),
                14,
                Color::srgb(1.0, 0.3, 0.3),
                100.0,
                0.45,
            );
            sounds.play(&mut commands, sounds.checkpoint.clone(), 0.5);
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
    mut player_q: Query<(&mut Player, &mut Transform), Without<ExtractionHelicopter>>,
) {
    let dt = time.delta_secs().min(0.05);

    let Ok((mut heli, mut htf)) = heli_q.single_mut() else {
        return;
    };
    heli.time += dt;

    let boss_alive = boss_q.iter().any(|b| !b.is_dead());

    if *state.get() == GameState::Playing {
        // Stay safely high above the battlefield while the boss still guards the LZ;
        // once destroyed, descend smoothly into extraction hover!
        let target_y = if boss_alive {
            heli.base_pos.y + 62.0
        } else {
            heli.base_pos.y
        } + (heli.time * 3.2).sin() * 4.0;
        htf.translation.y = htf.translation.y.lerp(target_y, (6.0 * dt).min(1.0));

        if !boss_alive && let Ok((mut player, ptf)) = player_q.single_mut() {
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
