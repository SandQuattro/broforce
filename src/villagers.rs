//! `Villager`: the people of the City. One who gets a gun follows the hero
//! (`FollowerMinion`). `TorturedVillager`: those who are tied up or hanged.

use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    Checkpoint, DoodadSprites, EnemyBullet, HeroPlace, MOOK_CANOPY, Mook, MookExtra, MookKind,
    PureEvil, Stray, Z_DOODAD, Z_ENEMY, canopy_sprite, feet_of, fell_mook, frame_rect,
};
use crate::flame_worm::enemy_step;
use crate::footsteps::{Move, Walker, emit_tread};
use crate::gore;
use crate::hanging::chance;
use crate::idle::Idle;
use crate::input::PlayerInput;
use crate::level::{BiomeTheme, Doodad};
use crate::parallax::ParallaxCamera;
use crate::pathing::{Cell, Keys, PathAgent, Place, Skills, cell_at, find_path};
use crate::player::walker::{Gait, Ground, JUMP_TIME, MAX_FALL};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, HERO_MIDDLE, Player, PlayerFeedback, SPRITE_OFFSET_Y,
    raycast_solid_terrain, spawn_primary_shot,
};
use crate::scenes::{Acting, Stance};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{AnimatedVfx, HARD_LANDING, PuffDrag, VfxEvent, emit_vfx, run_dust};

/// In front of the enemies and behind the hero.
const Z_VILLAGER: f32 = Z_ENEMY + 2.5;
const Z_CAPTIVE: f32 = Z_DOODAD + 0.33;
pub const Z_BUBBLE: f32 = -76.5;
const CELL: f32 = 32.0;
/// `maxFallSpeed` under a parachute.
const CHUTE_FALL: f32 = -48.0;
/// The cell of a `Head`.
const HEAD: f32 = 8.0;
/// `height`.
const HEIGHT: f32 = 8.0;

/// `HitUnits`: the middle and the half size of his body.
const BODY: Vec2 = Vec2::new(0.0, 6.0);
const BODY_HALF: Vec2 = Vec2::new(8.0, 9.0);
/// The hero is hit by a blast at this height and distance.
/// `FallDamage`: a fall at the full speed for longer than this.
const DEADLY_FALL: f32 = 0.2;
const OUT_OF_MAP: f32 = -64.0;

/// `fireDelay`, `fireRate`, and `UseFire`.
const FIRST_SHOT: f32 = 0.15;
const SHOT_TIME: f32 = 0.333;
const SHOT_SPEED: f32 = 400.0;
const MUZZLE: Vec2 = Vec2::new(10.0, 8.0);
/// `projectile` and `upgradedProjectile`.
const DAMAGE: i32 = 1;
const UPGRADED_DAMAGE: i32 = 3;
/// `ArmVillagerRPC`.
const HOP: f32 = 150.0;

/// `DisableWhenOffCamera`: how far outside of the screen he stops.
pub const ACTIVE_MARGIN: Vec2 = Vec2::new(160.0, 128.0);
/// `Map.CanSeeNPCEnemyUnit`: how far outside the enemies notice him.
const NOTICED_MARGIN: Vec2 = Vec2::new(80.0, 64.0);

/// `MobileSwitch`: the reach of the button and of the bubble, and `delay`.
const PRESS_REACH: Vec2 = Vec2::new(16.0, 24.0);
const BUBBLE_REACH: Vec2 = Vec2::splat(20.0);
const HAND_OVER: f32 = 0.25;

/// `villager1` of the City from variation 2 on, the two of its
/// `TorturedVillager`, the `Denizen1` of Hell, and the 10 citizens/President/FBI
/// agents of `Themeholder America`.
const PEOPLE: [&str; 19] = [
    "1",
    "3",
    "6",
    "7",
    "8",
    "9",
    "_man",
    "_woman",
    "_denizen",
    "america_citizen_1",
    "america_citizen_2",
    "america_citizen_3",
    "america_citizen_4",
    "america_citizen_5",
    "america_citizen_6",
    "america_citizen_7",
    "america_citizen_8",
    "america_president",
    "america_agent",
];
/// The pictures of `stunnedStars1Prefab` and the other two.
const STAR_FRAMES: [usize; 3] = [21, 21, 18];
const MAN: usize = 6;
const WOMAN: usize = 7;
const DENIZEN: usize = 8;
const AMERICA_CITIZEN_0: usize = 9;
pub const AMERICA_PRESIDENT: usize = 17;
pub const AMERICA_AGENT: usize = 18;

/// His sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    person: usize,
    armed: bool,
}

#[derive(Clone, Default)]
pub struct VillagerSprites {
    people: [Person; PEOPLE.len()],
    upgraded_gun: Handle<Image>,
    bullet: Handle<Image>,
    upgraded_bullet: Handle<Image>,
    tied: Handle<Image>,
    hanged: Handle<Image>,
    crucified: Handle<Image>,
    heads: Handle<Image>,
    villager_crucified: Handle<Image>,
    villager_heads: Handle<Image>,
    bubble: Handle<Image>,
    promoted: Handle<Image>,
    stars: [Handle<Image>; STAR_FRAMES.len()],
}

#[derive(Clone, Default)]
struct Person {
    armed: Handle<Image>,
    unarmed: Handle<Image>,
    gun: Handle<Image>,
}

impl VillagerSprites {
    pub fn load(mut load: impl FnMut(&str) -> Handle<Image>) -> Self {
        let bullet = load("proj/0.rgba");
        let mut load = |name: &str| load(&format!("biomes/interactive/{name}.rgba"));
        let gun = load("villager_gun");
        let people = PEOPLE.map(|name| {
            if name.starts_with("america_") {
                let sheet = load(name);
                let gun_sheet = if name == "america_agent" {
                    load("america_agent_gun")
                } else {
                    gun.clone()
                };
                Person {
                    armed: sheet.clone(),
                    unarmed: sheet,
                    gun: gun_sheet,
                }
            } else {
                Person {
                    armed: load(&format!("villager{name}_armed")),
                    unarmed: load(&format!("villager{name}_unarmed")),
                    gun: match name {
                        "_man" | "_woman" => gun.clone(),
                        _ => load(&format!("villager{name}_gun")),
                    },
                }
            }
        });
        Self {
            people,
            upgraded_gun: load("villager_gun_upgraded"),
            bullet,
            upgraded_bullet: load("villager_bullet_upgraded"),
            tied: load("beehive"),
            hanged: load("villager_hanging"),
            crucified: load("denizen_tied"),
            heads: load("denizen_heads"),
            villager_crucified: load("villager_crucified"),
            villager_heads: load("villager_heads"),
            bubble: load("villager_bubble"),
            promoted: load("promoted_bubble"),
            stars: ["1", "2", "3"].map(|kind| load(&format!("stun_stars{kind}"))),
        }
    }

