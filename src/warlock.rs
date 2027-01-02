//! The warlock of Hell (`Warlock`, `MookWarlockAI`): his spell finds the hero
//! and opens a portal that throws an undead bomber at him.

use std::collections::VecDeque;

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, EnemyClock, HeroPlace, MOOK_HALF, Mook, MookExtra, MookKind, ThrownMook,
    Z_ENEMY, feet_of, frame_rect, nearest, spawn_mook_entity,
};
use crate::hanging::{Strung, cell_of, chance, is_frozen};
use crate::parallax::TILE;
use crate::player::{Player, SPRITE_OFFSET_Y, raycast_solid_terrain};
use crate::scenes::Acting;
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};

/// `sightRangeX` and `sightRangeY`.
const SIGHT: f32 = 300.0;
const SIGHT_DELAY: f32 = 0.33;
/// `EnemyActionType.Fire` and the wait after it.
const CAST_PAUSE: f32 = 2.1;
const PORTAL_PAUSE: f32 = 1.0;
const GESTURE_FRAMES: usize = 16;
const GESTURE_FRAME_TIME: f32 = 0.06;
const GESTURE_ROW: usize = 11;
/// `startSummonFrames == 3`.
const SPELL_FRAME: usize = 13;

const SPELL_SPEED: f32 = 760.0;
/// Half of `projectileSize`.
const SPELL_REACH: f32 = 2.0;
const SPELL_FRAME_TIME: f32 = 1.0 / 60.0;
const OPENING_FRAMES: usize = 8;
const NEAR: f32 = 70.0;
const IN_SIGHT: f32 = 160.0;
const MAGIC_TIME: f32 = 0.034;
/// The longest search for a way, in cells.
const SEARCH: usize = 4096;

const PORTAL_FRAME_TIME: f32 = 0.034;
const PORTAL_LOOP_TIME: f32 = 0.03;
const PORTAL_LAST_FRAME: usize = 14;
/// `Unit.PlayingSummoningAnimationIntro`.
const LIFT_INTRO: f32 = 0.3;
const LAUNCH_DELAY: f32 = 1.0;
const RISE_SPEED: f32 = 56.0;
const LIFT_ROW: usize = 10;
const THROW_SPEED: f32 = 300.0;
const THROW_LIFT: f32 = 50.0;

/// He has felt the hero.
#[derive(Component)]
pub struct Casting {
    wait: f32,
    /// Time since the start of the gesture (`startSummonFrames`).
    gesture: Option<f32>,
}

/// `WarlockPortalProjectileGuided`.
#[derive(Component)]
pub struct Spell {
    owner: Entity,
    vel: Vec2,
    age: f32,
    magic: f32,
    /// `targetPoint`, once it could see the hero.
    goal: Option<Vec2>,
    got_near: bool,
    /// Time since it touched the ground (`transforming`).
    opening: Option<f32>,
}

/// `WarlockPortal`.
#[derive(Component)]
pub struct Portal {
    owner: Option<Entity>,
    owner_hp: Option<i32>,
    kind: MookKind,
    delay: f32,
    frame: usize,
    time: f32,
    /// The end of `growing`.
    open: bool,
    unit: Option<Entity>,
    /// Time since the unit came out.
    lift: f32,
    /// `DropUnit`.
    dropped: bool,
}

/// The unit in the power of a portal.
#[derive(Component)]
pub struct Lifted;

fn is_upset(mook: &Mook, ex: &MookExtra) -> bool {
    mook.stun > 0.0 || ex.panic > 0.0 || ex.burning > 0.0 || ex.dance > 0.0
}

