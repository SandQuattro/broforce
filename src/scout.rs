//! `ScoutMook` and `ScoutAI`: he never shoots. When he sees a hero he runs to the
//! nearest door of the mooks or alarm switch, and his cries alert the others.

use bevy::prelude::*;

use crate::alarms::{AlarmTower, Alert};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::climbers::Dangling;
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, ThrownMook, feet_of, nearest, wall_ahead,
};
use crate::flame_worm::enemy_step;
use crate::hanging::Strung;
use crate::mook_doors::MookDoor;
use crate::parallax::{ParallaxCamera, TILE};
use crate::pathing::{Cell, Keys, Node, PathAgent, Place, SCOUT, Skills, cell_at, find_path};
use crate::player::walker::{Gait, Ground, JUMP_TIME, MAX_FALL};
use crate::player::{Player, PlayerFeedback, SPRITE_OFFSET_Y};
use crate::scenes::Acting;
use crate::terrain::TerrainGrid;
use crate::vehicles::is_near;
use crate::vfx::next_unit;
use crate::villagers::{ACTIVE_MARGIN, Z_BUBBLE};

/// `speed` and `ScoutMook.runSpeed`, which he keeps after the first alert.
const SPEED: f32 = 80.0;
const RUN_SPEED: f32 = 100.0;
const JUMP: f32 = 160.0;
/// `sightDelay`.
const REACTION: f32 = 0.2;
/// `ScoutAI.GetInput`: how far his cry is heard.
const CRY_REACH: Vec2 = Vec2::new(64.0, 40.0);
/// `ScoutMook.FireWeapon`: he waves his arms.
const WAVE_TIME: f32 = 0.4;
/// How far he runs when there is nothing to raise the alarm with, in cells.
const FLIGHT: i32 = 32;
const DOOR_REACH: f32 = 32.0;
/// `Map.GetNearbyMookSwitch`.
const SWITCH_REACH: Vec2 = Vec2::new(16.0, 24.0);
/// The steps to and fro at the end of his way.
const PACES: u8 = 12;
/// `TestVanDammeAnim.halfWidth`.
const HALF_WIDTH: f32 = 6.0;
/// `repathCount`.
const MAX_SEARCHES: u8 = 5;

/// An enemy who moves by keys as a bro does.
#[derive(Component)]
pub struct Led {
    walker: Player,
    pub gait: Gait,
    /// None: he moves as the other enemies do.
    pub keys: Option<Keys>,
    /// `waveTime`: he runs with his arms in the air.
    pub waves: bool,
    /// `IsAlerted`: a climbing alien runs in other frames.
    pub hurries: bool,
    /// `fire` of an alien: it hurts, or takes hold of, whom it touches.
    pub bites: bool,
    /// How fast it has just fallen to the ground.
    pub landed_with: Option<f32>,
}

impl Led {
    pub fn new(feet: Vec2, speed: f32, jump: f32) -> Self {
        Self {
            walker: Player::standing(feet),
            gait: Gait {
                speed,
                jump,
                jump_time: JUMP_TIME,
                max_fall: MAX_FALL,
                climbs_walls: false,
            },
            keys: None,
            waves: false,
            hurries: false,
            bites: false,
            landed_with: None,
        }
    }

    /// Where his feet are after `dt`, and how fast he fell to the ground.
    pub fn walk(
        &mut self,
        grid: &TerrainGrid,
        mook: &mut Mook,
        feet: Vec2,
        keys: &Keys,
        dt: f32,
    ) -> (Vec2, Option<f32>) {
        let walker = &mut self.walker;
        (walker.vel, walker.grounded) = (mook.vel, mook.grounded);
        walker.facing = mook.facing;
        let ground = Ground {
            grid,
            platforms: &[],
        };
        let next = walker.walk(ground, feet, keys, &self.gait, dt);
        let has_landed = walker.grounded && !mook.grounded;
        let landed_with = has_landed.then_some(-mook.vel.y);
        (mook.vel, mook.grounded) = (walker.vel, walker.grounded);
        mook.facing = walker.facing;
        (next, landed_with)
    }

    pub fn let_go(&mut self) {
        self.walker.on_ladder = false;
    }

    pub fn climbs(&self) -> bool {
        self.walker.on_ladder
    }

    /// Column and row on his sheet while he climbs.
    pub fn climbing_cell(&self, feet: Vec2) -> (usize, usize) {
        self.walker.body_cell(feet)
    }

    fn place(&self, mook: &Mook, feet: Vec2) -> Place {
        Place {
            feet,
            grounded: mook.grounded,
            airborne: !mook.grounded && !self.climbs(),
            on_wall: false,
            on_roof: false,
        }
    }
}

