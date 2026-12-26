//! The flaming worms of Hell (`AlienGiantSandWorm`, the prefab `Hell BoneWorm`):
//! when Satan calls one, it falls in an arc beside the hero, breaks the ground,
//! and vanishes in flames.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, HeroPlace, Mook, MookExtra, MookKind, batter_mook, feet_of, frame_rect,
    unit_in_reach,
};
use crate::hanging::{cell_of, chance};
use crate::parallax::TILE;
use crate::player::bros::damage_single_cell;
use crate::player::{Bullet, EnemyExplosion, Player, PlayerFeedback, StrikeBox, end_shot};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// Behind the enemies.
pub const Z_WORM: f32 = -98.0;
/// `frameRate` of its frames, and the time between two bites at the ground.
pub const FRAME: f32 = 0.0334;
/// As far as a sphere of half `damageGroundRadius` reaches the middle of a block.
pub const DIG_REACH: f32 = 25.0;
const DIG_DAMAGE: i32 = 10;
pub const CRUSH_DAMAGE: i32 = 20;
/// Balls and shells in turn, and the tail.
pub const PIECES: usize = 33;

/// `curveRadius`.
const RADIUS: f32 = 160.0;
/// The points of the arc per radian, and those per second.
const DENSITY: f32 = RADIUS * 0.7;
const ARC_SPEED: f32 = 200.0;
/// `wormTunnelFollowSpeed` by the frame of the head.
const FALL_SPEED: [f32; 6] = [270.0, 330.0, 390.0, 150.0, 150.0, 150.0];
/// `wormBallFollowDistance`.
const GAP: f32 = 7.0;
/// `damageGroundRadius` x 0.45.
const CRUSH_REACH: f32 = 14.4;
/// Half the thickness of a piece.
const THICKNESS: f32 = 16.0;
/// `SortOfFollow.Shake` of 0.3, as in `update_brute_charges`.
const SHAKE: f32 = 0.49;
/// `FireSpawner`.
const FLAME_TIME: f32 = 0.02;
const FLAME_SPREAD: f32 = 20.0;

#[derive(Component)]
pub struct FlameWorm {
    /// `wormPoints` from the top of the arc down, and the count of those in the
    /// arc.
    way: Vec<Vec2>,
    arc: f32,
    /// `wormFollowCounter`: the point of the head.
    at: f32,
    /// `minDisappearHeight`: the head goes on up to a hit on the ground below.
    low: f32,
    /// The point in which the head and the pieces vanish.
    end: f32,
    /// The head and the pieces behind it, and the count of those that are gone.
    parts: Vec<Entity>,
    gone: usize,
    z: f32,
    time: f32,
    bite: f32,
    flame: f32,
}

/// The head or a piece of a worm, with a place in the level.
#[derive(Component)]
pub struct WormPart;

/// `SatanMiniboss.CallWorm`: the side of the fall, how far from the hero the top
/// of the arc is, the same in the hard mode, and the pause after the call.
const CALLS: [(f32, f32, f32, f32); 4] = [
    (1.0, 236.0, 204.0, 0.3),
    (-1.0, 236.0, 204.0, 1.0),
    (1.0, 212.0, 188.0, 0.5),
    (-1.0, 212.0, 188.0, 2.0),
];
const VANISH_FRAME: f32 = 0.033;
const RETURN_FRAME: f32 = 0.04;

/// Satan vanishes, calls his worms, and comes back.
#[derive(Component)]
pub struct WormCall {
    is_hard: bool,
    /// `EnemyActionType.UseSpecial2`: the seconds up to his return.
    left: f32,
    pause: f32,
    /// `summonWormFrame`.
    frame: usize,
    prey: Vec2,
}

impl WormCall {
    /// `PressSpecial2`.
    pub fn new(hero: Vec2, is_hard: bool) -> Self {
        Self {
            is_hard,
            left: if is_hard { 4.5 } else { 9.1 },
            pause: 0.0,
            frame: 0,
            prey: hero,
        }
    }

    /// `invulnerable`.
    pub fn is_out_of_reach(&self) -> bool {
        self.left > -10.0 * RETURN_FRAME - 0.1
    }

    /// Calls the worms whose time has come. Returns the column of his sheet, and
    /// `None` in the end.
    pub fn step(
        &mut self,
        commands: &mut Commands,
        sprites: Option<&DoodadSprites>,
        hero: Vec2,
        dt: f32,
    ) -> Option<usize> {
        self.left -= dt;
        if self.left <= 0.0 {
            // `returnFromDarknessFrame`.
            return 14_usize.checked_sub((-self.left / RETURN_FRAME) as usize);
        }
        self.pause -= dt;
        while self.pause <= 0.0 {
            self.frame += 1;
            self.pause += VANISH_FRAME;
            if self.frame == 14 && !self.is_hard {
                self.pause += 0.6 - VANISH_FRAME;
                self.prey = hero;
            }
            let call = self.frame.wrapping_sub(15);
            if let Some(&(side, far, near, pause)) = CALLS.get(call) {
                self.pause += pause - VANISH_FRAME;
                if call == 2 {
                    self.prey = hero;
                }
                let away = if self.is_hard { near } else { far };
                let at = self.prey + Vec2::new(-side * away, 128.0);
                if let Some(sprites) = sprites {
                    call_worm(commands, sprites, at, side, call);
                }
            }
        }
        Some(self.frame.min(15))
    }
}

