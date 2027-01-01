//! Satan in the caves of Hell (`SatanMiniboss`, `SatanMinibossAI`): he leaps at
//! the hero, breathes fire, and hides in a field. Beaten, he comes back in
//! flames and calls his worms. Beaten again, he turns into a field that eats the
//! level.

mod combat;
mod phases;
mod systems;

use std::collections::VecDeque;
use std::f32::consts::PI;

use bevy::prelude::*;

use crate::assets::bro_audio;
use crate::audio::Sfx;
use crate::doodads::frame_rect;
use crate::final_bosses::Z_FINAL_BOSS;
use crate::flame_worm::WormCall;
use crate::vehicles::Engine;

pub use systems::{fight_satan, strike_satan};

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
    max_health: i32,
    coop_scaled: bool,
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
        max_health: HEALTH,
        coop_scaled: false,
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

impl Satan {
    /// `GetHealthPercentage`.
    pub fn health(&self) -> f32 {
        self.health as f32 / self.max_health.max(1) as f32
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
}