    pub fn body(&self, look: Look) -> &Handle<Image> {
        let person = &self.people[look.person];
        if look.armed {
            &person.armed
        } else {
            &person.unarmed
        }
    }

    fn gun(&self, person: usize, is_promoted: bool) -> &Handle<Image> {
        if is_promoted && (MAN..=WOMAN).contains(&person) {
            &self.upgraded_gun
        } else {
            &self.people[person].gun
        }
    }
}

#[derive(Component)]
pub struct Villager {
    look: Look,
    state: Player,
    gun: Entity,
    follower: Option<Follower>,
    chute: Option<Entity>,
    /// `fallingTerminalSpeedTime`.
    fall_time: f32,
    /// `blindTime` and `blindCounter`.
    panic: f32,
    star_clock: f32,
    fire_delay: f32,
    held_jump: bool,
    has_killed: bool,
    is_promoted: bool,
    /// The enemies may notice him.
    pub is_on_screen: bool,
    /// `Unit.health` (`1` for citizens/President, `4` for FBI agents).
    pub health: i32,
    /// `Citizen.becomeTerroristOnGunfire`: player shots/explosions can hurt and kill
    /// this citizen (President & Secret Service agents in `WM_Whitehouse`).
    pub killable_by_hero: bool,
    /// `Citizen.runRightAfterHighFive`: Bill Clinton runs right after a high-five.
    pub run_right_after_high_five: bool,
    pub high_fived: bool,
    rolls: f32,
}

impl Villager {
    fn new(person: usize, feet: Vec2, gun: Entity) -> Self {
        let look = Look {
            person,
            armed: false,
        };
        Self {
            look,
            state: Player::standing(feet),
            gun,
            follower: None,
            chute: None,
            fall_time: 0.0,
            panic: 0.0,
            star_clock: 0.0,
            fire_delay: FIRST_SHOT,
            held_jump: false,
            has_killed: false,
            is_promoted: false,
            is_on_screen: false,
            health: 1,
            killable_by_hero: false,
            run_right_after_high_five: false,
            high_fived: false,
            rolls: feet.x + feet.y,
        }
    }

    pub fn is_armed(&self) -> bool {
        self.look.armed
    }

    pub fn vel(&self) -> Vec2 {
        self.state.vel
    }

    #[cfg(test)]
    pub fn person(&self) -> usize {
        self.look.person
    }

    /// `ArmVillagerRPC`.
    fn arm(&mut self) {
        self.look.armed = true;
        self.state.vel.y += HOP;
        self.state.grounded = false;
        let mut roll = || roll(&mut self.rolls);
        self.follower = Some(Follower::new(&mut roll));
    }
}

/// `Random.value`.
fn roll(rolls: &mut f32) -> f32 {
    *rolls += 1.7;
    chance(*rolls)
}

/// `FollowerMinion`.
struct Follower {
    agent: PathAgent,
    has_leader: bool,
    /// `waitingForBroToCatchUp`.
    waits: bool,
    path_delay: f32,
    move_delay: f32,
    climb_time: f32,
    /// `maxDistanceFromLeader` and `broCatchupDistance`, in cells.
    leash: u32,
    near: u32,
}

/// The hero as his followers see him.
#[derive(Clone, Copy)]
struct Leader {
    feet: Vec2,
    airborne: bool,
}

impl Follower {
    fn new(roll: &mut impl FnMut() -> f32) -> Self {
        let delay = roll();
        Self {
            agent: PathAgent::new(Skills::VILLAGER),
            has_leader: false,
            waits: false,
            path_delay: delay,
            move_delay: delay,
            climb_time: 0.0,
            leash: 13 + (roll() * 7.0) as u32,
            near: 3 + (roll() * 3.0) as u32,
        }
    }

    /// `FollowerMinion.GetInput`. `goal` is the next checkpoint.
    fn think(
        &mut self,
        grid: &TerrainGrid,
        place: &Place,
        leader: Option<Leader>,
        goal: Option<Cell>,
        roll: &mut impl FnMut() -> f32,
        dt: f32,
    ) -> Keys {
        /// `FindLeader`.
        const FINDS_LEADER: f32 = 128.0;
        let mut keys = Keys::default();
        let Some(leader) = leader else {
            self.has_leader = false;
            return keys;
        };
        self.has_leader |= (leader.feet - place.feet).abs().max_element() < FINDS_LEADER;
        if !self.has_leader {
            return keys;
        }
        let here = place.cell();
        let hero = cell_at(leader.feet);
        let apart = here.0.abs_diff(hero.0) + here.1.abs_diff(hero.1);
        self.path_delay -= dt;
        if !self.agent.has_way() && self.path_delay < 0.0 {
            if self.waits && apart < self.near {
                self.waits = false;
            } else if self.waits {
                if !leader.airborne {
                    let beside = hero.0 - (roll() * 2.0) as i32;
                    self.agent
                        .follow(find_path(grid, here, (beside, hero.1), Skills::VILLAGER));
                    // Without a way the original looks for one in every frame.
                    self.path_delay = 0.1;
                }
            } else if !place.airborne && !leader.airborne {
                if let Some((col, row)) = goal {
                    let beside = col - (roll() * 3.0) as i32;
                    self.agent
                        .follow(find_path(grid, here, (beside, row), Skills::VILLAGER));
                }
                self.path_delay = 0.1 + roll() * 2.0;
            }
        }
        if self.agent.has_way() {
            self.move_delay -= dt;
        }
        if self.agent.has_way() && self.move_delay < 0.0 {
            if !self.waits && apart > self.leash {
                self.waits = true;
                self.agent.follow(None);
                self.path_delay = 3.0 + (roll() * 3.0).floor();
            } else {
                keys = self.agent.steer(grid, place, dt);
                if self.agent.climbs() {
                    self.climb_time = 0.3;
                }
            }
            if self.waits && apart < self.near {
                self.waits = false;
                self.agent.follow(None);
                self.path_delay = 1.0 + roll();
            }
        }
        keys
    }

    /// Over the edge of a wall.
    fn climb_on(&mut self, keys: &mut Keys, facing: f32, dt: f32) {
        if self.climb_time > 0.0 {
            self.climb_time -= dt;
            keys.up = true;
            keys.jump = true;
            keys.left |= facing < 0.0;
            keys.right |= facing > 0.0;
        }
    }
}

