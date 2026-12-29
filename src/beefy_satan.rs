//! Satan in the caves of Hell (`SatanMiniboss`, `SatanMinibossAI`): he leaps at
//! the hero, breathes fire, and hides in a field. Beaten, he comes back in
//! flames and calls his worms. Beaten again, he turns into a field that eats the
//! level.

use std::collections::VecDeque;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_8, PI};

use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    BLIND_TIME, BlindPulse, DoodadSprites, HeroPlace, MOOK_GRAVITY, frame_rect, unit_in_reach,
};
use crate::final_bosses::{FinalBossSprites, Z_FINAL_BOSS};
use crate::fireballs::{FireKind, throw};
use crate::flame_worm::{FRAME, WormCall, enemy_step};
use crate::force_field::{FieldArt, ForceField, raise_field};
use crate::hanging::{cell_of, chance};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::bros::damage_ground_range;
use crate::player::bros::ground_wave::{WaveKind, spawn_ground_wave};
use crate::player::{FlashStun, Player, PlayerFeedback};
use crate::save::GameSettings;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::triggers::{LevelCue, TriggerRuntime, view_half};
use crate::vehicles::Engine;
use crate::vfx::{DustKind, LAND_DUST_MIN_FALL, VfxEvent, emit_vfx, puff_dust};
use crate::weather::{Sky, Weather};

const HEALTH: i32 = 300;
/// Half of the box that meets the ground, and that of `width` and `height`.
const BODY: Vec2 = Vec2::new(7.5, 12.0);
const REACH: Vec2 = Vec2::new(8.0, 20.0);
/// The middle of him over his feet, and that of his picture.
const MIDDLE: Vec2 = Vec2::new(0.0, 13.0);
const PICTURE: Vec2 = Vec2::new(0.0, 32.0);

/// `revealDelay`, and the 32 frames of his rise.
const SIGHT_TIME: f32 = 1.0;
const RISE_FRAME: f32 = 0.066;
const RISE_TIME: f32 = 32.0 * RISE_FRAME + 0.3;
/// 10 frames after a rise and a fall.
const GET_UP_FRAME: f32 = 0.045;
const GET_UP_TIME: f32 = 10.0 * GET_UP_FRAME;

const SPEED: f32 = 95.0;
const JUMP_FORCE: f32 = 260.0;
const JUMP_TIME: f32 = 0.123;
/// `jumpingSpeedTime`, and the three frames before he leaves the ground.
const LEAP_TIME: f32 = 0.6;
const WINDUP_TIME: f32 = 0.18;
const AIR_FRAME: f32 = 0.0667;
/// `PressDown`.
const STOMP_SPEED: f32 = 60.0;
const SMASH_RANGE: f32 = 96.0;
const SMASH_LOCK: f32 = 0.2;

const BALL_SPEED: f32 = 170.0;
/// `fireFlameRate`, `fireFlameSpeed`, and `fireAngleSpeed`.
const FLAME_RATE: f32 = 0.0667;
const FLAME_SPEED: f32 = 300.0;
const FLAME_TURN: f32 = PI / 3.0;

/// `shieldedRiseSpeed`, and how long he rises.
const SHIELD_SPEED: f32 = 10.0;
const SHIELD_RISE: f32 = 3.0;
const SHIELD_FRAME: f32 = 0.045;
const BOMB_FALL: Vec2 = Vec2::new(130.0, -400.0);
const STUN_TIME: f32 = 6.0;

/// `stage2TransformDelay` and `deathRiseDelay`.
const TURN_TIME: f32 = 2.0;
/// `stage2CutsceneDelay` and `greetingDelay`.
const GREET_TIME: f32 = 2.5;
/// `selfDestructXPosition` and `selfDestructYHeight`.
const THRONE: Vec2 = Vec2::new(-32.0, 112.0);
const DOOM_FRAME: f32 = 0.033;

/// `SatanBossPattern`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Plan {
    Idle,
    Jumping,
    Blasting,
    Shielded,
    Worms,
}

/// `EnemyActionType` with its `gridPoint`.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Wait,
    Greet,
    Face(i32),
    Jump(i32, i32),
    Stomp,
    Fire,
    Shield,
    Vanish,
}

#[derive(PartialEq)]
enum Stage {
    /// Not in the picture yet: `revealDelay`.
    Waits(f32),
    /// The seconds since the start of `revealFrames`.
    Rises(f32),
    Fights,
    /// `stage2Transforming`: the seconds that are left on the ground.
    Turns(f32),
    /// `deathRattling`.
    Ends,
}

/// `jumpAnticipationFrames`.
struct Leap {
    windup: f32,
    speed: f32,
    lift: f32,
}

/// `StartFlameFiring`.
struct Flames {
    angle: f32,
    turn: f32,
    left: f32,
    pause: f32,
}

/// `AnimateForceField`.
struct Shield {
    field: Entity,
    is_broken: bool,
    time: f32,
    frame: usize,
    pause: f32,
    shots: i32,
    target: Vec2,
}

/// The end of him.
#[derive(Default)]
struct Doom {
    time: f32,
    /// Seconds over the throne.
    rest: f32,
    shake: f32,
    /// `primedToSelfDestruct`: the seconds after it, there.
    fuse: f32,
    field: Option<Entity>,
    /// `acceptDeathDelay`.
    growth: f32,
}

