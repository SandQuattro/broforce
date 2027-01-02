//! The helicopter that takes the hero away (`Helicopter`): it hangs over the last
//! checkpoint, and its rotor cuts whoever touches it. Anybody can shoot it down, even
//! with the hero on its ladder, and then another one comes.

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::bosses::MookMech;
use crate::coop::{MAX_LOCAL_PLAYERS, PlayerSlot};
use crate::doodads::{DoodadSprites, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, feet_of};
use crate::extraction::{
    ExtractionPhase, ExtractionSprites, ExtractionState, FlightView, HeliOrder, Z_HELI,
};
use crate::flame_worm::{enemy_step, strike_all};
use crate::hell_air::smoulder;
use crate::player::bros::damage_ground_range;
use crate::player::{
    EnemyExplosion, GunVisual, Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
    UnitBlast, WreckBlast, Z_PLAYER,
};
use crate::terrain::{TerrainGrid, cells_in_circle};
use crate::vehicles::Engine;
use crate::vfx::{Breakable, VfxEvent, emit_vfx, next_unit};

const HEALTH: i32 = 3;
/// `Enter`: how high it hangs over the place it is called to.
const HEIGHT: f32 = 70.0;
/// How far away the first one of a level appears, and all others, with the shares of
/// the way that they fly in the first second.
const FIRST: (f32, Vec2) = (200.0, Vec2::new(2.0, 3.0));
const OTHER: (f32, Vec2) = (500.0, Vec2::new(0.2, 0.3));
/// `CallInNewHelicopter`.
const NEXT_DELAY: f32 = 4.0;
/// `Leave`: so far away is its next goal, and so near it no longer looks for it.
const AWAY: f32 = 500.0;
const AWAY_ENOUGH: f32 = 100.0;
/// `movementM` of an arrival, `leaveMovementM`, and how far both grow.
const PULL_IN: f32 = 5.0;
const PULL_OUT: f32 = 1.5;
const MAX_PULL: f32 = 10.0;
const AWAY_SPEED: f32 = 350.0;
/// The radius of the `SphereCast` that looks for a free way, and our step along it.
const ROOM: f32 = 50.0;
const LOOK_STEP: f32 = 8.0;
/// `CheckDirection`: the angles from the vertical to the side that it likes more.
const WAYS: [f32; 4] = [45.0, 75.0, 25.0, 90.0];

/// Its `BoxCollider`.
pub(crate) const SHELL: (Vec2, Vec2) = (Vec2::new(4.0, 20.0), Vec2::new(20.0, 12.15));
/// The hub of the rotor and how far it cuts.
const HUB: Vec2 = Vec2::new(0.0, 34.0);
const CUTS: Vec2 = Vec2::new(23.0, 5.0);
const CUT_DAMAGE: i32 = 20;
const CUT_FORCE: Vec2 = Vec2::new(300.0, 250.0);

/// The middle of the falling body: where it touches the ground and blows up.
pub(crate) const MIDDLE: Vec2 = Vec2::new(0.0, 24.0);
pub(crate) const BODY_RADIUS: f32 = 24.0;
pub(crate) const FALL: f32 = 120.0;
pub(crate) const SMOKE_PAUSE: f32 = 0.0334;
/// `Death`.
const BLAST_DAMAGE: i32 = 15;
const BLAST: UnitBlast = UnitBlast::new(128.0, 48.0, 200.0, 10.0);
const DIG: f32 = 80.0;