/// `EnemyActionType.FollowPath`.
#[derive(Component)]
pub struct Errand {
    agent: PathAgent,
    goal: Cell,
    skills: Skills,
    searches: u8,
    held_jump: bool,
}

impl Errand {
    pub fn to(goal: Cell, skills: Skills) -> Self {
        Self {
            agent: PathAgent::new(skills),
            goal,
            skills,
            searches: 0,
            held_jump: false,
        }
    }

    /// To the end of `way`.
    pub fn along(way: &[Node], skills: Skills) -> Option<Self> {
        let mut errand = Self::to(way.last()?.cell, skills);
        errand.agent.follow(Some(way.to_vec()));
        Some(errand)
    }

    /// The middle of the cell where it ends.
    pub fn end(&self) -> Vec2 {
        Vec2::new(self.goal.0 as f32, self.goal.1 as f32) * TILE
    }

    /// None: he is there or gives up.
    pub fn keys(&mut self, grid: &TerrainGrid, place: &Place, dt: f32) -> Option<Keys> {
        if place.cell_on(grid) == self.goal || self.searches > MAX_SEARCHES {
            return None;
        }
        if !self.agent.has_way() {
            self.searches += 1;
            let way = find_path(grid, place.cell_on(grid), self.goal, self.skills);
            self.agent.follow(way);
        }
        let mut keys = self.agent.steer(grid, place, dt);
        keys.leaps = keys.jump && !self.held_jump;
        self.held_jump = keys.jump;
        Some(keys)
    }
}

#[derive(Component)]
pub struct Scout {
    deed: Deed,
    /// What has just alerted him.
    news: Option<News>,
    /// `startPoint`: where he has seen the hero.
    hero_at: Cell,
    knows_hero: bool,
    /// `mookInterestPoint`.
    post: Option<Entity>,
    /// `runDirection`: he runs away without a post only once.
    has_fled: bool,
    /// `alertDelay`: the time to his next cry.
    cries_in: f32,
    waves: f32,
    flag: Entity,
    rng: u32,
}

/// `PolymorphicAI.FullyAlert`: where the alarm comes from, and the hero.
struct News {
    from: Vec2,
    hero: Option<Vec2>,
}

/// `ScoutAI.FullyAlert` puts these into his queue.
enum Deed {
    Calm,
    /// For some time. Then he runs to a cell.
    Greets(f32, Cell),
    Runs(Errand),
    /// `UseSpecial2`.
    Raises(Cell),
    Paces(Pacing),
}

/// `EnemyActionType.Move` to the left and to the right of a cell.
struct Pacing {
    around: Cell,
    steps: u8,
    /// `timeStuckAgainstWall` and `timeOnSameSpot`.
    stuck: f32,
    still: f32,
    last: Cell,
}

impl Pacing {
    fn around(cell: Cell) -> Self {
        Self {
            around: cell,
            steps: 0,
            stuck: 0.0,
            still: 0.0,
            last: cell,
        }
    }

    /// None: he has done all his steps.
    fn keys(&mut self, grid: &TerrainGrid, place: &Place, facing: f32, dt: f32) -> Option<Keys> {
        let gap = |steps: u8| {
            let side = if steps.is_multiple_of(2) { -1 } else { 1 };
            (self.around.0 + side) as f32 * TILE - place.feet.x
        };
        let here = place.cell_on(grid);
        let is_there = gap(self.steps).abs() < HALF_WIDTH && here.1 == self.around.1;
        let ahead = place.feet + Vec2::new(-3.0 * facing, 6.0);
        self.stuck = match wall_ahead(grid, ahead, facing, HALF_WIDTH + 5.0) {
            Some(_) => self.stuck + dt,
            None => self.stuck,
        };
        self.still = if here == self.last {
            self.still + dt
        } else {
            0.0
        };
        self.last = here;
        if is_there || self.stuck > 0.3 || self.still > 2.0 {
            self.steps += 1;
            (self.stuck, self.still) = (0.0, 0.0);
        }
        if self.steps == PACES {
            return None;
        }
        let mut keys = Keys::default();
        let gap = gap(self.steps);
        if place.grounded && gap.abs() > 1.0 {
            keys.turn(gap);
        }
        Some(keys)
    }
}

impl Scout {
    fn new(flag: Entity, seed: u32) -> Self {
        Self {
            deed: Deed::Calm,
            news: None,
            hero_at: (0, 0),
            knows_hero: false,
            post: None,
            has_fled: false,
            cries_in: 0.0,
            waves: 0.0,
            flag,
            rng: seed,
        }
    }

    pub fn is_calm(&self) -> bool {
        matches!(self.deed, Deed::Calm)
    }

    /// `FullyAlert`.
    pub fn alert(&mut self, from: Vec2, hero: Option<Vec2>) {
        if self.is_calm() {
            self.news = Some(News { from, hero });
        }
    }

