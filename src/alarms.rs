//! `Alarm Tower` with its `AlarmSystem`, and how the enemies take an alarm.

use bevy::prelude::*;

use crate::alarm_wave::AlarmWave;
use crate::alien_ai::{Climber, Prey};
use crate::audio::{Sfx, emit_sfx};
use crate::decor::{Cell, center};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookCorpse, MookExtra, MookKind, feet_of, spawn_mook_with_vel,
    unit_in_reach,
};
use crate::flame_worm::enemy_step;
use crate::hanging::chance;
use crate::idle::Idle;
use crate::input::PlayerInput;
use crate::level::{BiomeTheme, LevelData};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::PlayerFeedback;
use crate::scout::Scout;
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vehicles::is_near;
use crate::vfx::{VfxEvent, emit_vfx, next_unit};
use crate::villagers::{Bubble, GUN, Z_BUBBLE, drop_villager, spawn_bubble};

/// `DoodadType.Alarm`, and which of them is the tower.
pub const ALARM: u16 = 25;
pub const ON_TOWER: i32 = 1;

/// `Alarm Megaphones` and `SwitchAlarm`, seen from the middle of the cell.
const MEGAPHONES: Vec2 = Vec2::new(0.0, 48.0);
const SWITCH: Vec2 = Vec2::new(0.0, 2.53);
const PRESS_REACH: Vec2 = Vec2::new(16.0, 24.0);
const BUBBLE_REACH: Vec2 = Vec2::splat(20.0);
/// `alarmRate`, and how soon the siren howls when somebody switches it on.
const HOWLS_EACH: f32 = 3.0;
const FIRST_HOWL: f32 = 0.25;
/// `paratrooperRate`: a third of it goes by before the first ones.
const DROPS_EACH: f32 = 9.0;
/// `activeMookThreshold` and `deadMookThreshold`.
const MAX_MOOKS: usize = 50;
const MAX_CORPSES: usize = 80;
const PARATROOPERS: usize = 4;

/// `Map.AlertNearbyMooks`.
#[derive(Message, Clone, Copy, Debug)]
pub struct Alert {
    pub at: Vec2,
    pub reach: Vec2,
    /// The place of the hero, if whoever raises the alarm knows it.
    pub hero: Option<Vec2>,
}

/// `PolymorphicAI.FullyAlert` of everyone near.
#[allow(clippy::type_complexity)]
pub fn heed_alerts(
    time: Res<Time>,
    mut alerts: MessageReader<Alert>,
    mut mooks: Query<(
        &mut Mook,
        &mut MookExtra,
        &Transform,
        Option<&mut Idle>,
        Option<&mut Scout>,
        Option<&mut Climber>,
    )>,
) {
    for alert in alerts.read() {
        for (mut mook, mut ex, tf, idle, scout, climber) in &mut mooks {
            let kind = ex.kind;
            let feet = feet_of(tf, kind.frame_dims().2);
            let is_upset = ex.panic > 0.0 || ex.burning > 0.0 || ex.attracted || ex.lure.is_some();
            let hears = unit_in_reach(alert.at, alert.reach, feet, kind.unit_size());
            // `AnimalAI.FullyAlert` does nothing.
            if !hears || !mook.alive || is_upset || kind == MookKind::Pig {
                continue;
            }
            if let Some(mut scout) = scout {
                scout.alert(alert.at, alert.hero);
                continue;
            }
            if let Some(mut climber) = climber {
                climber.alert(Prey {
                    at: alert.hero.unwrap_or(alert.at),
                    is_hero: alert.hero.is_some(),
                });
                continue;
            }
            if ex.aiming || ex.guard.is_some() || ex.suicide_armed {
                continue;
            }
            let side = match alert.hero {
                Some(hero) => (hero.x - feet.x).signum(),
                None if chance(feet.x + time.elapsed_secs()) > 0.5 => 1.0,
                None => -1.0,
            };
            if kind.is_bomber() {
                ex.roused = true;
            } else if let Some(guard) = Guard::new(kind, side) {
                ex.guard = Some(guard);
            } else if let (true, Some(hero), Some(mut idle)) = (kind.is_dog(), alert.hero, idle) {
                idle.walk_to(hero.x);
            } else {
                mook.facing = side;
            }
        }
    }
}