#[derive(Component)]
pub struct Satan {
    health: i32,
    stage: Stage,
    is_second: bool,
    is_hard: bool,
    home: Vec2,
    vel: Vec2,
    speed: f32,
    facing: f32,
    is_grounded: bool,

    pub plan: Plan,
    /// `repeatPatternCount`.
    count: u32,
    is_alert: bool,
    queue: VecDeque<(Act, f32)>,
    /// The act of the last frame, for its beginning.
    last: Option<Act>,
    /// The hero as he was seen last.
    prey: Option<Vec2>,
    sees_hero: bool,

    leap: Option<Leap>,
    /// `jumpTime`.
    lift: f32,
    /// `airPauseTime`.
    hang: f32,
    /// `hasSmashed`: the next landing shakes the ground.
    smashes: bool,
    flames: Option<Flames>,
    /// `fireFrame` and the time in it.
    blast: Option<(usize, f32)>,
    shield: Option<Shield>,
    /// With the column of his sheet.
    call: Option<(WormCall, usize)>,
    doom: Doom,
    is_primed: bool,
    /// Which of the two songs his field has.
    song: usize,

    /// `invulnerableTime`, `lockedInPlaceTime`, `getUpFromStompFrames`,
    /// `stunTime`, `blindTime`, and `greetingDelay`.
    guard: f32,
    locked: f32,
    getting_up: f32,
    stun: f32,
    blind: f32,
    greeting: f32,
    /// Whether he rises in the air, and since when.
    flight: (bool, f32),
    burn: f32,
    age: f32,
}

pub fn spawn_satan(commands: &mut Commands, image: Handle<Image>, feet: Vec2) {
    let satan = Satan {
        health: HEALTH,
        stage: Stage::Waits(SIGHT_TIME),
        is_second: false,
        is_hard: false,
        home: feet,
        vel: Vec2::ZERO,
        speed: SPEED,
        facing: -1.0,
        is_grounded: false,
        plan: Plan::Idle,
        count: 0,
        is_alert: false,
        queue: VecDeque::new(),
        last: None,
        prey: None,
        sees_hero: false,
        leap: None,
        lift: 0.0,
        hang: 0.0,
        smashes: false,
        flames: None,
        blast: None,
        shield: None,
        call: None,
        doom: Doom::default(),
        is_primed: false,
        song: 0,
        guard: 0.0,
        locked: 0.0,
        getting_up: 0.0,
        stun: 0.0,
        blind: 0.0,
        greeting: 0.0,
        flight: (false, 0.0),
        burn: 0.0,
        age: 0.0,
    };
    let sprite = Sprite {
        image,
        rect: Some(sheet(0, 7)),
        flip_x: true,
        ..default()
    };
    // `forceFieldAudio`.
    let voice = Engine {
        clip: bro_audio::WORLD_SATAN_CHANT[0],
        volume: 0.66,
        pitch: 1.0,
        near: 2000.0,
        far: 5000.0,
        runs: false,
    };
    let at = Transform::from_translation((feet + PICTURE).extend(Z_FINAL_BOSS));
    commands.spawn((satan, sprite, voice, at));
}

/// `SpriteSM.SetLowerLeftPixel(col, spritePixelHeight * row)`.
fn sheet(col: usize, row: usize) -> Rect {
    frame_rect(col, row - 1, 64.0)
}

/// What Satan acts upon.
#[derive(SystemParam)]
#[allow(clippy::type_complexity)]
pub struct Cave<'w, 's> {
    commands: Commands<'w, 's>,
    grid: ResMut<'w, TerrainGrid>,
    fb: PlayerFeedback<'w>,
    sprites: Option<Res<'w, DoodadSprites>>,
    field_art: Option<Res<'w, FieldArt>>,
    weather: Option<ResMut<'w, Weather>>,
    triggers: Option<ResMut<'w, TriggerRuntime>>,
    cues: Option<ResMut<'w, Messages<LevelCue>>>,
    cameras: Query<'w, 's, &'static Transform, (With<ParallaxCamera>, Without<Satan>)>,
    fields: Query<
        'w,
        's,
        (&'static mut ForceField, &'static mut Transform),
        (Without<Satan>, Without<Player>, Without<ParallaxCamera>),
    >,
}

impl Cave<'_, '_> {
    fn sound(&mut self, sound: Sfx) {
        emit_sfx(&mut self.fb.sfx, sound);
    }

    fn show(&mut self, effect: VfxEvent) {
        emit_vfx(&mut self.fb.vfx, effect);
    }

    /// `SortOfFollow.Shake`.
    fn shake(&mut self, strength: f32) {
        if let Some(shake) = self.fb.shake.as_deref_mut() {
            shake.add(0.9 * strength.sqrt());
        }
    }

    /// The middle and the half of the picture.
    fn view(&self) -> Option<(Vec2, Vec2)> {
        let camera = self.cameras.single().ok()?;
        Some((camera.translation.truncate(), view_half(camera)))
    }

    /// `SortOfFollow.IsItSortOfVisible`.
    fn shows(&self, at: Vec2, margin: Vec2) -> bool {
        self.view().is_none_or(|(middle, half)| {
            let gap = (at - middle).abs() - half - margin;
            gap.max_element() <= 0.0
        })
    }

    /// `ForceCameraToFollow`.
    fn look_at(&mut self, feet: Vec2) {
        if let Some(triggers) = self.triggers.as_deref_mut() {
            triggers.boss_view = Some(feet + Vec2::new(0.0, 24.0));
        }
    }