/// `AnimatedTexture` of the body: it turns round in its frames, and looks to the
/// right in the first one and to the left in the other.
const BODY_CELL: Vec2 = Vec2::new(96.0, 64.0);
const FRAMES: usize = 12;
const FRAME_TIME: f32 = 0.066;
const RIGHT: usize = 0;
const LEFT: usize = 4;
/// Faster than that it turns to where it flies.
const TURN_SPEED: f32 = 60.0;
/// `SetLadderTransistion`: where the ladder hangs in every frame, and at first.
const LADDER_AT: [f32; FRAMES] = [
    6.0, 3.0, 0.0, -3.0, -6.0, -11.0, -16.0, -10.0, 0.0, 10.0, 16.0, 11.0,
];
const LADDER_FIRST: f32 = 3.0;
const LADDER_TOP: f32 = -1.0;
const RUNGS: usize = 7;
const RUNG: f32 = 8.0;
/// `ladderVictoryCollider`, seen from the ladder, and the `OverlapSphere` at the feet
/// of a hero.
const LADDER_ZONE: Shell = Shell {
    center: Vec2::new(0.0, -18.0),
    half: Vec2::new(2.6, 32.0),
    round: 4.0,
};
/// `AttachToHelicopter`: how far from the middle he hangs.
const SEAT: f32 = 5.0;
/// Seconds the extraction chopper waits on station in co-op after the first
/// teammate grabs the ladder so alive teammates can also board before takeoff.
const COOP_BOARD_WAIT: f32 = 3.0;

const ROTOR_CELL: Vec2 = Vec2::new(96.0, 16.0);
const ROTOR_AT: Vec3 = Vec3::new(0.0, 41.0, 0.2);
const ROTOR_FRAMES: usize = 4;
const ROTOR_FRAME_TIME: f32 = 0.017;
/// It is before the body when it looks to the right, and behind it otherwise.
const BLADE_AT: Vec3 = Vec3::new(-34.0, 29.76, 0.25);
const BLADE_SPIN: f32 = 3000.0_f32.to_radians();
const BODY_AT: Vec3 = Vec3::new(0.0, 34.0, 0.0);
const LADDER_Z: f32 = -0.3;
/// Before the whole helicopter.
pub(crate) const Z_RIDER: f32 = Z_HELI + 0.5;

#[derive(Clone, Copy, PartialEq)]
enum Course {
    /// With `sinCounter`.
    Landing(f32),
    TakingOff,
    FlyingStraight,
    /// With `crashTime`.
    Crashing(f32),
}

#[derive(Component)]
pub struct Helicopter {
    pub health: i32,
    pub vel: Vec2,
    /// Where the hero is.
    pickup: Vec2,
    target: Vec2,
    course: Course,
    /// `movementM`.
    pull: f32,
    /// `arriveDelay`.
    delay: f32,
    /// The side it looks to, its frame, and whether it turns.
    idle: usize,
    frame: usize,
    turns: bool,
    frame_time: f32,
    pub ladder: f32,
    /// Where the hero hangs, seen from the top of the ladder.
    rider: Option<Vec2>,
    /// Per-slot ladder attachment offsets for co-op boarding before takeoff.
    boarded: [Option<Vec2>; MAX_LOCAL_PLAYERS],
    /// Remaining co-op boarding window before takeoff once the first bro grabs on.
    board_wait: f32,
    is_bloody: bool,
    smoke: f32,
    time: f32,
    /// `HelicopterFake`: does not summon a replacement on crash and never wins on board.
    pub fake: bool,
    parts: Parts,
}

struct Parts {
    body: Entity,
    rotor: Entity,
    blade: Entity,
    ladder: Entity,
}

impl Helicopter {
    pub fn is_crashing(&self) -> bool {
        matches!(self.course, Course::Crashing(_))
    }

    pub fn is_slot_boarded(&self, slot: usize) -> bool {
        self.boarded.get(slot).and_then(|b| *b).is_some()
    }

    /// Packs helicopter visual flags for online replication (`frame 0..12`, `is_bloody`, `crashing`).
    pub fn net_pack_flags(&self) -> u8 {
        let f = (self.frame.min(FRAMES - 1) as u8) & 0x0F;
        let bloody = u8::from(self.is_bloody) << 4;
        let crashing = u8::from(matches!(self.course, Course::Crashing(_))) << 5;
        f | bloody | crashing
    }

