//! The tanks of the mooks (`Tank`, `TankWeapon`, `TankPolyAI`): one fires rockets,
//! and the Terrorkannon throws bombers (`TankMookLauncher`).

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::boomer::sees_within;
use crate::coop::PlayerSlot;
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, ThrownMook, Z_ENEMY_BULLET, nearest,
    spawn_mook_with_vel,
};
use crate::enemies::EnemyRocket;
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{EnemyExplosion, Player, PlayerFeedback, UnitBlast, WreckBlast};
use crate::save::GameSettings;
use crate::scenes::{Acting, Stance};
use crate::terrain::{OneWayPlatform, TerrainGrid};
use crate::vehicles::{Armor, Chassis, Engine, Roofs, THINK_MARGIN, blow_up, is_near, wreck_at};
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

const CELL: f32 = 64.0;
const HOLE_CELL: f32 = 16.0;
/// `SpriteSM.offset`: the middles of the pictures above the ground.
const HULL_SPRITE: f32 = 21.0;
const TURRET_SPRITE: f32 = 39.0;
/// The columns of the sheets. The turret has its turn in the first ones.
const ROLLING: usize = 3;
const HULL_TURN: usize = 3;
const HULL_WRECK: usize = 8;
const TURRET_WRECK: usize = 5;
const TURRET_FIRES: usize = 5;
const FRAME_TIME: f32 = 0.0334;
/// `AnimateTurning`: it looks to the other side after this frame.
const TURN_FRAMES: usize = 4;
const TURN_TIME: f32 = 0.067;
/// `SetHurtMaterial`.
const HURT_TIME: f32 = 0.0334;
const HURT: Color = Color::srgb(1.0, 0.0, 0.0);

/// The colliders of the prefabs, which are platforms.
const HULL_HALF: f32 = 29.0;
const HULL_TOP: f32 = 24.0;

const SPEED: f32 = 80.0;
/// `Tank.RunStanding`.
const OUT_OF_MAP: f32 = -40.0;
/// `DisableWhenOffCamera`.
const ACTIVE_MARGIN: Vec2 = Vec2::new(160.0, 128.0);
/// `DeathAtDelay` and `liveOnCounter`, and the blast of
/// `TankWeapon.MakeEffectsDeath`.
const FUSE: f32 = 0.6;
const TURRET_BLAST: Vec2 = Vec2::new(0.0, 31.0);
const TURRET_UNITS: UnitBlast = UnitBlast::new(32.0, 16.0, 200.0, 300.0);

/// `TankPolyAI`: `sightDelay`, `attackTime`, and `patrolBlocksRadius`.
const REACTION: f32 = 0.55;
const ATTACK_TIME: f32 = 1.1;
const PATROL: i32 = 2;
/// `DoAlertedThink` looks this much farther than `LookForEnemy`.
const KEEN_SIGHT: f32 = 1.2;
/// `UnitHalfWidth`.
const ARRIVAL: f32 = 4.0;
/// `timeOnSameSpot`.
const PATIENCE: f32 = 2.0;
/// `PolymorphicAI.Update` in the hard mode.
const HARD_PACE: f32 = 2.5;
const BUBBLE: Vec2 = Vec2::new(1.0, 64.0);

const FIRE_RATE: f32 = 0.4;
/// `TankMookLauncher`: the frame in which the mook leaves, the last frame, and
/// the place of the muzzle.
const THROW_FRAME: usize = 5;
const LAST_FRAME: usize = 8;
const MUZZLE: Vec2 = Vec2::new(11.0, 36.0);
/// `rocketHoles` from the middle of the tank to its front, and where the rocket
/// appears before a hole.
const ROCKET_HOLES: [Vec2; 4] = [
    Vec2::new(14.0, 44.0),
    Vec2::new(5.0, 44.0),
    Vec2::new(14.0, 33.0),
    Vec2::new(5.0, 33.0),
];
const ROCKET_OFFSET: Vec2 = Vec2::new(5.0, 1.0);
const ROCKET_SPEED: f32 = 90.0;
/// `TankRocketHole.Animate`: when the frames after the first one begin, and the
/// end of the last one.
const HOLE_FRAMES: [f32; 7] = [0.2, 0.2667, 0.3334, 0.9001, 0.9668, 1.0335, 1.1002];