    fn throw(&mut self, kind: FireKind, at: Vec2, vel: Vec2) {
        throw(&mut self.commands, self.sprites.as_deref(), kind, at, vel);
    }
}

/// `SatanMiniboss.Damage`. Runs before `strike_fields`: a field that is there
/// takes the blows.
pub fn strike_satan(mut blows: Blows, mut satans: Query<(Entity, &mut Satan, &Transform)>) {
    for (entity, mut satan, tf) in &mut satans {
        let is_covered = satan.shield.is_some()
            || (satan.call.as_ref()).is_some_and(|(call, _)| call.is_out_of_reach())
            || satan.guard > 0.0;
        if satan.health <= 0 || is_covered {
            continue;
        }
        let shell = Shell {
            center: tf.translation.truncate() - PICTURE + MIDDLE,
            half: REACH,
            round: 0.0,
        };
        for (damage, pos) in blows.at_body(entity, satan.health, shell) {
            if matches!(satan.stage, Stage::Waits(_) | Stage::Rises(_)) {
                satan.finish_rise();
            }
            satan.health = (satan.health - damage).max(0);
            let effect = if satan.is_second {
                VfxEvent::FlamePuff { pos }
            } else {
                let vel = Vec2::new(0.0, 75.0);
                VfxEvent::BloodDrop { pos, vel }
            };
            emit_vfx(&mut blows.fb.vfx, effect);
        }
    }
}

/// `SatanMiniboss.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn fight_satan(
    time: Res<Time>,
    mut cave: Cave,
    settings: Option<Res<GameSettings>>,
    art: Option<Res<FinalBossSprites>>,
    hero: HeroPlace,
    mut cues: Local<MessageCursor<LevelCue>>,
    mut stuns: Local<MessageCursor<FlashStun>>,
    mut flashes: MessageReader<BlindPulse>,
    mut satans: Query<
        (&mut Satan, &mut Transform, &mut Sprite, &mut Engine),
        (Without<Player>, Without<ParallaxCamera>),
    >,
) {
    // `Map.DamageUnit` with more than 1000.
    let news = cave.cues.as_deref().map(|all| cues.read(all));
    let is_primed = news.is_some_and(|mut news| news.any(|cue| cue.kind == 23));
    let stuns = cave.fb.stuns.as_deref().map(|all| stuns.read(all));
    let stuns: Vec<Vec3> = stuns
        .into_iter()
        .flatten()
        .map(|stun| stun.pos.extend(stun.radius))
        .collect();
    let flashes: Vec<BlindPulse> = flashes.read().copied().collect();
    if is_primed {
        for (mut satan, ..) in &mut satans {
            satan.is_primed |= satan.shield.is_none();
        }
    }
    let Some(dt) = enemy_step(&cave.fb, &time) else {
        return;
    };
    let is_hard = settings.is_some_and(|settings| settings.mode.is_hard());
    let hero = hero.feet();
    for (mut satan, mut tf, mut sprite, mut voice) in &mut satans {
        let satan = &mut *satan;
        let mut feet = tf.translation.truncate() - PICTURE;
        satan.age += dt;
        satan.is_hard = is_hard;
        satan.watch(&mut cave, feet, hero);
        if stuns
            .iter()
            .any(|stun| stun.truncate().distance(feet + MIDDLE) <= stun.z)
        {
            satan.go_blind(4.0);
        }
        if flashes
            .iter()
            .any(|flash| unit_in_reach(flash.pos, Vec2::splat(flash.reach), feet, REACH))
        {
            satan.go_blind(BLIND_TIME * 0.5);
        }
        match satan.stage {
            Stage::Waits(_) | Stage::Rises(_) => satan.rise(&mut cave, feet, dt),
            Stage::Fights => satan.fight(&mut cave, feet, dt),
            Stage::Turns(_) => {
                let art = art.as_deref();
                if satan.turn(&mut cave, feet, dt) {
                    sprite.image = art.map_or_else(default, |art| art.satan_stage2.clone());
                }
            }
            Stage::Ends => satan.end(&mut cave, feet, dt, &mut voice),
        }
        satan.go(&mut cave, &mut feet, dt);
        if feet.y < -TILE && satan.stage != Stage::Ends {
            // `Gib(DamageType.OutOfBounds)`. Only the second sheet has the end.
            if !satan.is_second {
                sprite.image = art
                    .as_deref()
                    .map_or_else(default, |art| art.satan_stage2.clone());
                satan.is_second = true;
            }
            satan.start_end(&mut cave);
            satan.vel.y = 100.0;
        }
        satan.smoulder(&mut cave, feet, dt);
        satan.hold_field(&mut cave, feet, dt);
        satan.sing(&mut voice);
        sprite.rect = Some(satan.look(dt));
        sprite.flip_x = satan.facing < 0.0;
        (tf.translation.x, tf.translation.y) = (feet + PICTURE).into();
    }
}

impl Satan {
    /// `GetHealthPercentage`.
    pub fn health(&self) -> f32 {
        self.health as f32 / HEALTH as f32
    }

    #[cfg(test)]
    pub fn is_second(&self) -> bool {
        self.is_second
    }

    fn act(&self) -> Option<Act> {
        self.queue.front().map(|(act, _)| *act)
    }

    fn sound(&self, first: Sfx, second: Sfx) -> Sfx {
        if self.is_second { second } else { first }
    }