impl FlameWorm {
    /// `RepositionAndRestartWorm` from the middle of the arc.
    fn new(at: Vec2, side: f32, z: f32) -> Self {
        let x = (at.x / TILE).round() * TILE + TILE * 0.5;
        let start = at.y - 144.0;
        let arc = (FRAC_PI_2 * DENSITY) as usize;
        let mut way: Vec<Vec2> = (0..=arc)
            .map(|point| {
                let (sin, cos) = (point as f32 / DENSITY).sin_cos();
                Vec2::new(x + side * RADIUS * sin, start + RADIUS * cos)
            })
            .collect();
        let mut y = start;
        while y > -64.0 {
            y -= 2.0;
            way.push(Vec2::new(x + side * RADIUS, y));
        }
        Self {
            end: way.len() as f32,
            way,
            arc: arc as f32,
            at: 0.0,
            low: at.y - 128.0,
            parts: vec![],
            gone: 0,
            z,
            time: 0.0,
            bite: 0.0,
            flame: 0.0,
        }
    }

    fn point(&self, index: f32) -> Vec2 {
        self.way[(index.max(0.0) as usize).min(self.way.len() - 1)]
    }

    /// Where the head (0) or a piece is on the way.
    fn index(&self, part: usize) -> f32 {
        self.at - GAP * part as f32
    }

    fn place(&self, part: usize) -> Transform {
        let index = self.index(part);
        let way = self.point(index + 15.0) - self.point(index - 15.0);
        let turn = Quat::from_rotation_z(way.to_angle() - PI);
        let (offset, back) = match part {
            0 => (-10.0, 0.0),
            // `SetupSandWorm`: the balls lie behind the shells.
            _ => (0.0, 0.05 + 0.01 * part as f32 + (part % 2) as f32 * 0.1),
        };
        let at = self.point(index).extend(self.z - back) + turn * Vec3::X * offset;
        Transform::from_translation(at).with_rotation(turn)
    }

    #[cfg(test)]
    pub fn landing(&self) -> f32 {
        self.way.last().unwrap().x
    }
}

/// `AlienSandWorm.CallToPosition`. `order` tells apart the worms of one call.
pub fn call_worm(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    at: Vec2,
    side: f32,
    order: usize,
) {
    let mut worm = FlameWorm::new(at, side, Z_WORM - 0.002 * order as f32);
    let root = commands.spawn((Transform::default(), Visibility::default()));
    let root = root.id();
    for part in 0..=PIECES {
        let (image, rect) = match part {
            0 => (&sprites.flame_worm_head, frame_rect(0, 0, 64.0)),
            PIECES => (&sprites.flame_worm, Rect::new(0.0, 112.0, 48.0, 160.0)),
            _ if part % 2 == 1 => (&sprites.flame_worm, Rect::new(0.0, 64.0, 48.0, 112.0)),
            _ => (&sprites.flame_worm, Rect::new(48.0, 64.0, 96.0, 112.0)),
        };
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(rect),
            flip_x: true,
            flip_y: side > 0.0,
            ..default()
        };
        let id = commands.spawn((WormPart, sprite, worm.place(part), ChildOf(root)));
        worm.parts.push(id.id());
    }
    commands.entity(root).insert(worm);
}

/// The step of an enemy. `None` while the game stands still.
pub fn enemy_step(fb: &PlayerFeedback, time: &Time) -> Option<f32> {
    let is_frozen = fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active());
    let is_slow = fb.time_slow.as_deref().is_some_and(|slow| slow.timer > 0.0);
    let dt = time.delta_secs().clamp(0.0, FRAME);
    (!is_frozen).then_some(if is_slow { dt * 0.25 } else { dt })
}

/// `MapController.DamageGroundLocal`. True when it struck a block.
pub fn dig(
    commands: &mut Commands,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    at: Vec2,
) -> bool {
    let mut strikes = false;
    let cells = |at: f32| cell_of(at - DIG_REACH).max(0)..=cell_of(at + DIG_REACH);
    for row in cells(at.y) {
        for col in cells(at.x) {
            let block = Vec2::new(col as f32, row as f32) * TILE;
            if block.distance(at) <= DIG_REACH && grid.is_solid(col, row) {
                let (col, row) = (col as usize, row as usize);
                strikes |= damage_single_cell(commands, grid, fb, col, row, block, DIG_DAMAGE);
            }
        }
    }
    strikes
}

/// A blow of an enemy that strikes the hero for sure.
pub fn strike_hero(
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    feet: Vec2,
    damage: i32,
) {
    if let Some(booms) = enemy_booms.as_deref_mut() {
        booms.write(EnemyExplosion {
            pos: feet + Vec2::new(0.0, 9.5),
            radius: 1.0,
            damage,
        });
    }
}