const ENGINE: Engine = Engine {
    clip: bro_audio::WORLD_TANK_ENGINE[0],
    volume: 0.562,
    pitch: 1.0,
    near: 150.0,
    far: 300.0,
    runs: false,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TankKind {
    Rocket,
    MookLauncher,
    /// `Mook_Tank_Rhino` (`Vehicle` variation `8`): armored cannon tank (`56` HP hull & turret).
    Cannon,
}

impl TankKind {
    /// Of the hull and of the turret.
    fn health(self) -> [i32; 2] {
        match self {
            Self::Rocket => [48, 40],
            Self::MookLauncher => [80, 72],
            Self::Cannon => [56, 56],
        }
    }

    /// `sightRangeX` and `sightRangeY`.
    fn sight(self) -> Vec2 {
        match self {
            Self::Rocket | Self::Cannon => Vec2::new(300.0, 35.0),
            Self::MookLauncher => Vec2::new(300.0, 20.0),
        }
    }

    /// The collider of the turret: from the middle of the tank to its front, half
    /// the width, and the top.
    fn turret(self) -> (f32, f32, f32) {
        match self {
            Self::Rocket | Self::Cannon => (2.0, 16.0, 54.0),
            Self::MookLauncher => (-7.0, 17.0, 55.25),
        }
    }

    /// The shots of a salvo, and the pause after it (`fireDelay`).
    fn salvo(self, hard: bool) -> (usize, f32) {
        match (self, hard) {
            (Self::Rocket, _) => (ROCKET_HOLES.len(), 1.1),
            (Self::Cannon, _) => (1, 1.5),
            (Self::MookLauncher, false) => (3, 2.1),
            (Self::MookLauncher, true) => (5, 1.7),
        }
    }
}

/// `TankWeapon.RunFiring`.
#[derive(Debug, Clone, Default)]
struct Gun {
    /// `fire`: it lasts to the end of a salvo.
    fires: bool,
    has_fired: bool,
    /// `fireCounter`.
    time: f32,
    pause: f32,
    /// How many shots of the salvo are gone.
    shots: usize,
    /// Of the Terrorkannon.
    frame: usize,
    frame_time: f32,
    /// The column of the sheet.
    cell: usize,
}

impl Gun {
    /// `TankWeapon.Fire`.
    fn pull(&mut self) {
        if !self.has_fired {
            self.time = 0.0;
        }
        self.fires = true;
    }

    /// The number of the shot that leaves.
    fn run(&mut self, kind: TankKind, is_ready: bool, hard: bool, dt: f32) -> Option<usize> {
        self.pause -= dt;
        let mut shot = None;
        if self.fires && is_ready && self.pause <= 0.0 {
            self.time += dt;
            if self.time > 0.0 && self.step(kind, dt, &mut shot) {
                let is_launcher = kind == TankKind::MookLauncher;
                self.time -= FIRE_RATE * if hard && is_launcher { 0.75 } else { 1.0 };
                let (shots, pause) = kind.salvo(hard);
                if self.shots >= shots {
                    (self.fires, self.shots, self.pause) = (false, 0, pause);
                }
            }
        }
        self.has_fired = self.fires;
        shot
    }

    /// True at the end of a shot.
    fn step(&mut self, kind: TankKind, dt: f32, shot: &mut Option<usize>) -> bool {
        let leaves = match kind {
            TankKind::Rocket | TankKind::Cannon => true,
            TankKind::MookLauncher => {
                self.frame_time += dt;
                if self.frame_time <= FRAME_TIME {
                    return false;
                }
                self.frame_time -= FRAME_TIME;
                self.frame = (self.frame + 1) % LAST_FRAME;
                self.cell = match self.frame {
                    0 => 0,
                    frame => TURRET_FIRES + frame,
                };
                self.frame == THROW_FRAME
            }
        };
        if leaves {
            *shot = Some(self.shots);
            self.shots += 1;
        }
        matches!(kind, TankKind::Rocket | TankKind::Cannon) || self.frame == 0
    }
}

/// `EnemyActionType`.
#[derive(Debug, Clone, PartialEq)]
enum Order {
    Wait(f32),
    LookForEnemy,
    Greet,
    /// To a column.
    Move(i32),
    /// To a column, with the time since the order.
    Face(i32, f32),
    Fire(f32),
    BecomeIdle,
}

/// `TankPolyAI`.
#[derive(Debug, Clone)]
struct Driver {
    orders: VecDeque<Order>,
    is_alerted: bool,
    /// `walkDirection`: where an alerted driver looks for the hero.
    side: f32,
    /// `availableGridPoints`.
    columns: Vec<i32>,
    /// `thoughtsWithoutSeeingPlayer` and `salvosFired`.
    lost: u32,
    salvos: u32,
    /// `timeOnSameSpot`.
    column: i32,
    still: f32,
    rng: u32,
}

impl Driver {
    fn new((col, row): (i32, i32)) -> Self {
        Self {
            // `InitialSetup`.
            orders: [Order::Face(0, 0.0)].into(),
            is_alerted: false,
            side: 1.0,
            columns: vec![],
            lost: 0,
            salvos: 0,
            column: col,
            still: 0.0,
            rng: (col * 7919 + row * 104_729 + 1) as u32,
        }
    }

    fn between(&mut self, from: f32, to: f32) -> f32 {
        from + (to - from) * next_unit(&mut self.rng)
    }

    /// `SetupAvailableGridPoints`.
    fn survey(&mut self, grid: &TerrainGrid, feet: Vec2) {
        let (col, row) = (cell_of(feet.x), cell_of(feet.y + 4.0));
        let is_free = |col: i32| {
            let is_open = |row| !grid.is_solid(col, row);
            grid.is_solid(col, row - 1) && is_open(row) && is_open(row + 1)
        };
        let reach = |side: i32| (1..=PATROL).map(move |far| col + side * far);
        let left = reach(-1).take_while(|&col| is_free(col));
        self.columns = left
            .chain(reach(1).take_while(|&col| is_free(col)))
            .collect();
    }

    /// `DoIdleThink`.
    fn think_idly(&mut self, col: i32) {
        let mut round = 0;
        while round < self.between(3.0, 6.0) as u32 {
            round += 1;
            let wait = self.between(1.0, 2.0);
            self.orders.extend([Order::Wait(wait), Order::LookForEnemy]);
            if self.between(0.0, 1.0) > 0.4 {
                let mut others = self.columns.clone();
                others.retain(|&other| other != col);
                let pick = self.between(0.0, others.len() as f32) as usize;
                let goal = others.get(pick).filter(|&goal| (goal - col).abs() >= 2);
                self.orders.extend(goal.map(|&goal| Order::Move(goal)));
            }
            self.orders.push_back(Order::LookForEnemy);
        }
    }

    /// `DoAlertedThink`. `hero` is the way to him if the driver sees him.
    fn think_alerted(&mut self, col: i32, facing: f32, hero: Option<f32>) {
        self.orders
            .extend([Order::Wait(REACTION / 2.0), Order::Fire(ATTACK_TIME)]);
        match hero {
            None => {
                self.lost += 1;
                if self.lost > 5 {
                    self.orders.push_back(Order::BecomeIdle);
                }
            }
            Some(way) if way * facing < 0.0 => {
                self.orders
                    .push_back(Order::Face(col - facing as i32 * 2, 0.0));
            }
            Some(_) => self.lost = 0,
        }
        self.salvos += 1;
        let wait = if self.salvos <= 3 { 2.5 } else { 4.5 };
        self.salvos %= 4;
        let wait = self.between(wait, wait + 1.0);
        self.orders.push_back(Order::Wait(wait));
    }

    /// `FullyAlert`.
    fn alert(&mut self, feet: Vec2, hero: Vec2) {
        self.is_alerted = true;
        self.side = (hero.x - feet.x).signum();
        self.orders = [
            Order::Wait(0.2),
            Order::Greet,
            Order::Wait(REACTION),
            Order::Face(cell_of(hero.x), 0.0),
        ]
        .into();
    }
}

#[derive(Component, Debug, Clone)]
#[require(Engine = ENGINE, Roofs)]
pub struct MookTank {
    pub kind: TankKind,
    /// Where the level puts it.
    pub cell: (i32, i32),
    /// It has the tag `Boss`.
    pub is_boss: bool,
    pub feet: Vec2,
    pub hull: Armor,
    pub turret: Armor,
    /// The hull has blown up, and the turret has.
    pub dead: bool,
    is_turret_dead: bool,
    /// The time up to the death of the other part.
    fuse: Option<f32>,
    /// How long the hull and the turret are still red.
    hurt: [f32; 2],
    pub chassis: Chassis,
    /// `facingDirection`: the side to which it is or turns, and the side of its
    /// picture.
    pub facing: f32,
    looks: f32,
    /// `turnFrame`.
    turn: usize,
    /// The column of the sheet.
    frame: usize,
    frame_time: f32,
    driver: Driver,
    gun: Gun,
    /// The time since the last shot of every rocket hole.
    holes: [f32; 4],
    has_started: bool,
}

#[derive(Component)]
pub struct TankTurret;

/// The number of a hole of the rocket tank.
#[derive(Component)]
pub struct RocketHole(pub usize);

impl MookTank {
    /// Packs hull/turret visual state (`gun.cell`, wreck/dead, hurt flashes, hull `frame` + `looks`)
    /// so `dress_tanks` renders identical hull, turret aiming, and damage sprites on remote Clients.
    pub(crate) fn net_pack_state(&self) -> (u8, i8) {
        let gun_cell = (self.gun.cell.min(15) as u8) & 0x0F;
        let flags = gun_cell
            | (u8::from(self.is_turret_dead) << 4)
            | (u8::from(self.dead) << 5)
            | (u8::from(self.hurt[0] > 0.0) << 6)
            | (u8::from(self.hurt[1] > 0.0) << 7);
        let frame_signed =
            ((self.frame.min(100) as i8) + 1) * if self.looks < 0.0 { -1 } else { 1 };
        (flags, frame_signed)
    }

    pub(crate) fn net_apply_state(&mut self, extra: u8, ladder_px: i8, pos: Vec2) {
        self.gun.cell = (extra & 0x0F) as usize;
        self.is_turret_dead = (extra & 0x10) != 0;
        self.dead = (extra & 0x20) != 0;
        self.hurt[0] = if (extra & 0x40) != 0 { HURT_TIME } else { 0.0 };
        self.hurt[1] = if (extra & 0x80) != 0 { HURT_TIME } else { 0.0 };
        if ladder_px != 0 {
            self.looks = if ladder_px < 0 { -1.0 } else { 1.0 };
            self.facing = self.looks;
            self.frame = (ladder_px.unsigned_abs().saturating_sub(1)) as usize;
        }
        self.feet = pos - Vec2::Y * HULL_SPRITE;
    }

    pub fn new(kind: TankKind, cell: (i32, i32), feet: Vec2) -> Self {
        let [hull, turret] = kind.health().map(Armor::new);
        Self {
            kind,
            cell,
            is_boss: false,
            feet,
            hull,
            turret,
            dead: false,
            is_turret_dead: false,
            fuse: None,
            hurt: [0.0; 2],
            chassis: Chassis::default(),
            facing: -1.0,
            looks: -1.0,
            turn: 0,
            frame: 0,
            frame_time: 0.0,
            driver: Driver::new(cell),
            gun: Gun::default(),
            holes: [f32::MAX; 4],
            has_started: false,
        }
    }

    pub fn is_alerted(&self) -> bool {
        self.driver.is_alerted
    }

    /// `TankMookLauncher.Start` for one player, and `InitialSetup`.
    fn start(&mut self, grid: &TerrainGrid, hard: bool) {
        self.has_started = true;
        self.driver.survey(grid, self.feet);
        if self.kind == TankKind::MookLauncher {
            for armor in [&mut self.hull, &mut self.turret] {
                let boss = if self.is_boss { 2.0 } else { 1.0 };
                let hard = if hard { 1.33 } else { 1.0 };
                armor.hp = (armor.hp as f32 * boss * hard).round() as i32;
            }
        }
    }

    fn is_turning(&self) -> bool {
        self.facing != self.looks || self.turn > 0
    }

    /// `HeroController.CanSeePlayer`.
    fn sees(&self, grid: &TerrainGrid, side: f32, keen: f32, hero: Vec2) -> bool {
        sees_within(self.kind.sight() * keen, grid, self.feet, side, hero)
    }

    fn think(&mut self, grid: &TerrainGrid, heroes: &[Vec2]) {
        let col = cell_of(self.feet.x);
        if !self.driver.is_alerted {
            self.driver.think_idly(col);
            return;
        }
        let side = self.driver.side;
        let seen = heroes.iter().copied();
        let seen = seen.filter(|&hero| self.sees(grid, side, KEEN_SIGHT, hero));
        let hero = nearest(seen, self.feet);
        let way = hero.map(|hero| hero.x - self.feet.x);
        self.driver.think_alerted(col, self.facing, way);
    }

    /// `PolymorphicAI.GetInput` and `Tank.RunInput`.
    fn steer(&mut self) -> Option<Sfx> {
        let mut way = 0.0;
        if self.chassis.is_grounded {
            match self.driver.orders.front() {
                Some(Order::Fire(_)) => self.gun.pull(),
                Some(Order::Move(col)) => {
                    let gap = *col as f32 * TILE - self.feet.x;
                    way = if gap.abs() > 1.0 { gap.signum() } else { 0.0 };
                }
                Some(Order::Face(col, _)) => {
                    let gap = (col - cell_of(self.feet.x)) as f32;
                    way = if gap * self.facing < 0.0 {
                        -self.facing
                    } else {
                        0.0
                    };
                }
                _ => {}
            }
        }
        self.chassis.vel.x = 0.0;
        if way * self.facing < 0.0 {
            self.facing = way;
            return Some(Sfx::TankTurn);
        }
        if !self.is_turning() {
            self.chassis.vel.x = way * SPEED;
        }
        None
    }

    /// `RunAnimations`.
    fn animate(&mut self, dt: f32) -> Option<Sfx> {
        let is_rolling = self.chassis.vel.x != 0.0;
        if !self.is_turning() {
            self.frame_time += dt;
            if self.frame_time > FRAME_TIME {
                self.frame_time -= FRAME_TIME;
                self.frame = if is_rolling {
                    (self.frame + 1) % ROLLING
                } else {
                    0
                };
            }
            return None;
        }
        self.frame_time += dt;
        if self.frame_time <= TURN_TIME {
            return None;
        }
        self.frame_time -= TURN_TIME;
        if self.facing == self.looks {
            self.turn -= 1;
        } else if self.turn == TURN_FRAMES {
            self.turn -= 1;
            self.looks = self.facing;
        } else {
            self.turn += 1;
        }
        // `SetSpriteTurn` and `TankrocketBattery.hidingHoles`.
        self.frame = HULL_TURN + self.turn;
        (self.gun.fires, self.gun.cell) = (false, self.turn);
        if self.kind == TankKind::Rocket {
            self.gun.shots = 0;
        }
        (self.turn == 0).then_some(Sfx::TankSettle)
    }

    /// `PolymorphicAI.RunQueue`. True when it shows its bubble.
    fn follow(&mut self, grid: &TerrainGrid, heroes: &[Vec2], dt: f32) -> bool {
        let col = cell_of(self.feet.x);
        let is_done = match self.driver.orders.front_mut() {
            None => return false,
            Some(Order::Wait(left) | Order::Fire(left)) => {
                *left -= dt;
                *left <= 0.0
            }
            Some(Order::Face(_, time)) => {
                *time += dt;
                *time > 0.05
            }
            Some(Order::Move(goal)) => {
                let gap = *goal as f32 * TILE - self.feet.x;
                self.driver.side = self.facing;
                self.driver.still += dt;
                if self.driver.column != col {
                    (self.driver.column, self.driver.still) = (col, 0.0);
                }
                gap.abs() < ARRIVAL || self.driver.still > PATIENCE
            }
            Some(Order::Greet | Order::LookForEnemy | Order::BecomeIdle) => true,
        };
        if !is_done {
            return false;
        }
        self.driver.still = 0.0;
        match self.driver.orders.pop_front() {
            Some(Order::Greet) => return true,
            Some(Order::LookForEnemy) => {
                let seen = heroes.iter().copied();
                let seen = seen.filter(|&hero| self.sees(grid, self.facing, 1.0, hero));
                let seen = nearest(seen, self.feet);
                if let Some(hero) = seen.filter(|_| !self.driver.is_alerted) {
                    self.driver.alert(self.feet, hero);
                }
            }
            Some(Order::BecomeIdle) => {
                self.driver.is_alerted = false;
                self.driver.orders.clear();
                self.driver.survey(grid, self.feet);
            }
            _ => {}
        }
        false
    }

    /// `TankMookLauncher.FireWeapon`: the speed of a mook.
    fn throw(&mut self, hero: Option<Vec2>) -> Vec2 {
        let power = match hero.map(|hero| hero - self.feet) {
            Some(way) => (0.2 + way.x.abs() / 200.0 + way.y / 300.0).max(0.25),
            None => self.driver.between(1.0, 1.5),
        };
        let scatter = self.driver.between(0.9, 1.1);
        Vec2::new(self.facing * 230.0 * scatter, 260.0) * power
    }

    /// The boxes of the hull and of the turret.
    fn shells(&self) -> [Shell; 2] {
        let (front, half, top) = self.kind.turret();
        let middle = |x: f32, low: f32, high: f32| self.feet + Vec2::new(x, (low + high) * 0.5);
        [
            (
                middle(0.0, 0.0, HULL_TOP),
                Vec2::new(HULL_HALF, HULL_TOP * 0.5),
            ),
            (
                middle(front * self.looks, HULL_TOP, top),
                Vec2::new(half, (top - HULL_TOP) * 0.5),
            ),
        ]
        .map(|(center, half)| Shell {
            center,
            half,
            round: 0.0,
        })
    }

    fn roofs(&self) -> [OneWayPlatform; 2] {
        self.shells()
            .map(|Shell { center, half, .. }| OneWayPlatform {
                min_x: center.x - half.x,
                max_x: center.x + half.x,
                top: center.y + half.y,
                is_floor: false,
            })
    }

    /// `None` while the turret turns or is a wreck.
    fn hole_cell(&self, hole: usize) -> Option<usize> {
        let time = self.holes[hole];
        let frame = HOLE_FRAMES.iter().position(|&end| time < end);
        let is_seen = self.turn == 0 && !self.is_turret_dead;
        is_seen.then(|| frame.map_or(0, |frame| frame + 1))
    }
}

fn frame_rect(frame: usize, size: f32) -> Rect {
    let left = frame as f32 * size;
    Rect::new(left, 0.0, left + size, size)
}

pub fn spawn_tank(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    tank: MookTank,
    z: f32,
) -> Entity {
    let part = |image: &Handle<Image>, size: f32| Sprite {
        image: image.clone(),
        rect: Some(frame_rect(0, size)),
        ..default()
    };
    let kind = tank.kind;
    // The hull covers the turret.
    let above = Vec3::new(0.0, TURRET_SPRITE - HULL_SPRITE, -0.002);
    let turret = part(&sprites.mook_tank_turrets[kind as usize], CELL);
    let at = tank.feet + Vec2::Y * HULL_SPRITE;
    let hull = part(&sprites.mook_tank_chassis, CELL);
    let mut tank = commands.spawn((tank, hull, Transform::from_translation(at.extend(z))));
    tank.with_child((TankTurret, turret, Transform::from_translation(above)));
    if kind == TankKind::Rocket {
        for (i, at) in ROCKET_HOLES.iter().enumerate() {
            let hole = part(&sprites.mook_tank_rocket_hole, HOLE_CELL);
            let at = Vec3::new(-at.x, at.y - HULL_SPRITE, -0.001);
            tank.with_child((RocketHole(i), hole, Transform::from_translation(at)));
        }
    }
    tank.id()
}

/// The blows to the hulls and the turrets.
pub fn strike_tanks(mut blows: Blows, mut tanks: Query<(Entity, &mut MookTank, &Children)>) {
    let mut parts = vec![];
    let mut bodies = vec![];
    for (entity, tank, children) in &tanks {
        let [hull, turret] = tank.shells();
        if !tank.dead {
            parts.push((entity, 0));
            bodies.push((entity, tank.hull.hp, hull));
        }
        if !tank.is_turret_dead {
            parts.push((entity, 1));
            bodies.push((children[0], tank.turret.hp, turret));
        }
    }
    for (i, damage, _) in blows.at_bodies(&bodies) {
        let (entity, part) = parts[i];
        if let Ok((_, mut tank, _)) = tanks.get_mut(entity) {
            tank.hurt[part] = HURT_TIME;
            let armor = if part == 0 {
                &mut tank.hull
            } else {
                &mut tank.turret
            };
            armor.take(damage);
        }
    }
}

/// `Tank.Update`, `TankWeapon.Update`, and `PolymorphicAI.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn drive_tanks(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    settings: Option<Res<GameSettings>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<MookTank>)>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut tanks: Query<
        (
            Entity,
            &mut MookTank,
            &mut Engine,
            &mut Transform,
            Option<&mut Acting>,
        ),
        (Without<Player>, Without<Mook>),
    >,
) {
    let (Some(dt), Ok(view)) = (enemy_step(&fb, &time), cameras.single()) else {
        return;
    };
    let hard = settings.is_some_and(|settings| settings.mode.is_hard());
    let sprites = sprites.as_deref();
    let heroes = hero.all_feet();
    let hides = |slot: PlayerSlot| fb.buffs_for(slot.0).is_some_and(|b| b.hides_player());
    let prey: Vec<_> = (hero.all())
        .filter(|(slot, _)| !hides(*slot))
        .map(|(_, feet)| feet)
        .collect();
    for (entity, mut tank, mut engine, mut tf, mut acting) in &mut tanks {
        if !tank.has_started {
            tank.start(&grid, hard);
        }
        tank.hull.cool(dt);
        tank.turret.cool(dt);
        tank.hurt = tank.hurt.map(|left| left - dt);
        tank.holes = tank.holes.map(|time| time + dt);

        let feet = tank.feet;
        if !tank.dead && (tank.hull.hp <= 0 || feet.y < OUT_OF_MAP) {
            (tank.dead, tank.hull.hp) = (true, 0);
            tank.fuse.get_or_insert(FUSE);
            blow_up(&mut commands, &mut fb, wreck_at(feet).giving_grace());
        }
        if !tank.is_turret_dead && tank.turret.hp <= 0 {
            tank.is_turret_dead = true;
            tank.fuse.get_or_insert(FUSE);
            let wreck = WreckBlast {
                units: TURRET_UNITS,
                ..wreck_at(feet + TURRET_BLAST)
            };
            blow_up(&mut commands, &mut fb, wreck);
        }
        if let Some(fuse) = &mut tank.fuse {
            *fuse -= dt;
            if *fuse <= 0.0 {
                (tank.hull.hp, tank.turret.hp) = (0, 0);
            }
        }

        if acting.is_none() && !is_near(view, tank.feet, ACTIVE_MARGIN) {
            engine.runs = false;
            continue;
        }

        let is_alive = !tank.dead && !tank.is_turret_dead;
        let pace = if hard { HARD_PACE } else { 1.0 };
        let mut sounds = [None, None];
        let mut is_scripted = false;
        if is_alive {
            if let Some(act) = acting.as_deref_mut() {
                is_scripted = true;
                tank.driver.orders.clear();
                let stance = Stance {
                    feet: tank.feet,
                    facing: tank.facing,
                    grounded: tank.chassis.is_grounded,
                    half_width: None,
                };
                tank.chassis.vel.x = 0.0;
                match act.step(&grid, stance, dt * pace) {
                    Some(deed) => {
                        if deed.fires && tank.chassis.is_grounded {
                            tank.gun.pull();
                        }
                        if deed.greets {
                            emit_vfx(&mut fb.vfx, VfxEvent::AlertBubble { pos: feet + BUBBLE });
                        }
                        if deed.side * tank.facing < 0.0 {
                            tank.facing = deed.side;
                            sounds[0] = Some(Sfx::TankTurn);
                        } else if !tank.is_turning() {
                            tank.chassis.vel.x = deed.side * SPEED;
                        }
                        if act.is_alerted && !tank.driver.is_alerted {
                            tank.driver.is_alerted = true;
                            tank.driver.side = tank.facing;
                        }
                        if act.is_empty() {
                            commands.entity(entity).remove::<Acting>();
                        }
                    }
                    None => {
                        if act.is_alerted && !tank.driver.is_alerted {
                            tank.driver.is_alerted = true;
                            tank.driver.side = tank.facing;
                        }
                        commands.entity(entity).remove::<Acting>();
                    }
                }
            } else {
                let thinks = tank.is_alerted() || is_near(view, feet, THINK_MARGIN);
                if thinks && tank.driver.orders.is_empty() {
                    tank.think(&grid, &prey);
                }
                sounds[0] = tank.steer();
            }
        } else {
            tank.chassis.vel.x = 0.0;
        }
        if !tank.dead {
            sounds[1] = tank.animate(dt);
        }
        for sfx in sounds.into_iter().flatten() {
            emit_sfx(&mut fb.sfx, sfx);
        }

        let mut feet = tank.feet;
        tank.chassis.roll(&mut feet, &mut grid, &mut fb, dt);
        let (aside, damage) = tank.chassis.stand(&mut feet, &mut grid, &mut fb, dt);
        tank.feet = feet;
        if damage > 0 {
            tank.hurt[0] = HURT_TIME;
            tank.hull.take(damage);
            tank.driver.survey(&grid, feet);
        }
        tank.chassis.crush(
            feet,
            &mut commands,
            &mut grid,
            &mut fb,
            &mut enemy_booms,
            sprites,
            &mut mooks,
            &heroes,
        );
        let at = feet + Vec2::new(aside, HULL_SPRITE);
        (tf.translation.x, tf.translation.y) = at.into();
        engine.runs = tank.chassis.vel.x != 0.0;
        if !is_alive {
            continue;
        }

        let kind = tank.kind;
        let is_ready = !tank.is_turning();
        let shot = tank.gun.run(kind, is_ready, hard, dt);
        if let (Some(shot), Some(sprites)) = (shot, sprites) {
            let facing = Vec2::new(tank.facing, 1.0);
            match kind {
                TankKind::Rocket => {
                    tank.holes[shot] = 0.0;
                    let at = feet + (ROCKET_HOLES[shot] + ROCKET_OFFSET) * facing;
                    let wobble = tank.driver.between(0.0, 1.0);
                    EnemyRocket::seeking(Vec2::new(tank.facing * ROCKET_SPEED, 0.0), wobble)
                        .launch(
                            &mut commands,
                            sprites.enemy_rocket.clone(),
                            at.extend(Z_ENEMY_BULLET + 0.1),
                        );
                }
                TankKind::Cannon => {
                    let at = feet + Vec2::new(22.0, 39.0) * facing;
                    EnemyRocket::seeking(Vec2::new(tank.facing * 220.0, 0.0), 0.0).launch(
                        &mut commands,
                        sprites.enemy_rocket.clone(),
                        at.extend(Z_ENEMY_BULLET + 0.1),
                    );
                }
                TankKind::MookLauncher => {
                    let (at, vel) = (
                        feet + MUZZLE * facing,
                        tank.throw(nearest(prey.iter().copied(), feet)),
                    );
                    let kind = MookKind::Suicide;
                    let mook =
                        spawn_mook_with_vel(&mut commands, sprites, at, vel, kind, false, false);
                    commands.entity(mook).insert(ThrownMook::rolling());
                }
            }
            emit_sfx(&mut fb.sfx, Sfx::Rocket);
        }

        // `TryForgetPlayer`.
        if !is_scripted {
            if tank.is_alerted()
                && heroes.is_empty()
                && !tank.driver.orders.contains(&Order::BecomeIdle)
            {
                tank.driver.orders.push_back(Order::BecomeIdle);
            }
            if tank.follow(&grid, &prey, dt * pace) {
                let pos = feet + BUBBLE;
                emit_vfx(&mut fb.vfx, VfxEvent::AlertBubble { pos });
            }
        }
    }
}

