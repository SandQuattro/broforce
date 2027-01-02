//! Bulldozer dump trucks (`MookDumpTruck`, `MookDumpTruckAI`, `MookVehicleDigger`):
//! they roll forward while their front roller digs through terrain and shreds
//! anyone in front, stop past the hero, tip the bed open, and toss troopers out.

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, spawn_mook_with_vel,
};
use crate::flame_worm::{enemy_step, strike_all};
use crate::hanging::cell_of;
use crate::parallax::ParallaxCamera;
use crate::player::bros::damage_ground_range;
use crate::player::{EnemyExplosion, Player, PlayerFeedback};
use crate::scenes::{Acting, Stance};
use crate::terrain::{OneWayPlatform, TerrainGrid};
use crate::vehicles::{Armor, Chassis, Engine, OUT_OF_MAP, Roofs, blow_up, is_near, wreck_at};

const HEALTH: i32 = 30;
const CELL: Vec2 = Vec2::new(80.0, 64.0);
const FRAME_TIME: f32 = 0.0334;
/// `SpriteSM.offset` of `MookDumpTruck`.
const SPRITE_OFFSET: Vec2 = Vec2::new(7.0, 32.0);
/// `BackCollider` (`localPos (9, 31)`, `center (-9, -1.5)`, `size (58, 43)`).
const HULL_CENTER: Vec2 = Vec2::new(0.0, 29.5);
const HULL_HALF: Vec2 = Vec2::new(29.0, 21.5);
/// `Digger` child (`localPos (-21, 0)`, `offset (0, 10)`).
const DIGGER_OFFSET: Vec2 = Vec2::new(-21.0, 10.0);
const DIGGER_CELL: Vec2 = Vec2::new(48.0, 32.0);
const DIGGER_ROW_TOP: f32 = 160.0;
const DIGGER_FRAMES: usize = 5;
const DIGGER_FRAME_TIME: f32 = 0.0334;
const DIGGER_HIT_CENTER: Vec2 = Vec2::new(-21.0, 11.0);
const DIGGER_HIT_HALF: Vec2 = Vec2::new(18.0, 12.0);
/// `Digger/Platform` (`localPos (-21, 0)`, `center (-2, 20)`, `size (36, 8)`).
const DIGGER_ROOF: (f32, f32, f32) = (-41.0, -5.0, 24.0);
const WRECK_SAG: f32 = 2.0;
const BOUNCE: f32 = 250.0;
const SPEED: f32 = 120.0;
/// `MookDumpTruckAI.maxDistance`.
const MAX_DISTANCE: f32 = 256.0;
const ARRIVAL: f32 = 4.0;
const PATIENCE: f32 = 2.0;
/// `MookDumpTruckAI` `sightRangeX = 360`, `sightRangeY = 132`.
const SIGHT: Vec2 = Vec2::new(360.0, 132.0);
/// `SortOfFollow.IsItSortOfVisible(..., 128, 12)` and `DisableWhenOffCamera`.
const LOOK_MARGIN: Vec2 = Vec2::new(128.0, 12.0);
const ACTIVE_MARGIN: Vec2 = Vec2::new(200.0, 128.0);
/// `MookDumpTruck` unloading: 4 troopers every `0.22 s`, 5 bed-opening frames.
const TROOPERS: u32 = 4;
const TROOPER_PAUSE: f32 = 0.22;
const LAUNCH_FRAMES: usize = 5;
const LAUNCH_FRAME_TIME: f32 = 0.033;
const TAILGATE: Vec2 = Vec2::new(28.0, 24.0);
/// `MookVehicleDigger`: `damage = 15`, `damageOffset = (-16, 16)`, `damageRange = (16, 24)`.
const DIG_DAMAGE: i32 = 15;
const DIG_GROUND_OFFSET: Vec2 = Vec2::new(-45.0, 16.0);
const DIG_GROUND_RADIUS: f32 = 20.0;
const DIG_UNIT_OFFSET: Vec2 = Vec2::new(-29.0, 8.0);
const DIG_UNIT_HALF: Vec2 = Vec2::splat(16.0);

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_TRUCK_ENGINE[0],
    volume: 0.604,
    pitch: 1.0,
    near: 50.0,
    far: 180.0,
    runs: false,
};

#[derive(Debug, Clone, PartialEq)]
enum Order {
    Wait,
    Drive { column: i32, stuck: f32 },
    Unload { is_alerted: bool },
}

/// Child visual of the spinning front roller (`MookVehicleDigger`).
#[derive(Component)]
pub struct DiggerVisual;

