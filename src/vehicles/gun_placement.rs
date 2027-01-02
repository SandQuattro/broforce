//! Mounted sandbag chaingun emplacements (`MookGunplacement`,
//! `MookGunplacementAI`, `TankChaingun`): placed by `DoodadType.Mook` variation
//! `13` (`activeTheme.sandbag`), manned by a trooper who fires 25-round
//! chaingun streams and is knocked out by melee or rear shots.

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    BlindPulse, DoodadSprites, EnemyBullet, HeroPlace, MookKind, ThrownMook, Z_ENEMY,
    spawn_mook_with_vel,
};
use crate::flame_worm::enemy_step;
use crate::parallax::ParallaxCamera;
use crate::player::bros::damage_ground_range;
use crate::player::{Bullet, Explosion, Player, PlayerFeedback, StrikeBox, end_shot, shot_half};
use crate::terrain::{TerrainGrid, standing_on_solid};
use crate::vehicles::{GRAVITY, OUT_OF_MAP, is_near};
use crate::vfx::{VfxEvent, emit_vfx};

const HEALTH: i32 = 25;
const BASE_CELL: Vec2 = Vec2::splat(32.0);
const BASE_OFFSET: Vec2 = Vec2::new(0.0, 16.0);
const GUN_CELL: Vec2 = Vec2::new(64.0, 32.0);
/// `Mook_Gun_Placement`: root faces left (`facing = -1`), so driver at local
/// `(-6, 6) + (0, 15)` flips to `(+6, 21)`, and `MinigunForeground` at local
/// `(-6, 15) + (-1 * -24, 6)` flips to `(-18, 21)`.
const DRIVER_LOCAL: Vec2 = Vec2::new(6.0, 5.0);
const GUN_LOCAL: Vec2 = Vec2::new(-18.0, 5.0);
const DRIVER_ROW: f32 = 12.0; // `lowerLeftPixel = (0, 416)` in `mook2_anim` (`32x32`).
/// `BoxCollider`: `center = (0, 12)`, `size = (16, 24)`.
const HIT_CENTER: Vec2 = Vec2::new(0.0, 12.0);
const HIT_HALF: Vec2 = Vec2::new(8.0, 12.0);
/// `MookGunplacementAI`: `sightRangeX = 250`, `sightRangeY = 150`.
const SIGHT: Vec2 = Vec2::new(250.0, 150.0);
const ACTIVE_MARGIN: Vec2 = Vec2::new(260.0, 160.0);
const DELAY_BETWEEN_FIRING: f32 = 0.3;
/// `TankChaingun`: `chainGunFireLimit = 25`, `chaingunFiringFrameCount = 4`,
/// `chaingunFiringWindupSpins = 1`, `fireOffset = (39, 4)`, `bulletSpreadYI = 50`.
const FIRE_LIMIT: u32 = 25;
const FRAME_COUNT: usize = 4;
const WINDUP_FRAMES: usize = 4;
const WINDDOWN_FRAMES: usize = 4;
const FIRE_FRAME_RATE: f32 = 0.0175;
const FIRE_COOLDOWN: f32 = 1.1;
const BULLET_SPEED: f32 = 450.0;
const BULLET_LIFE: f32 = 0.6;
const BULLET_SPREAD_Y: f32 = 50.0;
/// Muzzle world offset from feet when facing left: `(+6 - 39, +15 + 4)`.
const MUZZLE_OFFSET: Vec2 = Vec2::new(-33.0, 19.0);

#[derive(Component)]
pub struct GunPlacementDriver;

#[derive(Component)]
pub struct GunPlacementGun;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GunPhase {
    Idle,
    Windup,
    Firing,
    Winddown,
}

#[derive(Component, Debug, Clone)]
pub struct MookGunplacement {
    pub hp: i32,
    pub dead: bool,
    pub facing: f32,
    pub mook_killed: bool,
    pub alerted: bool,
    pub stun: f32,
    vel_y: f32,
    wait_timer: f32,
    fire_cooldown: f32,
    phase: GunPhase,
    frame: usize,
    frame_counter: f32,
    shots_fired: u32,
    winddown_count: usize,
    blind_star_timer: f32,
    pub driver: Option<Entity>,
    pub gun: Option<Entity>,
}