    /// Applies replicated visual state on a remote Client and advances rotor animation.
    pub fn net_apply_visual(&mut self, ladder_px: f32, flags: u8, dt: f32) {
        self.ladder = ladder_px.clamp(-16.0, 16.0);
        self.frame = ((flags & 0x0F) as usize).min(FRAMES - 1);
        self.turns = !matches!(self.frame, LEFT | RIGHT);
        if matches!(self.frame, LEFT | RIGHT) {
            self.idle = self.frame;
        }
        self.is_bloody = (flags & 0x10) != 0;
        if (flags & 0x20) != 0 {
            if !matches!(self.course, Course::Crashing(_)) {
                self.course = Course::Crashing(0.0);
            }
        } else if matches!(self.course, Course::Crashing(_)) {
            self.course = Course::Landing(0.0);
        }
        self.time += dt;
    }

    /// Where the ladder hangs.
    fn ladder_top(&self, at: Vec2) -> Vec2 {
        at + Vec2::new(self.ladder, LADDER_TOP)
    }

    /// `StartTurningAnim` and `CheckIfTurningMustStop`.
    fn turn(&mut self, dt: f32) {
        let is_wrong = if self.idle == LEFT {
            self.vel.x > TURN_SPEED
        } else {
            self.vel.x < -TURN_SPEED
        };
        if is_wrong && !self.turns && !self.is_crashing() {
            self.turns = true;
            self.frame += 1;
            self.frame_time = 0.0;
        }
        if !self.turns && !self.is_crashing() {
            return;
        }
        self.frame_time += dt;
        if self.frame_time >= FRAME_TIME {
            self.frame_time -= FRAME_TIME;
            self.frame = (self.frame + 1) % FRAMES;
        }
        if self.turns {
            self.ladder = LADDER_AT[self.frame];
            if matches!(self.frame, LEFT | RIGHT) {
                self.idle = self.frame;
                self.turns = false;
            }
        }
    }

    /// `Update` of the four states: where it is after `dt`.
    fn step(&mut self, at: Vec2, dt: f32, now: f32) -> Vec2 {
        let way = self.target - at;
        match &mut self.course {
            Course::Landing(sway) => {
                self.vel += way * dt * self.pull;
                self.vel *= 1.0 - dt * 4.0;
                *sway += dt;
                self.vel.y += (*sway * 6.0).sin() * 60.0 * dt;
                self.pull = (self.pull + dt).min(MAX_PULL);
            }
            Course::TakingOff => {
                self.vel += way * dt * self.pull;
                self.vel *= 1.0 - dt * 6.0;
                self.pull = (self.pull + dt).min(MAX_PULL);
                if way.abs().max_element() < AWAY_ENOUGH {
                    self.course = Course::FlyingStraight;
                }
            }
            Course::FlyingStraight => {
                let goal = Vec2::new(AWAY_SPEED, now.sin() * 30.0);
                self.vel = self.vel.lerp(goal, dt);
            }
            Course::Crashing(time) => {
                *time += dt;
                self.vel.x = self.vel.x.max(25.0 - *time * 5.0) * (1.0 - dt);
                self.vel.y -= FALL * dt;
            }
        }
        at + self.vel * dt
    }

    /// `Leave`.
    fn leave(&mut self, grid: &TerrainGrid, at: Vec2) {
        self.target = at + best_way(grid, at, 1.0) * AWAY;
        self.pull = PULL_OUT;
        self.course = Course::TakingOff;
    }

    /// `StartCrashAnim`.
    fn crash(&mut self) {
        self.course = Course::Crashing(0.0);
        self.turns = false;
        self.frame_time = 0.0;
    }
}