#[derive(Component, Debug, Clone)]
#[require(Engine = ENGINE, Roofs)]
pub struct MookDumpTruck {
    pub armor: Armor,
    pub dead: bool,
    pub chassis: Chassis,
    order: Order,
    x_min: Option<f32>,
    delay: f32,
    bounces: bool,
    thrown_out: u32,
    roll_time: f32,
    open_back: bool,
    launch_frame: usize,
    launch_counter: f32,
    drilling: bool,
    digger_bloody: bool,
    digger_frame: usize,
    digger_counter: f32,
    pub digger_visual: Option<Entity>,
}

impl Default for MookDumpTruck {
    fn default() -> Self {
        Self {
            armor: Armor::new(HEALTH),
            dead: false,
            chassis: Chassis::default(),
            order: Order::Wait,
            x_min: None,
            delay: 0.0,
            bounces: true,
            thrown_out: 0,
            roll_time: 0.0,
            open_back: false,
            launch_frame: 0,
            launch_counter: 0.0,
            drilling: false,
            digger_bloody: false,
            digger_frame: 0,
            digger_counter: 0.0,
            digger_visual: None,
        }
    }
}

impl MookDumpTruck {
    pub fn feet(tf: &Transform) -> Vec2 {
        tf.translation.truncate() - SPRITE_OFFSET
    }

    /// Hull and front-digger hit shells (`BackCollider` + `MookVehicleDigger`).
    fn shells(&self, feet: Vec2) -> [Shell; 2] {
        [
            Shell {
                center: feet + HULL_CENTER,
                half: HULL_HALF,
                round: 0.0,
            },
            Shell {
                center: feet + DIGGER_HIT_CENTER,
                half: DIGGER_HIT_HALF,
                round: 0.0,
            },
        ]
    }

    fn roofs(&self, feet: Vec2) -> Vec<OneWayPlatform> {
        let sag = if self.dead { WRECK_SAG } else { 0.0 };
        let back_top = feet.y + HULL_CENTER.y + HULL_HALF.y - sag;
        let (min_x, max_x, top) = DIGGER_ROOF;
        vec![
            OneWayPlatform {
                min_x: feet.x - HULL_HALF.x,
                max_x: feet.x + HULL_HALF.x,
                top: back_top,
                is_floor: false,
            },
            OneWayPlatform {
                min_x: feet.x + min_x,
                max_x: feet.x + max_x,
                top: feet.y + top - sag,
                is_floor: false,
            },
        ]
    }

    /// `MookDumpTruckAI` + `MookDumpTruck.FireWeapon`: returns `true` when
    /// launching a trooper out the back.
    fn think(
        &mut self,
        feet: Vec2,
        x_min: f32,
        heroes: &[Vec2],
        view: &Transform,
        dt: f32,
    ) -> bool {
        self.chassis.vel.x = 0.0;
        let sees_ahead = |origin: Vec2| {
            heroes.iter().any(|h| {
                let d = origin - *h;
                d.x >= 0.0 && d.x <= SIGHT.x && d.y.abs() <= SIGHT.y
            })
        };
        let sees_behind = |origin: Vec2| {
            heroes.iter().any(|h| {
                let d = *h - origin;
                d.x >= 0.0 && d.x <= SIGHT.x && d.y.abs() <= SIGHT.y
            })
        };
        match &mut self.order {
            Order::Wait => {
                if is_near(view, feet + Vec2::Y * 16.0, LOOK_MARGIN) {
                    if sees_ahead(feet + Vec2::new(32.0, 32.0))
                        || sees_ahead(feet + Vec2::new(32.0, 64.0))
                    {
                        self.order = Order::Drive {
                            column: cell_of(feet.x),
                            stuck: 0.0,
                        };
                        self.drilling = true;
                        self.open_back = true;
                    } else if sees_behind(feet + Vec2::new(32.0, 32.0)) {
                        self.order = Order::Unload { is_alerted: true };
                        self.open_back = true;
                    }
                }
            }
            Order::Drive { column, stuck } => {
                *stuck += dt;
                if *column != cell_of(feet.x) {
                    (*column, *stuck) = (cell_of(feet.x), 0.0);
                }
                let past_hero = sees_behind(feet + Vec2::new(32.0, 0.0));
                if past_hero || feet.x <= x_min + ARRIVAL || *stuck > PATIENCE {
                    self.drilling = false;
                    self.order = Order::Unload {
                        is_alerted: past_hero || !heroes.is_empty(),
                    };
                } else if self.chassis.is_grounded {
                    self.chassis.vel.x = -SPEED;
                    self.drilling = true;
                }
            }
            Order::Unload { .. } if self.chassis.is_grounded && self.thrown_out < TROOPERS => {
                self.drilling = false;
                self.open_back = true;
                if self.launch_frame < LAUNCH_FRAMES {
                    self.launch_counter += dt;
                    while self.launch_counter >= LAUNCH_FRAME_TIME
                        && self.launch_frame < LAUNCH_FRAMES
                    {
                        self.launch_counter -= LAUNCH_FRAME_TIME;
                        self.launch_frame += 1;
                    }
                }
                self.delay -= dt;
                if self.delay < 0.0 {
                    self.delay = TROOPER_PAUSE;
                    self.thrown_out += 1;
                    return true;
                }
            }
            Order::Unload { .. } => {
                self.drilling = false;
            }
        }
        false
    }