/// An alerted enemy who does not see the hero: he stands, looks to one side, and
/// shoots at nobody (`DoAlertedThink` of the `MookAI` of his kind).
#[derive(Clone, Copy, Debug)]
pub struct Guard {
    pub side: f32,
    greets_in: f32,
    thinks_in: f32,
    thoughts: u8,
}

/// What comes into the mind of a [`Guard`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thought {
    Fire,
    CalmDown,
}

/// `sightDelay`, the time from one thought to the next with what chance adds to
/// it, and after how many thoughts he calms down.
struct Nerves {
    sight_delay: f32,
    pause: f32,
    extra: f32,
    patience: u8,
}

impl Nerves {
    fn of(kind: MookKind) -> Option<Self> {
        let (sight_delay, pause, extra, patience) = match kind {
            MookKind::Regular | MookKind::Undead => (1.66, 2.24, 0.8, u8::MAX),
            MookKind::BigGuy => (0.667, 3.4, 0.0, 6),
            MookKind::Grenadier => (0.5, 1.75, 0.0, 1),
            MookKind::Bazooka => (1.66, 2.06, 0.0, 1),
            MookKind::Jetpack => (0.6, 0.39, 0.0, u8::MAX),
            _ => return None,
        };
        Some(Self {
            sight_delay,
            pause,
            extra,
            patience,
        })
    }
}

impl Guard {
    /// The delay before `PlayGreetingSound`.
    const GREETING: f32 = 0.2;

    /// None: an alarm does not make him shoot.
    pub fn new(kind: MookKind, side: f32) -> Option<Self> {
        let nerves = Nerves::of(kind)?;
        Some(Self {
            side,
            greets_in: Self::GREETING,
            thinks_in: Self::GREETING + nerves.sight_delay,
            thoughts: 0,
        })
    }

    /// One who has jumped out at the hero (`JumpOutOfHiding`) thinks after `wait`.
    pub fn silent(side: f32, wait: f32) -> Self {
        Self {
            side,
            greets_in: 0.0,
            thinks_in: wait,
            thoughts: 0,
        }
    }

    pub fn has_greeted(&self) -> bool {
        self.greets_in <= 0.0
    }

    /// The hero is in sight again.
    pub fn see_hero(&mut self, side: f32) {
        (self.side, self.greets_in, self.thoughts) = (side, 0.0, 0);
    }

    /// `chances` are for the pause and for the side.
    pub fn think(&mut self, kind: MookKind, chances: [f32; 2], dt: f32) -> Option<Thought> {
        let nerves = Nerves::of(kind)?;
        self.greets_in -= dt;
        self.thinks_in -= dt;
        if self.thinks_in > 0.0 {
            return None;
        }
        if self.thoughts >= nerves.patience {
            return Some(Thought::CalmDown);
        }
        self.thinks_in += nerves.pause + nerves.extra * chances[0];
        self.thoughts = self.thoughts.saturating_add(1);
        if self.thoughts > 2 {
            self.side = if chances[1] > 0.5 { 1.0 } else { -1.0 };
        }
        Some(Thought::Fire)
    }
}

/// `AlarmSystem` and `MobileSwitchAlternate`, on the picture of the tower.
#[derive(Component)]
pub struct AlarmTower {
    cell: Cell,
    megaphones: [Entity; 2],
    button: Entity,
    bubble: Entity,
    is_on: bool,
    /// `hasBeenActivated`: the scouts have no interest in it any more.
    is_used: bool,
    /// `activatedPlayerNum`: the hero was the last to touch it.
    is_hacked: bool,
    has_called: bool,
    howls_in: f32,
    drops_in: f32,
    clock: f32,
}