    /// `FullyAlert`, and `TryLaughAtDeadPlayer`.
    fn watch(&mut self, cave: &mut Cave, feet: Vec2, hero: Option<Vec2>) {
        if self.sees_hero && hero.is_none() && self.health > 0 {
            cave.sound(self.sound(Sfx::SatanLaugh, Sfx::FireSatanLaugh));
        }
        self.sees_hero = hero.is_some();
        self.prey = hero;
        if self.is_alert || !self.is_grounded || !cave.shows(feet, Vec2::splat(32.0)) {
            return;
        }
        self.is_alert = true;
        self.plan = Plan::Idle;
        let col = cell_of(hero.unwrap_or(feet).x);
        self.queue = VecDeque::from([
            (Act::Wait, 0.2),
            (Act::Greet, 0.0),
            (Act::Wait, 0.1),
            (Act::Face(col), 0.0),
        ]);
    }

    /// `AnimateIdle` up to `FinishReveal`.
    fn rise(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        match &mut self.stage {
            Stage::Waits(left) => {
                if cave.shows(feet, Vec2::new(-16.0, 0.0)) {
                    *left -= dt;
                    if *left <= 0.0 {
                        self.stage = Stage::Rises(0.0);
                    }
                }
            }
            Stage::Rises(time) => {
                let frame = |time: f32| (time / RISE_FRAME) as usize;
                let before = frame(*time);
                *time += dt;
                let (now, is_over) = (frame(*time), *time > RISE_TIME);
                if now != before {
                    match now {
                        3 => cave.sound(Sfx::BassDrop),
                        6 | 16 => cave.sound(Sfx::SatanArm),
                        10 | 20 => {
                            cave.shake(1.0);
                            cave.sound(Sfx::SatanStomp);
                        }
                        _ => {}
                    }
                }
                if is_over {
                    self.finish_rise();
                }
            }
            _ => {}
        }
    }

    fn finish_rise(&mut self) {
        self.stage = Stage::Fights;
        self.getting_up = GET_UP_TIME;
    }

    /// `Blind`.
    fn go_blind(&mut self, time: f32) {
        if self.stage == Stage::Fights {
            self.blind = time;
            self.queue.clear();
        }
    }

    fn fight(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        if self.health <= 0 {
            self.queue.clear();
            (self.leap, self.flames, self.blast) = (None, None, None);
            (self.lift, self.hang, self.stun) = (0.0, 0.0, 0.0);
            if self.is_second {
                self.start_end(cave);
            } else {
                // `StartStage2Transformation`.
                self.stage = Stage::Turns(TURN_TIME);
                self.plan = Plan::Jumping;
                cave.sound(Sfx::SatanDeath);
                cave.sound(Sfx::BassDrop);
            }
            return;
        }
        for left in [
            &mut self.guard,
            &mut self.locked,
            &mut self.getting_up,
            &mut self.stun,
            &mut self.blind,
        ] {
            *left = (*left - dt).max(0.0);
        }
        // `enemyAI.enabled`.
        if self.is_alert && self.blind <= 0.0 && !(self.hang > 0.0 && self.is_second) {
            self.think(if self.is_hard { dt * 2.5 } else { dt });
        }
        self.begin(cave, feet);
        self.breathe(cave, feet, dt);
        if let Some((mut call, _)) = self.call.take() {
            let (commands, sprites) = (&mut cave.commands, cave.sprites.as_deref());
            let col = call.step(commands, sprites, self.prey.unwrap_or(feet), dt);
            self.call = col.map(|col| (call, col));
        }
    }

    /// `PolymorphicAI.Update` and `RunQueue`.
    fn think(&mut self, dt: f32) {
        if self.queue.is_empty() {
            self.make_plans();
        }
        if self.stun > 0.0 {
            return;
        }
        if let Some((act, left)) = self.queue.front_mut() {
            *left -= dt;
            let is_over = match act {
                Act::Greet => true,
                Act::Face(_) => *left < -0.05,
                Act::Jump(..) => *left < 0.0,
                _ => *left <= 0.0,
            };
            if is_over {
                self.queue.pop_front();
            }
        }
    }

    /// `SatanMinibossAI.DoAlertedThink`.
    fn make_plans(&mut self) {
        let prey = self.prey.filter(|feet| feet.y > 0.0);
        let cell = prey.map(|feet| (cell_of(feet.x), cell_of(feet.y)));
        match (self.plan, cell) {
            (Plan::Idle, _) => {
                self.count = 0;
                self.plan = if self.is_second {
                    Plan::Worms
                } else {
                    Plan::Jumping
                };
                self.queue.extend([(Act::Wait, 0.5)]);
            }
            (Plan::Jumping | Plan::Blasting, None) => self.queue.extend([(Act::Wait, 2.0)]),
            (Plan::Jumping, Some((col, row))) => {
                self.count += 1;
                if self.count > 4 {
                    self.plan = Plan::Blasting;
                    self.count = 0;
                }
                self.queue.extend([
                    (Act::Wait, 0.3),
                    (Act::Face(col), 0.1),
                    (Act::Jump(col, row), LEAP_TIME),
                    (Act::Stomp, 4.2),
                    (Act::Wait, 0.3),
                ]);
            }
            (Plan::Blasting, Some((col, _))) => {
                self.count += 1;
                self.queue.extend([
                    (Act::Wait, 0.3),
                    (Act::Face(col), 0.1),
                    (Act::Wait, 0.4),
                    (Act::Fire, 1.3),
                ]);
                if self.count <= 1 {
                    self.queue.extend([(Act::Wait, 0.45)]);
                } else if self.is_second {
                    self.plan = Plan::Worms;
                } else {
                    self.plan = Plan::Shielded;
                }
            }
            (Plan::Shielded, _) => {
                self.plan = Plan::Idle;
                self.queue.extend([(Act::Wait, 0.4), (Act::Shield, 15.0)]);
            }
            (Plan::Worms, _) => {
                self.plan = Plan::Jumping;
                self.queue.extend([
                    (Act::Wait, 0.4),
                    (Act::Vanish, if self.is_hard { 4.5 } else { 9.1 }),
                    (Act::Wait, 3.5),
                ]);
            }
        }
    }

