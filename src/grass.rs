//! The long grass (`DoodadGrass`): it sways, is cut, bleeds, burns, and hides a hero
//! who ducks in it.

use std::collections::HashSet;
use std::f32::consts::TAU;

use bevy::ecs::message::MessageCursor;
use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::assets::decor_prefabs::{Bits, DecorDef};
use crate::audio::{Sfx, emit_sfx};
use crate::block_fires::Ignition;
use crate::blood_pool::{Blood, shake_reach, wades_in};
use crate::blows::{Blows, Shell};
use crate::coop::{MAX_LOCAL_PLAYERS, PlayerSlot, slot_of};
use crate::decor::{Cell, SHOT_REACH, base, center, layer, picture};
use crate::doodads::{
    Blaze, DoodadSprites, EnemyBullet, GROUND_FIRE_RATE, Mook, MookExtra, feet_of, is_flame,
};
use crate::flame_worm::enemy_step;
use crate::footsteps::{Move, emit_tread};
use crate::hanging::cell_of;
use crate::parallax::TILE;
use crate::player::{Bullet, Explosion, Player, PlayerFeedback, SPRITE_OFFSET_Y, StrikeBox};
use crate::stains::Stain;
use crate::terrain::TerrainGrid;
use crate::vfx::{DustKind, VfxEvent, emit_vfx, next_unit};

/// `width` and `height` of every part, whatever its picture is.
const HALF: Vec2 = Vec2::new(2.0, 8.0);
/// `burnTime`: of the grass, and at most of what is left of it.
const BURN_TIME: f32 = 8.0;
const LAST_FLAME: f32 = 0.4;
/// `scorchDamage`: how much darker a flame makes it, and how dark it can get.
const SCORCH: f32 = 0.1;
const BLACK: f32 = 0.2;

/// `WobbleSprite`: how far the top is aside, and what moves it.
#[derive(Default)]
pub struct Sway {
    pub aside: f32,
    pub speed: f32,
    /// The time while it feels no other wind.
    wait: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wear {
    Whole,
    Hurt,
    Cut,
}

/// A part of a clump: one of the four blades before the units, or what is behind them.
/// It is at the foot of its picture.
#[derive(Component)]
pub struct Blade {
    /// The middle of the picture, and that of the clump.
    pub at: Vec2,
    clump: Vec2,
    pub picture: Entity,
    ground: Cell,
    width: f32,
    /// `intensity`.
    bend: f32,
    middle: Rect,
    /// From there to the picture of an end of the ground.
    end: f32,
    bloody: Handle<Image>,
    pub is_bloody: bool,
    is_leafy: bool,
    pub leaf: Bits,
    health: i32,
    wear: Wear,
    /// The time while the blows do nothing.
    spared: f32,
    tint: f32,
    sway: Sway,
    /// `DamageableScenery`: the time while it feels no shot.
    pub deaf: f32,
    /// Of the backing only.
    pub root: Option<Root>,
}

pub struct Root {
    /// `GrassGibHolder`.
    bits: Option<Bits>,
    /// `damageSoundCooldown`.
    rustles: f32,
    /// `burnTime`, `burnDamage`, `burnCounter`, `burnUnitsCounter`, and `flameCounter`.
    burns: f32,
    heat: i32,
    beat: f32,
    units_clock: f32,
    flame_clock: f32,
}

#[derive(Component)]
pub struct BladePicture;

impl Sway {
    /// `UpdateWindXI`.
    pub fn blow(&mut self, speed: f32) {
        const STRONGEST: f32 = 100.0;
        const SLOW: f32 = 10.0;
        const WAIT: f32 = 0.3;
        let is_ready = self.wait <= 0.0 || self.speed.abs() < SLOW;
        if is_ready && speed.abs() > self.speed.abs() {
            self.wait = WAIT;
            self.speed = speed.clamp(-STRONGEST, STRONGEST);
        }
    }