impl Default for MookGunplacement {
    fn default() -> Self {
        Self {
            hp: HEALTH,
            dead: false,
            facing: -1.0,
            mook_killed: false,
            alerted: false,
            stun: 0.0,
            vel_y: 0.0,
            wait_timer: 0.0,
            fire_cooldown: 0.0,
            phase: GunPhase::Idle,
            frame: 0,
            frame_counter: 0.0,
            shots_fired: 0,
            winddown_count: 0,
            blind_star_timer: 0.0,
            driver: None,
            gun: None,
        }
    }
}

impl MookGunplacement {
    pub fn feet(tf: &Transform) -> Vec2 {
        tf.translation.truncate() - BASE_OFFSET
    }

    fn hit_box(&self, feet: Vec2) -> (Vec2, Vec2) {
        (feet + HIT_CENTER, HIT_HALF)
    }

    fn base_col(&self) -> usize {
        if self.hp <= HEALTH / 2 { 1 } else { 0 }
    }

    fn gun_col(&self) -> usize {
        match self.phase {
            GunPhase::Idle => 0,
            GunPhase::Windup | GunPhase::Winddown => self.frame % FRAME_COUNT,
            GunPhase::Firing => FRAME_COUNT + (self.frame % FRAME_COUNT),
        }
    }
}

fn base_rect(col: usize) -> Rect {
    let x = col as f32 * BASE_CELL.x;
    Rect::new(x, 0.0, x + BASE_CELL.x, BASE_CELL.y)
}

fn gun_rect(col: usize) -> Rect {
    let x = col as f32 * GUN_CELL.x;
    Rect::new(x, 0.0, x + GUN_CELL.x, GUN_CELL.y)
}

pub fn spawn_gun_placement(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    z: f32,
) -> Entity {
    let driver = commands
        .spawn((
            GunPlacementDriver,
            Sprite {
                image: sprites.mook_body.clone(),
                rect: Some(Rect::new(
                    0.0,
                    DRIVER_ROW * 32.0,
                    32.0,
                    (DRIVER_ROW + 1.0) * 32.0,
                )),
                custom_size: Some(Vec2::splat(32.0)),
                flip_x: true,
                ..default()
            },
            Transform::from_translation(DRIVER_LOCAL.extend(0.01)),
        ))
        .id();
    let gun = commands
        .spawn((
            GunPlacementGun,
            Sprite {
                image: sprites.gun_placement_gun.clone(),
                rect: Some(gun_rect(0)),
                custom_size: Some(GUN_CELL),
                ..default()
            },
            Transform::from_translation(GUN_LOCAL.extend(0.02)),
        ))
        .id();
    let placement = MookGunplacement {
        driver: Some(driver),
        gun: Some(gun),
        ..default()
    };
    commands
        .spawn((
            placement,
            Sprite {
                image: sprites.gun_placement.clone(),
                rect: Some(base_rect(0)),
                custom_size: Some(BASE_CELL),
                flip_x: true,
                ..default()
            },
            Transform::from_translation((feet + BASE_OFFSET).extend(z)),
        ))
        .add_children(&[driver, gun])
        .id()
}

fn eject_driver(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    placement: &mut MookGunplacement,
    feet: Vec2,
    drivers: &mut Query<&mut Visibility, With<GunPlacementDriver>>,
) {
    if placement.mook_killed {
        return;
    }
    placement.mook_killed = true;
    placement.alerted = false;
    placement.phase = GunPhase::Idle;
    if let Some(driver_e) = placement.driver
        && let Ok(mut vis) = drivers.get_mut(driver_e)
    {
        *vis = Visibility::Hidden;
    }
    if let Some(sprites) = sprites {
        let dir = placement.facing;
        let at = feet + Vec2::new(-dir * 8.0, 14.0);
        let vel = Vec2::new(-dir * 70.0, 100.0);
        let mook = spawn_mook_with_vel(commands, sprites, at, vel, MookKind::Regular, false, true);
        commands.entity(mook).insert(ThrownMook::leaping());
    }
}

