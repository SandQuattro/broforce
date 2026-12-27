//! The unseen meter of `StatisticsController`: havoc fills it, calm drains it, and
//! most reinforcements of a level come only if it is full enough.

use bevy::ecs::entity::EntityHashMap;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::blimp::Blimp;
use crate::bosses::MammothTankBoss;
use crate::cutscene::CutsceneState;
use crate::doodads::{Mook, PureEvil, Rescue};
use crate::drill_carrier::DrillCarrier;
use crate::enemies::{MookTank, Terrorcopter};
use crate::motorbike::MotorBike;
use crate::terrain::TerrainGrid;
use crate::triggers::TriggerRuntime;
use crate::trucks::MookTruck;

/// Seconds before a new level begins to drain.
const START_GRACE: f32 = 6.0;
/// `CalculateBrotalityLevel`: the level is the number of these below the value.
const LEVELS: [f32; 5] = [12.0, 37.0, 87.0, 162.0, 362.0];
/// The drain per second at every level.
const DRAIN: [f32; 6] = [3.0, 6.25, 12.5, 18.75, 50.0, 50.0];
/// The campaign has a scoreboard of time (`hasTimeScoreBoard`).
const HASTE: f32 = 1.4;
/// `NotifyBlockDestroyed`.
const BLOCK: f32 = 0.1;

/// What a unit gives.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Worth {
    death: f32,
    /// Seconds without the drain after its death.
    grace: f32,
    /// For every point of damage.
    damage: f32,
}

impl Worth {
    const fn new(death: f32, grace: f32, damage: f32) -> Self {
        Self {
            death,
            grace,
            damage,
        }
    }
}

/// `NotifyMookDeath`.
const MOOK: Worth = Worth::new(1.0, 1.5, 0.0);
/// `NotifyRescue` and `TestVanDammeAnim.CheckRescues`.
const RESCUE: Worth = Worth::new(3.0, 3.0, 0.0);
/// `NotifyTruckDeath`: drill carriers and motorbikes are trucks too.
const TRUCK: Worth = Worth::new(5.0, 1.0, 0.0);
/// `NotifyTankDeath`.
const BLIMP: Worth = Worth::new(10.0, 1.0, 0.0);
/// `TankMassiveGun.Damage`: the rest that it carries over makes up for its fifth.
const TANK: Worth = Worth::new(10.0, 1.0, 1.0);
/// `Mookopter.Damage`.
const KOPTER: Worth = Worth::new(10.0, 1.0, 1.0 / 3.0);
/// `BossPiece.Damage`.
const MAMMOTH: Worth = Worth::new(0.0, 0.0, 1.0 / 20.0);

#[derive(Resource, Debug)]
pub struct Brotality {
    value: f32,
    /// Seconds until the drain begins; below 0 the time that it lasts.
    grace: f32,
    /// `cachedStats`: the value at the super checkpoint.
    kept: f32,
    /// Health of the units in the last frame.
    units: EntityHashMap<(i32, Worth)>,
    /// Destroyed blocks that have been counted.
    blocks: u32,
}

impl Default for Brotality {
    fn default() -> Self {
        Self {
            value: 0.0,
            grace: START_GRACE,
            kept: 0.0,
            units: EntityHashMap::default(),
            blocks: 0,
        }
    }
}

impl Brotality {
    /// `GetBrotalityLevel`.
    pub fn level(&self) -> usize {
        LEVELS.iter().filter(|&&level| self.value > level).count()
    }

    pub fn gain(&mut self, value: f32, grace: f32) {
        self.value += value;
        self.grace = grace;
    }

    /// `NotifyCaptureCheckPoint` and `CacheStats`.
    pub fn reach_checkpoint(&mut self, is_super: bool) {
        self.gain(3.0, 1.0);
        if is_super {
            self.kept = self.value;
        }
    }

    /// The level starts anew, maybe from its super checkpoint.
    pub fn restart(&mut self, from_checkpoint: bool) {
        let kept = if from_checkpoint { self.kept } else { 0.0 };
        *self = Self {
            value: kept,
            kept,
            ..default()
        };
    }

    /// `AddBrotality`.
    fn hurt(&mut self, extra: f32) {
        self.value += extra;
        self.grace = if extra < 5.0 {
            self.grace.max(1.0)
        } else {
            1.0
        };
    }

    /// Compares the units with those of the last frame. A living one leaves the
    /// world only by its death.
    fn watch(&mut self, units: EntityHashMap<(i32, Worth)>) {
        for (unit, (before, worth)) in std::mem::replace(&mut self.units, units) {
            if before <= 0 {
                continue;
            }
            let now = self.units.get(&unit).map(|&(health, _)| health);
            let damage = before - now.unwrap_or(before);
            if damage > 0 && worth.damage > 0.0 {
                self.hurt(damage as f32 * worth.damage);
            }
            if now.is_none_or(|health| health <= 0) && worth.death > 0.0 {
                self.gain(worth.death, worth.grace);
            }
        }
    }

