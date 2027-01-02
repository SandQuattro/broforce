//! `ZiplinePoint` and `ZipLine`: the cables between two posts, and the hero who slides
//! down on them.

use std::ops::Deref;

use bevy::prelude::*;
use platformer_core::zipline::{ZiplineCable, ZiplineRider};

use crate::assets::bro_audio::WORLD_ZIPLINE;
use crate::assets::decor_prefabs::{
    DecorDef, HELL_ZIPLINE_POSTS, HELL_ZIPLINES, ZIPLINE_POSTS, ZIPLINES, ZiplineDef,
};
use crate::coop::{MAX_LOCAL_PLAYERS, PlayerSlot};
use crate::cross::perch_gull;
use crate::decor::{center, layer, picture};
use crate::doodads::{DoodadSprites, MookKind};
use crate::hanging::chance;
use crate::input::PlayerInput;
use crate::level::Doodad;
use crate::parallax::TILE;
use crate::player::{ActiveSpecialBuffs, CoopBuffs, Player, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::transformer::Transformer;
use crate::vehicles::{Engine, Roofs};
use crate::vfx::VfxEvent;

/// `DoodadType.Zipline`.
pub const ZIPLINE: u16 = 43;
const CABLE_DEPTH: f32 = 9.0;

type Cell = (i32, i32);

fn kinds(is_hell: bool) -> (&'static [DecorDef], &'static [ZiplineDef]) {
    if is_hell {
        (HELL_ZIPLINE_POSTS, HELL_ZIPLINES)
    } else {
        (ZIPLINE_POSTS, ZIPLINES)
    }
}

#[derive(Clone, Copy)]
pub struct Zipline {
    pub cable: ZiplineCable,
    def: &'static ZiplineDef,
}

impl Deref for Zipline {
    type Target = ZiplineCable;

    fn deref(&self) -> &Self::Target {
        &self.cable
    }
}

/// The cables of the level.
#[derive(Resource, Default)]
pub struct Ziplines(pub Vec<Zipline>);

impl Zipline {
    /// `Map.ResetZiplines` and `ZiplinePoint.SetupZipline`: every second post gets a
    /// cable to the one before it. Its own values hold for both.
    fn between(first: &Doodad, second: &Doodad, grid: &TerrainGrid) -> Self {
        let (_, defs) = kinds(grid.is_hell);
        let def = &defs[second.variant_index(defs.len())];
        let [a, b] = [first, second].map(|post| center((post.x, post.y)));
        let [mut aside, up] = def.anchor;
        if def.is_washing && has_wall(second, grid) {
            aside = -aside;
        }
        let cable = ZiplineCable::between(
            a,
            b,
            Vec2::new(aside, up),
            def.flipped.unwrap_or(0.0),
            def.cable.speed,
            def.is_telephone,
        );
        Self { cable, def }
    }
}

/// `ZiplineFlip.CheckFlip`: it hangs on the wall to its right.
fn has_wall(post: &Doodad, grid: &TerrainGrid) -> bool {
    grid.is_solid(post.x + 1, post.y)
}

/// `makeGroundUnderneathSteel` and `makeGroundAtSidesSteel`: the blocks that must not
/// go away.
pub fn holders(post: &Doodad, is_hell: bool, is_ground: impl Fn(&Cell) -> bool) -> Vec<Cell> {
    let (_, defs) = kinds(is_hell);
    let def = &defs[post.variant_index(defs.len())];
    let mut below = (1..=6).map(|down| (post.x, post.y - down));
    if def.is_washing {
        vec![(post.x - 1, post.y), (post.x + 1, post.y)]
    } else if def.steel_below {
        below.find(is_ground).into_iter().collect()
    } else {
        vec![]
    }
}

/// A piece of a cable between its left end, the hands of the heroes, and its right
/// end. The pieces after the right end are empty.
#[derive(Component)]
pub struct CablePiece {
    line: usize,
    /// How many hands are on the left of it.
    hands: usize,
}

/// `WashingLineHangingItem`: a column of pixels of a piece of clothing.
#[derive(Component)]
pub struct Cloth {
    line: usize,
    /// The middle of the whole piece.
    middle: f32,
}

/// The coasting sound of a cable.
#[derive(Component)]
pub struct Voice(usize);

/// `ZiplinePoint.Start` of all posts.
pub fn hang_ziplines(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    doodads: &[Doodad],
) {
    let posts: Vec<&Doodad> = doodads.iter().filter(|d| d.dtype == ZIPLINE).collect();
    let pairs = posts.as_chunks::<2>().0;
    let lines: Vec<Zipline> = pairs
        .iter()
        .map(|[first, second]| Zipline::between(first, second, grid))
        .collect();
    for (n, post) in posts.iter().enumerate() {
        let lift = n as f32 * 5e-5 + 2.5e-5;
        let is_lower = lines
            .get(n / 2)
            .is_some_and(|line| (line.to.x - post.x as f32 * TILE).abs() < TILE);
        raise_post(commands, sprites, grid, post, is_lower, lift);
    }
    for (n, line) in lines.iter().enumerate() {
        hang_cable(commands, sprites, n, line);
    }
    commands.insert_resource(Ziplines(lines));
}

fn raise_post(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    grid: &TerrainGrid,
    post: &Doodad,
    is_lower: bool,
    lift: f32,
) {
    let (heads, defs) = kinds(grid.is_hell);
    let kind = post.variant_index(defs.len());
    let (head, def) = (&heads[kind], &defs[kind]);
    let is_mirrored =
        (def.is_washing && has_wall(post, grid)) || (def.flipped.is_some() && is_lower);
    let at = center((post.x, post.y));
    let show = |sheet, cell, depth: f32, down: i32, lift: f32| {
        let (rect, offset) = picture(cell, is_mirrored);
        let sprite = Sprite {
            image: sprites.decor(sheet),
            rect: Some(rect),
            flip_x: is_mirrored,
            ..default()
        };
        let place = at + offset - Vec2::Y * TILE * down as f32;
        let z = layer(depth) + lift;
        (sprite, Transform::from_translation(place.extend(z)))
    };
    let mut top = commands.spawn(show(head.sheet, &head.cell, head.depth, 0, lift));
    if !head.ledges.is_empty() {
        top.insert(Roofs::over(at, head.ledges));
    }
    if let Some(thing) = &def.transformer {
        let look = &thing.look;
        let (sprite, place) = show(look.sheet, &look.cell, look.depth, 0, lift);
        let transformer = Transformer::new(thing, place.translation.truncate());
        commands.spawn((transformer, sprite, place));
    }
    for (perch, depth) in head.gulls {
        let place = at.extend(layer(*depth) + lift);
        perch_gull(commands, &sprites.seagull, perch, place);
    }
    // `GeneratePole`.
    let Some([piece, foot]) = &def.pole else {
        return;
    };
    let is_free = |down: &i32| grid.raw(post.x, post.y - down) == 0;
    for down in (1..post.y).take_while(is_free) {
        let part = if is_free(&(down + 1)) { piece } else { foot };
        commands.spawn(show(part.sheet, &part.cell, part.depth, down, lift));
    }
}

fn hang_cable(commands: &mut Commands, sprites: &DoodadSprites, n: usize, line: &Zipline) {
    let cable = &line.def.cable;
    let lift = n as f32 * 1e-4;
    for hands in 0..=MAX_LOCAL_PLAYERS {
        let sprite = Sprite {
            image: sprites.decor(cable.sheet),
            custom_size: Some(Vec2::new(0.0, cable.width)),
            ..default()
        };
        let z = layer(CABLE_DEPTH) + lift + hands as f32 * 1.5e-5;
        let piece = CablePiece { line: n, hands };
        commands.spawn((piece, sprite, Transform::from_xyz(0.0, 0.0, z)));
    }
    let voice = Engine {
        clip: WORLD_ZIPLINE[0],
        volume: 0.0,
        pitch: 0.5,
        near: 120.0,
        far: 230.0,
        runs: false,
    };
    let middle = (line.from + line.to) * 0.5;
    commands.spawn((
        Voice(n),
        voice,
        Transform::from_translation(middle.extend(0.0)),
    ));

    let (left, right) = (line.from.x.min(line.to.x), line.from.x.max(line.to.x));
    let random = |x: f32, of: usize| (chance(x + line.from.y * 0.7) * of as f32) as usize;
    let stride = |x: f32| 8.0 * (1 + random(x, 2)) as f32;
    let mut x = left + stride(left);
    while x <= right - 15.0 && !cable.clothes.is_empty() {
        let item = &cable.clothes[random(x + 0.5, cable.clothes.len())];
        let [from, top, width, height] = item.cell.rect;
        for column in 0..width as usize {
            let column = column as f32;
            let corner = Vec2::new(from + column, top);
            let sprite = Sprite {
                image: sprites.decor(item.sheet),
                rect: Some(Rect::from_corners(corner, corner + Vec2::new(1.0, height))),
                custom_size: Some(Vec2::new(1.0, height)),
                ..default()
            };
            let place =
                Transform::from_xyz(x + column + 0.5, 0.0, layer(item.depth) + lift + x * 1e-7);
            let cloth = Cloth {
                line: n,
                middle: x + width * 0.5,
            };
            commands.spawn((cloth, sprite, place));
        }
        x += stride(x);
    }
}

/// `ZiplineUnit`: the hero on a cable.
#[derive(Clone, Copy)]
pub struct Ride {
    rider: ZiplineRider,
    def: &'static ZiplineDef,
    /// Where he held his gun when he took hold.
    pub gun_at: Vec2,
}

impl Deref for Ride {
    type Target = ZiplineRider;

    fn deref(&self) -> &Self::Target {
        &self.rider
    }
}

impl Ride {
    /// `ZipLine.AttachUnit`.
    fn new(index: usize, line: Zipline, player: &Player, x: f32, gun_at: Vec2) -> Self {
        Self {
            rider: ZiplineRider::attach(index, line.cable, player.facing, x),
            def: line.def,
            gun_at,
        }
    }

    pub fn is_guts(&self) -> bool {
        self.def.cable.is_guts
    }

    /// `AnimateZipline`: he climbs hand over hand.
    pub fn climbs(&self, input: &PlayerInput) -> bool {
        self.rider.climbs(input.move_x, input.fire_held)
    }

    /// `ZipLine.Update`: goes on, and tells where his feet are. `None` at an end.
    fn step(&mut self, input: &PlayerInput, y: f32, t: f32) -> Option<Vec2> {
        self.rider.step(input.move_x, input.fire_held, y, t)
    }

    /// `ZipLine.DetachUnit` and `TestVanDammeAnim.SetVelocity`.
    fn throw(&self, player: &mut Player, blast_x: &mut f32, input: &PlayerInput) {
        let Some(impulse) = self
            .rider
            .detach_impulse(player.facing, input.move_x, input.move_y)
        else {
            return;
        };
        player.vel.x = (player.vel.x + impulse.run).clamp(-200.0, 200.0);
        player.vel.y += impulse.rise;
        *blast_x = impulse.push;
    }
}

/// `ZipLine.CheckUnits`: the hero takes hold of a cable.
pub fn take_hold(
    lines: Option<&Ziplines>,
    buffs: &mut ActiveSpecialBuffs,
    player: &mut Player,
    feet: Vec2,
    input: &PlayerInput,
    gun_at: Vec2,
    t: f32,
) {
    if buffs.ride.is_some() || input.move_y < 0.0 {
        return;
    }
    let mut lines = lines.map_or(&[][..], |lines| &lines.0).iter().enumerate();
    if let Some((n, line)) = lines.find(|(_, line)| line.catches(feet, player.vel, t)) {
        buffs.ride = Some(Ride::new(n, *line, player, feet.x, gun_at));
        buffs.acrobatics.flipping = false;
        player.frame = 0;
        player.grounded = false;
        player.on_ladder = false;
        player.ducking = false;
        player.wall_dir = 0;
        player.coyote = 0.0;
        player.jump_buffer = 0.0;
        player.jump_hold = 0.0;
    }
}

/// Where the cable takes the feet of the hero. `None` without one, or at its end:
/// from there he flies on in the same frame.
pub fn ride(
    buffs: &mut ActiveSpecialBuffs,
    player: &mut Player,
    input: &PlayerInput,
    jump_force: f32,
    feet: Vec2,
    t: f32,
) -> Option<Vec2> {
    let ride = buffs.ride.as_mut()?;
    // `CalculateMovement`.
    let jumps = input.jump_button_just_pressed;
    if jumps || input.move_y < 0.0 {
        let_go(buffs, player, input);
        if jumps {
            player.vel.y = jump_force;
        }
        return Some(feet);
    }
    let there = ride.step(input, feet.y, t);
    if there.is_some() {
        player.vel = Vec2::ZERO;
    } else {
        let_go(buffs, player, input);
    }
    there
}

pub fn let_go(buffs: &mut ActiveSpecialBuffs, player: &mut Player, input: &PlayerInput) {
    if let Some(ride) = buffs.ride.take() {
        ride.throw(player, &mut buffs.blast_x, input);
    }
}

/// `SetGunSprite` with `gunSpriteHangingFrame`: the arm with which `id` does not hold on.
pub fn free_hand(id: usize, (col, row): (usize, usize)) -> (usize, usize) {
    match id {
        14 => (11, 1),
        26 if col == 11 => (12, row),
        4 | 15 | 35 | 41 => (9 + col, row),
        10 | 44 => (11 + col, row),
        16 | 42 => (12 + col, row),
        30 => (7 + col, row),
        _ => (6 + col, row),
    }
}

/// `AnimateZipline`: what flies off the cable under the hand of the hero.
pub fn spray(ride: &Ride, feet: Vec2, facing: f32) -> VfxEvent {
    const FORCE: f32 = 80.0;

    let pos = feet + Vec2::new(5.0 * facing, 18.0);
    let vel = Vec2::new(60.0 * facing, 0.0);
    if ride.is_guts() {
        VfxEvent::Blood {
            kind: MookKind::Regular,
            pos,
            count: 1,
            force: FORCE,
            vel,
        }
    } else {
        VfxEvent::Dots {
            color: Color::srgb(1.0, 0.9, 0.27),
            pos,
            spread: Vec2::ONE,
            force: FORCE,
            vel,
            count: 4,
        }
    }
}

/// `ZipLine.GetYPos`.
fn cable_y_at(bends: &[Vec2], x: f32) -> f32 {
    let next = bends.iter().position(|bend| x < bend.x);
    let next = next.unwrap_or(bends.len() - 1).max(1);
    let (a, b) = (bends[next - 1], bends[next]);
    let t = (x - a.x) / (b.x - a.x).max(f32::EPSILON);
    a.y.lerp(b.y, t)
}

/// `ZipLine.DrawLine`, the sound of `ZipLine.Update`, and
/// `WashingLineHangingItem.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn draw_ziplines(
    time: Res<Time>,
    lines: Option<Res<Ziplines>>,
    buffs: Option<Res<ActiveSpecialBuffs>>,
    coop_buffs: Option<Res<CoopBuffs>>,
    heroes: Query<(Option<&PlayerSlot>, &Player, &Transform)>,
    mut pieces: Query<(&CablePiece, &mut Sprite, &mut Transform), Without<Player>>,
    mut clothes: Query<
        (&Cloth, &mut Sprite, &mut Transform),
        (Without<Player>, Without<CablePiece>),
    >,
    mut voices: Query<(&Voice, &mut Engine)>,
) {
    let Some(lines) = lines else {
        return;
    };
    let mut hands: Vec<(usize, Vec2, bool)> = Vec::new();
    if let Some(p1) = buffs.as_deref() {
        for (slot, player, tf) in &heroes {
            let s = slot.copied().unwrap_or(PlayerSlot::P1).0;
            if let Some(ride) = CoopBuffs::get(s, p1, coop_buffs.as_deref()).ride {
                let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
                let hand = feet + Vec2::new(4.0 * player.facing, 19.0);
                let is_bent = hand.y < ride.height();
                let straight = Vec2::new(feet.x, ride.height());
                hands.push((
                    ride.index,
                    if is_bent { hand } else { straight },
                    ride.is_sliding,
                ));
            }
        }
    }
    let bends: Vec<Vec<Vec2>> = lines
        .0
        .iter()
        .enumerate()
        .map(|(n, line)| {
            let [left, _, right] = line.bend_points(None);
            let held = hands.iter().filter(|(index, ..)| *index == n);
            let mut bends: Vec<Vec2> = held.map(|&(_, hand, _)| hand).collect();
            // `SortByProgress`.
            bends.sort_by(|a, b| a.x.total_cmp(&b.x));
            bends.insert(0, left);
            bends.resize(MAX_LOCAL_PLAYERS + 2, right);
            bends
        })
        .collect();

    for (piece, mut sprite, mut tf) in &mut pieces {
        let (a, b) = (
            bends[piece.line][piece.hands],
            bends[piece.line][piece.hands + 1],
        );
        let along = b - a;
        let width = sprite.custom_size.map_or(0.0, |size| size.y);
        sprite.custom_size = Some(Vec2::new(along.length(), width));
        tf.translation = ((a + b) * 0.5).extend(tf.translation.z);
        tf.rotation = Quat::from_rotation_z(along.to_angle());
    }
    for (cloth, mut sprite, mut tf) in &mut clothes {
        let bends = &bends[cloth.line];
        let (top, bottom) = (
            cable_y_at(bends, tf.translation.x) + 1.0,
            cable_y_at(bends, cloth.middle) - 13.0,
        );
        sprite.custom_size = Some(Vec2::new(1.0, top - bottom));
        tf.translation.y = (top + bottom) * 0.5;
    }
    let dt = time.delta_secs().clamp(0.0, 1.0 / 30.0);
    for (voice, mut engine) in &mut voices {
        if hands
            .iter()
            .any(|&(index, _, is_sliding)| index == voice.0 && is_sliding)
        {
            if engine.runs {
                engine.volume = engine.volume.lerp(0.35, 3.0 * dt);
                engine.pitch = engine.pitch.lerp(0.8, 3.0 * dt);
            } else {
                (engine.runs, engine.volume, engine.pitch) = (true, 0.0, 0.5);
            }
        } else if engine.runs {
            engine.pitch = engine.pitch.lerp(1.5, 3.0 * dt);
            engine.volume -= 8.0 * dt;
            engine.runs = engine.volume > 0.0;
        }
    }
}