/// One who is tied up, hanged, or on a cross.
#[derive(Component)]
pub struct Captive {
    /// Where he stands after that, seen from here.
    lands: Vec2,
    bond: Bond,
}

enum Bond {
    Stake,
    /// With the clock of the swinging.
    Rope(f32),
    Cross,
    /// `Torture DoodadCrucifix` (Jungle villager, `MAN` or `WOMAN`).
    Crucifix(usize),
}

/// `LookAtPLayer`: the head of one on a cross, with its sprite row.
#[derive(Component)]
pub struct Head(pub usize);

/// `MobileSwitch` of an owner who takes a gun.
#[derive(Component)]
pub struct Switch {
    /// Seen from the owner.
    at: Vec2,
    bubble: Entity,
    /// Time left after the press.
    pressed: Option<f32>,
}

/// `ReactionBubble`.
#[derive(Component)]
pub struct Bubble {
    course: &'static Course,
    /// None: it is hidden.
    cell: Option<usize>,
    clock: f32,
}

pub struct Course {
    size: f32,
    /// `animatedRestFrame`, `restTime` and `animatedFinishFrame`.
    rests_at: usize,
    rest: f32,
    ends_at: usize,
    /// `slowlyRise`; it is shown once, and at once.
    rises: bool,
}

/// `Arm Villager Bubble`, and the bubble over an alarm switch.
pub static GUN: Course = Course {
    size: 32.0,
    rests_at: 14,
    rest: 0.2,
    ends_at: 20,
    rises: false,
};
/// `Ammo Full Bubble`.
pub static AMMO_FULL: Course = Course {
    size: 32.0,
    rests_at: 17,
    rest: 0.3,
    ends_at: 26,
    rises: false,
};
/// `Promoted Bubble` and `AmmoBonus`.
pub static RISING: Course = Course {
    size: 64.0,
    rests_at: 22,
    rest: 0.0,
    ends_at: 31,
    rises: true,
};

impl Bubble {
    pub fn is_hidden(&self) -> bool {
        self.cell.is_none()
    }

    /// `ShowBubble`.
    pub fn show(&mut self) {
        match self.cell {
            Some(cell) if cell < self.course.rests_at => {}
            Some(cell) if cell == self.course.rests_at => self.clock = -0.1,
            _ => (self.cell, self.clock) = (Some(0), 0.0),
        }
    }

    /// `GoAway`.
    fn go_away(&mut self) {
        let rests_at = self.course.rests_at;
        if self.cell.is_some_and(|cell| cell <= rests_at) {
            (self.cell, self.clock) = (Some(rests_at + 1), 0.0);
        }
    }
}

/// Doodads of the type 42.
pub fn place_villager(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    doodad: &Doodad,
    feet: Vec2,
    theme: BiomeTheme,
) -> Entity {
    if theme == BiomeTheme::America {
        let (person, armed_guard, health, killable, high_five) = match doodad.variation {
            0..=7 => (
                AMERICA_CITIZEN_0 + doodad.variation as usize,
                false,
                1,
                false,
                false,
            ),
            8 => (AMERICA_PRESIDENT, false, 1, true, true),
            9 => (AMERICA_AGENT, true, 4, true, false),
            _ => (
                AMERICA_CITIZEN_0 + doodad.variant_index(8),
                false,
                1,
                false,
                false,
            ),
        };
        return spawn_america_citizen(
            commands,
            sprites,
            person,
            feet,
            armed_guard,
            health,
            killable,
            high_five,
        );
    }
    let is_city = theme == BiomeTheme::City;
    let person = match doodad.variation {
        v if v < 0 && !is_city => MAN + doodad.variant_index(2),
        v if v < 0 => doodad.variant_index(MAN),
        0 => MAN,
        1 => WOMAN,
        v => usize::try_from(v - 2).unwrap_or_default() % MAN,
    };
    spawn_villager(commands, sprites, person, feet, false)
}

#[allow(clippy::too_many_arguments)]
fn spawn_america_citizen(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    person: usize,
    feet: Vec2,
    armed_guard: bool,
    health: i32,
    killable_by_hero: bool,
    run_right_after_high_five: bool,
) -> Entity {
    let z = Z_VILLAGER + 2.0 * chance(feet.x + feet.y * 0.37);
    let sprite = |image: Handle<Image>| Sprite {
        image,
        rect: Some(frame_rect(0, 0, CELL)),
        custom_size: Some(Vec2::splat(CELL)),
        ..default()
    };
    let gun = commands
        .spawn((
            sprite(sprites.villagers.gun(person, false).clone()),
            Transform::from_xyz(0.0, 0.0, 0.004),
            if armed_guard {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        ))
        .id();
    let mut villager = Villager::new(person, feet, gun);
    villager.look.armed = armed_guard;
    villager.health = health;
    villager.killable_by_hero = killable_by_hero;
    villager.run_right_after_high_five = run_right_after_high_five;
    commands
        .spawn((
            sprite(sprites.villagers.body(villager.look).clone()),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, z),
            villager,
            Idle::default(),
        ))
        .add_child(gun)
        .id()
}

/// `MapController.SpawnVillager_Networked` with a parachute. `roll` says which of
/// `villager1` of the theme.
pub fn drop_villager(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    is_city: bool,
    roll: f32,
) {
    let (first, people) = if is_city { (0, DENIZEN) } else { (MAN, 2) };
    let person = first + ((roll * people as f32) as usize).min(people - 1);
    let villager = spawn_villager(commands, sprites, person, feet, false);
    let at = Transform::from_xyz(0.0, MOOK_CANOPY - SPRITE_OFFSET_Y, -0.002);
    let chute = commands.spawn((canopy_sprite(sprites), at)).id();
    commands
        .entity(villager)
        .add_child(chute)
        .entry::<Villager>()
        .and_modify(move |mut villager| villager.chute = Some(chute));
}

/// `SmallCageBlock.ActuallyCollapse`.
pub fn free_prisoners(
    mut commands: Commands,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
) {
    if grid.freed.is_empty() {
        return;
    }
    for at in std::mem::take(&mut grid.freed) {
        let Some(sprites) = sprites.as_deref() else {
            continue;
        };
        let prisoner = spawn_villager(&mut commands, sprites, DENIZEN, at, false);
        commands
            .entity(prisoner)
            .entry::<Villager>()
            .and_modify(|mut villager| villager.state.vel.y = 40.0);
    }
}