    pub fn step(&mut self, dt: f32) {
        const SPRING: f32 = 100.0;
        self.wait -= dt;
        let last = self.aside;
        self.speed -= last * SPRING * dt;
        self.aside += self.speed * dt;
        if (last >= 0.0) != (self.aside >= 0.0) {
            self.speed *= 0.4;
            if self.speed.abs() < 0.1 {
                (self.speed, self.aside) = (0.0, 0.0);
            }
        }
    }
}

impl Blade {
    /// The part of the sheet that shows how it is.
    pub fn rect(&self) -> Rect {
        /// `damageOffsetWidth`.
        const NEXT: f32 = 64.0;
        let aside = match self.wear {
            Wear::Cut => NEXT * 2.0,
            // `changeSpriteToShowDamage`.
            Wear::Hurt if self.root.is_none() => NEXT,
            _ => self.end,
        };
        let aside = Vec2::X * aside;
        Rect::from_corners(self.middle.min + aside, self.middle.max + aside)
    }

    /// `IsInSubstance`: whether it hides this place.
    pub fn hides(&self, place: Vec2) -> bool {
        self.wear == Wear::Whole && is_within(self.at, place)
    }

    fn shell(&self) -> Shell {
        Shell {
            center: self.at,
            half: HALF + SHOT_REACH,
            round: 0.0,
        }
    }

    /// `BurnCollapsePoint`.
    fn is_burnt_through(&self) -> bool {
        let heat = self.root.as_ref().map_or(0, |root| root.heat);
        heat > self.health * 3 - 2
    }

    /// `DoodadDestroyable.Damage`. True when it looks worse than before.
    fn take(&mut self, mut damage: i32, is_fire: bool) -> bool {
        const SPARED: f32 = 0.33;
        if is_fire {
            self.tint = (self.tint - SCORCH).max(BLACK);
        }
        if self.spared > 0.0 || self.wear == Wear::Cut {
            return false;
        }
        if is_fire && let Some(root) = &mut self.root {
            root.burns = BURN_TIME;
            root.heat += damage;
            if self.is_burnt_through() {
                // `Burn` and `Damage` call each other until nothing is left.
                (damage, self.tint) = (self.health, BLACK);
            }
        }
        self.health -= damage;
        let last = self.wear;
        if self.health <= 0 {
            self.wear = Wear::Cut;
            if let Some(root) = &mut self.root {
                root.burns = root.burns.min(LAST_FLAME);
            }
        } else if last == Wear::Whole {
            self.wear = Wear::Hurt;
            self.spared = SPARED;
        }
        self.wear != last
    }

    /// `RunBurnLogic`.
    fn burn(&mut self, blows: &mut Blows, rng: &mut u32, dt: f32) {
        /// `Map.BurnUnitsAround_Local`.
        const FIRE: Blaze = Blaze::new(4.0, 1);
        /// `burningFlamesScatterDistance`.
        const SCATTER: f32 = 3.3;

        let place = self.clump;
        let Some(root) = self.root.as_mut().filter(|root| root.burns > 0.0) else {
            return;
        };
        root.burns -= dt;
        let heat = root.heat;
        if root.burns <= 0.0 {
            self.take(heat, true);
            return;
        }
        root.units_clock += dt;
        if root.units_clock > GROUND_FIRE_RATE {
            root.units_clock -= GROUND_FIRE_RATE;
            blows.commands.spawn(FIRE.at(place));
        }
        root.flame_clock += dt;
        if root.flame_clock > 0.05 {
            root.flame_clock -= 0.04 + dt;
            let way = Vec2::from_angle(next_unit(rng) * TAU) * next_unit(rng).sqrt() * SCATTER;
            let pos = place + Vec2::new(way.x, way.y * 1.5 + SCATTER);
            emit_vfx(&mut blows.fb.vfx, VfxEvent::FlamePuff { pos });
        }
        root.beat += dt;
        if root.beat > 1.0 {
            root.beat -= 3.0;
            let around = Ignition::Beside { is_forced: false };
            blows.commands.spawn(around.at(place));
            if self.is_burnt_through() {
                self.take(heat, true);
            }
        }
    }

