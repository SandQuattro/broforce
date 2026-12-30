//! The doors that send mooks out (`MookDoor`, `MookDoorSliding`).

use bevy::prelude::*;

use crate::assets::decor_prefabs::{
    ALIEN_DOORS, AlienDoorDef, Bits, DecorDef, MOOK_DOORS, MookDoorDef,
};
use crate::audio::{Sfx, emit_sfx};
use crate::decor::{Cell, base, center, layer, picture};
use crate::doodads::{DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, spawn_mook_with_vel};
use crate::flame_worm::enemy_step;
use crate::level::{BiomeTheme, Doodad};
use crate::parallax::ParallaxCamera;
use crate::pathing::{Node, Skills, cell_at, find_path};
use crate::player::PlayerFeedback;
use crate::scout::{Errand, Led};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vehicles::drill_carrier::ground_below;
use crate::vehicles::is_near;
use crate::vfx::{Breakable, VfxEvent, emit_vfx, next_unit};

/// `spawningRate`.
const PAUSE: f32 = 1.0;
/// `maxMookCount` and `maxMooksOnCollapse`: so many of its mooks live at a time.
const GUARDS: usize = 3;
const FUGITIVES: usize = 8;
/// `chanceToSpawnSuicideMook`.
const BOMBERS: f32 = 0.33;
/// `alarmSpawnCount`.
const REINFORCEMENTS: u8 = 5;
/// `jumpForce` of the mooks who follow a way.
const JUMP: f32 = 200.0;
/// `Mook.RegisterOriginDoor`: how far beside the door a mook starts.
const BESIDE: f32 = 16.0;
/// `Mook.SetPosition` of one who leaves a door: between its front and its room.
const LEAVER_DEPTH: f32 = 14.0;
/// `maxDoorOffset`, `doorSpeed`, and `doorCloseDelay`.
const GAP: f32 = 18.0;
const LEAF_SPEED: f32 = 50.0;
const CLOSE_DELAY: f32 = 1.0;
/// How far the flames and the smoke of the blast are apart.
const TILE_SPREAD: f32 = 8.0;
const SPARK: Color = Color::srgb(1.0, 0.85, 0.35);

#[derive(Component)]
pub struct MookDoor {
    def: &'static MookDoorDef,
    /// The middle of its cell.
    at: Vec2,
    /// The block that it stands on.
    base: Option<Cell>,
    behind: Entity,
    leaf: Option<Leaf>,
    /// `spawningCounter`.
    clock: f32,
    state: State,
    /// `AlarmMooks`: so many come out at once, by this way.
    alarmed: u8,
    way: Vec<Node>,
}

struct Leaf {
    entity: Entity,
    /// How far it is open.
    gap: f32,
    closes_in: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Whole,
    /// `destroyedDelay`: the time until it blows up.
    Burning(f32),
    Ruined,
}

#[cfg(test)]
impl MookDoor {
    pub fn parts(&self) -> impl Iterator<Item = Entity> + use<> {
        let leaf = self.leaf.as_ref().map(|leaf| leaf.entity);
        [self.behind].into_iter().chain(leaf)
    }

    pub fn is_ruined(&self) -> bool {
        self.state == State::Ruined
    }
}

/// `Mook.originDoor`.
#[derive(Component)]
pub struct FromDoor(pub Entity);

/// `Mook.exitingDoor`: a mook on his way out. Nothing can hit him yet.
#[derive(Component)]
pub struct Leaver {
    door: Entity,
    kind: MookKind,
    feet: Vec2,
    exit_x: f32,
    clock: f32,
}

pub fn spawn_mook_door(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    theme: BiomeTheme,
    d: &Doodad,
) {
    let def = match theme {
        BiomeTheme::City | BiomeTheme::Forest => &MOOK_DOORS[1],
        _ => &MOOK_DOORS[0],
    };
    let at = center((d.x, d.y));
    let look = |part: &DecorDef| {
        let (rect, offset) = picture(&part.cell, false);
        let sprite = Sprite {
            image: sprites.decor(part.sheet),
            rect: Some(rect),
            ..default()
        };
        let place = (at + offset).extend(layer(part.depth));
        (sprite, Transform::from_translation(place))
    };
    let behind = commands.spawn(look(&def.behind)).id();
    let leaf = def.leaf.as_ref().map(|leaf| Leaf {
        entity: commands.spawn(look(leaf)).id(),
        gap: 0.0,
        closes_in: CLOSE_DELAY,
    });
    let door = MookDoor {
        def,
        at,
        base: base(grid, (d.x, d.y), 3),
        behind,
        leaf,
        clock: 0.0,
        state: State::Whole,
        alarmed: 0,
        way: vec![],
    };
    commands.spawn((door, look(&def.front)));
}