fn spawn_villager(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    person: usize,
    feet: Vec2,
    is_armed: bool,
) -> Entity {
    // Of its own for everyone in the level.
    let z = Z_VILLAGER + 2.0 * chance(feet.x + feet.y * 0.37);
    let sprite = |image: Handle<Image>| Sprite {
        image,
        rect: Some(frame_rect(0, 0, CELL)),
        custom_size: Some(Vec2::splat(CELL)),
        ..default()
    };
    let gun = commands
        .spawn((
            sprite(sprites.villagers.gun(person, false).clone()),
            Transform::from_xyz(0.0, 0.0, 0.004),
            Visibility::Hidden,
        ))
        .id();
    let mut villager = Villager::new(person, feet, gun);
    if is_armed {
        villager.arm();
    }
    let switch = (!is_armed).then(|| {
        let at = Vec2::new(0.0, 6.0 - SPRITE_OFFSET_Y);
        // The bottom of the bubble hangs 5 px lower than its prefab.
        let bubble = Vec2::new(0.0, 15.0 - SPRITE_OFFSET_Y);
        spawn_switch(commands, sprites, at, bubble, z)
    });
    let children: Vec<Entity> = switch.iter().map(|s| s.bubble).chain([gun]).collect();
    let mut owner = commands.spawn((
        sprite(sprites.villagers.body(villager.look).clone()),
        Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, z),
        villager,
        Idle::default(),
    ));
    owner.add_children(&children);
    if let Some(switch) = switch {
        owner.insert(switch);
    }
    owner.id()
}

/// `bubble` is the bottom of it.
fn spawn_switch(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    at: Vec2,
    bubble: Vec2,
    owner_z: f32,
) -> Switch {
    let image = sprites.villagers.bubble.clone();
    let place = bubble.extend(Z_BUBBLE - owner_z);
    let bubble = spawn_bubble(commands, image, &GUN, place);
    Switch {
        at,
        bubble,
        pressed: None,
    }
}

/// `bottom` is that of the bubble.
pub fn spawn_bubble(
    commands: &mut Commands,
    image: Handle<Image>,
    course: &'static Course,
    bottom: Vec3,
) -> Entity {
    let bubble = Bubble {
        course,
        cell: course.rises.then_some(0),
        // `delayOnFirstFrame`.
        clock: if course.rises { -0.1 } else { 0.0 },
    };
    let sprite = Sprite {
        image,
        rect: Some(frame_rect(0, 0, course.size)),
        custom_size: Some(Vec2::splat(course.size)),
        ..default()
    };
    let place = Transform::from_translation(bottom + Vec3::Y * course.size * 0.5);
    commands
        .spawn((bubble, sprite, place, Visibility::Hidden))
        .id()
}

/// Doodads of the type 57 with a `TorturedVillager`. False for the others.
pub fn place_captive(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    doodad: &Doodad,
    pos: Vec2,
) -> bool {
    let sheets = &sprites.villagers;
    let hangs = doodad.variation == 4;
    let person = |x| (sheets.tied.clone(), Rect::new(x, 228.0, x + 16.0, 248.0));
    let (image, rect) = match doodad.variation {
        4 => (sheets.hanged.clone(), frame_rect(0, 0, CELL)),
        7 | 10 => person(128.0),
        8 | 11 => person(144.0),
        9 | 12 => person(160.0),
        _ => return false,
    };
    let cell = |image, rect: Rect| Sprite {
        image,
        rect: Some(rect),
        custom_size: Some(rect.size()),
        ..default()
    };
    // Where the picture, the switch and the bubble are, and where he will stand.
    let [offset, switch, bubble, lands] = if hangs {
        [-6.0, -26.493, -7.325, -32.0]
    } else {
        [1.0, 0.0, 18.0, 9.0]
    }
    .map(|y| Vec2::new(0.0, y));
    if hangs {
        // The rope stays.
        commands.spawn((
            cell(sheets.hanged.clone(), frame_rect(0, 1, CELL)),
            Transform::from_translation((pos + offset).extend(Z_CAPTIVE)),
        ));
    }
    let z = Z_CAPTIVE + 0.01 + pos.x.rem_euclid(100.0) * 1e-4;
    let switch = spawn_switch(commands, sprites, switch - offset, bubble - offset, z);
    let bubble = switch.bubble;
    let captive = Captive {
        lands: lands - offset,
        bond: if hangs { Bond::Rope(0.0) } else { Bond::Stake },
    };
    commands
        .spawn((
            cell(image, rect),
            Transform::from_translation((pos + offset).extend(z)),
            captive,
            switch,
        ))
        .add_child(bubble);
    true
}

/// `CrucifiedDenizen` of a cross at `pos`.
pub fn crucify(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) -> Entity {
    const BODY_AT: Vec2 = Vec2::new(0.0, 14.5);
    const HEAD_AT: Vec2 = Vec2::new(0.0, 5.0);
    const LANDS: Vec2 = Vec2::new(0.0, 16.0);
    const BUBBLE: Vec2 = Vec2::new(0.0, 31.0);
    let sheets = &sprites.villagers;
    let part = |image: &Handle<Image>, side: f32| Sprite {
        image: image.clone(),
        rect: Some(frame_rect(0, 0, side)),
        custom_size: Some(Vec2::splat(side)),
        ..default()
    };
    let z = Z_CAPTIVE + 0.01 + pos.x.rem_euclid(100.0) * 1e-4;
    let switch = spawn_switch(commands, sprites, -BODY_AT, BUBBLE - BODY_AT, z);
    let bubble = switch.bubble;
    let head = Transform::from_translation(HEAD_AT.extend(0.005));
    let captive = Captive {
        lands: LANDS - BODY_AT,
        bond: Bond::Cross,
    };
    commands
        .spawn((
            part(&sheets.crucified, 24.0),
            Transform::from_translation((pos + BODY_AT).extend(z)),
            captive,
            switch,
        ))
        .add_child(bubble)
        .with_child((Head(0), part(&sheets.heads, HEAD), head))
        .id()
}