/// `CheckDirection`: whether a helicopter fits through there. What touches it at the
/// start does not count (`SphereCast`).
fn is_free(grid: &TerrainGrid, from: Vec2, way: Vec2) -> bool {
    let around = cells_in_circle(grid, from, ROOM);
    let end = grid.world_size() + ROOM;
    (1..)
        .map(|step| from + way * step as f32 * LOOK_STEP)
        .take_while(|at| at.x > -ROOM && at.cmplt(end).all())
        .flat_map(|at| cells_in_circle(grid, at, ROOM))
        .all(|cell| around.contains(&cell))
}

/// `FindBestWayIn` and `FindBestWayOut`: it comes from the left (-1) and leaves to the
/// right (1) if it can.
fn best_way(grid: &TerrainGrid, from: Vec2, side: f32) -> Vec2 {
    let to = |side: f32| WAYS.map(|angle| angle * side);
    let angles = to(side).into_iter().chain([1.0]).chain(to(-side));
    let mut ways = angles.map(|angle| {
        let (sin, cos) = angle.to_radians().sin_cos();
        Vec2::new(sin, cos)
    });
    ways.find(|&way| is_free(grid, from, way))
        .unwrap_or(Vec2::Y)
}

/// `Damage` of anybody's shots and blasts (covers both extraction and drop-off helicopters).
pub fn strike_helicopters(
    mut blows: Blows,
    mut helicopters: Query<(&mut Helicopter, &Transform)>,
    mut intro_helis: Query<&mut crate::intro::IntroHeli, Without<Helicopter>>,
) {
    let mut helicopters: Vec<_> = helicopters.iter_mut().collect();
    let mut intro_helis: Vec<_> = intro_helis.iter_mut().collect();
    let split = helicopters.len();
    let mut shells: Vec<_> = helicopters
        .iter()
        .map(|(_, tf)| Shell {
            center: tf.translation.truncate() + SHELL.0,
            half: SHELL.1,
            round: 0.0,
        })
        .collect();
    shells.extend(intro_helis.iter().map(|heli| Shell {
        center: heli.pos + SHELL.0,
        half: SHELL.1,
        round: 0.0,
    }));
    for (i, damage) in blows.at(&shells) {
        if i < split {
            helicopters[i].0.health -= damage;
        } else {
            intro_helis[i - split].health -= damage;
        }
    }
}

pub(crate) fn spawn_helicopter(
    commands: &mut Commands,
    sprites: &ExtractionSprites,
    grid: &TerrainGrid,
    order: HeliOrder,
    is_first: bool,
) -> Entity {
    let target = order.pickup + Vec2::Y * HEIGHT;
    let (far, speed) = if is_first { FIRST } else { OTHER };
    let start = target + best_way(grid, target, -1.0) * far;
    let place = Transform::from_translation(start.extend(Z_HELI));
    let heli = commands.spawn((place, Visibility::default())).id();
    let mut part = |image: &Handle<Image>, rect: Option<Rect>, at: Vec3| {
        let sprite = Sprite {
            image: image.clone(),
            rect,
            flip_x: at == ROTOR_AT,
            ..default()
        };
        let place = Transform::from_translation(at);
        commands.spawn((sprite, place, ChildOf(heli))).id()
    };
    let cell = |size| Some(Rect::from_corners(Vec2::ZERO, size));
    let body = part(&sprites.body, cell(BODY_CELL), BODY_AT);
    let rotor = part(&sprites.rotor, cell(ROTOR_CELL), ROTOR_AT);
    let blade = part(&sprites.tail_blade, None, BLADE_AT);
    let top = Transform::from_xyz(LADDER_FIRST, LADDER_TOP, LADDER_Z);
    let ladder = commands
        .spawn((top, Visibility::default(), ChildOf(heli)))
        .with_children(|ladder| {
            for i in 0..RUNGS {
                let i = i as f32;
                ladder.spawn((
                    Sprite::from_image(sprites.ladder_rung.clone()),
                    Transform::from_xyz(0.0, -i * RUNG, i * 0.005),
                ));
            }
        })
        .id();
    let engine = Engine {
        clip: bro_audio::WORLD_HELICOPTER_LOOP[0],
        volume: 0.6,
        pitch: 1.0,
        near: 150.0,
        far: 320.0,
        runs: true,
    };
    let helicopter = Helicopter {
        health: HEALTH,
        vel: (target - start) * speed,
        pickup: order.pickup,
        target,
        course: Course::Landing(0.0),
        pull: PULL_IN,
        delay: order.delay,
        idle: RIGHT,
        frame: RIGHT,
        turns: false,
        frame_time: 0.0,
        ladder: LADDER_FIRST,
        rider: None,
        boarded: [None; MAX_LOCAL_PLAYERS],
        board_wait: 0.0,
        is_bloody: false,
        smoke: 0.0,
        time: 0.0,
        fake: order.fake,
        parts: Parts {
            body,
            rotor,
            blade,
            ladder,
        },
    };
    commands.entity(heli).insert((helicopter, engine));
    heli
}