    /// `StatisticsController.Update`.
    fn drain(&mut self, is_scene: bool, dt: f32) {
        if is_scene {
            self.grace = 1.0;
        }
        let is_calm = self.grace <= 0.0;
        self.grace -= dt;
        if is_calm {
            let boredom = match self.grace {
                ..=-6.0 => 3.0,
                ..=-4.0 => 2.0,
                ..=-2.0 => 1.5,
                _ => 1.0,
            };
            let rate = DRAIN[self.level()] * boredom * HASTE;
            self.value = (self.value - rate * dt).max(0.0);
        }
    }
}

/// Everything whose end fills the meter.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Units<'w, 's> {
    mooks: Query<'w, 's, (Entity, &'static Mook)>,
    satans: Query<'w, 's, (Entity, &'static PureEvil)>,
    captives: Query<'w, 's, (Entity, &'static Rescue)>,
    trucks: Query<'w, 's, (Entity, &'static MookTruck)>,
    carriers: Query<'w, 's, (Entity, &'static DrillCarrier)>,
    bikes: Query<'w, 's, (Entity, &'static MotorBike)>,
    blimps: Query<'w, 's, (Entity, &'static Blimp)>,
    tanks: Query<'w, 's, (Entity, &'static MookTank)>,
    kopters: Query<'w, 's, (Entity, &'static Terrorcopter)>,
    mammoths: Query<'w, 's, (Entity, &'static MammothTankBoss)>,
}

impl Units<'_, '_> {
    fn health(&self) -> EntityHashMap<(i32, Worth)> {
        let mooks = self.mooks.iter().map(|(e, m)| (e, m.alive as i32, MOOK));
        let satans = self.satans.iter().map(|(e, s)| (e, s.alive as i32, MOOK));
        let captives = self.captives.iter();
        let captives = captives.map(|(e, r)| (e, (r.state == 0) as i32, RESCUE));
        let trucks = self.trucks.iter().map(|(e, t)| (e, t.hp, TRUCK));
        let carriers = self.carriers.iter().map(|(e, c)| (e, c.armor.hp, TRUCK));
        let bikes = self.bikes.iter().map(|(e, b)| (e, b.armor.hp, TRUCK));
        let blimps = self.blimps.iter().map(|(e, b)| (e, b.armor.hp, BLIMP));
        let tanks = self.tanks.iter().map(|(e, t)| (e, t.hp, TANK));
        let kopters = self.kopters.iter().map(|(e, k)| (e, k.hp, KOPTER));
        let mammoths = self.mammoths.iter().map(|(e, m)| (e, m.hp, MAMMOTH));
        mooks
            .chain(satans)
            .chain(captives)
            .chain(trucks)
            .chain(carriers)
            .chain(bikes)
            .chain(blimps)
            .chain(tanks)
            .chain(kopters)
            .chain(mammoths)
            .map(|(unit, health, worth)| (unit, (health, worth)))
            .collect()
    }
}

pub fn run_brotality(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    triggers: Option<Res<TriggerRuntime>>,
    units: Units,
    mut meter: ResMut<Brotality>,
) {
    let destroyed = grid.destroyed - meter.blocks;
    meter.blocks = grid.destroyed;
    meter.value += destroyed as f32 * BLOCK;
    meter.watch(units.health());
    let is_scene =
        cutscene.is_some_and(|c| c.active) || triggers.is_some_and(|t| t.letterbox.amount() > 0.0);
    meter.drain(is_scene, time.delta_secs());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doodads::DoodadSprites;
    use crate::level::LevelData;
    use std::time::Duration;

    const STEP: f32 = 0.05;

    fn full(value: f32, grace: f32) -> Brotality {
        Brotality {
            value,
            grace,
            ..default()
        }
    }

    fn drained(mut meter: Brotality, seconds: f32) -> f32 {
        let before = meter.value;
        for _ in 0..(seconds / 0.01).round() as u32 {
            meter.drain(false, 0.01);
        }
        before - meter.value
    }

    #[test]
    fn levels_begin_above_their_bars() {
        let levels = [0.0, 12.0, 12.1, 37.1, 87.1, 162.1, 362.1];
        let levels = levels.map(|value| full(value, 0.0).level());
        assert_eq!(levels, [0, 0, 1, 2, 3, 4, 5]);
    }

    /// Measured in the running original.
    #[test]
    fn calm_drains_the_meter_faster_and_faster() {
        assert_eq!(drained(Brotality::default(), 5.0), 0.0);
        let near = |value: f32, grace: f32, rate: f32| {
            let lost = drained(full(value, grace), 0.5);
            assert!((lost - rate * 0.5).abs() < 0.01, "{value} {grace}: {lost}");
        };
        near(10.0, 0.0, 3.0 * 1.4);
        near(30.0, 0.0, 6.25 * 1.4);
        near(80.0, 0.0, 12.5 * 1.4);
        near(150.0, 0.0, 18.75 * 1.4);
        near(300.0, 0.0, 50.0 * 1.4);
        near(30.0, -2.0, 6.25 * 1.4 * 1.5);
        near(30.0, -4.0, 6.25 * 1.4 * 2.0);
        near(30.0, -6.0, 6.25 * 1.4 * 3.0);
        assert_eq!(drained(full(1.0, 0.0), 2.0), 1.0, "not below 0");
    }

    #[test]
    fn the_super_checkpoint_keeps_the_meter() {
        let mut meter = full(20.0, 0.0);
        meter.reach_checkpoint(true);
        meter.reach_checkpoint(false);
        assert_eq!(meter.value, 26.0);
        meter.restart(true);
        assert_eq!((meter.value, meter.grace), (23.0, START_GRACE));
        meter.restart(true);
        assert_eq!(meter.value, 23.0);
        meter.restart(false);
        assert_eq!(meter.value, 0.0);
    }

    fn meter_app() -> App {
        let cells = vec![vec![2; 8]; 4];
        let level = LevelData {
            width: 8,
            height: 4,
            raw_terrain: cells.clone(),
            raw_back: cells,
            ..default()
        };
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .insert_resource(TerrainGrid::from_level(&level))
            .init_resource::<DoodadSprites>()
            .init_resource::<CutsceneState>()
            .init_resource::<Brotality>()
            .add_systems(
                Update,
                (
                    |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f32(STEP)),
                    run_brotality,
                )
                    .chain(),
            );
        app
    }

    fn meter(app: &App) -> &Brotality {
        app.world().resource()
    }

    #[test]
    fn deaths_fill_the_meter() {
        let mut app = meter_app();
        let spawn = |mut commands: Commands, sprites: Res<DoodadSprites>| {
            for x in [20.0, 40.0] {
                crate::doodads::spawn_mook_entity(
                    &mut commands,
                    &sprites,
                    Vec2::new(x, 72.0),
                    crate::doodads::MookKind::Regular,
                    false,
                    false,
                );
            }
            crate::trucks::spawn_truck(&mut commands, &sprites, Vec2::new(80.0, 72.0), 0.0);
        };
        app.world_mut().run_system_cached(spawn).unwrap();
        app.update();
        assert_eq!(meter(&app).value, 0.0);

        // One lies dead, one is torn to pieces.
        let world = app.world_mut();
        let mut mooks = world.query::<(Entity, &mut Mook)>();
        let all: Vec<_> = mooks.iter(world).map(|(e, _)| e).collect();
        mooks.get_mut(world, all[0]).unwrap().1.alive = false;
        world.despawn(all[1]);
        app.update();
        app.update();
        assert_eq!(meter(&app).value, 2.0, "each counts once");
        assert!((meter(&app).grace - (1.5 - 2.0 * STEP)).abs() < 1e-4);

        let world = app.world_mut();
        let mut trucks = world.query::<&mut MookTruck>();
        trucks.single_mut(world).unwrap().hp = -3;
        app.update();
        app.update();
        assert_eq!(meter(&app).value, 7.0);

        let mut grid = app.world_mut().resource_mut::<TerrainGrid>();
        grid.collapse_cell(3, 3);
        grid.collapse_cell(4, 3);
        app.update();
        assert!((meter(&app).value - 7.2).abs() < 1e-4);
    }

    #[test]
    fn blows_at_a_boss_fill_the_meter() {
        let mut meter = full(0.0, 0.0);
        let unit = Entity::from_raw_u32(7).unwrap();
        let mut see = |health| {
            meter.watch([(unit, (health, KOPTER))].into_iter().collect());
            meter.value
        };
        assert_eq!(see(100), 0.0);
        assert_eq!(see(94), 2.0);
        assert_eq!(see(-5), 45.0, "33 for the blow and 10 for the end");
        assert_eq!(see(-20), 45.0);
    }

    #[test]
    fn scenes_hold_the_meter() {
        let mut app = meter_app();
        *app.world_mut().resource_mut::<Brotality>() = full(30.0, -3.0);
        app.world_mut().resource_mut::<CutsceneState>().active = true;
        app.update();
        assert_eq!((meter(&app).value, meter(&app).grace), (30.0, 1.0 - STEP));
    }
}