    /// `CreateLeafBurst`.
    fn shed(&self, fb: &mut PlayerFeedback) {
        if self.is_leafy {
            let leaves = VfxEvent::Bits {
                bits: self.leaf,
                pos: self.at,
                spread: HALF.x,
                force: 50.0,
                vel: Vec2::new(0.0, 5.0),
            };
            emit_vfx(&mut fb.vfx, leaves);
        }
    }
}

/// `Map.IsInSubstance` with its range of 2 px.
fn is_within(middle: Vec2, place: Vec2) -> bool {
    (middle - place).abs().cmple(HALF + 2.0).all()
}

/// The turn and the scale of a parent, and the turn of its child, that together move
/// everything `lean` times its height to the side: a shear, which no `Transform` has.
fn shear(lean: f32) -> (Quat, Vec3, Quat) {
    let half = lean * 0.5;
    let whole = (1.0 + half * half).sqrt();
    let turn = |lean: f32| Quat::from_rotation_z(2.0_f32.atan2(lean) * 0.5);
    let scale = Vec3::new(whole + half, whole - half, 1.0);
    (turn(lean), scale, turn(-lean).inverse())
}

/// `DoodadGrass.Start` and `SetupGrass`.
pub fn plant(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    cell: Cell,
    def: &'static DecorDef,
    lift: f32,
) {
    let (Some(grass), Some(ground)) = (&def.grass, base(grid, cell, 3)) else {
        return;
    };
    let is_end = |side: i32| !grid.is_solid(ground.0 + side, ground.1);
    let end = match (is_end(-1), is_end(1)) {
        (true, _) => -TILE,
        (false, true) => TILE,
        (false, false) => 0.0,
    };
    let backing = (def.sheet, &def.cell, def.depth);
    let blades = def.layers.iter();
    let blades = blades.map(|blade| (blade.sheet, &blade.cell, blade.depth));
    let parts = [backing].into_iter().chain(blades).zip(grass.bloody);
    for (i, ((sheet, piece, depth), bloody)) in parts.enumerate() {
        let is_backing = i == 0;
        let (middle, aside) = picture(piece, false);
        let at = center(cell) + aside;
        let sprite = Sprite {
            image: sprites.decor(sheet),
            rect: Some(middle),
            ..default()
        };
        let drawn = (BladePicture, sprite, Anchor::BOTTOM_CENTER);
        let drawn = commands.spawn((drawn, Transform::default())).id();
        let blade = Blade {
            at,
            clump: center(cell),
            picture: drawn,
            ground,
            width: middle.width(),
            bend: if is_backing { 0.05 } else { 0.1 },
            middle,
            end,
            bloody: sprites.decor(bloody),
            is_bloody: false,
            is_leafy: !is_backing && grass.is_leafy,
            leaf: grass.leaf,
            health: if is_backing { 11 } else { 5 },
            wear: Wear::Whole,
            spared: 0.0,
            tint: 1.0,
            sway: Sway::default(),
            deaf: 0.0,
            root: is_backing.then_some(Root {
                bits: def.gibs,
                rustles: 0.0,
                burns: 0.0,
                heat: 0,
                beat: 0.0,
                units_clock: 0.0,
                flame_clock: 0.0,
            }),
        };
        let foot = at - Vec2::Y * TILE * 0.5;
        let foot = foot.extend(layer(depth) + lift + i as f32 * 1e-5);
        commands
            .spawn((
                blade,
                Transform::from_translation(foot),
                Visibility::Inherited,
            ))
            .add_child(drawn);
    }
}

/// `WavyGrassEffector`, `DamageableScenery.Knock`, `Map.JiggleDoodads`, and
/// `WobbleSprite.Update`.
#[allow(clippy::too_many_arguments)]
pub fn sway_grass(
    time: Res<Time>,
    fb: PlayerFeedback,
    mut seen: Local<MessageCursor<Explosion>>,
    heroes: Query<(&Player, &Transform)>,
    mooks: Query<(&Mook, &MookExtra, &Transform)>,
    shots: Query<(&Bullet, &Transform), Without<StrikeBox>>,
    enemy_shots: Query<(&EnemyBullet, &Transform)>,
    mut rng: Local<u32>,
    mut grass: Query<&mut Blade>,
) {
    /// `xRadius`, `yRadius`.
    const NEAR: Vec2 = Vec2::splat(32.0);
    const CHANCE: f32 = 0.333;

    let Some(dt) = enemy_step(&fb, &time).filter(|_| !grass.is_empty()) else {
        return;
    };
    let blasts = fb.booms.as_deref().map(|booms| seen.read(booms));
    let blasts = blasts.into_iter().flatten();
    let blasts: Vec<_> = blasts.map(|b| (b.pos, shake_reach(b.radius))).collect();
    let heroes = heroes.iter();
    let heroes = heroes.map(|(hero, tf)| (hero.vel, feet_of(tf, SPRITE_OFFSET_Y)));
    let mooks = mooks.iter();
    let mooks = mooks.map(|(mook, ex, tf)| (mook.vel, feet_of(tf, ex.kind.frame_dims().2)));
    let units = heroes.chain(mooks).filter_map(|(vel, feet)| {
        let (col, row) = wades_in(feet)?;
        Some(((col, row - 1), feet.x, vel.x))
    });
    let units: Vec<(Cell, f32, f32)> = units.collect();
    let shots = shots.iter().filter(|(shot, _)| shot.def.affect_scenery);
    let shots = shots.map(|(shot, tf)| (shot.vel.x, tf));
    let shots = shots.chain(enemy_shots.iter().map(|(shot, tf)| (shot.vel.x, tf)));
    let shots: Vec<(f32, Vec2)> = shots
        .map(|(speed, tf)| (speed, tf.translation.truncate()))
        .collect();
    for mut blade in &mut grass {
        let blade = &mut *blade;
        for &(ground, x, speed) in &units {
            if ground == blade.ground && (x - blade.at.x).abs() <= blade.width {
                blade.sway.blow(speed);
            }
        }
        for &(from, reach) in &blasts {
            let way = blade.clump - from;
            if way.abs().cmple(reach).all() {
                // Its `force` is so great that it is the strongest from 2 px on.
                blade.sway.blow(way.x * 50.0);
            }
        }
        blade.deaf -= dt;
        for &(speed, at) in shots.iter().filter(|_| blade.root.is_none()) {
            if blade.deaf <= 0.0 && (blade.clump - at).abs().cmple(NEAR).all() {
                if next_unit(&mut rng) < CHANCE {
                    blade.sway.blow(speed);
                }
                blade.deaf = 0.33 + next_unit(&mut rng) * 0.3;
            }
        }
        blade.sway.step(dt);
    }
}

/// `Map.DamageDoodads`, and `Collapse` with the ground.
pub fn cut_grass(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut blows: Blows,
    shots: Query<&Bullet>,
    mut rng: Local<u32>,
    mut grass: Query<(Entity, &mut Blade)>,
) {
    const RUSTLES: f32 = 0.2;

    let left = grass.iter().filter(|(_, blade)| blade.wear != Wear::Cut);
    let (targets, shells): (Vec<_>, Vec<_>) =
        left.map(|(entity, blade)| (entity, blade.shell())).unzip();
    let struck = blows.through(&shells, SHOT_REACH);
    let Some(dt) = enemy_step(&blows.fb, &time) else {
        return;
    };
    for blow in struck {
        let Ok((_, mut blade)) = grass.get_mut(targets[blow.index]) else {
            continue;
        };
        if blade.wear == Wear::Cut {
            continue;
        }
        if let Some(root) = &mut blade.root
            && root.rustles <= 0.0
        {
            root.rustles = RUSTLES;
            emit_sfx(&mut blows.fb.sfx, Sfx::GrassHit);
        }
        blade.sway.blow(blow.force.x);
        let shot = blow.shot.and_then(|shot| shots.get(shot).ok());
        let is_fire = shot.is_some_and(|shot| is_flame(shot.def.class));
        if blade.take(blow.damage, is_fire) {
            blade.shed(&mut blows.fb);
        }
    }
    for (entity, mut blade) in &mut grass {
        blade.spared -= dt;
        blade.burn(&mut blows, &mut rng, dt);
        let (col, row) = blade.ground;
        let is_whole = blade.wear == Wear::Whole;
        let is_scorched = blade.tint < 1.0;
        if let Some(root) = &mut blade.root {
            root.rustles -= dt;
        }
        if grid.is_solid(col, row) {
            continue;
        }
        blows.commands.entity(entity).try_despawn();
        // `CreateLeafBurstDeath` and `CreateLeafBurstDamaged`.
        for _ in 0..1 + usize::from(is_whole) {
            blade.shed(&mut blows.fb);
        }
        let bits = blade.root.as_ref().and_then(|root| root.bits);
        if let Some(bits) = bits.filter(|_| !is_scorched) {
            let bits = VfxEvent::Bits {
                bits,
                pos: blade.at,
                spread: 4.0,
                force: 50.0,
                vel: Vec2::new(0.0, 50.0),
            };
            emit_vfx(&mut blows.fb.vfx, bits);
        }
    }
}

/// `Block.CreateDecal` and `Doodad.Bloody`: the backing with the first red blood on the
/// block, and a blade with the drop that hits it.
pub fn stain_grass(
    mut events: MessageReader<VfxEvent>,
    stains: Query<&Stain>,
    mut grass: Query<&mut Blade>,
) {
    if grass.is_empty() {
        events.clear();
        return;
    }
    let red = stains.iter().filter(|stain| !stain.kind.has_green_blood());
    let red: HashSet<Cell> = red.map(|stain| stain.cell).collect();
    let drops = events.read().filter_map(|event| match *event {
        VfxEvent::StainBlock {
            cell,
            kind,
            drop: Some(x),
            ..
        } if !kind.has_green_blood() => Some((cell, x)),
        _ => None,
    });
    let drops: Vec<(Cell, f32)> = drops.collect();
    for mut blade in grass.iter_mut().filter(|blade| !blade.is_bloody) {
        let hits =
            |&(cell, x): &(Cell, f32)| cell == blade.ground && (x - blade.at.x).abs() <= HALF.x;
        let is_hit = match blade.root {
            Some(_) => red.contains(&blade.ground),
            None => drops.iter().any(hits),
        };
        if is_hit {
            blade.is_bloody = true;
        }
    }
}

/// What the grass knows of the last frame.
#[derive(Default)]
pub struct Hiding {
    is_low: [bool; MAX_LOCAL_PLAYERS],
    seen: MessageCursor<VfxEvent>,
    /// `longGrassDelayTimer`.
    wait: f32,
}

/// `TestVanDammeAnim.IsInStealthMode`, `Land`, and `PlayFootStepSound` in the grass.
#[allow(clippy::too_many_arguments)]
pub fn hide_in_grass(
    time: Res<Time>,
    mut fb: PlayerFeedback,
    grid: Res<TerrainGrid>,
    heroes: Query<(Option<&PlayerSlot>, &Player, &Transform)>,
    pools: Query<&Blood>,
    mut last: Local<Hiding>,
    mut rng: Local<u32>,
    mut grass: Query<&mut Blade>,
) {
    /// `longGrassDelay`.
    const DELAY: f32 = 0.15;

    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let last = &mut *last;
    last.wait -= dt;
    let rooted: HashSet<Cell> = grass.iter().map(|blade| blade.ground).collect();
    let stands_in_grass =
        |feet: Vec2| wades_in(feet).is_some_and(|(col, row)| rooted.contains(&(col, row - 1)));
    let mut rustles = false;
    let mut landed = vec![];
    let events = fb.vfx.as_deref().map(|events| last.seen.read(events));
    for event in events.into_iter().flatten() {
        match *event {
            VfxEvent::Dust {
                kind: DustKind::Foot,
                pos,
                ..
            } if last.wait <= 0.0 && stands_in_grass(pos) => {
                last.wait = DELAY;
                rustles = true;
            }
            VfxEvent::HardLanding { feet, who } => landed.push((who, feet)),
            _ => {}
        }
    }
    for (who, feet) in landed {
        let is_soft = stands_in_grass(feet)
            | (who.is_friend() && part_grass(&mut fb, &grid, &mut grass, feet, &mut rng));
        rustles |= is_soft;
        if !is_soft && !pools.iter().any(|pool| is_within(pool.at, feet)) {
            emit_tread(&mut fb.treads, who, Move::Land, feet);
        }
    }
    for (slot, hero, tf) in &heroes {
        let slot = slot_of(slot);
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let is_low = hero.ducking && hero.vel.x.abs() < 0.5;
        let is_covered = |side: f32| {
            let place = feet + Vec2::X * side;
            grass.iter().any(|blade| blade.hides(place))
                || pools.iter().any(|pool| is_within(pool.at, place))
        };
        let hides = is_low && is_covered(-5.0) && is_covered(5.0);
        let was_low = std::mem::replace(&mut last.is_low[slot.index()], is_low);
        let has_just_hid = hides && !was_low;
        if let Some(buffs) = fb.buffs_for_mut(slot.0) {
            (buffs.lies_in_grass, buffs.has_just_hid) = (hides, has_just_hid);
        }
        if has_just_hid {
            rustles |= part_grass(&mut fb, &grid, &mut grass, feet, &mut rng);
        }
    }
    if rustles {
        emit_sfx(&mut fb.sfx, Sfx::GrassStep);
    }
}

/// `TestVanDammeAnim.PushGrassAway`: on the blocks below the feet and beside them. True
/// when there is any.
fn part_grass(
    fb: &mut PlayerFeedback,
    grid: &TerrainGrid,
    grass: &mut Query<&mut Blade>,
    feet: Vec2,
    rng: &mut u32,
) -> bool {
    const PUSH: f32 = 300.0;
    let below = |aside: f32| {
        let (col, row) = (cell_of(feet.x + aside), cell_of(feet.y + 6.0));
        let top = |row: i32| (row as f32 + 0.5) * TILE;
        let below = (row - 2..row).rev().map(|row| (col, row));
        let mut below = below.filter(|&(_, row)| top(row) >= feet.y - 10.0);
        below.find(|&(col, row)| grid.is_solid(col, row))
    };
    let blocks: HashSet<Cell> = [-9.0, -4.0, 4.0, 9.0]
        .into_iter()
        .filter_map(below)
        .collect();
    let mut has_parted = false;
    for mut blade in grass {
        let aside = blade.at.x - feet.x;
        if blade.wear != Wear::Whole || aside == 0.0 || !blocks.contains(&blade.ground) {
            continue;
        }
        let side = aside.signum();
        // The wind blows a fifth of the way to him.
        if aside.abs() <= blade.width * 5.0 {
            blade.sway.blow(side * PUSH);
        }
        // `ShakeEffects`.
        let mut unit = || next_unit(rng) * 2.0 - 1.0;
        let scatter = Vec2::new(unit(), unit()).clamp_length_max(1.0);
        let leaf = VfxEvent::Bit {
            bits: blade.leaf,
            kind: 1,
            pos: blade.at + Vec2::new(0.0, 3.0) + scatter * HALF.x,
            vel: Vec2::new(side * 12.0, 28.0) + scatter * 20.0,
        };
        emit_vfx(&mut fb.vfx, leaf);
        has_parted = true;
    }
    has_parted
}

/// `SpriteSM.shearAmount`: the foot stands, and the top leans.
pub fn draw_grass(
    mut grass: Query<(&Blade, &mut Transform), Without<BladePicture>>,
    mut pictures: Query<(&mut Sprite, &mut Transform), With<BladePicture>>,
) {
    for (blade, mut foot) in &mut grass {
        let Ok((mut sprite, mut place)) = pictures.get_mut(blade.picture) else {
            continue;
        };
        let lean = blade.sway.aside * blade.bend * blade.width / TILE;
        let (rotation, scale, turn) = shear(lean);
        let translation = foot.translation;
        foot.set_if_neq(Transform {
            translation,
            rotation,
            scale,
        });
        place.set_if_neq(Transform::from_rotation(turn));
        let mut look = sprite.clone();
        look.rect = Some(blade.rect());
        look.color = Color::srgb(blade.tint, blade.tint, blade.tint);
        if blade.is_bloody {
            look.image = blade.bloody.clone();
        }
        if (look.rect, look.color, &look.image) != (sprite.rect, sprite.color, &sprite.image) {
            *sprite = look;
        }
    }
}