/// `Enter`, `StartCrashAnim`, and `TestVanDammeAnim.IsOverFinish`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn board_helicopters(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    level: Option<Res<crate::level::LevelData>>,
    sprites: Option<Res<ExtractionSprites>>,
    mut end: ResMut<ExtractionState>,
    mut helicopters: Query<(&mut Helicopter, &Transform), Without<Player>>,
    mut heroes: Query<(
        Option<&PlayerSlot>,
        &mut Player,
        &mut Transform,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
    )>,
) {
    if let (Some(sprites), Some(order)) = (sprites, end.order.take()) {
        spawn_helicopter(&mut commands, &sprites, &grid, order, end.flights == 0);
        end.flights += 1;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let only_triggers_win = level.as_deref().is_some_and(|l| l.meta.only_triggers_win);
    for (mut heli, tf) in &mut helicopters {
        let at = tf.translation.truncate();
        if heli.health <= 0 && !heli.is_crashing() {
            heli.crash();
            if !heli.fake {
                end.order = Some(HeliOrder {
                    pickup: heli.pickup,
                    delay: NEXT_DELAY,
                    fake: false,
                });
            }
            let had_riders =
                heli.rider.take().is_some() || heli.boarded.iter().any(Option::is_some);
            heli.boarded = [None; MAX_LOCAL_PLAYERS];
            heli.board_wait = 0.0;
            if had_riders {
                for (_, _, mut hero, _, mut life) in &mut heroes {
                    hero.translation.z = Z_PLAYER;
                    if end.phase == ExtractionPhase::FakeRide
                        && let Some(life) = life.as_deref_mut()
                    {
                        life.invuln = 0.5;
                    }
                }
                if end.phase == ExtractionPhase::FakeRide {
                    end.fall_off_fake();
                } else {
                    end.fall_off();
                }
            }
            if end.is_over() {
                end.view = Some(FlightView::Rises);
            }
        }
        let top = heli.ladder_top(at);
        if end.phase == ExtractionPhase::Called && !heli.is_crashing() {
            let mut alive_slots: Vec<usize> = Vec::new();
            let mut first_feet: Option<Vec2> = None;
            for (slot_opt, mut player, hero, intro, mut life) in &mut heroes {
                let is_away =
                    intro.is_some_and(|i| i.pending) || life.as_deref().is_some_and(|l| l.dead);
                if is_away {
                    continue;
                }
                let idx = slot_opt.copied().unwrap_or(PlayerSlot::P1).index();
                alive_slots.push(idx);
                let feet = feet_of(&hero, SPRITE_OFFSET_Y);
                if heli.boarded[idx].is_none() && LADDER_ZONE.touches(feet - top, Vec2::ZERO) {
                    let side = if feet.x > at.x { 1.0 } else { -1.0 };
                    let seat = Vec2::new((at.x + side * SEAT).round(), feet.y.round());
                    player.facing = -side;
                    player.vel = Vec2::ZERO;
                    heli.boarded[idx] = Some(seat - top);
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(COOP_BOARD_WAIT + 1.0);
                    }
                    first_feet.get_or_insert(feet);
                }
            }
            let any_boarded = alive_slots.iter().any(|&i| heli.boarded[i].is_some());
            if any_boarded {
                let all_boarded = alive_slots.iter().all(|&i| heli.boarded[i].is_some());
                if !all_boarded && heli.board_wait <= 0.0 {
                    heli.board_wait = COOP_BOARD_WAIT;
                }
                if !all_boarded {
                    heli.board_wait = (heli.board_wait - dt).max(0.0);
                }
                if all_boarded || heli.board_wait <= 0.0 {
                    let mut boarded_mask = [false; MAX_LOCAL_PLAYERS];
                    for (i, seat) in heli.boarded.iter().enumerate() {
                        boarded_mask[i] = seat.is_some();
                    }
                    let seat_off = heli
                        .boarded
                        .iter()
                        .flatten()
                        .copied()
                        .next()
                        .unwrap_or(Vec2::new(SEAT, -16.0));
                    let anchor_feet = first_feet.unwrap_or(top + seat_off);
                    heli.rider = Some(seat_off);
                    heli.boarded = [None; MAX_LOCAL_PLAYERS];
                    heli.board_wait = 0.0;
                    heli.leave(&grid, at);
                    if only_triggers_win || heli.fake {
                        end.fly_away_fake(anchor_feet);
                    } else {
                        end.boarded_slots = boarded_mask;
                        end.fly_away(anchor_feet);
                    }
                }
            }
        }
    }
}