    /// The first frame of an act: `CheckInput`.
    fn begin(&mut self, cave: &mut Cave, feet: Vec2) {
        let act = self.act().filter(|act| match act {
            Act::Face(_) | Act::Fire | Act::Jump(..) => self.is_grounded,
            Act::Stomp => !self.is_grounded,
            _ => true,
        });
        if let Some(Act::Face(col)) = act
            && col != cell_of(feet.x)
        {
            self.facing = (col - cell_of(feet.x)).signum() as f32;
        }
        if act == self.last {
            return;
        }
        self.last = act;
        self.blast = None;
        match act {
            Some(Act::Greet) => {
                cave.sound(self.sound(Sfx::SatanGreet, Sfx::FireSatanGreet));
                let pos = feet + Vec2::new(0.0, 44.0);
                cave.show(VfxEvent::AlertBubble { pos });
            }
            Some(Act::Jump(col, row)) => {
                let goal = Vec2::new(col as f32 - 0.5, row as f32 - 0.5) * TILE;
                let way = goal - feet;
                self.leap = Some(Leap {
                    windup: WINDUP_TIME,
                    speed: way.x.abs() / LEAP_TIME,
                    lift: JUMP_TIME + (way.y / JUMP_FORCE).clamp(0.0, 0.6),
                });
                cave.sound(self.sound(Sfx::SatanJump, Sfx::FireSatanJump));
            }
            Some(Act::Stomp) => {
                self.lift = 0.0;
                self.hang = if self.is_second { 1.8 } else { 0.3 };
                self.speed = STOMP_SPEED;
                self.smashes = true;
                self.guard = 0.0;
                if self.is_second {
                    self.flames = Some(self.aim(feet, if self.is_hard { 1.2 } else { 0.54 }));
                }
            }
            Some(Act::Fire) if self.is_second => {
                self.flames = Some(self.aim(feet, if self.is_hard { 1.5 } else { 0.6 }));
            }
            Some(Act::Fire) => self.blast = Some((0, 0.0)),
            Some(Act::Shield) => {
                self.guard = 0.1;
                self.song = usize::from(chance(self.age) > 0.5);
                let at = feet + Vec2::new(0.0, 16.0);
                let (commands, art) = (&mut cave.commands, cave.field_art.as_deref());
                self.shield = Some(Shield {
                    field: raise_field(commands, art, at, ForceField::shield()),
                    is_broken: false,
                    time: 0.0,
                    frame: 0,
                    pause: 0.0,
                    shots: 0,
                    target: feet,
                });
                cave.sound(Sfx::SatanChant);
            }
            Some(Act::Vanish) => {
                let call = WormCall::new(self.prey.unwrap_or(feet), self.is_hard);
                self.call = Some((call, 0));
                cave.sound(self.sound(Sfx::SatanLaugh, Sfx::FireSatanLaugh));
            }
            _ => {}
        }
    }

    /// `StartFlameFiring`.
    fn aim(&self, feet: Vec2, seconds: f32) -> Flames {
        let way = self.prey.unwrap_or(feet) - feet;
        let mut angle = way.to_angle();
        if (angle - FRAC_PI_2).abs() < FRAC_PI_8 {
            angle += if angle > FRAC_PI_2 {
                FRAC_PI_8
            } else {
                -FRAC_PI_8
            };
        }
        let turn = if way.x < 0.0 { -1.0 } else { 1.0 };
        Flames {
            angle: angle - turn * PI * 4.0 / 25.0,
            turn: turn * FLAME_TURN * FLAME_RATE,
            left: seconds,
            pause: 0.0,
        }
    }

    /// `AnimateIdle` and `RunFiring`.
    fn breathe(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        let is_firing = self.is_grounded && self.act() == Some(Act::Fire);
        if let Some(flames) = &mut self.flames {
            let is_over = flames.left <= dt;
            flames.left -= dt;
            flames.pause += dt;
            let (at, turn) = if self.hang > 0.0 {
                (feet, flames.turn)
            } else {
                let mouth = Vec2::new(self.facing * 8.0, 18.0);
                (feet + mouth, flames.turn * 0.5)
            };
            if flames.pause > FLAME_RATE {
                flames.pause -= FLAME_RATE;
                let vel = Vec2::from_angle(flames.angle) * FLAME_SPEED;
                flames.angle += turn;
                cave.throw(FireKind::Flame, at, vel);
                cave.sound(Sfx::FireSatanShot);
            }
            if is_over || !(is_firing || self.hang > 0.0) {
                self.flames = None;
            }
        }
        let Some((frame, time)) = &mut self.blast else {
            return;
        };
        *time += dt;
        if *time <= FRAME {
            return;
        }
        *time -= FRAME;
        let puffs = *frame % 12;
        *frame += 1;
        let is_over = *frame > 23;
        let from = |x: f32, y: f32| feet + Vec2::new(self.facing * x, y);
        if puffs == 9 {
            let vel = Vec2::new(self.facing * BALL_SPEED, 0.0);
            cave.throw(FireKind::Ball, from(30.0, 21.0), vel);
            cave.sound(Sfx::SatanShot);
        } else if (3..=5).contains(&puffs) {
            cave.show(VfxEvent::FlamePuff {
                pos: from(21.0, 35.0),
            });
        }
        if is_over {
            self.queue.clear();
            self.blast = None;
        }
    }