/// `MookWarlockAI` and `Warlock.RunFiring`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn cast_spells(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    hero: HeroPlace,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut warlocks: Query<
        (
            Entity,
            Option<&mut Casting>,
            &mut Mook,
            &mut MookExtra,
            &Transform,
            &mut Sprite,
        ),
        (Without<ThrownMook>, Without<Strung>, Without<Acting>),
    >,
    spells: Query<&Spell>,
    portals: Query<&Portal>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, casting, mut mook, mut ex, tf, mut sprite) in &mut warlocks {
        if ex.kind != MookKind::Warlock || !mook.alive {
            continue;
        }
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let prey = nearest(hero.all_feet(), feet);
        let prey = prey.filter(|_| mook.grounded && !is_upset(&mook, &ex));
        let Some(mut casting) = casting else {
            if prey.is_some_and(|prey| (prey - feet).abs().max_element() < SIGHT) {
                emit_sfx(&mut sfx, Sfx::WarlockAlert);
                let pos = feet + Vec2::new(0.0, 28.0);
                emit_vfx(&mut vfx, VfxEvent::AlertBubble { pos });
                commands.entity(entity).insert(Casting {
                    wait: SIGHT_DELAY,
                    gesture: None,
                });
            }
            continue;
        };
        let Some(prey) = prey else {
            commands.entity(entity).remove::<Casting>();
            ex.lure = None;
            continue;
        };
        // He stands still.
        ex.lure = Some(feet);
        let has_portal = portals
            .iter()
            .any(|p| p.owner == Some(entity) && !p.dropped);
        let is_busy = has_portal || spells.iter().any(|spell| spell.owner == entity);
        casting.wait -= dt;
        if casting.wait <= 0.0 && has_portal {
            casting.wait += PORTAL_PAUSE;
        } else if casting.wait <= 0.0 {
            casting.wait += CAST_PAUSE;
            mook.facing = if prey.x < feet.x { -1.0 } else { 1.0 };
            if !is_busy {
                casting.gesture = Some(0.0);
                emit_sfx(&mut sfx, Sfx::UndeadWake);
            }
        }
        let frame = |time: f32| (time / GESTURE_FRAME_TIME) as usize + 1;
        let Some(gesture) = &mut casting.gesture else {
            continue;
        };
        let was = frame(*gesture);
        *gesture += dt;
        let is = frame(*gesture);
        if is > GESTURE_FRAMES {
            casting.gesture = None;
            continue;
        }
        sprite.rect = Some(frame_rect(is, GESTURE_ROW, 32.0));
        sprite.flip_x = mook.facing < 0.0;
        if was < SPELL_FRAME && is >= SPELL_FRAME && !is_busy {
            emit_sfx(&mut sfx, Sfx::WarlockSpell);
            let image = sprites.as_ref().map(|s| s.warlock_spell.clone());
            commands.spawn((
                Spell {
                    owner: entity,
                    vel: Vec2::new(60.0 * mook.facing, 10.0),
                    age: 0.0,
                    magic: 0.0,
                    goal: None,
                    got_near: false,
                    opening: None,
                },
                Sprite {
                    image: image.unwrap_or_default(),
                    rect: Some(frame_rect(0, 0, 32.0)),
                    ..default()
                },
                Transform::from_xyz(feet.x, feet.y + 8.0, Z_ENEMY + 4.0),
            ));
        }
    }
}

/// `PathAgent.GetPath` of a flying agent: the first cell on the shortest way.
fn way_to(grid: &TerrainGrid, from: IVec2, to: IVec2) -> Option<IVec2> {
    let size = IVec2::new(grid.width as i32, grid.height as i32);
    let is_free = |cell: IVec2| {
        cell.cmpge(IVec2::ZERO).all() && cell.cmplt(size).all() && !grid.is_solid(cell.x, cell.y)
    };
    let mut seen = vec![false; grid.width * grid.height];
    let mut front = VecDeque::from([to]);
    for _ in 0..SEARCH {
        let cell = front.pop_front()?;
        for step in [IVec2::Y, IVec2::NEG_Y, IVec2::X, IVec2::NEG_X] {
            let next = cell + step;
            if next == from {
                return Some(cell);
            }
            let index = (next.y * size.x + next.x) as usize;
            if is_free(next) && !std::mem::replace(&mut seen[index], true) {
                front.push_back(next);
            }
        }
    }
    None
}

impl Spell {
    /// `CanSeeTarget`.
    fn sees(&self, grid: &TerrainGrid, pos: Vec2, hero: Vec2) -> bool {
        let far = hero.distance(pos);
        let way = hero + Vec2::new(0.0, 6.0) - pos;
        far < NEAR
            || far < IN_SIGHT && raycast_solid_terrain(grid, pos, way, way.length() - 6.0).is_none()
    }