/// `Update`: the flight, the rotor, and the end of a falling one.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fly_helicopters(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut helicopters: Query<
        (Entity, &mut Helicopter, &mut Transform, &mut Engine),
        (Without<Player>, Without<Mook>, Without<MookCorpse>),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<(&mut MookCorpse, &Transform), Without<Mook>>,
    mechs: Query<&Transform, (With<MookMech>, Without<Helicopter>)>,
    mut rng: Local<u32>,
    mut layer: Local<u32>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let sprites = sprites.as_deref();
    let heroes = hero.all_feet();
    let metal = |slot: PlayerSlot| fb.buffs_for(slot.0).is_some_and(|b| b.metal_timer > 0.0);
    let metal: Vec<_> = hero.all().filter(|(slot, _)| metal(*slot)).collect();
    for (entity, mut heli, mut tf, mut engine) in &mut helicopters {
        let at = tf.translation.truncate();
        heli.time += dt;
        heli.turn(dt);
        if !heli.is_crashing() {
            // `Map.GetUnitsInRange`.
            let is_cut = |_: MookKind, feet: Vec2| {
                let way = feet + Vec2::Y * 6.0 - at - HUB;
                way.abs().cmple(CUTS).all()
            };
            let force = CUT_FORCE * Vec2::new(next_unit(&mut rng) * 2.0 - 1.0, 1.0);
            let mut cuts = strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites,
                &mut mooks,
                &heroes,
                (CUT_DAMAGE, force),
                is_cut,
            );
            for (mut body, tf) in &mut bodies {
                if is_cut(body.kind, body.feet(tf)) {
                    body.strike(CUT_DAMAGE, force);
                    cuts = true;
                }
            }
            // `Brominator.Damage`.
            if (metal.iter()).any(|(_, feet)| is_cut(MookKind::Regular, *feet)) {
                heli.health = 0;
            }
            if mechs
                .iter()
                .any(|tf| is_cut(MookKind::Regular, feet_of(tf, 24.0)))
            {
                heli.health = 0;
            }
            if cuts {
                heli.is_bloody = true;
                emit_sfx(&mut fb.sfx, Sfx::RotorCut);
            }
        }
        if heli.delay > 0.0 {
            heli.delay -= dt;
            engine.runs = heli.delay <= 0.0;
            continue;
        }
        let next = heli.step(at, dt, time.elapsed_secs());
        match heli.course {
            Course::Landing(_) => engine.far = (engine.far + dt * 80.0).min(500.0),
            // The victory drowns it.
            Course::TakingOff => engine.volume *= 1.0 - dt,
            Course::FlyingStraight => {}
            Course::Crashing(_) => {
                heli.smoke += dt;
                if heli.smoke > SMOKE_PAUSE
                    && let Some(sprites) = sprites
                {
                    heli.smoke -= SMOKE_PAUSE;
                    smoulder(&mut commands, sprites, at, &mut rng, &mut layer);
                }
                if !cells_in_circle(&grid, at + MIDDLE, BODY_RADIUS).is_empty() {
                    blow_up(&mut grid, &mut fb, &mut enemy_booms, at);
                    commands.entity(entity).try_despawn();
                }
            }
        }
        (tf.translation.x, tf.translation.y) = next.into();
    }
}