    /// `ForgetPlayer`.
    pub fn forget(&mut self) {
        self.deed = Deed::Calm;
        (self.news, self.post, self.has_fled) = (None, None, false);
    }

    fn calm_down(&mut self) {
        (self.deed, self.news) = (Deed::Calm, None);
    }

    /// Where he runs when he hears `news`.
    fn goal(
        &mut self,
        grid: &TerrainGrid,
        posts: &[(Entity, Cell)],
        here: Cell,
        away: f32,
    ) -> Cell {
        let far = |cell: Cell| cell.0.abs_diff(here.0) + cell.1.abs_diff(here.1);
        let known = posts.iter().find(|(post, _)| Some(*post) == self.post);
        let post = known.or_else(|| posts.iter().min_by_key(|(_, cell)| far(*cell)));
        self.post = post.map(|&(post, _)| post);
        if let Some(&(_, cell)) = post {
            return cell;
        }
        if std::mem::replace(&mut self.has_fled, true) {
            return here;
        }
        let col = if away < 0.0 {
            (here.0 - FLIGHT).max(1).min(here.0)
        } else {
            (here.0 + FLIGHT).min(grid.width as i32).max(here.0)
        };
        (col, here.1)
    }
}

/// `ramboBubble`, a `ReactionBubble` with the flag of the bros.
#[derive(Component)]
pub struct Flag {
    clock: f32,
    life: f32,
}

impl Flag {
    /// Its bottom over his feet.
    const AT: Vec2 = Vec2::new(1.0, 20.0);
    const SIZE: f32 = 32.0;
    /// `tweenTime`.
    const TWEEN: f32 = 0.18;

    /// Its shift and its alpha.
    fn look(&self) -> Option<(f32, f32)> {
        let left = self.life - self.clock;
        let m = (self.clock.min(left) / Self::TWEEN).min(1.0);
        let shift = if self.clock < Self::TWEEN { -5.0 } else { 5.0 };
        (left > 0.0).then_some((shift * (1.0 - m), m + (1.0 - m) * m))
    }
}

/// What makes an enemy a scout.
pub fn enlist(commands: &mut Commands, sprites: &DoodadSprites, mook: Entity, at: Vec3) {
    let middle = Flag::AT + Vec2::new(0.0, Flag::SIZE * 0.5 - SPRITE_OFFSET_Y);
    let sprite = Sprite {
        image: sprites.rambro_face.clone(),
        custom_size: Some(Vec2::splat(Flag::SIZE)),
        ..default()
    };
    let flag = Flag {
        clock: 0.0,
        life: 0.0,
    };
    let place = Transform::from_translation(middle.extend(Z_BUBBLE - at.z));
    let flag = commands
        .spawn((flag, sprite, place, Visibility::Hidden))
        .id();
    let feet = at.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
    let seed = (at.x * 7.0 + at.y).to_bits();
    commands
        .entity(mook)
        .insert((Scout::new(flag, seed), Led::new(feet, SPEED, JUMP)))
        .add_child(flag);
}

/// Something else has a hold on him, or he does not listen.
pub fn is_distracted(ex: &MookExtra) -> bool {
    ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0 || ex.attracted || ex.lure.is_some()
}

/// `DisableWhenOffCamera`.
pub(crate) fn is_asleep(view: Option<&Transform>, mook: &Mook, feet: Vec2) -> bool {
    mook.grounded && view.is_some_and(|view| !is_near(view, feet, ACTIVE_MARGIN))
}