impl AlarmTower {
    pub fn cell(&self) -> Cell {
        self.cell
    }

    pub fn is_used(&self) -> bool {
        self.is_used
    }

    #[cfg(test)]
    pub fn is_on(&self) -> bool {
        self.is_on
    }

    pub fn switch_at(&self) -> Vec2 {
        center(self.cell) + SWITCH
    }

    fn siren_at(&self) -> Vec2 {
        center(self.cell) + MEGAPHONES
    }

    /// `MobileSwitch.Activate`, `SetAlarmOn`, and `SetAlarmOff`.
    pub fn press(&mut self, by_hero: bool, fb: &mut PlayerFeedback) {
        self.is_on = !self.is_on;
        self.is_used = true;
        self.is_hacked = by_hero;
        if !self.is_on {
            (self.howls_in, self.drops_in) = (FIRST_HOWL, HOWLS_EACH / 3.0);
        } else if by_hero && self.has_called {
            self.drops_in = f32::INFINITY;
        }
        emit_sfx(&mut fb.sfx, Sfx::AlarmSwitch);
        let pos = self.switch_at();
        emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos });
    }
}

/// Puts the megaphones and the button on the pole, whose picture is `middle` px
/// away from the centre of its cell.
pub fn equip_tower(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    tower: Entity,
    (cell, middle): (Cell, Vec2),
    image: Handle<Image>,
    z: f32,
) {
    let mut part = |at: Vec2, rect: Rect, z: f32, flip_x: bool| {
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(rect),
            flip_x,
            ..default()
        };
        let place = Transform::from_translation((at - middle).extend(z));
        commands.spawn((sprite, place)).id()
    };
    let megaphones = [(12.0, false), (-11.0, true)].map(|(x, flip_x)| {
        part(
            MEGAPHONES + Vec2::X * x,
            megaphone_cell(0),
            layer_gap(1.0),
            flip_x,
        )
    });
    let button = part(SWITCH, button_cell(false), layer_gap(3.0), false);
    // It hangs 5 px lower than its prefab.
    let over = SWITCH + Vec2::new(0.5, 14.0 - 5.0) - middle;
    let image = sprites.alarm_bubble.clone();
    let bubble = spawn_bubble(commands, image, &GUN, over.extend(Z_BUBBLE - z));
    let alarm = AlarmTower {
        cell,
        megaphones,
        button,
        bubble,
        is_on: false,
        is_used: false,
        is_hacked: false,
        has_called: false,
        howls_in: FIRST_HOWL,
        drops_in: DROPS_EACH / 3.0,
        clock: 0.0,
    };
    let [left, right] = megaphones;
    commands
        .entity(tower)
        .insert((alarm, Visibility::Inherited))
        .add_children(&[left, right, button, bubble]);
}

/// How far a part is before the pole when it is `depth` nearer in the original.
fn layer_gap(depth: f32) -> f32 {
    depth * 0.02
}

fn megaphone_cell(frame: usize) -> Rect {
    let left = frame as f32 * 16.0;
    Rect::new(left, 80.0, left + 16.0, 96.0)
}

fn button_cell(is_on: bool) -> Rect {
    let left = if is_on { 40.0 } else { 32.0 };
    Rect::new(left, 48.0, left + 8.0, 56.0)
}

/// `MobileSwitch.Update` and `PressHighFiveMelee`.
pub fn touch_alarms(
    mut input: ResMut<PlayerInput>,
    mut fb: PlayerFeedback,
    hero: HeroPlace,
    mut towers: Query<&mut AlarmTower>,
    mut bubbles: Query<&mut Bubble>,
) {
    let Some(hero) = hero.feet() else {
        return;
    };
    for mut tower in &mut towers {
        let bubble = bubbles.get_mut(tower.bubble).ok();
        if touch_switch(tower.switch_at(), hero, bubble, &mut input) {
            tower.press(true, &mut fb);
        }
    }
}