/// `Death`.
fn blow_up(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    at: Vec2,
) {
    let pos = at + MIDDLE;
    damage_ground_range(grid, fb, pos, DIG, BLAST_DAMAGE);
    explode_crash_fx(
        &mut fb.wrecks,
        enemy_booms,
        &mut fb.vfx,
        &mut fb.sfx,
        &mut fb.shake,
        at,
    );
}

/// Shared crash blast VFX/SFX/damage for both extraction and drop-off helicopters.
pub(crate) fn explode_crash_fx(
    wrecks: &mut Option<ResMut<Messages<WreckBlast>>>,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    shake: &mut Option<ResMut<crate::vfx::CameraShake>>,
    at: Vec2,
) {
    let pos = at + MIDDLE;
    if let Some(wrecks) = wrecks.as_deref_mut() {
        wrecks.write(WreckBlast {
            pos,
            damage: BLAST_DAMAGE,
            units: BLAST,
            gives_grace: false,
        });
    }
    if let Some(booms) = enemy_booms.as_deref_mut() {
        booms.write(EnemyExplosion {
            pos,
            radius: BLAST.kill,
            damage: BLAST_DAMAGE,
        });
    }
    for x in [24.0, 24.0, -24.0, -24.0] {
        let pos = pos + Vec2::X * x;
        emit_vfx(vfx, VfxEvent::Explosion { pos, radius: 24.0 });
    }
    let gibs = VfxEvent::DoodadGibs {
        doodad: Breakable::Helicopter,
        pos: at,
        force: Vec2::splat(100.0),
        vel: Vec2::Y * 100.0,
    };
    emit_vfx(vfx, gibs);
    emit_sfx(sfx, Sfx::Explosion);
    if let Some(camera) = shake.as_deref_mut() {
        camera.add(0.5);
    }
}

pub(crate) fn crash_dig_radius() -> (f32, i32) {
    (DIG, BLAST_DAMAGE)
}