    /// `AnimateForceField` and `ForceFieldDown`.
    fn hold_field(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        let middle = feet + Vec2::new(0.0, 16.0);
        if let Some(field) = self.doom.field
            && let Ok((_, mut tf)) = cave.fields.get_mut(field)
        {
            (tf.translation.x, tf.translation.y) = middle.into();
        }
        let is_chanting = self.act() == Some(Act::Shield);
        let Some(shield) = &mut self.shield else {
            return;
        };
        if let Ok((mut field, mut tf)) = cave.fields.get_mut(shield.field) {
            (tf.translation.x, tf.translation.y) = middle.into();
            shield.is_broken = field.is_broken();
            if !is_chanting {
                field.fade(&mut cave.fb);
            }
        } else if shield.time > 0.0 {
            // The commands of the last frame have made it.
            self.queue.clear();
            if shield.is_broken {
                self.stun = STUN_TIME * if self.is_hard { 0.7 } else { 1.0 };
                cave.sound(Sfx::SatanDizzy);
            } else {
                cave.sound(Sfx::SatanChantEnd);
            }
            self.shield = None;
            return;
        }
        shield.time += dt;
        shield.pause -= dt;
        if !is_chanting || shield.pause > 0.0 {
            return;
        }
        let frame = shield.frame;
        shield.frame += 1;
        if frame % 4 != 3 {
            shield.pause += SHIELD_FRAME;
            return;
        }
        let shot = shield.shots % 3;
        shield.pause += if shot == 2 { 0.8 } else { 0.6 };
        if shot == 0
            && let Some(prey) = self.prey
        {
            shield.target = (prey / TILE).round() * TILE + TILE * 0.5;
        }
        if self.prey.is_some() {
            let side = if shield.shots / 3 % 2 == 0 { 1.0 } else { -1.0 };
            let offset = side * (shot as f32 * 48.0 - 48.0);
            let vel = Vec2::new(side * BOMB_FALL.x, BOMB_FALL.y);
            let from = shield.target - vel * 2.5 + Vec2::new(offset, 0.0);
            shield.shots += 1;
            cave.throw(FireKind::Bombardment, from, vel);
        }
    }

    /// `StartStage2Transformation` up to `SetSatanStage2`. True in the end.
    fn turn(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) -> bool {
        let Stage::Turns(left) = &mut self.stage else {
            return false;
        };
        if !self.is_grounded && feet.y > 0.0 {
            return false;
        }
        *left -= dt;
        if *left > 0.0 {
            return false;
        }
        self.stage = Stage::Fights;
        self.is_second = true;
        self.health = HEALTH;
        self.greeting = GREET_TIME;
        (self.locked, self.getting_up, self.last) = (0.0, 0.0, None);
        let pos = feet + Vec2::new(0.0, 12.0);
        cave.show(VfxEvent::Explosion { pos, radius: 60.0 });
        cave.show(VfxEvent::HotFlash { pos, strength: 2.0 });
        cave.sound(Sfx::Explosion);
        cave.shake(1.0);
        for spark in 0..30 {
            let way = Vec2::from_angle(chance(self.age + spark as f32) * 2.0 * PI);
            let far = chance(self.age + spark as f32 + 0.5).sqrt();
            let pos = pos + way * far * 24.0;
            cave.show(if spark < 11 {
                VfxEvent::FlamePuff { pos }
            } else {
                VfxEvent::BarrelSparks { pos }
            });
        }
        if let Some(weather) = cave.weather.as_deref_mut() {
            weather.switch(Sky::Burning);
        }
        true
    }

    /// `StartDeathRattle`.
    fn start_end(&mut self, cave: &mut Cave) {
        self.stage = Stage::Ends;
        self.health = 0;
        self.queue.clear();
        cave.sound(Sfx::FireSatanDeath);
        if let Some(cues) = cave.cues.as_deref_mut() {
            // `Sound.FadeOutMusic`.
            cues.write(LevelCue { kind: 12, arg: 0 });
        }
    }