    fn body_rect(&self) -> Rect {
        if self.dead {
            // `SetDeathFrame`: col 2, row 0 (`x = 160..240, y = 0..64`).
            return truck_rect(2, 0);
        }
        if self.chassis.vel.x != 0.0 {
            let col = (self.roll_time / FRAME_TIME) as usize % 2;
            return truck_rect(col, 0);
        }
        if self.open_back && self.chassis.is_grounded {
            return truck_rect(self.launch_frame.min(LAUNCH_FRAMES), 1);
        }
        truck_rect(0, 0)
    }

    fn digger_rect(&self) -> Rect {
        if self.dead {
            // `MookVehicleDigger.SetDeathFrame`: `lowerLeftPixel = (384, 160)`.
            return Rect::new(384.0, 128.0, 384.0 + DIGGER_CELL.x, 160.0);
        }
        let col = (self.digger_frame % DIGGER_FRAMES)
            + if self.digger_bloody { DIGGER_FRAMES } else { 0 };
        let x = col as f32 * DIGGER_CELL.x;
        Rect::new(
            x,
            DIGGER_ROW_TOP,
            x + DIGGER_CELL.x,
            DIGGER_ROW_TOP + DIGGER_CELL.y,
        )
    }
}

fn truck_rect(col: usize, row: usize) -> Rect {
    let corner = Vec2::new(col as f32 * CELL.x, row as f32 * CELL.y);
    Rect::from_corners(corner, corner + CELL)
}

pub fn spawn_dump_truck(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    z: f32,
) -> Entity {
    let digger_local = (DIGGER_OFFSET - SPRITE_OFFSET).extend(0.02);
    let digger = commands
        .spawn((
            DiggerVisual,
            Sprite {
                image: sprites.dump_truck.clone(),
                rect: Some(Rect::new(
                    0.0,
                    DIGGER_ROW_TOP,
                    DIGGER_CELL.x,
                    DIGGER_ROW_TOP + DIGGER_CELL.y,
                )),
                custom_size: Some(DIGGER_CELL),
                ..default()
            },
            Transform::from_translation(digger_local),
        ))
        .id();
    let truck = MookDumpTruck {
        digger_visual: Some(digger),
        ..default()
    };
    let sprite = Sprite {
        image: sprites.dump_truck.clone(),
        rect: Some(truck_rect(0, 0)),
        custom_size: Some(CELL),
        ..default()
    };
    let at = (feet + SPRITE_OFFSET).extend(z);
    commands
        .spawn((truck, sprite, Transform::from_translation(at)))
        .add_child(digger)
        .id()
}

/// Applies bullets, explosions, and melee `StrikeBox`es to both hull and digger.
pub fn strike_dump_trucks(
    mut blows: Blows,
    mut trucks: Query<(Entity, &mut MookDumpTruck, &Transform)>,
) {
    let mut live: Vec<(Entity, &mut MookDumpTruck, Vec2)> = Vec::new();
    let mut targets: Vec<(Entity, i32, Shell)> = Vec::new();
    let mut owners: Vec<usize> = Vec::new();
    for (entity, truck, tf) in &mut trucks {
        if truck.dead {
            continue;
        }
        let feet = MookDumpTruck::feet(tf);
        let idx = live.len();
        let hp = truck.armor.hp;
        for shell in truck.shells(feet) {
            targets.push((entity, hp, shell));
            owners.push(idx);
        }
        live.push((entity, truck.into_inner(), feet));
    }
    if targets.is_empty() {
        return;
    }
    for (i, damage, at) in blows.at_bodies(&targets) {
        live[owners[i]].1.armor.take(damage);
        emit_sfx(&mut blows.fb.sfx, Sfx::TileBreakStone);
        crate::vfx::emit_vfx(
            &mut blows.fb.vfx,
            crate::vfx::VfxEvent::BarrelSparks { pos: at },
        );
    }
}