/// `Torture DoodadCrucifix` villager (`DoodadType.VillagerCaptured` var 0) at `pos`.
pub fn crucify_villager(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) -> Entity {
    // Prefab: `CrucifiedMook` at `(1, 10)` + `SpriteSM.offset (0, 8)` = `(1, 18)`.
    const BODY_AT: Vec2 = Vec2::new(1.0, 18.0);
    // `Female head` / `Male head` at `(-1, 14)` relative to `CrucifiedMook` (`(1, 10)`),
    // i.e. `(-1, 6)` relative to the sprite centre `(1, 18)`.
    const HEAD_AT: Vec2 = Vec2::new(-1.0, 6.0);
    const LANDS: Vec2 = Vec2::new(0.0, 16.0);
    const BUBBLE: Vec2 = Vec2::new(0.0, 31.0);
    let sheets = &sprites.villagers;
    let (person, head_row) = if chance(pos.x) < 0.5 {
        (MAN, 0)
    } else {
        (WOMAN, 1)
    };
    let z = Z_CAPTIVE + 0.01 + pos.x.rem_euclid(100.0) * 1e-4;
    let switch = spawn_switch(commands, sprites, -BODY_AT, BUBBLE - BODY_AT, z);
    let bubble = switch.bubble;
    let head = Transform::from_translation(HEAD_AT.extend(0.005));
    let captive = Captive {
        lands: LANDS - BODY_AT,
        bond: Bond::Crucifix(person),
    };
    commands
        .spawn((
            Sprite {
                image: sheets.villager_crucified.clone(),
                rect: Some(frame_rect(0, 0, CELL)),
                custom_size: Some(Vec2::splat(CELL)),
                ..default()
            },
            Transform::from_translation((pos + BODY_AT).extend(z)),
            captive,
            switch,
        ))
        .add_child(bubble)
        .with_child((
            Head(head_row),
            Sprite {
                image: sheets.villager_heads.clone(),
                rect: Some(frame_rect(0, head_row, HEAD)),
                custom_size: Some(Vec2::splat(HEAD)),
                ..default()
            },
            head,
        ))
        .id()
}

impl Captive {
    /// `TorturedVillager.FreeVillagerRPC`. `at` is his place, `entity` is he.
    pub fn free(
        &self,
        commands: &mut Commands,
        sprites: &DoodadSprites,
        entity: Entity,
        at: Vec2,
        is_armed: bool,
    ) {
        commands.entity(entity).try_despawn();
        let person = match self.bond {
            Bond::Cross => DENIZEN,
            Bond::Crucifix(person) => person,
            _ if chance(at.x) < 0.5 => MAN,
            _ => WOMAN,
        };
        spawn_villager(commands, sprites, person, at + self.lands, is_armed);
    }
}

/// `PressHighFiveMelee` and `MobileSwitch`: the button hands over a gun before
/// it means a blow.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn arm_villagers(
    mut commands: Commands,
    time: Res<Time>,
    mut input: ResMut<PlayerInput>,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut switches: Query<(
        Entity,
        &mut Switch,
        &Transform,
        Option<&mut Villager>,
        Option<&Captive>,
    )>,
    mut high_fivers: Query<(&mut Villager, &Transform), Without<Switch>>,
    mut bubbles: Query<&mut Bubble>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let hero = hero.feet();
    let mut nearest: Option<(f32, Mut<Switch>, Vec2)> = None;
    for (owner, mut switch, tf, villager, captive) in &mut switches {
        let owner_at = tf.translation.truncate();
        let at = owner_at + switch.at;
        if let Some(left) = &mut switch.pressed {
            *left -= dt;
            if *left > 0.0 {
                continue;
            }
            emit_sfx(&mut fb.sfx, Sfx::VillagerArmed);
            if let Some(mut villager) = villager {
                villager.arm();
                commands.entity(switch.bubble).try_despawn();
                commands.entity(owner).remove::<Switch>();
            } else if let Some(captive) = captive {
                captive.free(&mut commands, &sprites, owner, owner_at, true);
            }
            continue;
        }
        let Some(away) = hero.map(|hero| (hero - at).abs()) else {
            continue;
        };
        if away.cmplt(BUBBLE_REACH).all()
            && let Ok(mut bubble) = bubbles.get_mut(switch.bubble)
        {
            bubble.show();
        }
        let is_nearest = nearest.as_ref().is_none_or(|(gap, ..)| away.x < *gap);
        if away.cmplt(PRESS_REACH).all() && is_nearest {
            nearest = Some((away.x, switch, at));
        }
    }
    if input.melee_just_pressed
        && let Some((_, mut switch, at)) = nearest
    {
        input.melee_just_pressed = false;
        switch.pressed = Some(HAND_OVER);
        if let Ok(mut bubble) = bubbles.get_mut(switch.bubble) {
            bubble.go_away();
        }
        emit_sfx(&mut fb.sfx, Sfx::VillagerUsed);
        emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos: at });
    } else if input.melee_just_pressed
        && let Some(hero) = hero
    {
        // `Citizen.TryConnectHighFive`: high-fiving the President hops and makes him run right.
        for (mut villager, tf) in &mut high_fivers {
            if villager.run_right_after_high_five && !villager.high_fived {
                let feet = feet_of(tf, SPRITE_OFFSET_Y);
                if (hero - feet).abs().cmplt(PRESS_REACH).all() {
                    input.melee_just_pressed = false;
                    villager.high_fived = true;
                    villager.state.vel.y = 140.0;
                    villager.state.grounded = false;
                    emit_sfx(&mut fb.sfx, Sfx::Cheer);
                    break;
                }
            }
        }
    }
}