    /// `deathRising` and `selfDestructing`.
    fn end(&mut self, cave: &mut Cave, feet: Vec2, dt: f32, voice: &mut Engine) {
        let throne = self.home + THRONE;
        let doom = &mut self.doom;
        doom.time += dt;
        if doom.time <= TURN_TIME {
            cave.look_at(feet);
            return;
        }
        if self.is_grounded {
            self.vel.y = 40.0;
        }
        // `RunDeathRisingGravity`.
        let vel = &mut self.vel;
        if feet.y < throne.y - 64.0 {
            vel.y = vel.y.max(40.0) + 140.0 * dt;
        } else if feet.y < throne.y {
            vel.y = (vel.y + 90.0 * dt) * (1.0 - dt);
        } else if feet.y > throne.y + 16.0 {
            vel.y = (vel.y - 70.0 * dt) * (1.0 - 3.0 * dt);
        } else {
            vel.y *= 1.0 - 3.0 * dt;
        }
        let is_low = feet.y <= throne.y || vel.y > 60.0;
        let way = throne.x - feet.x;
        let is_aside = way.abs() > 8.0 || vel.x.abs() > 10.0;
        if doom.field.is_none() && (is_low || is_aside) {
            let (grid, fb) = (&mut cave.grid, &mut cave.fb);
            damage_ground_range(grid, fb, feet + Vec2::new(0.0, 6.0), 24.0, 15);
            if is_low {
                vel.x *= 1.0 - 3.0 * dt;
            } else {
                if way.abs() > 8.0 {
                    vel.x += way.signum() * 250.0 * dt;
                }
                vel.x *= 1.0 - 5.0 * dt;
            }
            if doom.rest <= 1.0 {
                cave.look_at(feet);
            }
            return;
        }
        vel.x *= 1.0 - 12.0 * dt;
        let before = doom.rest;
        doom.rest += dt;
        if doom.rest <= 1.0 {
            cave.look_at(feet);
        } else if before <= 1.0
            && let Some((camera, _)) = cave.view()
            && let Some(triggers) = cave.triggers.as_deref_mut()
        {
            triggers.release_boss_view(camera);
        }

        if !self.is_primed {
            if doom.shake == 0.0 {
                (voice.volume, voice.pitch) = (0.4, 0.3);
            } else if voice.volume < 1.0 {
                voice.volume += 0.25 * dt;
                voice.pitch += 0.05 * dt;
            } else if voice.pitch < 0.75 {
                voice.pitch += 0.1 * dt;
            }
            let tenths = |time: f32| (time * 10.0) as i32;
            if tenths(doom.shake) != tenths(doom.shake + dt) {
                cave.shake(voice.volume);
            }
            doom.shake += dt;
            return;
        }
        doom.fuse += dt;
        let Some(field) = doom.field else {
            if doom.fuse >= 2.0 {
                let at = feet + Vec2::new(0.0, 16.0);
                let (commands, art) = (&mut cave.commands, cave.field_art.as_deref());
                doom.field = Some(raise_field(
                    commands,
                    art,
                    at,
                    ForceField::doom(self.is_hard),
                ));
                doom.growth = 2.0;
                (voice.volume, voice.pitch) = (0.66, 1.0);
                vel.x = 0.0;
            }
            return;
        };
        doom.growth -= dt;
        if doom.growth <= 0.0 {
            doom.growth = 2.5;
            if let Ok((mut field, _)) = cave.fields.get_mut(field) {
                field.grow *= 1.333;
            }
        }
    }

    /// `RunMovement`, `CalculateMovement`, `ApplyFallingGravity`, and `Land`.
    fn go(&mut self, cave: &mut Cave, feet: &mut Vec2, dt: f32) {
        if self.stage != Stage::Ends || self.doom.time <= TURN_TIME {
            if self.call.is_some() {
                return;
            }
            self.set_course(cave, *feet, dt);
        }
        let fall = -self.vel.y;
        let (at, _, hit_y) = move_and_collide(&cave.grid, *feet, BODY, self.vel * dt);
        *feet = at;
        let was_grounded = self.is_grounded;
        self.is_grounded = hit_y && fall >= 0.0;
        if hit_y {
            self.vel.y = 0.0;
        }
        if self.is_grounded && !was_grounded {
            if fall > LAND_DUST_MIN_FALL {
                cave.show(puff_dust(
                    DustKind::Land,
                    at,
                    self.vel.x,
                    self.facing,
                    false,
                ));
            }
            if self.stage == Stage::Fights {
                self.land(cave, at);
            }
        }
    }

    fn set_course(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        if let Some(shield) = &self.shield {
            let is_rising = self.act() == Some(Act::Shield) && shield.time < SHIELD_RISE;
            self.vel = Vec2::new(0.0, if is_rising { SHIELD_SPEED } else { 0.0 });
            return;
        }
        if self.hang > 0.0 {
            self.hang -= dt;
            self.vel = Vec2::ZERO;
            return;
        }
        if let Some(leap) = &mut self.leap {
            leap.windup -= dt;
            if leap.windup <= 0.0 {
                (self.speed, self.lift) = (leap.speed, leap.lift);
                self.vel = Vec2::new(self.speed * self.facing, JUMP_FORCE);
                self.leap = None;
                let dust = puff_dust(DustKind::Jump, feet, self.vel.x, self.facing, false);
                cave.show(dust);
                return;
            }
        }

        let act = self.act();
        let is_leaping = matches!(act, Some(Act::Jump(..) | Act::Stomp));
        if self.locked > 0.0 || (self.is_grounded && self.vel.y <= 0.0) {
            self.vel.x = 0.0;
        } else if is_leaping {
            // `AddSpeedLeft`.
            let mut speed = (self.vel.x * self.facing).max(25.0) + self.speed * 2.0 * dt;
            if speed > self.speed {
                speed = self.speed;
            } else if speed < 50.0 {
                speed += self.speed * 2.6 * dt;
            }
            self.vel.x = speed * self.facing;
        }
        // `ConstrainSpeedToSidesOfScreen`.
        if let Some((middle, half)) = cave.view() {
            let way = feet.x - middle.x;
            if way.abs() >= half.x - 8.0 && way * self.vel.x > 0.0 {
                self.vel.x = 0.0;
            }
        }

        self.lift -= dt;
        let (gravity, limit) = match act {
            Some(Act::Stomp) => (3.0 * MOOK_GRAVITY, 1100.0),
            _ => (MOOK_GRAVITY, 660.0),
        };
        if self.lift > 0.0 && matches!(act, Some(Act::Jump(..))) {
            self.vel.y = JUMP_FORCE;
        } else {
            self.vel.y = (self.vel.y - gravity * dt).max(-limit);
        }
    }