/// The hero near a `MobileSwitch` sees its bubble. True when he presses it.
pub fn touch_switch(
    at: Vec2,
    hero: Vec2,
    bubble: Option<Mut<Bubble>>,
    input: &mut PlayerInput,
) -> bool {
    let away = (at - hero).abs();
    if away.cmplt(BUBBLE_REACH).all()
        && let Some(mut bubble) = bubble
    {
        bubble.show();
    }
    let is_pressed = input.melee_just_pressed && away.cmplt(PRESS_REACH).all();
    if is_pressed {
        input.melee_just_pressed = false;
    }
    is_pressed
}

/// `AlarmSystem.Update`.
#[allow(clippy::too_many_arguments)]
pub fn run_alarms(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    level: Option<Res<LevelData>>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut rng: Local<u32>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mooks: Query<&Mook>,
    corpses: Query<(), With<MookCorpse>>,
    mut towers: Query<&mut AlarmTower>,
    mut looks: Query<&mut Sprite>,
) {
    const MEGAPHONE_FRAME: f32 = 0.0334;
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let rng = &mut *rng;
    for mut tower in &mut towers {
        let is_on = tower.is_on;
        tower.clock = if is_on { tower.clock + dt } else { 0.0 };
        let frame = (tower.clock / MEGAPHONE_FRAME) as usize % 4;
        let cells = [megaphone_cell(frame); 2];
        let parts = tower.megaphones.into_iter().zip(cells);
        for (part, cell) in parts.chain([(tower.button, button_cell(is_on))]) {
            if let Ok(mut sprite) = looks.get_mut(part)
                && sprite.rect != Some(cell)
            {
                sprite.rect = Some(cell);
            }
        }
        if !is_on {
            continue;
        }
        let at = tower.siren_at();
        let is_seen = |margin: Vec2| {
            let mut cameras = cameras.iter();
            cameras.any(|view| is_near(view, at, margin))
        };
        tower.howls_in -= dt;
        if tower.howls_in < 0.0 {
            tower.howls_in += HOWLS_EACH;
            emit_sfx(&mut fb.sfx, Sfx::Siren);
            if is_seen(Vec2::splat(64.0)) {
                let cell = (tower.cell.0, tower.cell.1 + 3);
                commands.spawn((AlarmWave::from(cell), Transform::default()));
            }
        }
        tower.drops_in -= dt;
        if tower.drops_in > 0.0 || !is_seen(Vec2::splat(256.0)) {
            continue;
        }
        tower.drops_in += DROPS_EACH;
        // `AlarmSystem.CallInParatroopers`.
        let (col, row) = (tower.cell.0, tower.cell.1 + 3);
        let is_under_roof = (col - 1..=col + 1).any(|col| {
            (row..=row + 16).any(|row| row < grid.height as i32 && grid.is_solid(col, row))
        });
        let (Ok(view), false, true) = (
            cameras.single(),
            is_under_roof,
            is_seen(Vec2::new(48.0, 64.0)),
        ) else {
            continue;
        };
        let top = view.translation.y + view_half(view).y + TILE;
        let is_hacked = tower.is_hacked;
        let is_crowded = mooks.iter().filter(|mook| mook.alive).count() >= MAX_MOOKS
            || corpses.iter().count() >= MAX_CORPSES;
        if !is_hacked && is_crowded {
            continue;
        }
        let city = level
            .as_deref()
            .is_some_and(|level| BiomeTheme::from_raw(level.meta.theme) == BiomeTheme::City);
        for i in 0..PARATROOPERS {
            let x = at.x + (i as f32 - 1.5) * 32.0;
            let feet = Vec2::new(x, top + 8.0 * next_unit(rng));
            if is_hacked {
                drop_villager(&mut commands, &sprites, feet, city, next_unit(rng));
            } else {
                let kind = MookKind::Regular;
                spawn_mook_with_vel(&mut commands, &sprites, feet, Vec2::ZERO, kind, true, false);
            }
        }
        if is_hacked {
            tower.has_called = true;
            tower.drops_in = f32::INFINITY;
        }
    }
}