/// A blow of a worm to all those who `is_near`, by the kind (the hero is as big
/// as a soldier) and the feet. True when it struck somebody.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn strike_all(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<&DoodadSprites>,
    mooks: &mut Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    hero: Option<Vec2>,
    (damage, force): (i32, Vec2),
    is_near: impl Fn(MookKind, Vec2) -> bool,
) -> bool {
    let mut strikes = false;
    for (entity, mut mook, mut ex, tf) in mooks.iter_mut() {
        if mook.alive && is_near(ex.kind, feet_of(tf, ex.kind.frame_dims().2)) {
            strikes = true;
            let victim = (entity, &mut *mook, &mut *ex, tf);
            batter_mook(commands, fb, enemy_booms, sprites, victim, damage, force);
        }
    }
    if let Some(feet) = hero
        && is_near(MookKind::Regular, feet)
    {
        strikes = true;
        strike_hero(enemy_booms, feet, damage);
    }
    strikes
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn leap_flame_worms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    mut worms: Query<(Entity, &mut FlameWorm)>,
    mut parts: Query<
        (&mut Transform, &mut Sprite),
        (
            With<WormPart>,
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    shots: Query<(Entity, &Bullet, &Transform), Without<StrikeBox>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let hero = hero.feet();
    let mut bodies = vec![];
    for (entity, mut worm) in &mut worms {
        if worm.time == 0.0 {
            emit_sfx(&mut fb.sfx, Sfx::FlameWormScream);
        }
        let frame = (worm.time / FRAME) as usize % FALL_SPEED.len();
        worm.time += dt;
        worm.at += dt
            * if worm.at > worm.arc {
                FALL_SPEED[frame]
            } else {
                ARC_SPEED
            };
        while worm.gone <= PIECES && worm.index(worm.gone) >= worm.end {
            commands.entity(worm.parts[worm.gone]).try_despawn();
            let index = worm.index(worm.gone);
            burst_into_flames(&mut fb, worm.point(index), 8, index);
            worm.gone += 1;
        }
        if worm.gone > PIECES {
            commands.entity(entity).try_despawn();
            continue;
        }
        if let Some(shake) = fb.shake.as_deref_mut() {
            shake.trauma = shake.trauma.max(SHAKE);
        }
        for part in worm.gone..=PIECES {
            if let Ok((mut tf, mut sprite)) = parts.get_mut(worm.parts[part]) {
                *tf = worm.place(part);
                if part == 0 {
                    sprite.rect = Some(frame_rect(frame, 0, 64.0));
                }
                bodies.push(tf.translation.truncate());
            }
        }

        worm.flame += dt;
        while worm.flame > FLAME_TIME {
            worm.flame -= FLAME_TIME;
            for part in (worm.gone.max(1)..=PIECES).filter(|part| part % 2 == 1) {
                // The others wait out of sight.
                if worm.index(part) > 0.0 {
                    let seed = worm.time + worm.flame + part as f32;
                    let spread = Vec2::new(chance(seed), chance(seed + 0.5)) * 2.0 - 1.0;
                    let pos = worm.point(worm.index(part)) + spread * FLAME_SPREAD;
                    emit_vfx(&mut fb.vfx, VfxEvent::BackFlame { pos });
                }
            }
        }

        worm.bite += dt;
        if worm.bite <= FRAME || worm.at > worm.end - 6.0 * GAP {
            continue;
        }
        worm.bite -= FRAME;
        let [ground, prey, ahead] = [40.0, 50.0, 60.0].map(|way| worm.point(worm.at + way));
        let force = (ahead - ground) * 3.0;
        if dig(&mut commands, &mut grid, &mut fb, ground) && ground.y < worm.low {
            // `wormDisappearPoint`: 4 pieces, and the head hides after 6 more.
            worm.end = worm.at + 10.0 * GAP;
            worm.low = f32::MIN;
            burst_into_flames(&mut fb, ground, 10, worm.at);
        }
        strike_all(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            &mut mooks,
            hero,
            (CRUSH_DAMAGE, force),
            |kind, feet| {
                let reach = Vec2::splat(CRUSH_REACH);
                unit_in_reach(prey, reach, feet, kind.unit_size())
            },
        );
    }
    for (shot, bullet, tf) in &shots {
        let pos = tf.translation.truncate();
        if bodies.iter().any(|body| body.distance(pos) < THICKNESS) {
            end_shot(
                &mut commands,
                &mut fb.sfx,
                &mut fb.vfx,
                shot,
                &bullet.def,
                pos,
            );
        }
    }
}

/// `EffectsController.CreateFire` within 25.6 px.
fn burst_into_flames(fb: &mut PlayerFeedback, at: Vec2, count: usize, seed: f32) {
    for flame in 0..count {
        let seed = seed + flame as f32;
        let way = Vec2::from_angle(chance(seed) * 2.0 * PI) * chance(seed + 0.5).sqrt();
        let pos = at + way * 25.6;
        emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos });
    }
}