/// What the enemies do to villagers and captives (`playerNum = 5`). Player
/// bullets and explosions also hurt `Citizen`s with `becomeTerroristOnGunfire`
/// (President & FBI agents in `WM_Whitehouse`).
#[allow(clippy::too_many_arguments)]
pub fn strike_villagers(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    mut blasts: MessageReader<EnemyExplosion>,
    mut hero_blast_cursor: Local<MessageCursor<Explosion>>,
    bullets: Query<(Entity, &EnemyBullet, &Transform), Without<Stray>>,
    hero_bullets: Query<(Entity, &Bullet, &Transform), Without<EnemyBullet>>,
    mut villagers: Query<(Entity, &mut Villager, &Transform)>,
    captives: Query<(Entity, &Captive, &Transform)>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let blasts: Vec<EnemyExplosion> = blasts.read().copied().collect();
    let hero_blasts: Vec<Explosion> = fb
        .booms
        .as_deref()
        .map(|msgs| hero_blast_cursor.read(msgs).copied().collect())
        .unwrap_or_default();
    let mut spent = Vec::new();
    let mut spent_hero = Vec::new();
    // The blow and the damage of the first who strikes the body over `feet`.
    let mut struck = |feet: Vec2, by_hero: bool| {
        let middle = feet + BODY;
        for (bullet, shot, tf) in &bullets {
            let at = tf.translation.truncate();
            let nearest = at
                + (middle - at).clamp(Vec2::ZERO.min(shot.vel * dt), {
                    Vec2::ZERO.max(shot.vel * dt)
                });
            if !spent.contains(&bullet) && (nearest - middle).abs().cmple(BODY_HALF).all() {
                spent.push(bullet);
                return Some((shot.vel, 1, Some(nearest.y)));
            }
        }
        if by_hero {
            for (bullet, shot, tf) in &hero_bullets {
                let at = tf.translation.truncate();
                let nearest = at
                    + (middle - at).clamp(Vec2::ZERO.min(shot.vel * dt), {
                        Vec2::ZERO.max(shot.vel * dt)
                    });
                if !spent_hero.contains(&bullet) && (nearest - middle).abs().cmple(BODY_HALF).all()
                {
                    spent_hero.push(bullet);
                    return Some((shot.vel, shot.def.damage.max(1), Some(nearest.y)));
                }
            }
            if let Some(blast) = hero_blasts
                .iter()
                .find(|blast| blast.pos.distance(feet + HERO_MIDDLE) < blast.radius)
            {
                let away = if feet.x >= blast.pos.x { 1.0 } else { -1.0 };
                return Some((Vec2::new(away * 200.0, 220.0), blast.damage.max(1), None));
            }
        }
        let blast = blasts
            .iter()
            .find(|blast| blast.pos.distance(feet + HERO_MIDDLE) < blast.radius)?;
        let away = if feet.x >= blast.pos.x { 1.0 } else { -1.0 };
        Some((Vec2::new(away * 200.0, 220.0), blast.damage, None))
    };
    for (entity, mut villager, tf) in &mut villagers {
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let kind = MookKind::Villager(villager.look);
        let Some((blow, damage, hole)) = struck(feet, villager.killable_by_hero) else {
            continue;
        };
        if let Some(y) = hole {
            gore::gush(&mut fb.vfx, kind, feet, y, blow);
        }
        villager.health -= damage;
        if villager.health <= 0 {
            kill(
                &mut commands,
                &mut fb,
                &sprites,
                entity,
                &villager,
                feet,
                blow,
                damage,
            );
        }
    }
    for (entity, captive, tf) in &captives {
        let at = tf.translation.truncate();
        if matches!(captive.bond, Bond::Stake) && struck(at - BODY, false).is_some() {
            captive.free(&mut commands, &sprites, entity, at, false);
        }
    }
    for bullet in spent.into_iter().chain(spent_hero) {
        commands.entity(bullet).try_despawn();
    }
}

#[allow(clippy::too_many_arguments)]
fn kill(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    sprites: &DoodadSprites,
    entity: Entity,
    villager: &Villager,
    feet: Vec2,
    blow: Vec2,
    damage: i32,
) {
    let kind = MookKind::Villager(villager.look);
    gore::bleed(&mut fb.vfx, kind, feet, gore::thrown_by(blow));
    emit_sfx(&mut fb.sfx, Sfx::VillagerDeath);
    let body = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
    let facing = villager.state.facing;
    fell_mook(
        commands,
        Some(sprites),
        body,
        blow,
        facing,
        kind,
        Some(1 - damage),
    );
    commands.entity(entity).try_despawn();
}

/// `Unit.QuietDeath`: turns a living villager silently into a lying corpse with no
/// scream, blood burst, or kill credit.
pub fn kill_quietly(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    entity: Entity,
    villager: &Villager,
    body: Vec2,
) {
    let kind = MookKind::Villager(villager.look);
    fell_mook(
        commands,
        sprites,
        body,
        Vec2::ZERO,
        villager.state.facing,
        kind,
        Some(0),
    );
    commands.entity(entity).try_despawn();
}

/// A bullet of this villager (`Projectile.firedBy`).
#[derive(Component)]
pub struct ShotBy(Entity);

/// `YouKilledMe`.
#[derive(SystemParam)]
pub struct Credit<'w, 's> {
    shots: Query<'w, 's, &'static ShotBy>,
    villagers: Query<'w, 's, &'static mut Villager>,
}

impl Credit<'_, '_> {
    pub fn give(&mut self, bullet: Entity) {
        if let Ok(&ShotBy(villager)) = self.shots.get(bullet)
            && let Ok(mut villager) = self.villagers.get_mut(villager)
        {
            villager.has_killed = true;
        }
    }
}