/// `ScoutAI` and `ScoutMook.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_scouts(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    mut alerts: Option<ResMut<Messages<Alert>>>,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut doors: Query<(Entity, &mut MookDoor)>,
    mut towers: Query<(Entity, &mut AlarmTower)>,
    mut scouts: Query<
        (
            &mut Scout,
            &mut Led,
            &Mook,
            &mut MookExtra,
            &Transform,
            &mut Sprite,
        ),
        (
            Without<ThrownMook>,
            Without<Strung>,
            Without<Dangling>,
            Without<Acting>,
        ),
    >,
    mut flags: Query<
        (&mut Flag, &mut Transform, &mut Sprite, &mut Visibility),
        (Without<Mook>, Without<Player>, Without<ParallaxCamera>),
    >,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let doors_at = doors.iter().map(|(entity, door)| (entity, door.cell()));
    let unused = towers.iter().filter(|(_, tower)| !tower.is_used());
    let posts: Vec<(Entity, Cell)> = doors_at
        .chain(unused.map(|(entity, tower)| (entity, tower.cell())))
        .collect();
    for (mut scout, mut led, mook, mut ex, tf, mut sprite) in &mut scouts {
        let scout = &mut *scout;
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if !mook.alive || is_asleep(cameras.single().ok(), mook, feet) {
            continue;
        }
        if let Ok((mut flag, mut tf, mut sprite, mut visibility)) = flags.get_mut(scout.flag) {
            flag.clock += dt;
            let look = flag.look();
            if let Some((shift, alpha)) = look {
                let middle = Flag::AT.y + Flag::SIZE * 0.5 - SPRITE_OFFSET_Y;
                tf.translation.y = middle + shift;
                sprite.color.set_alpha(alpha);
            }
            visibility.set_if_neq(match look {
                Some(_) => Visibility::Inherited,
                None => Visibility::Hidden,
            });
        }
        scout.waves -= dt;
        led.waves = scout.waves > 0.0;
        led.keys = None;
        if mook.stun > 0.0 {
            continue;
        }
        let here = cell_at(feet);
        if is_distracted(&ex) {
            scout.calm_down();
        } else if let Some(news) = scout.news.take() {
            scout.hero_at = news.hero.map_or(here, cell_at);
            scout.knows_hero = news.hero.is_some();
            let goal = scout.goal(&grid, &posts, here, feet.x - news.from.x);
            scout.deed = Deed::Greets(REACTION, goal);
            led.gait.speed = RUN_SPEED;
            emit_sfx(&mut fb.sfx, ex.kind.voice(Sfx::MookAlert));
        }
        let place = led.place(mook, feet);
        let mut keys = Some(Keys::default());
        let next = match &mut scout.deed {
            Deed::Calm => {
                keys = None;
                None
            }
            Deed::Greets(left, goal) => {
                *left -= dt;
                (*left <= 0.0).then(|| Deed::Runs(Errand::to(*goal, SCOUT)))
            }
            Deed::Runs(errand) => {
                keys = errand.keys(&grid, &place, dt);
                keys.is_none().then_some(Deed::Raises(errand.goal))
            }
            Deed::Raises(cell) => {
                let door = scout.post.and_then(|post| doors.get_mut(post).ok());
                if let Some((_, mut door)) = door
                    && door.at().distance(feet) < DOOR_REACH
                {
                    door.alarm(&grid, scout.hero_at);
                }
                Some(Deed::Paces(Pacing::around(*cell)))
            }
            Deed::Paces(pacing) => {
                keys = pacing.keys(&grid, &place, mook.facing, dt);
                keys.is_none().then_some(Deed::Calm)
            }
        };
        led.keys = keys;
        if let Some(next) = next {
            scout.deed = next;
        }
        if !scout.is_calm() {
            scout.cries_in -= dt;
            if scout.cries_in < 0.0 {
                scout.cries_in = 0.7 + 0.8 * next_unit(&mut scout.rng);
                scout.waves = WAVE_TIME;
                emit_sfx(&mut fb.sfx, Sfx::ScoutCry);
                if let Ok((mut flag, ..)) = flags.get_mut(scout.flag) {
                    *flag = Flag {
                        clock: 0.0,
                        life: scout.cries_in * 0.5,
                    };
                }
                if let (Deed::Runs(_), Some(alerts)) = (&scout.deed, alerts.as_deref_mut()) {
                    alerts.write(Alert {
                        at: feet,
                        reach: CRY_REACH,
                        hero: nearest(hero.all_feet(), feet).filter(|_| scout.knows_hero),
                    });
                }
            }
            // `ScoutMook.AnimateRunning`.
            if mook.grounded && mook.vel.x.abs() > 5.0 {
                let near = towers.iter_mut().map(|(_, tower)| tower).find(|tower| {
                    let away = (tower.switch_at() - feet).abs();
                    !tower.is_used() && away.cmplt(SWITCH_REACH).all()
                });
                if let Some(mut tower) = near {
                    tower.press(false, &mut fb);
                }
            }
        }
        ex.disarmed = !scout.is_calm();
        let sheet = sprites.body(Victim::of(Some(&ex)));
        if ex.acid.is_none() && sprite.image != *sheet {
            sprite.image = sheet.clone();
        }
    }
}

/// The mooks of an alarmed door on their way to the hero.
#[allow(clippy::type_complexity)]
pub fn run_errands(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    fb: PlayerFeedback,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut mooks: Query<(Entity, &mut Errand, &mut Led, &Mook, &MookExtra, &Transform)>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut errand, mut led, mook, ex, tf) in &mut mooks {
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        led.keys = None;
        if mook.stun > 0.0 || is_asleep(cameras.single().ok(), mook, feet) {
            continue;
        }
        let has_other_plans = ex.suicide_armed || ex.mind.is_busy();
        let place = led.place(mook, feet);
        led.keys = errand
            .keys(&grid, &place, dt)
            .filter(|_| !has_other_plans && !is_distracted(ex));
        if led.keys.is_none() {
            commands.entity(entity).remove::<(Errand, Led)>();
        }
    }
}