/// The hero on the ladder (`AttachHeroToHelicopter`).
#[allow(clippy::type_complexity)]
pub fn carry_hero(
    time: Res<Time>,
    mut end: ResMut<ExtractionState>,
    helicopters: Query<(&Helicopter, &Transform), Without<Player>>,
    mut heroes: Query<(
        Option<&PlayerSlot>,
        &mut Player,
        &mut Transform,
        &mut Sprite,
        Option<&PlayerLife>,
    )>,
    mut guns: Query<(Option<&PlayerSlot>, &mut Visibility), With<GunVisual>>,
) {
    for (heli, tf) in &helicopters {
        let ladder_top = heli.ladder_top(tf.translation.truncate());
        if let Some(seat) = heli.rider {
            let base_feet = ladder_top + seat;
            let mut carried_any = false;
            for (idx, (_, player, mut hero, mut sprite, life)) in heroes.iter_mut().enumerate() {
                if life.is_some_and(|l| l.dead) {
                    continue;
                }
                let rung_offset = Vec2::new(
                    if idx % 2 == 0 { 0.0 } else { -seat.x * 2.0 },
                    -(idx as f32) * 10.0,
                );
                let feet = base_feet + rung_offset;
                hero.translation =
                    (feet + Vec2::Y * SPRITE_OFFSET_Y).extend(Z_RIDER + idx as f32 * 0.05);
                sprite.flip_x = player.facing < 0.0;
                sprite.rect = Some(Rect::new(0.0, 5.0 * 32.0, 32.0, 6.0 * 32.0));
                carried_any = true;
            }
            if carried_any {
                for (_, mut gun) in &mut guns {
                    *gun = Visibility::Hidden;
                }
                end.look_after(base_feet, time.delta_secs().clamp(0.0, 0.0334));
            }
        } else if heli.boarded.iter().any(Option::is_some) {
            // Co-op boarding hold: pin already-attached players onto the hovering
            // ladder while waiting up to `COOP_BOARD_WAIT` s for teammates.
            for (slot_opt, mut player, mut hero, mut sprite, life) in &mut heroes {
                if life.is_some_and(|l| l.dead) {
                    continue;
                }
                let idx = slot_opt.copied().unwrap_or(PlayerSlot::P1).index();
                let Some(seat) = heli.boarded[idx] else {
                    continue;
                };
                let feet = ladder_top + seat;
                player.vel = Vec2::ZERO;
                hero.translation =
                    (feet + Vec2::Y * SPRITE_OFFSET_Y).extend(Z_RIDER + idx as f32 * 0.05);
                sprite.flip_x = player.facing < 0.0;
                sprite.rect = Some(Rect::new(0.0, 5.0 * 32.0, 32.0, 6.0 * 32.0));
                for (gs, mut gun) in &mut guns {
                    if gs.copied().unwrap_or(PlayerSlot::P1).index() == idx {
                        *gun = Visibility::Hidden;
                    }
                }
            }
        }
    }
}

pub fn dress_helicopters(
    sprites: Option<Res<ExtractionSprites>>,
    helicopters: Query<&Helicopter>,
    mut looks: Query<(&mut Transform, &mut Visibility, Option<&mut Sprite>), Without<Helicopter>>,
) {
    let Some(sprites) = sprites else {
        return;
    };
    let cell = |size: Vec2, frame: usize| {
        let corner = Vec2::new(size.x * frame as f32, 0.0);
        Some(Rect::from_corners(corner, corner + size))
    };
    let shown = |is_shown| {
        if is_shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        }
    };
    for heli in &helicopters {
        let parts = &heli.parts;
        if let Ok((.., Some(mut body))) = looks.get_mut(parts.body) {
            body.rect = cell(BODY_CELL, heli.frame);
        }
        if let Ok((_, mut is_shown, Some(mut rotor))) = looks.get_mut(parts.rotor) {
            let frame = (heli.time / ROTOR_FRAME_TIME) as usize % ROTOR_FRAMES;
            rotor.rect = cell(ROTOR_CELL, frame);
            if heli.is_bloody {
                rotor.image = sprites.rotor_bloody.clone();
            }
            *is_shown = shown(!heli.is_crashing());
        }
        if let Ok((mut tf, mut is_shown, _)) = looks.get_mut(parts.blade) {
            let side = if heli.idle == LEFT { -1.0 } else { 1.0 };
            tf.translation = BLADE_AT * Vec3::new(side, 1.0, side);
            tf.rotation = Quat::from_rotation_z(heli.time * BLADE_SPIN);
            *is_shown = shown(!heli.is_crashing() && !heli.turns);
        }
        if let Ok((mut tf, mut is_shown, _)) = looks.get_mut(parts.ladder) {
            tf.translation.x = heli.ladder;
            *is_shown = shown(!heli.is_crashing());
        }
    }
}