/// Applies bullets, melees, explosions, and flashes to `MookGunplacement`s.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_gun_placements(
    mut commands: Commands,
    time: Res<Time>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    blind_msgs: Option<Res<Messages<BlindPulse>>>,
    mut seen_booms: Local<MessageCursor<Explosion>>,
    mut seen_blinds: Local<MessageCursor<BlindPulse>>,
    shots: Query<(Entity, &Bullet, &Transform, Option<&StrikeBox>)>,
    mut placements: Query<(Entity, &mut MookGunplacement, &Transform)>,
    mut drivers: Query<&mut Visibility, With<GunPlacementDriver>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let booms: Vec<Explosion> = fb
        .booms
        .as_deref()
        .map(|b| seen_booms.read(b).copied().collect())
        .unwrap_or_default();
    let blinds: Vec<BlindPulse> = blind_msgs
        .as_deref()
        .map(|b| seen_blinds.read(b).copied().collect())
        .unwrap_or_default();

    for (entity, mut gp, tf) in &mut placements {
        if gp.dead {
            continue;
        }
        let feet = MookGunplacement::feet(tf);
        let (center, half) = gp.hit_box(feet);

        for pulse in &blinds {
            if !gp.mook_killed && pulse.pos.distance(center) <= pulse.reach + half.x {
                gp.stun = gp.stun.max(9.0);
                gp.alerted = true;
            }
        }

        for (shot_e, bullet, stf, strike) in &shots {
            let from = stf.translation.truncate();
            let hit = if let Some(sb) = strike {
                (from - center).abs().cmple(half + sb.half).all()
            } else {
                let reach = shot_half(&bullet.def);
                let way = bullet.vel * dt;
                let steps = (way.length() / 4.0).ceil().max(1.0) as usize;
                (0..=steps).any(|i| {
                    let at = from + way * (i as f32 / steps as f32);
                    (at - center).abs().cmple(half + reach).all()
                })
            };
            if !hit {
                continue;
            }
            let is_melee = strike.is_some() || bullet.def.sprite.is_none();
            // Facing left (`-1`): a shot traveling left (`vel.x < 0`) hits from behind!
            let from_behind = !is_melee && bullet.vel.x * gp.facing > 0.0;
            let mut dmg = bullet.def.damage.max(1);
            if from_behind {
                dmg *= 2;
            }
            if is_melee || from_behind {
                eject_driver(
                    &mut commands,
                    sprites.as_deref(),
                    &mut gp,
                    feet,
                    &mut drivers,
                );
            }
            gp.hp -= dmg;
            emit_sfx(&mut fb.sfx, Sfx::TileBreakStone);
            emit_vfx(&mut fb.vfx, VfxEvent::BarrelSparks { pos: from });
            if let Some(sb) = strike {
                if let Some(strikes) = fb.strikes.as_deref_mut() {
                    strikes.hits.push(sb.hit(entity, from, HEALTH));
                }
            } else {
                let (sfx, vfx) = (&mut fb.sfx, &mut fb.vfx);
                end_shot(&mut commands, sfx, vfx, shot_e, bullet, from);
            }
        }

        for boom in &booms {
            if boom.pos.distance(center) <= boom.radius + half.x {
                gp.hp -= boom.damage;
            }
        }
    }
}