    /// The part of `RunProjectile` that changes the speed.
    fn steer(&mut self, grid: &TerrainGrid, pos: Vec2, hero: Option<Vec2>, dt: f32) {
        self.vel *= 1.0 - dt * 2.0;
        if let Some(hero) = hero
            && (self.goal.is_some() || self.sees(grid, pos, hero))
        {
            self.goal = Some(hero + Vec2::new(0.0, 12.0));
        }
        if let Some(goal) = self.goal {
            let mut way = goal - pos;
            self.got_near |= way.length() <= NEAR;
            if self.got_near {
                way = Vec2::new(-self.vel.x, -SPELL_SPEED);
            } else {
                let wobble = Vec2::new((self.age * 8.0).sin(), (self.age * 10.3).sin());
                way = way.normalize_or_zero() + wobble * 0.25;
            }
            self.vel += way.normalize_or_zero() * SPELL_SPEED * dt;
            return;
        }
        let Some(hero) = hero else {
            return;
        };
        let mut to = IVec2::new(cell_of(hero.x), cell_of(hero.y));
        for _ in 0..3 {
            if grid.is_solid(to.x, to.y + 1) {
                break;
            }
            to.y += 1;
        }
        let from = IVec2::new(cell_of(pos.x), cell_of(pos.y));
        let Some(next) = way_to(grid, from, to) else {
            return;
        };
        self.vel *= 1.0 - dt;
        let way = next.as_vec2() * TILE - pos;
        let push = Vec2::select(way.abs().cmpgt(Vec2::splat(3.0)), way.signum(), Vec2::ZERO);
        let turns = (self.vel * push).cmplt(Vec2::ZERO);
        let force = Vec2::select(turns, Vec2::splat(2.0), Vec2::ONE);
        self.vel += push * force * SPELL_SPEED * dt;
    }

    /// `HitWalls` and `Bounce`. Whether it has hit the ground after it saw the
    /// hero.
    fn bounce(&mut self, grid: &TerrainGrid, pos: Vec2, dt: f32) -> bool {
        let ahead = pos + self.vel * dt + self.vel.normalize_or_zero() * SPELL_REACH;
        let back = if self.goal.is_some() { -1.0 } else { 0.0 };
        if grid.is_solid(cell_of(pos.x), cell_of(ahead.y)) {
            if self.goal.is_some() && self.vel.y < 0.0 {
                return true;
            }
            self.vel.y *= back;
        }
        if grid.is_solid(cell_of(ahead.x), cell_of(pos.y)) {
            self.vel.x *= back;
        }
        false
    }
}

/// `WarlockPortalProjectileGuided.RunProjectile`.
#[allow(clippy::too_many_arguments)]
pub fn fly_spells(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    hero: HeroPlace,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut spells: Query<(Entity, &mut Spell, &mut Transform, &mut Sprite), Without<Player>>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, mut spell, mut tf, mut sprite) in &mut spells {
        spell.age += dt;
        let mut pos = tf.translation.truncate();
        if let Some(opening) = &mut spell.opening {
            *opening += dt;
            let frame = (*opening / SPELL_FRAME_TIME) as usize;
            sprite.rect = Some(frame_rect(frame, 1, 32.0));
            if frame >= OPENING_FRAMES {
                commands.entity(entity).try_despawn();
                emit_sfx(&mut sfx, Sfx::PortalOpen);
                open_portal(&mut commands, sprites.as_deref(), pos, Some(spell.owner));
            }
            continue;
        }
        spell.magic -= dt;
        if spell.magic < 0.0 {
            spell.magic += MAGIC_TIME;
            let vary = |seed: f32| chance(spell.age + seed);
            let offset = Vec2::new(vary(0.1), vary(0.2)) * 4.0 - 2.0;
            let share = Vec2::new(vary(0.3), vary(0.4)) * 1.6 - 0.1;
            let (pos, vel) = (pos + offset, spell.vel * 0.2 * share);
            emit_vfx(&mut vfx, VfxEvent::Magic { pos, vel });
        }
        if spell.bounce(&grid, pos, dt) {
            pos = Vec2::new(cell_of(pos.x) as f32, cell_of(pos.y) as f32) * TILE;
            spell.opening = Some(0.0);
        } else {
            pos += spell.vel * dt;
            spell.steer(&grid, pos, nearest(hero.all_feet(), pos), dt);
            if pos.y < 0.0 {
                commands.entity(entity).try_despawn();
            }
        }
        tf.translation = pos.extend(tf.translation.z);
        let frame = (spell.age / SPELL_FRAME_TIME) as usize % 4;
        sprite.rect = Some(frame_rect(frame, 0, 32.0));
    }
}

/// `ProjectileController.SummonPortalNetworked`. Without an owner nothing closes it
/// early.
pub fn open_portal(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    pos: Vec2,
    owner: Option<Entity>,
) {
    open_portal_with(commands, sprites, pos, owner, MookKind::UndeadBomber, 0.0);
}

/// `MookHellBoomer.StartSummoningAnimation`: 26 frames (`47 - 26 ..= 47`) on row 0 at `0.0334 s`.
const BOOMER_SUMMON_FRAMES: usize = 26;
const BOOMER_SUMMON_FRAME_TIME: f32 = 0.0334;
const BOOMER_SUMMON_START_COL: usize = 47 - BOOMER_SUMMON_FRAMES;