    fn land(&mut self, cave: &mut Cave, feet: Vec2) {
        let is_stomping = self.act() == Some(Act::Stomp);
        // `SatanMinibossAI.Land`.
        if self.plan == Plan::Idle {
            self.queue.clear();
        }
        if is_stomping || self.queue.iter().any(|(act, _)| *act == Act::Stomp) {
            self.queue.clear();
            if is_stomping && self.smashes {
                self.guard = 0.1;
                let commands = &mut cave.commands;
                spawn_ground_wave(commands, WaveKind::Satan, feet, SMASH_RANGE, true, true);
                cave.sound(self.sound(Sfx::SatanLand, Sfx::FireSatanLand));
            }
            self.smashes = false;
            self.locked = SMASH_LOCK;
            self.speed = SPEED;
            self.getting_up = GET_UP_TIME;
        } else if self.plan == Plan::Worms {
            self.queue.clear();
        }
    }

    /// The fires on the second form, and its greeting.
    fn smoulder(&mut self, cave: &mut Cave, feet: Vec2, dt: f32) {
        if !self.is_second || self.health <= 0 {
            return;
        }
        if self.greeting > 0.0 {
            self.greeting -= dt;
            if self.greeting <= 0.0 {
                cave.sound(Sfx::FireSatanGreet);
            }
        }
        if self.act() == Some(Act::Vanish) {
            return;
        }
        self.burn += dt;
        if self.burn <= FRAME {
            return;
        }
        self.burn -= FRAME;
        for (i, (x, spread, y, height)) in [
            (17.0, 3.0, 8.0, 7.0),
            (-17.0, 3.0, 8.0, 7.0),
            (5.0, 6.0, 17.0, 8.0),
            (-5.0, 6.0, 17.0, 8.0),
            (5.0, 6.0, 17.0, 8.0),
        ]
        .into_iter()
        .enumerate()
        {
            let seed = self.age + i as f32;
            let x = x + spread * (chance(seed) * 2.0 - 1.0);
            let pos = feet + Vec2::new(x, y + height * chance(seed + 0.5));
            cave.show(VfxEvent::FlamePuff { pos });
        }
    }

    /// `forceFieldAudio`. A new clip waits for a frame: the old one ends first.
    fn sing(&self, voice: &mut Engine) {
        let is_rattling = self.stage == Stage::Ends && self.doom.rest > 0.0;
        let clip = if is_rattling && self.doom.field.is_none() {
            bro_audio::WORLD_SATAN_SKULL[0]
        } else {
            bro_audio::WORLD_SATAN_CHANT[self.song]
        };
        voice.runs = voice.clip == clip && (self.shield.is_some() || is_rattling);
        voice.clip = clip;
    }

    /// `AnimateIdle`, `AnimateJumping`, and `AnimateDeath`: the cell of his sheet.
    fn look(&mut self, dt: f32) -> Rect {
        let is_rising = self.vel.y > 40.0;
        self.flight = if self.is_grounded || self.flight.0 != is_rising {
            (is_rising, 0.0)
        } else {
            (is_rising, self.flight.1 + dt)
        };
        let frame = |time: f32, seconds: f32| (time / seconds) as usize;
        match self.stage {
            Stage::Waits(_) => return sheet(0, 7),
            Stage::Rises(time) => return sheet(frame(time, RISE_FRAME).min(31), 7),
            Stage::Turns(_) => return sheet(if self.is_grounded { 5 } else { 4 }, 1),
            Stage::Ends => {
                let frame = frame(self.doom.time, DOOM_FRAME).min(55);
                return sheet(frame % 32, 9 + frame / 32);
            }
            Stage::Fights => {}
        }
        if self.stun > 0.0 && self.getting_up < GET_UP_TIME * 0.5 {
            self.getting_up = 0.0;
        }
        if let Some((_, col)) = self.call {
            sheet(col, 11)
        } else if let Some(shield) = &self.shield
            && self.act() == Some(Act::Shield)
        {
            sheet(shield.frame.saturating_sub(1) % 9, 4)
        } else if let Some(leap) = &self.leap {
            let frame = frame(WINDUP_TIME - leap.windup, 0.045);
            sheet(10 + frame.min(2), 4)
        } else if !self.is_grounded {
            let frame = frame(self.flight.1, AIR_FRAME);
            sheet(
                if is_rising {
                    frame.min(1)
                } else {
                    (1 + frame).min(5)
                },
                3,
            )
        } else if let Some((frame, _)) = self.blast {
            sheet(9 + frame % 12, 5)
        } else if self.getting_up > 0.0 {
            let frame = frame(GET_UP_TIME - self.getting_up, GET_UP_FRAME);
            sheet(frame.min(9), 8)
        } else if self.stun > 0.0 {
            sheet(frame(self.age, 0.045) % 8, 5)
        } else {
            sheet(0, 1)
        }
    }
}