/// Shows the frames, and puts the platforms on their places.
#[allow(clippy::type_complexity)]
pub fn dress_tanks(
    mut tanks: Query<(&MookTank, &mut Sprite, &mut Roofs, &Children)>,
    mut parts: Query<
        (
            &mut Sprite,
            &mut Transform,
            &mut Visibility,
            Option<&RocketHole>,
        ),
        (Without<MookTank>, Or<(With<TankTurret>, With<RocketHole>)>),
    >,
) {
    for (tank, mut hull, mut roofs, children) in &mut tanks {
        roofs.0 = tank.roofs().to_vec();
        let is_flipped = tank.looks > 0.0;
        let tint = |hurt: f32| if hurt > 0.0 { HURT } else { Color::WHITE };
        let cell = if tank.dead { HULL_WRECK } else { tank.frame };
        hull.rect = Some(frame_rect(cell, CELL));
        (hull.flip_x, hull.color) = (is_flipped, tint(tank.hurt[0]));
        for part in children {
            let Ok((mut sprite, mut tf, mut visibility, hole)) = parts.get_mut(*part) else {
                continue;
            };
            sprite.flip_x = is_flipped;
            let Some(&RocketHole(hole)) = hole else {
                let cell = if tank.is_turret_dead {
                    TURRET_WRECK
                } else {
                    tank.gun.cell
                };
                sprite.rect = Some(frame_rect(cell, CELL));
                sprite.color = tint(tank.hurt[1]);
                continue;
            };
            tf.translation.x = ROCKET_HOLES[hole].x * tank.looks;
            *visibility = match tank.hole_cell(hole) {
                Some(cell) => {
                    sprite.rect = Some(frame_rect(cell, HOLE_CELL));
                    Visibility::Inherited
                }
                None => Visibility::Hidden,
            };
        }
    }
}