/// `WarlockPortalController.Summon*Portal`: spawns a portal of `kind` after `delay` s.
pub fn open_portal_with(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    pos: Vec2,
    owner: Option<Entity>,
    kind: MookKind,
    delay: f32,
) {
    let custom_size = kind.is_boomer().then_some(Vec2::splat(48.0));
    commands.spawn((
        Portal {
            owner,
            owner_hp: None,
            kind,
            delay,
            frame: 0,
            time: 0.0,
            open: false,
            unit: None,
            lift: 0.0,
            dropped: false,
        },
        Sprite {
            image: sprites
                .map(|s| s.warlock_portal.clone())
                .unwrap_or_default(),
            rect: Some(frame_rect(0, 0, 32.0)),
            custom_size,
            ..default()
        },
        if delay > 0.0 {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
        bevy::sprite::Anchor(Vec2::new(0.0, -7.0 / 32.0)),
        Transform::from_translation(pos.extend(Z_ENEMY - 0.6)),
    ));
}

/// `WarlockPortalController.SpawnPortals`: scans `[col-max..=col+max, row-max..=row+max]`
/// for solid floors at horizontal distance `>= min_range` with 3 empty cells above and
/// clear line of sight from `(col, row)`, then opens staggered `WarlockPortal`s spaced
/// `delay` s apart.
#[allow(clippy::too_many_arguments)]
pub fn spawn_portals(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    grid: &TerrainGrid,
    col: i32,
    row: i32,
    trooper_count: u32,
    suicide_count: u32,
    boomer: bool,
    max_range: i32,
    min_range: i32,
    delay: f32,
    rng: &mut u32,
) -> usize {
    let mut spots: Vec<Vec2> = Vec::new();
    let origin = Vec2::new(col as f32 * TILE, row as f32 * TILE + 4.0);
    for i in (col - max_range)..=(col + max_range) {
        if (col - i).abs() < min_range || i < 0 || i >= grid.width as i32 {
            continue;
        }
        for j in (row - max_range)..=(row + max_range) {
            if j < 0 || j >= grid.height as i32 || !grid.is_solid(i, j) {
                continue;
            }
            if (j + 1..j + 4).any(|k| grid.is_solid(i, k)) {
                continue;
            }
            let head = Vec2::new(i as f32 * TILE, (j + 4) as f32 * TILE);
            let way = origin - head;
            let dist = way.length();
            if dist <= 1.0 || raycast_solid_terrain(grid, head, way, dist).is_none() {
                spots.push(Vec2::new(i as f32 * TILE, (j + 1) as f32 * TILE));
            }
        }
    }
    let mut spawned = 0usize;
    let mut next_delay = 0.0f32;
    for (kind, count) in [
        (MookKind::Undead, trooper_count),
        (MookKind::UndeadBomber, suicide_count),
        (MookKind::HellBoomer, u32::from(boomer)),
    ] {
        for _ in 0..count {
            if spots.is_empty() {
                break;
            }
            let pick = (crate::vfx::next_unit(rng) * spots.len() as f32) as usize % spots.len();
            let pos = spots.swap_remove(pick);
            open_portal_with(commands, sprites, pos, None, kind, next_delay);
            next_delay += delay;
            spawned += 1;
        }
    }
    spawned
}

/// `WarlockPortal.Update` and the summoning frames of `MookSuicideUndead`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_portals(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    hero: HeroPlace,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut portals: Query<
        (
            Entity,
            &mut Portal,
            &Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        Without<Mook>,
    >,
    owners: Query<&MookExtra, Without<Lifted>>,
    mut units: Query<
        (&mut Mook, &mut MookExtra, &mut Transform, &mut Sprite),
        (With<Lifted>, Without<Player>),
    >,
) {
    let (Some(doodad_sprites), false) = (sprites, is_frozen(&clock)) else {
        return;
    };
    let dt = clock.step(&time);
    for (entity, mut portal, tf, mut sprite, mut vis) in &mut portals {
        if portal.delay > 0.0 {
            portal.delay -= dt;
            if portal.delay <= 0.0 {
                *vis = Visibility::Inherited;
                emit_sfx(&mut sfx, Sfx::PortalOpen);
            }
            continue;
        }
        let mouth = tf.translation.truncate();
        // `Warlock.Damage`.
        let hp = portal.owner.and_then(|owner| owners.get(owner).ok());
        let hp = hp.map(|ex| ex.hp);
        let is_hurt = portal.owner.is_some()
            && hp.is_none_or(|hp| portal.owner_hp.is_some_and(|was| hp < was));
        portal.owner_hp = hp;
        if is_hurt && !portal.dropped {
            portal.dropped = true;
            if let Some(unit) = portal.unit {
                commands.entity(unit).try_remove::<Lifted>();
            }
        }

        if portal.open && portal.unit.is_none() && !portal.dropped {
            let kind = portal.kind;
            let unit = spawn_mook_entity(&mut commands, &doodad_sprites, mouth, kind, false, false);
            let intro_rect = if kind.is_boomer() {
                frame_rect(BOOMER_SUMMON_START_COL, 0, crate::boomer::CELL)
            } else {
                frame_rect(0, LIFT_ROW, 32.0)
            };
            commands
                .entity(unit)
                .insert(Lifted)
                .entry::<Sprite>()
                .and_modify(move |mut sprite| sprite.rect = Some(intro_rect));
            portal.unit = Some(unit);
        }
        let shrinks = portal.dropped || portal.lift > LIFT_INTRO;
        portal.time += dt;
        let looping = portal.open && !shrinks;
        let frame_time = if looping {
            PORTAL_LOOP_TIME
        } else {
            PORTAL_FRAME_TIME
        };
        if portal.time >= frame_time {
            portal.time -= frame_time;
            portal.frame += 1;
            if !portal.open {
                portal.open = portal.frame > 5;
                let (pos, vel) = (mouth, Vec2::ZERO);
                emit_vfx(&mut vfx, VfxEvent::Magic { pos, vel });
            }
            if looping && portal.frame > 9 {
                portal.frame = 2;
            }
            if portal.frame > PORTAL_LAST_FRAME {
                portal.frame = PORTAL_LAST_FRAME;
                if portal.dropped {
                    commands.entity(entity).try_despawn();
                }
            }
            sprite.rect = Some(frame_rect(portal.frame, 0, 32.0));
        }

        let Some(unit) = portal.unit.filter(|_| !portal.dropped) else {
            continue;
        };
        let Ok((mut mook, mut ex, mut tf, mut sprite)) = units.get_mut(unit) else {
            if portal.lift > 0.0 {
                commands.entity(entity).try_despawn();
            }
            continue;
        };
        portal.lift += dt;
        if ex.hp < portal.kind.health() || !mook.alive || is_upset(&mook, &ex) {
            commands.entity(unit).remove::<Lifted>();
            commands.entity(entity).try_despawn();
            continue;
        }
        // `MookHellBoomer.ChangeFrame` & `WarlockPortal.Update` (`unit.IsHeavy()` -> `DropUnit()`).
        if portal.kind.is_boomer() {
            let step = (portal.lift / BOOMER_SUMMON_FRAME_TIME) as usize;
            let col = (BOOMER_SUMMON_START_COL + step).min(47);
            sprite.rect = Some(frame_rect(col, 0, crate::boomer::CELL));
            if step >= BOOMER_SUMMON_FRAMES {
                portal.dropped = true;
                commands.entity(unit).remove::<Lifted>();
            }
            continue;
        }
        // `MookSuicideUndead.ChangeFrame`.
        let col = if portal.lift < 0.76 {
            ((portal.lift / 0.06) as usize).min(11)
        } else {
            12 + ((portal.lift - 0.76) / 0.1) as usize % 2
        };
        sprite.rect = Some(frame_rect(col, LIFT_ROW, 32.0));
        if portal.lift < LIFT_INTRO {
            continue;
        }
        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let step = Vec2::new(0.0, RISE_SPEED * dt);
        let (feet, ..) = move_and_collide(&grid, feet, MOOK_HALF, step);
        tf.translation.y = feet.y + SPRITE_OFFSET_Y;
        ex.fall_start_y = feet.y;
        mook.grounded = false;
        if portal.lift < LIFT_INTRO + LAUNCH_DELAY {
            continue;
        }
        // `LaunchUnit`.
        commands.entity(entity).try_despawn();
        let mut unit = commands.entity(unit);
        unit.remove::<Lifted>();
        let Some(hero) = nearest(hero.all_feet(), mouth) else {
            continue;
        };
        let way = (hero - mouth).normalize_or_zero();
        mook.vel = way * THROW_SPEED + Vec2::new(0.0, THROW_LIFT);
        unit.insert(ThrownMook::flying_forwards());
        emit_sfx(&mut sfx, Sfx::PortalThrow);
        emit_sfx(&mut sfx, Sfx::PortalClose);
    }
}