/// Steps `MookGunplacementAI`, `TankChaingun`, gravity, and death bursts.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_gun_placements(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<MookGunplacement>)>,
    mut fb: PlayerFeedback,
    mut placements: Query<
        (Entity, &mut MookGunplacement, &mut Transform, &mut Sprite),
        (Without<Player>, Without<GunPlacementGun>),
    >,
    mut guns: Query<&mut Sprite, (With<GunPlacementGun>, Without<MookGunplacement>)>,
    mut drivers: Query<&mut Visibility, With<GunPlacementDriver>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let heroes = hero.all_feet();
    for (entity, mut gp, mut tf, mut sprite) in &mut placements {
        if gp.dead {
            continue;
        }
        let mut feet = MookGunplacement::feet(&tf);

        if gp.hp <= 0 || feet.y < OUT_OF_MAP {
            gp.dead = true;
            eject_driver(
                &mut commands,
                sprites.as_deref(),
                &mut gp,
                feet,
                &mut drivers,
            );
            emit_sfx(&mut fb.sfx, Sfx::Explosion);
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::BarrelSparks {
                    pos: feet + Vec2::Y * 12.0,
                },
            );
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::FlamePuff {
                    pos: feet + Vec2::Y * 8.0,
                },
            );
            commands.entity(entity).try_despawn();
            continue;
        }

        // Gravity if support blocks below are destroyed (`GetGroundHeight` +
        // `CheckCrushGroundWhenStanding`).
        let left_ground = standing_on_solid(&grid, Vec2::new(feet.x - 6.0, feet.y), 0.5);
        let right_ground = standing_on_solid(&grid, Vec2::new(feet.x + 6.0, feet.y), 0.5);
        if left_ground || right_ground {
            if !left_ground || !right_ground {
                damage_ground_range(&mut grid, &mut fb, feet - Vec2::Y * 8.0, 12.0, 20);
            }
            gp.vel_y = 0.0;
        } else {
            gp.vel_y = (gp.vel_y - GRAVITY * dt).max(-400.0);
            feet.y += gp.vel_y * dt;
            if standing_on_solid(&grid, feet, 6.0) {
                let row = ((feet.y - 0.5 + 8.0) / 16.0).floor() as i32;
                feet.y = row as f32 * 16.0 + 8.0;
                gp.vel_y = 0.0;
            }
            tf.translation.y = feet.y + BASE_OFFSET.y;
        }

        if cameras
            .single()
            .is_ok_and(|view| !is_near(view, feet, ACTIVE_MARGIN))
        {
            continue;
        }

        if gp.stun > 0.0 {
            gp.stun = (gp.stun - dt).max(0.0);
            gp.blind_star_timer += dt;
            if gp.blind_star_timer >= 0.5 {
                gp.blind_star_timer -= 0.5;
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::BarrelSparks {
                        pos: feet + Vec2::Y * 27.0,
                    },
                );
            }
        }

        let sees_hero = heroes.iter().any(|h| {
            let dx = (h.x - feet.x) * gp.facing;
            let dy = (h.y - (feet.y + 17.0)).abs();
            (0.0..=SIGHT.x).contains(&dx) && dy <= SIGHT.y
        });
        if !gp.mook_killed && sees_hero && !gp.alerted {
            gp.alerted = true;
            gp.wait_timer = DELAY_BETWEEN_FIRING;
            emit_sfx(&mut fb.sfx, Sfx::MookAlert);
        }

        if gp.fire_cooldown > 0.0 {
            gp.fire_cooldown = (gp.fire_cooldown - dt).max(0.0);
        }

        // `MookGunplacement.CanFire`: `!mookKilled && stunTime <= 0f`.
        let active_fire = !gp.mook_killed && gp.alerted && gp.stun <= 0.0 && sees_hero;

        if gp.phase == GunPhase::Idle {
            if active_fire && gp.fire_cooldown <= 0.0 {
                gp.wait_timer -= dt;
                if gp.wait_timer <= 0.0 {
                    gp.phase = GunPhase::Windup;
                    gp.frame = 0;
                    gp.frame_counter = 0.0;
                    gp.shots_fired = 0;
                    gp.winddown_count = 0;
                    emit_sfx(&mut fb.sfx, Sfx::MinigunWindup);
                }
            }
        } else if gp.mook_killed || gp.stun > 0.0 {
            gp.phase = GunPhase::Idle;
        } else {
            gp.frame_counter += dt;
            let rate = match gp.phase {
                GunPhase::Windup => {
                    let rem = WINDUP_FRAMES.saturating_sub(gp.frame) as f32;
                    0.015 + (rem / WINDUP_FRAMES as f32) * 0.05
                }
                GunPhase::Firing => FIRE_FRAME_RATE,
                GunPhase::Winddown => {
                    let rem = WINDDOWN_FRAMES.saturating_sub(gp.winddown_count) as f32;
                    0.015 + (1.0 - rem / WINDDOWN_FRAMES as f32) * 0.05
                }
                GunPhase::Idle => 1.0,
            };
            while gp.frame_counter >= rate && gp.phase != GunPhase::Idle {
                gp.frame_counter -= rate;
                gp.frame += 1;
                match gp.phase {
                    GunPhase::Windup => {
                        if gp.frame == 1 {
                            emit_vfx(
                                &mut fb.vfx,
                                VfxEvent::RedWarningDiamond {
                                    pos: feet + MUZZLE_OFFSET + Vec2::Y * 3.0,
                                    vel: Vec2::ZERO,
                                },
                            );
                        }
                        if gp.frame >= WINDUP_FRAMES {
                            gp.phase = GunPhase::Firing;
                        }
                    }
                    GunPhase::Firing => {
                        if gp.frame.is_multiple_of(FRAME_COUNT) {
                            let muzzle = feet + MUZZLE_OFFSET;
                            let spread = (((gp.shots_fired as f32 * 37.0 + feet.x).sin()) * 0.5)
                                * BULLET_SPREAD_Y;
                            if let Some(sprites) = sprites.as_deref() {
                                commands.spawn((
                                    EnemyBullet {
                                        vel: Vec2::new(gp.facing * BULLET_SPEED, spread),
                                        life: BULLET_LIFE,
                                    },
                                    Sprite {
                                        image: sprites.bullet.clone(),
                                        custom_size: Some(Vec2::new(8.0, 4.0)),
                                        flip_x: gp.facing < 0.0,
                                        ..default()
                                    },
                                    Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY + 0.05),
                                ));
                            }
                            emit_sfx(&mut fb.sfx, Sfx::Cannon);
                            emit_vfx(
                                &mut fb.vfx,
                                VfxEvent::MuzzleFlash {
                                    pos: muzzle,
                                    facing: gp.facing,
                                },
                            );
                            gp.shots_fired += 1;
                            if gp.shots_fired >= FIRE_LIMIT {
                                gp.phase = GunPhase::Winddown;
                                gp.winddown_count = 0;
                                emit_sfx(&mut fb.sfx, Sfx::MinigunWinddown);
                            }
                        }
                    }
                    GunPhase::Winddown => {
                        gp.winddown_count += 1;
                        if gp.winddown_count >= WINDDOWN_FRAMES {
                            gp.phase = GunPhase::Idle;
                            gp.fire_cooldown = FIRE_COOLDOWN;
                            gp.wait_timer = DELAY_BETWEEN_FIRING;
                            gp.shots_fired = 0;
                            gp.frame = 0;
                        }
                    }
                    GunPhase::Idle => break,
                }
            }
        }

        sprite.rect = Some(base_rect(gp.base_col()));
        if let Some(gun_e) = gp.gun
            && let Ok(mut gun_sprite) = guns.get_mut(gun_e)
        {
            gun_sprite.rect = Some(gun_rect(gp.gun_col()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::bro_defs;
    use crate::doodads::Mook;
    use crate::level::LevelData;
    use crate::player::{PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};

    fn test_app(hero_x: f32) -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(DoodadSprites::default());
        let mut raw = vec![vec![0u8; 30]; 12];
        raw[0].fill(2);
        let level = LevelData {
            width: 30,
            height: 12,
            raw_terrain: raw,
            raw_back: vec![vec![0u8; 30]; 12],
            ..default()
        };
        let grid = TerrainGrid::from_level(&level);
        app.insert_resource(grid);
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.add_message::<Explosion>();
        app.add_message::<BlindPulse>();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
                },
                strike_gun_placements,
                run_gun_placements,
            )
                .chain(),
        );
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(240.0, 64.0, 0.0)));
        app.world_mut().spawn((
            Player::standing(Vec2::new(hero_x, 8.0)),
            PlayerIntro { pending: false },
            PlayerLife::default(),
            Transform::from_xyz(hero_x, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        let sprites = DoodadSprites::default();
        let gp = spawn_gun_placement(
            &mut app.world_mut().commands(),
            &sprites,
            Vec2::new(240.0, 8.0),
            Z_ENEMY,
        );
        app.world_mut().flush();
        (app, gp)
    }

    #[test]
    fn gun_placement_winds_up_and_fires_chaingun_stream_at_hero_ahead() {
        let (mut app, _) = test_app(120.0);
        for _ in 0..60 {
            app.update();
        }
        let bullets = app
            .world_mut()
            .query::<&EnemyBullet>()
            .iter(app.world())
            .count();
        assert!(bullets >= 3, "chaingun must fire bullet stream: {bullets}");
    }

    #[test]
    fn rear_shot_deals_double_damage_and_ejects_driver() {
        let (mut app, gp) = test_app(300.0);
        // Shot traveling left (`vel.x < 0`) hits the left-facing emplacement from behind.
        app.world_mut().spawn((
            Bullet {
                vel: Vec2::new(-300.0, 0.0),
                life: 0.5,
                anim_time: 0.0,
                def: bro_defs::BROS[0].projectile,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Transform::from_xyz(248.0, 20.0, 0.0),
        ));
        app.update();
        let state = app.world().get::<MookGunplacement>(gp).unwrap();
        assert!(state.mook_killed, "rear shot must eject driver");
        assert_eq!(
            state.hp,
            HEALTH - bro_defs::BROS[0].projectile.damage.max(1) * 2,
            "rear shot must deal 2x damage"
        );
        let ejected = app.world_mut().query::<&Mook>().iter(app.world()).count();
        assert_eq!(ejected, 1, "ejected driver becomes a live Mook");
    }
}