/// `MookDumpTruck`, `MookDumpTruckAI`, and `MookVehicleDigger`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drive_dump_trucks(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<MookDumpTruck>)>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut trucks: Query<
        (
            Entity,
            &mut MookDumpTruck,
            &mut Engine,
            &mut Roofs,
            &mut Transform,
            &mut Sprite,
            Option<&mut Acting>,
        ),
        (Without<Player>, Without<Mook>, Without<DiggerVisual>),
    >,
    mut diggers: Query<&mut Sprite, (With<DiggerVisual>, Without<MookDumpTruck>)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let heroes = hero.all_feet();
    for (entity, mut truck, mut engine, mut roofs, mut tf, mut sprite, mut acting) in &mut trucks {
        let mut feet = MookDumpTruck::feet(&tf);
        let x_min = *truck.x_min.get_or_insert(feet.x - MAX_DISTANCE);
        truck.armor.cool(dt);

        if !truck.dead && (truck.armor.hp <= 0 || feet.y < OUT_OF_MAP) {
            truck.dead = true;
            truck.drilling = false;
            truck.chassis.is_settled = false;
            truck.chassis.vel = Vec2::new(0.0, if truck.bounces { BOUNCE } else { 0.0 });
            blow_up(&mut commands, &mut fb, wreck_at(feet));
            feet.y += 4.0;
        }

        if acting.is_none()
            && cameras
                .single()
                .is_ok_and(|view| !is_near(view, feet, ACTIVE_MARGIN))
        {
            engine.runs = false;
            continue;
        }

        let was_rolling = truck.chassis.vel.x != 0.0;
        // `CharacterAction` (`MookDumpTruckAI.BecomeAlert` + `DoAlertedThink`):
        // alerting a waiting dump truck immediately launches its charge toward `x_min`.
        if !truck.dead
            && let Some(act) = acting.as_deref_mut()
        {
            let stance = Stance {
                feet,
                facing: -1.0,
                grounded: truck.chassis.is_grounded,
                half_width: None,
            };
            let stepped = act.step(&grid, stance, dt);
            if act.is_alerted && matches!(truck.order, Order::Wait) {
                truck.order = Order::Drive {
                    column: cell_of(feet.x),
                    stuck: 0.0,
                };
                truck.drilling = true;
                truck.open_back = true;
            }
            if stepped.is_none() || act.is_empty() {
                commands.entity(entity).remove::<Acting>();
            }
        }
        if !truck.dead
            && let Ok(view) = cameras.single()
            && truck.think(feet, x_min, &heroes, view, dt)
            && let Some(sprites) = sprites.as_deref()
        {
            let is_alerted = matches!(truck.order, Order::Unload { is_alerted: true });
            let vx = 50.0 + (truck.thrown_out % 6) as f32 * 35.0;
            let vel = Vec2::new(vx, 150.0);
            let at = feet + TAILGATE;
            let trooper = spawn_mook_with_vel(
                &mut commands,
                sprites,
                at,
                vel,
                MookKind::Regular,
                false,
                is_alerted,
            );
            commands.entity(trooper).insert(ThrownMook::rolling());
            if is_alerted {
                emit_sfx(&mut fb.sfx, Sfx::MookAlert);
            }
        }
        if was_rolling && truck.chassis.vel.x == 0.0 {
            emit_sfx(&mut fb.sfx, Sfx::TruckStop);
        }

        // `MookVehicleDigger.Update`: drill terrain & shred units while driving.
        if !truck.dead && truck.drilling {
            damage_ground_range(
                &mut grid,
                &mut fb,
                feet + DIG_GROUND_OFFSET,
                DIG_GROUND_RADIUS,
                DIG_DAMAGE,
            );
            if strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                &heroes,
                (DIG_DAMAGE, Vec2::new(-100.0, 100.0)),
                |_, victim_feet| {
                    ((victim_feet + Vec2::Y * 8.0) - (feet + DIG_UNIT_OFFSET))
                        .abs()
                        .cmple(DIG_UNIT_HALF)
                        .all()
                },
            ) {
                truck.digger_bloody = true;
            }
            truck.digger_counter += dt;
            while truck.digger_counter >= DIGGER_FRAME_TIME {
                truck.digger_counter -= DIGGER_FRAME_TIME;
                truck.digger_frame = (truck.digger_frame + 1) % DIGGER_FRAMES;
            }
        }

        truck.chassis.roll(&mut feet, &mut grid, &mut fb, dt);
        let (aside, damage) = truck.chassis.stand(&mut feet, &mut grid, &mut fb, dt);
        if damage > 0 {
            truck.armor.take(damage);
            truck.bounces = truck.armor.hp > 0;
        }
        truck.chassis.crush(
            feet,
            &mut commands,
            &mut grid,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            &mut mooks,
            &heroes,
        );

        let at = feet + SPRITE_OFFSET;
        (tf.translation.x, tf.translation.y) = (at.x + aside, at.y);
        truck.roll_time += dt;
        engine.runs = truck.chassis.vel.x != 0.0;
        roofs.0 = truck.roofs(feet);
        sprite.rect = Some(truck.body_rect());
        if let Some(digger_e) = truck.digger_visual
            && let Ok(mut dig_sprite) = diggers.get_mut(digger_e)
        {
            dig_sprite.rect = Some(truck.digger_rect());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::LevelData;
    use crate::player::{Explosion, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
    use crate::vehicles::trucks::Z_TRUCK;

    fn test_app() -> (App, Entity) {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(DoodadSprites::default());
        let mut raw = vec![vec![0u8; 40]; 12];
        raw[0].fill(2);
        // Wall of dirt right ahead of the dump truck to test digging.
        for row in raw.iter_mut().take(4).skip(1) {
            row[16] = 1;
        }
        let level = LevelData {
            width: 40,
            height: 12,
            raw_terrain: raw,
            raw_back: vec![vec![0u8; 40]; 12],
            ..default()
        };
        let grid = TerrainGrid::from_level(&level);
        let hp = crate::terrain::TerrainHealth::from_grid(&grid);
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty(false));
        app.add_message::<Sfx>();
        app.add_message::<crate::vfx::VfxEvent>();
        app.add_message::<Explosion>();
        app.add_message::<EnemyExplosion>();
        app.add_message::<crate::player::WreckBlast>();
        app.add_message::<crate::blows::DoodadBlow>();
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(std::time::Duration::from_secs_f64(1.0 / 60.0));
                },
                strike_dump_trucks,
                drive_dump_trucks,
            )
                .chain(),
        );
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(320.0, 64.0, 0.0)));
        app.world_mut().spawn((
            Player::standing(Vec2::new(120.0, 8.0)),
            PlayerIntro { pending: false },
            PlayerLife::default(),
            Transform::from_xyz(120.0, 8.0 + SPRITE_OFFSET_Y, 0.0),
        ));
        let sprites = DoodadSprites::default();
        let truck = spawn_dump_truck(
            &mut app.world_mut().commands(),
            &sprites,
            Vec2::new(320.0, 8.0),
            Z_TRUCK,
        );
        app.world_mut().flush();
        (app, truck)
    }

    #[test]
    fn dump_truck_digs_wall_and_unloads_four_troopers_past_hero() {
        let (mut app, truck) = test_app();
        // Run ~3.5 seconds so the dump truck drives through the dirt wall at col 16,
        // passes the hero at x=120, stops, opens its dump bed, and launches 4 troopers.
        for _ in 0..220 {
            app.update();
        }
        let grid = app.world().resource::<TerrainGrid>();
        assert_eq!(
            grid.cells[1][16], 0,
            "digger must carve dirt wall at col 16"
        );
        assert_eq!(grid.cells[2][16], 0, "digger must carve upper dirt wall");
        let t = app.world().get::<MookDumpTruck>(truck).unwrap();
        assert_eq!(t.thrown_out, TROOPERS, "must unload all 4 troopers");
        assert_eq!(t.launch_frame, LAUNCH_FRAMES, "dump bed must swing open");
        let mooks = app.world_mut().query::<&Mook>().iter(app.world()).count();
        assert_eq!(mooks, TROOPERS as usize);
    }

    #[test]
    fn dump_truck_wreck_switches_both_truck_and_digger_frames() {
        let (mut app, truck) = test_app();
        app.world_mut().write_message(Explosion {
            pos: Vec2::new(320.0, 24.0),
            radius: 40.0,
            damage: 50,
            ..default()
        });
        app.update();
        app.update();
        let t = app.world().get::<MookDumpTruck>(truck).unwrap();
        assert!(t.dead);
        let body_rect = app.world().get::<Sprite>(truck).unwrap().rect.unwrap();
        assert_eq!(body_rect, truck_rect(2, 0));
        let digger_rect = app
            .world()
            .get::<Sprite>(t.digger_visual.unwrap())
            .unwrap()
            .rect
            .unwrap();
        assert_eq!(digger_rect, Rect::new(384.0, 128.0, 432.0, 160.0));
    }
}