/// `VillagerAI`, `FollowerMinion` and `Villager.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_villagers(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    leader: Query<&Player>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    checkpoints: Query<&Checkpoint>,
    foes: Query<(&Transform, Option<&MookExtra>), Or<(With<Mook>, With<PureEvil>)>>,
    mut villagers: Query<
        (
            Entity,
            &mut Villager,
            &mut Idle,
            Option<&mut Acting>,
            &mut Transform,
            &mut Sprite,
        ),
        (
            Without<Player>,
            Without<Mook>,
            Without<PureEvil>,
            Without<ParallaxCamera>,
        ),
    >,
    mut guns: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (
            Without<Villager>,
            Without<Player>,
            Without<Mook>,
            Without<PureEvil>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let platforms = fb.platforms.as_ref().map(|p| p.0.clone());
    let ground = Ground {
        grid: &grid,
        platforms: platforms.as_deref().unwrap_or_default(),
    };
    let leader = hero.feet().zip(leader.single().ok());
    let leader = leader.map(|(feet, player)| Leader {
        feet,
        airborne: player.place(feet).airborne,
    });
    let view = cameras.single().ok();
    let foes: Vec<Vec2> = foes
        .iter()
        .map(|(tf, extra)| feet_of(tf, extra.map_or(SPRITE_OFFSET_Y, |e| e.kind.frame_dims().2)))
        .collect();
    for (entity, mut villager, mut idle, acting, mut tf, mut sprite) in &mut villagers {
        let villager = &mut *villager;
        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let is_seen = |margin: Vec2| {
            view.is_none_or(|camera| {
                let away = (feet - camera.translation.truncate()).abs();
                away.cmple(view_half(camera) + margin).all()
            })
        };
        villager.is_on_screen = is_seen(NOTICED_MARGIN);
        let is_still = !villager.state.place(feet).airborne;
        if is_still && acting.is_none() && !is_seen(ACTIVE_MARGIN) {
            continue;
        }

        let place = villager.state.place(feet);
        let deed = acting.and_then(|mut acting| {
            let stance = Stance {
                feet,
                facing: villager.state.facing,
                grounded: place.grounded,
                half_width: None,
            };
            let deed = acting.step(&grid, stance, dt);
            if deed.is_none() {
                commands.entity(entity).remove::<Acting>();
            }
            deed
        });
        if let Some(seconds) = deed.and_then(|deed| deed.panics) {
            if villager.panic <= 0.0 {
                emit_sfx(&mut fb.sfx, Sfx::VillagerPanic);
            }
            villager.panic = villager.panic.max(seconds);
        }
        let mut roll = || roll(&mut villager.rolls);
        let mut keys = Keys::default();
        let mut foe = None;
        if let Some(follower) = &mut villager.follower {
            let goal = next_checkpoint(&checkpoints, feet);
            keys = follower.think(&grid, &place, leader, goal, &mut roll, dt);
            let facing = villager.state.facing;
            if follower.has_leader {
                follower.climb_on(&mut keys, facing, dt);
                foe = foe_in_sight(&grid, &foes, feet, facing);
            }
            if let Some(side) = foe {
                keys.turn(if side == facing { 0.0 } else { side });
                follower.move_delay = 0.1 + roll() * 1.3;
            }
        } else if villager.high_fived && villager.run_right_after_high_five {
            keys.turn(1.0);
        } else if let Some(deed) = deed {
            idle.forget();
            keys.turn(deed.side);
        } else if place.grounded {
            let facing = &mut villager.state.facing;
            let now = time.elapsed_secs();
            keys.turn(idle.step(dt, now, &grid, MookKind::Regular, feet, facing));
        }

        keys.leaps = keys.jump && !villager.held_jump;
        villager.held_jump = keys.jump;
        let gait = Gait {
            speed: 80.0,
            jump: match villager.look.person {
                DENIZEN => 260.0,
                MAN | WOMAN => 180.0,
                _ => 200.0,
            },
            jump_time: JUMP_TIME,
            max_fall: if villager.chute.is_some() {
                CHUTE_FALL
            } else {
                MAX_FALL
            },
            climbs_walls: true,
        };
        let before = villager.state.clone();
        let falls_to_death = villager.fall_time > DEADLY_FALL;
        let next = villager.state.walk(ground, feet, &keys, &gait, dt);
        let state = &villager.state;
        villager.fall_time = if state.vel.y <= MAX_FALL {
            villager.fall_time + dt
        } else {
            0.0
        };
        if state.grounded
            && let Some(chute) = villager.chute.take()
        {
            commands.entity(chute).try_despawn();
        }
        if next.y < OUT_OF_MAP {
            commands.entity(entity).try_despawn();
            continue;
        }
        if falls_to_death && state.grounded {
            kill(
                &mut commands,
                &mut fb,
                &sprites,
                entity,
                villager,
                next,
                Vec2::new(0.0, 450.0),
                5,
            );
            continue;
        }
        if state.wall_dir == 0 && keys.side() != 0.0 && state.vel.x == 0.0 {
            idle.give_up();
        }
        let who = Walker::Unit(MookKind::Villager(villager.look));
        for what in state.moves_since(&before, &keys) {
            if what == Move::Step {
                emit_vfx(&mut fb.vfx, run_dust(next, state.facing, false));
            }
            emit_tread(&mut fb.treads, who, what, next);
        }
        if state.grounded && !before.grounded && before.vel.y < -HARD_LANDING {
            emit_vfx(&mut fb.vfx, VfxEvent::HardLanding { feet: next, who });
        }

        if villager.panic > 0.0 {
            villager.star_clock += dt;
            if villager.star_clock > 0.1 {
                villager.star_clock -= 0.5;
                let star = star(&sprites, [roll(), roll()], HEIGHT, SPRITE_OFFSET_Y);
                commands.entity(entity).with_child(star);
            }
            villager.panic -= dt;
            if villager.panic <= 0.0 {
                villager.state.vel.x = 0.0;
            }
        }

        villager.fire_delay -= dt;
        if foe.is_none() {
            villager.state.fire_counter = 0.0;
        } else if villager.fire_delay <= 0.0 {
            villager.state.fire_counter += dt;
        }
        if villager.state.fire_counter >= SHOT_TIME {
            villager.state.fire_counter -= SHOT_TIME;
            villager.state.gun_frame = 3;
            villager.state.gun_counter = 0.0;
            let spread = roll() * 40.0 - 20.0;
            shoot(
                &mut commands,
                &mut fb,
                &sprites,
                entity,
                villager,
                next,
                spread,
            );
        }
        if villager.has_killed && !villager.is_promoted {
            villager.is_promoted = true;
            emit_sfx(&mut fb.sfx, Sfx::VillagerPromoted);
            let image = sprites.villagers.promoted.clone();
            let bottom = (next + Vec2::new(0.0, 8.0)).extend(Z_BUBBLE);
            spawn_bubble(&mut commands, image, &RISING, bottom);
        }

        let state = &villager.state;
        (tf.translation.x, tf.translation.y) = (next.x, next.y + SPRITE_OFFSET_Y);
        let (col, row) = state.body_cell(next);
        sprite.rect = Some(frame_rect(col, row, CELL));
        sprite.flip_x = state.facing < 0.0;
        let body = sprites.villagers.body(villager.look);
        if sprite.image != *body {
            sprite.image = body.clone();
        }
        let Ok((mut tf, mut sprite, mut visibility)) = guns.get_mut(villager.gun) else {
            continue;
        };
        let cell = state.gun_cell().filter(|_| villager.is_armed());
        visibility.set_if_neq(if cell.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(((col, row), offset)) = cell {
            sprite.rect = Some(frame_rect(col, row, CELL));
            sprite.flip_x = state.facing < 0.0;
            (tf.translation.x, tf.translation.y) = (offset.x * state.facing, offset.y);
            let gun = sprites
                .villagers
                .gun(villager.look.person, villager.is_promoted);
            if sprite.image != *gun {
                sprite.image = gun.clone();
            }
        }
    }
}

/// `EffectsController.CreateShrapnelBlindStar` over the head of its owner with this
/// `height`. His picture is `offset_y` over his feet.
pub(crate) fn star(
    sprites: &DoodadSprites,
    [kind, side]: [f32; 2],
    height: f32,
    offset_y: f32,
) -> impl Bundle + use<> {
    let over_feet = 6.0 + height * 1.4;
    let kind = ((kind * STAR_FRAMES.len() as f32) as usize).min(STAR_FRAMES.len() - 1);
    let sprite = Sprite {
        image: sprites.villagers.stars[kind].clone(),
        rect: Some(frame_rect(0, 0, CELL)),
        ..default()
    };
    let puff = AnimatedVfx {
        frame_w: CELL,
        frame_h: CELL,
        start_frame: 0,
        frames: STAR_FRAMES[kind],
        frame_time: 0.033,
        delay: 0.0,
        elapsed: 0.0,
        vel: Vec2::new(0.0, 20.0),
    };
    let place = Vec2::new(side * 2.0 - 1.0, over_feet - offset_y);
    let place = Transform::from_translation(place.extend(0.01));
    (puff, PuffDrag, sprite, place)
}

/// `Map.GetNearestCheckPointToRight`.
fn next_checkpoint(checkpoints: &Query<&Checkpoint>, feet: Vec2) -> Option<Cell> {
    let ahead = checkpoints
        .iter()
        .filter(|cp| !cp.activated && cp.cell.x > feet.x - 32.0)
        .map(|cp| cp.cell);
    let away = |at: &Vec2| (at.x - feet.x).abs() + (at.y + 6.0 - feet.y).abs();
    let nearest = ahead.min_by(|a, b| away(a).total_cmp(&away(b)))?;
    Some(cell_at(nearest))
}

/// `CanSeeEnemy`: the side of the nearest one.
fn foe_in_sight(grid: &TerrainGrid, foes: &[Vec2], feet: Vec2, facing: f32) -> Option<f32> {
    let sight = Rect::from_center_half_size(
        feet + Vec2::new(facing * 32.0, 0.5),
        Vec2::new(64.0 + 8.0, 8.0),
    );
    let eye = Vec2::new(0.0, 4.0);
    let mut seen: Vec<Vec2> = foes
        .iter()
        .copied()
        .filter(|&at| sight.contains(at))
        .collect();
    seen.sort_by(|a, b| a.distance(feet).total_cmp(&b.distance(feet)));
    let is_open = |foe: &Vec2| {
        let way = *foe - feet;
        raycast_solid_terrain(grid, feet + eye, way, way.length()).is_none()
    };
    let foe = seen.into_iter().find(is_open)?;
    Some(if foe.x > feet.x { 1.0 } else { -1.0 })
}

/// `UseFire`.
fn shoot(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    sprites: &DoodadSprites,
    entity: Entity,
    villager: &Villager,
    feet: Vec2,
    spread: f32,
) {
    let facing = villager.state.facing;
    let muzzle = feet + MUZZLE * Vec2::new(facing, 1.0);
    let mut shot = bro_defs::BROS[0].projectile;
    let sheets = &sprites.villagers;
    // The denizen has the voice of Rambro and never gets better bullets.
    let is_denizen = villager.look.person == DENIZEN;
    let (image, damage, sfx) = match (villager.is_promoted, is_denizen) {
        (false, false) => (&sheets.bullet, DAMAGE, Sfx::VillagerShot),
        (false, true) => (&sheets.bullet, DAMAGE, Sfx::VillagerUpgradedShot),
        (true, true) => (&sheets.bullet, DAMAGE, Sfx::DenizenUpgradedShot),
        (true, false) => {
            let image = &sheets.upgraded_bullet;
            (image, UPGRADED_DAMAGE, Sfx::VillagerUpgradedShot)
        }
    };
    shot.damage = damage;
    let bullet = spawn_primary_shot(
        commands,
        muzzle,
        Vec2::new(facing * SHOT_SPEED, spread),
        shot,
        1,
        Some(image.clone()),
        Color::WHITE,
        facing < 0.0,
    );
    commands.entity(bullet).insert(ShotBy(entity));
    emit_sfx(&mut fb.sfx, sfx);
    let pos = muzzle;
    emit_vfx(&mut fb.vfx, VfxEvent::MuzzleFlash { pos, facing });
}

/// `ReactionBubble.Update`, the swinging of the hanged one, `LookAtPLayerFlipX`
/// of those who are tied up, and `LookAtPLayer`.
#[allow(clippy::type_complexity)]
pub fn run_bubbles(
    mut commands: Commands,
    time: Res<Time>,
    fb: PlayerFeedback,
    hero: HeroPlace,
    mut bubbles: Query<
        (
            Entity,
            &mut Bubble,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        (Without<Player>, Without<Captive>, Without<Head>),
    >,
    mut captives: Query<(&mut Captive, &Transform, &mut Sprite), (Without<Bubble>, Without<Head>)>,
    mut heads: Query<(&ChildOf, &Head, &mut Sprite)>,
) {
    /// `rangeX` and `rangeY`.
    const LOOKS_FOR_HERO: Vec2 = Vec2::new(80.0, 32.0);
    const BUBBLE_FRAME: f32 = 0.0334;
    const SWING_FRAME: f32 = 0.1;
    const SWING_CELLS: f32 = 4.0;

    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut bubble, mut tf, mut sprite, mut visibility) in &mut bubbles {
        let course = bubble.course;
        if let Some(cell) = bubble.cell {
            bubble.clock += dt;
            if bubble.clock > BUBBLE_FRAME {
                bubble.clock -= BUBBLE_FRAME;
                bubble.cell = Some(cell + 1).filter(|&cell| cell < course.ends_at);
                if course.rises {
                    tf.translation.y += 1.0;
                }
                if bubble.cell == Some(course.rests_at) {
                    bubble.clock -= course.rest;
                }
            }
        }
        if let Some(cell) = bubble.cell {
            sprite.rect = Some(frame_rect(cell, 0, course.size));
            visibility.set_if_neq(Visibility::Inherited);
        } else if course.rises {
            commands.entity(entity).try_despawn();
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    for (mut captive, tf, mut sprite) in &mut captives {
        let at = tf.translation.truncate();
        if let Bond::Rope(clock) = &mut captive.bond {
            // Below zero he hangs still.
            *clock += dt;
            if *clock >= SWING_FRAME * SWING_CELLS {
                *clock = -5.0 - 5.0 * chance(at.x + time.elapsed_secs());
            }
            let cell = (clock.max(0.0) / SWING_FRAME) as usize;
            sprite.rect = Some(frame_rect(cell, 0, CELL));
        } else if matches!(captive.bond, Bond::Stake)
            && let Some(way) = hero.feet().map(|hero| hero - at)
            && way.abs().cmplt(LOOKS_FOR_HERO).all()
        {
            sprite.flip_x = way.x < 0.0;
        }
    }
    let Some(hero) = hero.feet() else {
        return;
    };
    for (owner, head, mut sprite) in &mut heads {
        let Ok((_, tf, _)) = captives.get(owner.parent()) else {
            continue;
        };
        let way = (hero.x - tf.translation.x) / LOOKS_FOR_HERO.x;
        let edges = [-0.6, -0.2, 0.2, 0.6];
        let cell = edges.iter().filter(|&&edge| way > edge).count();
        sprite.rect = Some(frame_rect(cell, head.0, HEAD));
    }
}