impl MookDoor {
    pub fn at(&self) -> Vec2 {
        self.at
    }

    pub fn cell(&self) -> Cell {
        cell_at(self.at)
    }

    /// `MookDoor.AlarmMooks`.
    pub fn alarm(&mut self, grid: &TerrainGrid, target: Cell) {
        if self.state == State::Whole {
            self.alarmed = REINFORCEMENTS;
            self.way = find_path(grid, self.cell(), target, Skills::MOOK).unwrap_or_default();
        }
    }

    fn next_kind(rng: &mut u32) -> MookKind {
        if next_unit(rng) <= BOMBERS {
            MookKind::Suicide
        } else {
            MookKind::Regular
        }
    }

    /// One of the reinforcements.
    fn send(
        &self,
        commands: &mut Commands,
        sprites: &DoodadSprites,
        grid: &TerrainGrid,
        rng: &mut u32,
    ) {
        let kind = Self::next_kind(rng);
        let skills = if kind.is_bomber() {
            Skills::BOMBER
        } else {
            Skills::MOOK
        };
        let ground = ground_below(grid, self.at, 32.0);
        let feet = Vec2::new(self.at.x, ground.unwrap_or(self.at.y));
        let mook = spawn_mook_with_vel(commands, sprites, feet, Vec2::ZERO, kind, false, false);
        if let Some(errand) = Errand::along(&self.way, skills) {
            let led = Led::new(feet, kind.run_speeds().0, JUMP);
            commands.entity(mook).insert((errand, led));
        }
    }

    /// `MookDoorSliding.Update`. True while the leaf is on its way open.
    fn slide(&mut self, is_wanted: bool, dt: f32) -> bool {
        let Some(leaf) = &mut self.leaf else {
            return false;
        };
        if is_wanted && leaf.gap < GAP {
            leaf.gap = (leaf.gap + LEAF_SPEED * dt).min(GAP);
            leaf.closes_in = CLOSE_DELAY;
            return true;
        }
        if !is_wanted {
            leaf.closes_in -= dt;
            if leaf.closes_in < 0.0 {
                leaf.gap = (leaf.gap - LEAF_SPEED * dt).max(0.0);
            }
        }
        false
    }

    /// `MookDoor.SpawnMook` and `MookDoor.ReleaseMook`.
    fn release(
        &self,
        commands: &mut Commands,
        sprites: &DoodadSprites,
        grid: &TerrainGrid,
        door: Entity,
        rng: &mut u32,
    ) {
        let kind = Self::next_kind(rng);
        let on_ground = |x: f32| {
            let from = Vec2::new(x, self.at.y);
            let ground = ground_below(grid, from, 32.0);
            Vec2::new(x, ground.unwrap_or(self.at.y))
        };
        // The leaf slides to the left, and the mooks come from there.
        let side = if self.leaf.is_some() || next_unit(rng) > 0.5 {
            1.0
        } else {
            -1.0
        };
        if self.state != State::Whole {
            let vel = Vec2::new(side, 0.0);
            let feet = on_ground(self.at.x);
            let mook = spawn_mook_with_vel(commands, sprites, feet, vel, kind, false, false);
            let ignite = move |mut ex: Mut<MookExtra>| {
                ex.start_on_fire();
                ex.panic_dir = side;
            };
            commands
                .entity(mook)
                .insert(FromDoor(door))
                .entry::<MookExtra>()
                .and_modify(ignite);
            return;
        }
        let leaver = Leaver {
            door,
            kind,
            feet: on_ground(self.at.x - side * BESIDE),
            exit_x: self.at.x,
            clock: 0.0,
        };
        let (size, height) = (Vec2::splat(32.0), kind.frame_dims().2);
        let place = (leaver.feet + Vec2::Y * height).extend(layer(LEAVER_DEPTH));
        let body = Sprite {
            image: sprites.body(kind).clone(),
            rect: Some(leaver.cell()),
            flip_x: side < 0.0,
            ..default()
        };
        let mut body = commands.spawn((leaver, body, Transform::from_translation(place)));
        if kind.has_gun_sprite() {
            let upright = Vec2::new(0.0, 64.0);
            let gun = Sprite {
                image: sprites.mook_gun.clone(),
                rect: Some(Rect::from_corners(upright, upright + size)),
                flip_x: side < 0.0,
                ..default()
            };
            body.with_child((gun, Transform::from_xyz(0.0, 0.0, 0.002)));
        }
    }

    /// `MookDoor.DestroyDoor`.
    fn blow_up(&self, fb: &mut PlayerFeedback, rng: &mut u32) {
        emit_sfx(&mut fb.sfx, Sfx::MookDoorBlast);
        let blast = VfxEvent::Explosion {
            pos: self.at,
            radius: 36.0,
        };
        emit_vfx(&mut fb.vfx, blast);
        for _ in 0..6 {
            let away = Vec2::new(next_unit(rng) - 0.5, next_unit(rng) - 0.5);
            let pos = self.at + away * TILE_SPREAD;
            emit_vfx(&mut fb.vfx, VfxEvent::RocketSmoke { pos });
            emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos });
        }
        let sparks = VfxEvent::Dots {
            color: SPARK,
            pos: self.at,
            spread: Vec2::splat(3.0),
            force: 200.0,
            vel: Vec2::new(0.0, 250.0),
            count: 40,
        };
        emit_vfx(&mut fb.vfx, sparks);
    }
}

/// `MookDoor.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn send_mooks_out(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    mut fb: PlayerFeedback,
    mut rng: Local<u32>,
    mut doors: Query<(Entity, &mut MookDoor)>,
    mooks: Query<(&FromDoor, &Mook)>,
    leavers: Query<&Leaver>,
    mut looks: Query<(&mut Sprite, &mut Transform), Without<ParallaxCamera>>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let rng = &mut *rng;
    for (entity, mut door) in &mut doors {
        if door.state == State::Ruined {
            continue;
        }
        let has_lost_base = door.base.is_some_and(|(col, row)| !grid.is_solid(col, row));
        if door.state == State::Whole && has_lost_base {
            door.state = State::Burning(1.5 + 1.5 * next_unit(rng));
            if let Some(leaf) = door.leaf.take() {
                commands.entity(leaf.entity).try_despawn();
                let gibs = VfxEvent::DoodadGibs {
                    doodad: Breakable::DoorLeaf,
                    pos: door.at - Vec2::X * leaf.gap,
                    force: Vec2::splat(20.0),
                    vel: Vec2::ZERO,
                };
                emit_vfx(&mut fb.vfx, gibs);
            }
        }
        let guards = mooks
            .iter()
            .filter(|(from, mook)| from.0 == entity && mook.alive)
            .count()
            + leavers
                .iter()
                .filter(|leaver| leaver.door == entity)
                .count();
        let is_alarmed = door.alarmed > 0;
        if door.slide(guards < GUARDS || is_alarmed, dt) {
            door.clock -= dt;
        }
        if let Some(leaf) = &door.leaf
            && let Some(def) = &door.def.leaf
            && let Ok((_, mut tf)) = looks.get_mut(leaf.entity)
        {
            tf.translation.x = door.at.x + def.cell.at[0] - leaf.gap;
        }
        door.clock += dt;
        let is_due = door.clock >= PAUSE;
        match door.state {
            State::Whole if is_due && is_alarmed => {
                door.clock -= PAUSE * (0.3 + 0.5 * next_unit(rng));
                door.alarmed -= 1;
                door.send(&mut commands, &sprites, &grid, rng);
            }
            State::Whole if is_due => {
                door.clock -= PAUSE * (0.9 + 0.2 * next_unit(rng));
                let is_in_sight = cameras.single().is_ok_and(|camera| {
                    let away = (door.at - camera.translation.truncate()).abs();
                    away.cmplt(view_half(camera) + Vec2::new(4.0, 0.0)).all()
                });
                if guards < GUARDS && is_in_sight {
                    door.release(&mut commands, &sprites, &grid, entity, rng);
                }
            }
            State::Burning(left) => {
                if is_due {
                    door.clock -= PAUSE * (0.9 + 0.2 * next_unit(rng) + 0.5 * next_unit(rng));
                    if guards < FUGITIVES {
                        door.release(&mut commands, &sprites, &grid, entity, rng);
                    }
                    emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos: door.at });
                }
                door.clock += 3.0 * dt;
                door.state = State::Burning(left - dt);
                if left <= dt {
                    door.state = State::Ruined;
                    door.blow_up(&mut fb, rng);
                    let ruined = [entity, door.behind].into_iter().zip(door.def.ruins);
                    for (part, sheet) in ruined {
                        if let Ok((mut sprite, _)) = looks.get_mut(part) {
                            sprite.image = sprites.decor(sheet);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

impl Leaver {
    /// `Mook.AnimateRunning`.
    fn cell(&self) -> Rect {
        let (rate, frames, row, _) = self.kind.run_cycle(false);
        let col = (self.clock / rate) as i32 % frames;
        let corner = Vec2::new(col as f32, row as f32) * 32.0;
        Rect::from_corners(corner, corner + 32.0)
    }
}

/// `Mook.GetEnemyMovement` of one who leaves a door.
pub fn walk_out(
    mut commands: Commands,
    time: Res<Time>,
    sprites: Option<Res<DoodadSprites>>,
    fb: PlayerFeedback,
    mut leavers: Query<(Entity, &mut Leaver, &mut Sprite, &mut Transform)>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    for (entity, mut leaver, mut sprite, mut tf) in &mut leavers {
        let side = if sprite.flip_x { -1.0 } else { 1.0 };
        let speed = leaver.kind.run_speeds().0;
        leaver.clock += dt;
        leaver.feet.x += side * speed * dt;
        tf.translation.x = leaver.feet.x;
        sprite.rect = Some(leaver.cell());
        if (leaver.exit_x - leaver.feet.x) * side > 0.0 {
            continue;
        }
        commands.entity(entity).try_despawn();
        let vel = Vec2::new(side * speed, 0.0);
        let (feet, kind) = (leaver.feet, leaver.kind);
        let mook = spawn_mook_with_vel(&mut commands, &sprites, feet, vel, kind, false, false);
        commands.entity(mook).insert(FromDoor(leaver.door));
    }
}

/// `DoodadType.AlienDoor` (`68`): `MookDoor` configured with `closedAtStart`,
/// `collapseWhenNear`, wobble/collapse sprite animations, and alien spawning
/// (Xenomorph, Melter, Mosquito Normal, Mosquito Eternal).
#[derive(Component)]
pub struct AlienDoor {
    def: &'static AlienDoorDef,
    at: Vec2,
    middle: Option<Entity>,
    middle_collapsed: Option<Entity>,
    spawning: bool,
    is_destroyed: bool,
    destroyed_delay: f32,
    think_counter: f32,
    nearby_counter: f32,
    wobble_frame: usize,
    collapse_frame: usize,
    collapse_frame_counter: f32,
    spawning_counter: f32,
}

impl AlienDoor {
    fn kind(&self) -> MookKind {
        match self.def.kind {
            0 => MookKind::AlienXenomorph,
            1 => MookKind::AlienMelter,
            _ => MookKind::AlienMosquito,
        }
    }

    fn frame_rect(&self, col: usize) -> Rect {
        let [_, top, w, h] = self.def.front.cell.rect;
        let left = col as f32 * w;
        Rect::new(left, top, left + w, top + h)
    }

    #[cfg(test)]
    pub fn is_destroyed(&self) -> bool {
        self.is_destroyed
    }

    #[cfg(test)]
    pub fn is_spawning(&self) -> bool {
        self.spawning
    }

    #[cfg(test)]
    pub fn collapse_frame(&self) -> usize {
        self.collapse_frame
    }

    #[cfg(test)]
    pub fn nearby_counter(&self) -> f32 {
        self.nearby_counter
    }

    #[cfg(test)]
    pub fn def(&self) -> &'static AlienDoorDef {
        self.def
    }
}

/// Spawns `activeTheme.alienDoorPrefabs[variation % 4]` (`Map.cs:5535`).
pub fn spawn_alien_door(commands: &mut Commands, sprites: &DoodadSprites, d: &Doodad) {
    let idx = (d.variation.max(0) as usize) % ALIEN_DOORS.len();
    let def = &ALIEN_DOORS[idx];
    let at = center((d.x, d.y));
    let lift = (d.x as f32 * 0.0001) + (d.y as f32 * 0.00001);
    let look = |part: &DecorDef, extra_z: f32| {
        let (rect, offset) = picture(&part.cell, false);
        let sprite = Sprite {
            image: sprites.decor(part.sheet),
            rect: Some(rect),
            ..default()
        };
        let place = (at + offset).extend(layer(part.depth) + lift + extra_z);
        (sprite, Transform::from_translation(place))
    };
    commands.spawn(look(&def.behind, 0.0));
    let middle = def.middle.as_ref().map(|part| {
        commands
            .spawn((look(part, 0.0), Visibility::Inherited))
            .id()
    });
    let middle_collapsed = def
        .middle_collapsed
        .as_ref()
        .map(|part| commands.spawn((look(part, 1e-5), Visibility::Hidden)).id());
    let door = AlienDoor {
        def,
        at,
        middle,
        middle_collapsed,
        spawning: false,
        is_destroyed: false,
        destroyed_delay: 0.0,
        think_counter: 0.0,
        nearby_counter: 0.0,
        wobble_frame: 0,
        collapse_frame: 0,
        collapse_frame_counter: 0.0,
        spawning_counter: 0.0,
    };
    commands.spawn((door, look(&def.front, 0.0)));
}

/// `MookDoor.Update` for `DoodadType.AlienDoor` (`68`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_alien_doors(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    hero: HeroPlace,
    mut fb: PlayerFeedback,
    mut rng: Local<u32>,
    mut doors: Query<(Entity, &mut AlienDoor, &mut Sprite)>,
    mooks: Query<(&FromDoor, &Mook)>,
    mut vis_q: Query<&mut Visibility>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let rng = &mut *rng;
    let cam = cameras.single().ok();
    let hero_feet = hero.feet();

    for (entity, mut door, mut sprite) in &mut doors {
        let def = door.def;
        // 1) Proximity check (`collapseWhenNear && !isDestroyed`).
        if !door.is_destroyed {
            door.think_counter += dt;
            if door.think_counter > 0.1 {
                door.think_counter -= 0.1;
                let sort_of_visible = cam.is_some_and(|c| is_near(c, door.at, Vec2::splat(12.0)));
                if sort_of_visible && let Some(feet) = hero_feet {
                    let dx = (feet.x - door.at.x).abs();
                    let dy = (feet.y - door.at.y).abs();
                    if dx < 32.0 && dy < 32.0 {
                        door.nearby_counter += 0.25;
                    } else if dx < 48.0 && dy < 48.0 {
                        door.nearby_counter += 0.1;
                    } else if dx < 64.0 && dy < 64.0 {
                        door.nearby_counter += 0.05;
                    } else {
                        door.nearby_counter = (door.nearby_counter - 0.1).clamp(0.0, 2.0);
                    }
                    if door.nearby_counter > 2.0 || (dx < 24.0 && dy < 24.0) {
                        // `TriggerCollapse` -> `Collapse`.
                        door.spawning = true;
                        door.is_destroyed = true;
                        door.destroyed_delay = 1.5 + 1.5 * next_unit(rng);
                        if door.collapse_frame < def.collapse_frames {
                            door.collapse_frame = 1;
                            door.collapse_frame_counter = 0.0;
                            sprite.rect = Some(door.frame_rect(def.collapse_offset + 1));
                        }
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::Bits {
                                bits: Bits::AlienDirt,
                                pos: door.at + Vec2::Y * 12.0,
                                spread: 12.0,
                                force: 200.0,
                                vel: Vec2::new(0.0, 70.0),
                            },
                        );
                        emit_sfx(&mut fb.sfx, Sfx::TileBreakStone);
                        emit_sfx(&mut fb.sfx, Sfx::EggOpen);
                    }
                }
            }
        }

        // 2) Pre-collapse wobble animation (`nearbyCounter > 0 && wobbleFrames > 0`).
        if !door.is_destroyed && door.nearby_counter > 0.0 && def.wobble_frames > 0 {
            door.collapse_frame_counter += dt;
            if door.nearby_counter >= 1.0 {
                door.collapse_frame_counter += dt;
            }
            if door.collapse_frame_counter >= 0.0667 {
                door.collapse_frame_counter -= 0.0667;
                door.wobble_frame += 1;
                let col = door.wobble_frame % def.wobble_frames;
                sprite.rect = Some(door.frame_rect(col));
                if col == 1 {
                    emit_sfx(&mut fb.sfx, Sfx::EggPulse);
                }
            }
        }

        // 3) Collapse burst animation (`isDestroyed && collapseFrame < collapseFrames`).
        if door.is_destroyed && door.collapse_frame < def.collapse_frames {
            door.collapse_frame_counter += dt;
            if door.collapse_frame_counter >= 0.045 {
                door.collapse_frame_counter -= 0.045;
                door.collapse_frame += 1;
                if let Some(mid) = door.middle
                    && let Ok(mut vis) = vis_q.get_mut(mid)
                {
                    vis.set_if_neq(Visibility::Hidden);
                }
                if let Some(mid_col) = door.middle_collapsed
                    && let Ok(mut vis) = vis_q.get_mut(mid_col)
                {
                    vis.set_if_neq(Visibility::Inherited);
                }
                sprite.rect = Some(door.frame_rect(def.collapse_offset + door.collapse_frame));
            }
        }

        // 4) Alien spawning (`spawning == true`).
        if !door.spawning {
            continue;
        }
        let guards = mooks
            .iter()
            .filter(|(from, mook)| from.0 == entity && mook.alive)
            .count();
        let kind = door.kind();
        let door_at = door.at;
        let spawn_alien = |commands: &mut Commands, rng: &mut u32| {
            let side = if next_unit(rng) > 0.5 { 1.0 } else { -1.0 };
            let feet = if kind == MookKind::AlienMosquito {
                door_at + Vec2::Y * 8.0
            } else {
                let ground = ground_below(&grid, door_at, 32.0);
                Vec2::new(door_at.x, ground.unwrap_or(door_at.y))
            };
            let vel = Vec2::new(side * 40.0, 0.0);
            let alien =
                spawn_mook_with_vel(commands, &sprites, feet, vel, kind, false, def.suspicious);
            commands.entity(alien).insert(FromDoor(entity));
            if kind == MookKind::AlienMosquito {
                let hover_y = door_at.y + 24.0;
                commands
                    .entity(alien)
                    .entry::<MookExtra>()
                    .and_modify(move |mut ex| ex.jetpack_y = hover_y);
            }
        };

        door.spawning_counter += dt;
        if door.destroyed_delay > 0.0 {
            if door.spawning_counter >= def.spawning_rate {
                door.spawning_counter -=
                    def.spawning_rate * (0.9 + 0.2 * next_unit(rng) + 0.5 * next_unit(rng));
                if guards < def.max_on_collapse {
                    spawn_alien(&mut commands, rng);
                }
            }
            door.spawning_counter += 3.0 * dt;
            door.destroyed_delay -= dt;
            if door.destroyed_delay <= 0.0 && def.max_after_collapse == 0 {
                door.spawning = false;
            }
        } else if def.max_after_collapse > 0 && door.spawning_counter >= def.spawning_rate {
            door.spawning_counter -= def.spawning_rate * (0.9 + 0.2 * next_unit(rng));
            let visible = cam.is_some_and(|camera| {
                let away = (door.at - camera.translation.truncate()).abs();
                away.cmplt(view_half(camera) + Vec2::new(4.0, 0.0)).all()
            });
            if guards < def.max_after_collapse && visible {
                spawn_alien(&mut commands, rng);
            }
        }
    }
}
