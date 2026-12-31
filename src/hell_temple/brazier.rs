//! Hanging `Brazier` (`DoodadType.HangingDoodads = 29`, `variation = 1`, `BrazierBlock.cs`)
//! and `Hell Chandelier 1` chain anchor (`DoodadType.Boulder = 63`, `variation = 4`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::chains::{Bouncy, Chain, ChainLink};
use crate::doodads::{
    Blaze, DoodadSprites, EnemyBullet, EnemyClock, Mook, MookExtra, MookKind, crush, feet_of,
    unit_in_reach,
};
use crate::flame_worm::{CRUSH_DAMAGE, strike_hero};
use crate::hanging::{cell_of, is_frozen};
use crate::hell_air::Emitter;
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::vfx::{VfxEvent, emit_vfx};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum BrazierMotion {
    Hangs,
    Shakes(f32),
    Falls(f32),
    Gone,
}

/// `Brazier` (`BrazierBlock.cs`, `hangingDoodads[1]` in Hell): 1×1 burning hanging pot
/// suspended by a `ChainAnchor` + `Bouncy`. When its chain snaps or it takes fatal
/// damage, it falls and bursts into a `40 px` fire blast that burns units and ground.
#[derive(Component)]
pub struct Brazier {
    pub pos: Vec2,
    pub cell: (i32, i32),
    pub hp: i32,
    pub lit: bool,
    pub(super) motion: BrazierMotion,
    pub(super) chain: Chain,
    pub(super) bouncy: Bouncy,
}

impl Brazier {
    pub fn is_whole(&self) -> bool {
        self.motion != BrazierMotion::Gone
    }

    pub(super) fn let_go(&mut self) {
        if self.motion == BrazierMotion::Hangs {
            self.motion = BrazierMotion::Shakes(BRAZIER_SHAKE_TIME);
        }
        self.chain.let_go();
    }
}

/// `ChainAnchor` + `Bouncy` attachment for `Hell Chandelier 1` (`Boulder(4)` in Hell),
/// keeping its 3×1 `WideCrate` suspended until its chain breaks or is stepped on 3 times.
#[derive(Component)]
pub struct ChandelierChain {
    pub doodad: usize,
    pub col: usize,
    pub row: usize,
    pub pos: Vec2,
    pub released: bool,
    pub(super) chain: Chain,
    pub(super) bouncy: Bouncy,
}

/// Updates hanging `Brazier`s (`BrazierBlock.cs`): chain/bouncy strain, flame sparks,
/// blood extinguishing, falling crush, and `40 px` fire explosion on impact or break.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_braziers(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    input: Option<Res<PlayerInput>>,
    mut last_hero: Local<(bool, f32)>,
    mut grid: ResMut<TerrainGrid>,
    mut hits: TempleHits,
    mut fb: TempleFeedback,
    hero: Query<(
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mut shots: Query<
        (&mut Bullet, &Transform, Option<&StrikeBox>),
        (Without<Brazier>, Without<ChainLink>),
    >,
    enemy_shots: Query<(&EnemyBullet, &Transform), (Without<Brazier>, Without<ChainLink>)>,
    mut mooks: Query<
        (Entity, &mut Mook, Option<&mut MookExtra>, &Transform),
        (Without<Brazier>, Without<Player>, Without<ChainLink>),
    >,
    mut braziers: Query<
        (Entity, &mut Brazier, &mut Transform, &mut Visibility),
        (Without<ChainLink>, Without<Player>),
    >,
    mut links: ParamSet<(
        Query<&mut Sprite, With<ChainLink>>,
        Query<&mut Transform, (With<ChainLink>, Without<Player>)>,
    )>,
) {
    if braziers.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let (blasts, doodad_blows) = hits.collect(&mut fb);

    // Blood hitting a brazier extinguishes its flame (`BrazierBlock.Bloody`).
    let stains: Vec<(i32, i32)> = fb
        .vfx
        .p0()
        .read()
        .filter_map(|&ev| match ev {
            VfxEvent::StainBlock { cell, .. } => Some(cell),
            _ => None,
        })
        .collect();
    for cell in stains {
        for (ent, mut b, _, _) in &mut braziers {
            if b.cell == cell && b.lit {
                b.lit = false;
                commands.entity(ent).remove::<Emitter>();
            }
        }
    }

    // Hero stepping / clinging / bumping triggers `Bouncy.StepOn`.
    let present = |intro: Option<&PlayerIntro>, life: Option<&PlayerLife>| {
        !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
    };
    for (idx, (player, tf, intro, life)) in hero.iter().enumerate() {
        let landed = if idx == 0 {
            let (stood, speed) =
                std::mem::replace(&mut *last_hero, (player.grounded, player.vel.y));
            player.grounded && !stood && speed < -50.0
        } else {
            player.grounded && player.vel.y < -50.0
        };
        let holds_up = input
            .as_deref()
            .is_some_and(|i| i.jump_held || i.move_y > 0.0);
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if present(intro, life) {
            let mut link_sprites = links.p0();
            for (_, mut b, _, _) in &mut braziers {
                if b.is_whole()
                    && strains_box((b.pos, Vec2::splat(8.0)), player, feet, landed, holds_up)
                {
                    let Brazier { chain, bouncy, .. } = &mut *b;
                    bouncy.step(std::slice::from_mut(chain), &mut link_sprites, &mut fb.sfx);
                }
            }
        }
    }

    // Bullets / explosions / blows hitting brazier body or chain.
    let way = |from: Vec2, vel: Vec2| {
        let steps = (vel.length() * dt / 4.0).ceil().max(1.0);
        let mut path = Vec::new();
        for i in 0..=steps as usize {
            let at = from + vel * dt * (i as f32 / steps);
            path.push(at);
            if collides_solid_centered(&grid, at, Vec2::splat(3.0)) {
                break;
            }
        }
        path
    };
    let mut hit = |path: &[Vec2], reach: Vec2, damage: i32| -> bool {
        let near = |center: Vec2, half: Vec2| {
            path.iter()
                .any(|at| (*at - center).abs().cmplt(half + reach).all())
        };
        let mut stopped = false;
        for (_, mut b, _, _) in &mut braziers {
            b.chain.strike(near);
            if b.is_whole() && near(b.pos, Vec2::splat(8.0)) {
                stopped |= matches!(b.motion, BrazierMotion::Falls(_));
                b.hp -= damage;
                if b.hp > 0 {
                    b.let_go();
                }
            }
        }
        stopped
    };
    for (pos, radius, damage) in blasts {
        hit(&[pos], Vec2::splat(radius), damage);
    }
    for at in doodad_blows {
        hit(&[at], Vec2::splat(DoodadBlow::REACH), DoodadBlow::DAMAGE);
    }
    for (mut shot, tf, strike) in &mut shots {
        if spares_doodads(&shot.def, strike) {
            continue;
        }
        let from = tf.translation.truncate();
        if let Some(strike) = strike {
            hit(&[from], strike.half, shot.def.damage.min(MELEE_DAMAGE));
        } else if shot.def.sprite.is_none() {
            hit(
                &way(from, shot.vel),
                Vec2::splat(10.0),
                shot.def.damage.min(MELEE_DAMAGE),
            );
        } else if hit(
            &way(from, shot.vel),
            Vec2::splat(SHOT_REACH),
            shot.def.damage,
        ) {
            shot.life = shot.life.min(dt * 2.0);
        }
    }
    for (shot, tf) in &enemy_shots {
        hit(
            &way(tf.translation.truncate(), shot.vel),
            Vec2::splat(SHOT_REACH),
            1,
        );
    }

    let chain_sheet = sprites
        .as_ref()
        .map(|s| s.chain.clone())
        .unwrap_or_default();
    let hero_feet = hero.iter().find_map(|(_, tf, intro, life)| {
        present(intro, life).then(|| feet_of(tf, SPRITE_OFFSET_Y))
    });

    let mut link_tfs = links.p1();
    for (entity, mut b, mut tf, mut vis) in &mut braziers {
        let lift = b.bouncy.lift(dt);
        if b.chain
            .update(&mut commands, &chain_sheet, &grid, &mut link_tfs, lift, dt)
        {
            b.let_go();
        }

        let mut burst = b.is_whole() && b.hp <= 0;
        let mut sway = 0.0;
        match &mut b.motion {
            BrazierMotion::Hangs => {}
            BrazierMotion::Shakes(left) => {
                *left -= dt;
                sway = (*left * 60.0).sin() * 1.5;
                if *left <= 0.0 {
                    grid.caged.remove(&b.cell);
                    b.motion = BrazierMotion::Falls(0.0);
                }
            }
            BrazierMotion::Falls(vel_y) => {
                *vel_y = (*vel_y - BRAZIER_GRAVITY * dt).max(-BRAZIER_MAX_FALL);
                b.pos.y += *vel_y * dt;
                let col = cell_of(b.pos.x);
                let below_row = cell_of(b.pos.y - 8.0);
                if b.pos.y < -64.0 {
                    b.motion = BrazierMotion::Gone;
                    *vis = Visibility::Hidden;
                    commands.entity(entity).remove::<Emitter>();
                } else if grid.is_solid(col, below_row) {
                    b.pos.y = (below_row + 1) as f32 * TILE;
                    burst = true;
                } else {
                    // Crush units directly underneath while falling.
                    let below = b.pos - Vec2::new(0.0, 10.0);
                    if let Some(feet) = hero_feet
                        && unit_in_reach(
                            below,
                            Vec2::splat(6.0),
                            feet,
                            MookKind::Regular.unit_size(),
                        )
                    {
                        strike_hero(&mut fb.enemy_booms.p1(), feet, CRUSH_DAMAGE);
                    }
                    for (me, mut mook, extra, mtf) in &mut mooks {
                        if !mook.alive {
                            continue;
                        }
                        let who = crate::beheading::Victim::of(extra.as_deref());
                        let feet = feet_of(mtf, who.kind.frame_dims().2);
                        if unit_in_reach(below, Vec2::splat(6.0), feet, who.kind.unit_size()) {
                            mook.alive = false;
                            commands.entity(me).try_despawn();
                            commands.entity(mook.gun).try_despawn();
                            crush(&mut commands, &mut fb.vfx.p1(), who, feet);
                            emit_sfx(&mut fb.sfx, Sfx::MookDeath);
                            emit_sfx(&mut fb.sfx, Sfx::GibSplat);
                        }
                    }
                }
            }
            BrazierMotion::Gone => {}
        }

        if burst {
            grid.caged.remove(&b.cell);
            b.motion = BrazierMotion::Gone;
            b.lit = false;
            *vis = Visibility::Hidden;
            commands.entity(entity).remove::<Emitter>();
            b.chain.let_go();
            // `BrazierBlock.DestroyBlockInternal`: burn living units & ground within 40 px!
            let center = b.pos;
            commands.spawn(Blaze::of_mooks(BRAZIER_BURN_RADIUS * 2.0).at(center));
            for (_, mut mook, extra, mtf) in &mut mooks {
                if !mook.alive {
                    continue;
                }
                let kind = extra.as_deref().map_or(MookKind::Regular, |e| e.kind);
                let feet = feet_of(mtf, kind.frame_dims().2);
                if feet.distance(center) <= BRAZIER_BURN_RADIUS {
                    if let Some(mut ex) = extra {
                        ex.hp -= BRAZIER_FIRE_DAMAGE;
                        ex.burning = ex.burning.max(4.0);
                        if ex.hp <= 0 {
                            mook.alive = false;
                        }
                    } else {
                        mook.alive = false;
                    }
                }
            }
            if let Some(feet) = hero_feet
                && feet.distance(center) <= BRAZIER_BURN_RADIUS
            {
                strike_hero(&mut fb.enemy_booms.p1(), feet, BRAZIER_FIRE_DAMAGE);
            }
            crate::block_fires::light_blocks(&mut grid, center, BRAZIER_BURN_RADIUS);
            emit_vfx(
                &mut fb.vfx.p1(),
                VfxEvent::Explosion {
                    pos: center,
                    radius: BRAZIER_BURN_RADIUS,
                },
            );
            emit_sfx(&mut fb.sfx, Sfx::TileBreakWood);
            if let Some(shake) = fb.shake.as_deref_mut() {
                shake.add(0.2);
            }
        }

        if b.motion == BrazierMotion::Gone && b.chain.is_gone() {
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation = (b.pos + Vec2::new(sway, lift)).extend(tf.translation.z);
    }
}

/// Manages `ChainAnchor` + `Bouncy` on `Hell Chandelier 1` (`Boulder(4)` in Hell).
/// Keeps the 3×1 `WideCrate` suspended in `grid.chained_crates` until its chain snaps
/// (via shots, blasts, ceiling destruction, or 3 steps), then releases it to fall!
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_chandelier_chains(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    input: Option<Res<PlayerInput>>,
    mut last_hero: Local<(bool, f32)>,
    mut grid: ResMut<TerrainGrid>,
    mut hits: TempleHits,
    mut fb: TempleFeedback,
    hero: Query<(
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    shots: Query<(&Bullet, &Transform, Option<&StrikeBox>), Without<ChainLink>>,
    enemy_shots: Query<(&EnemyBullet, &Transform), Without<ChainLink>>,
    mut chains: Query<(Entity, &mut ChandelierChain)>,
    mut links: ParamSet<(
        Query<&mut Sprite, With<ChainLink>>,
        Query<&mut Transform, (With<ChainLink>, Without<Player>)>,
    )>,
) {
    if chains.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let (blasts, doodad_blows) = hits.collect(&mut fb);

    // Hero stepping / clinging / bumping on the 3×1 chandelier strains its chain.
    let present = |intro: Option<&PlayerIntro>, life: Option<&PlayerLife>| {
        !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
    };
    for (idx, (player, tf, intro, life)) in hero.iter().enumerate() {
        let landed = if idx == 0 {
            let (stood, speed) =
                std::mem::replace(&mut *last_hero, (player.grounded, player.vel.y));
            player.grounded && !stood && speed < -50.0
        } else {
            player.grounded && player.vel.y < -50.0
        };
        let holds_up = input
            .as_deref()
            .is_some_and(|i| i.jump_held || i.move_y > 0.0);
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        if present(intro, life) {
            let mut link_sprites = links.p0();
            for (_, mut ch) in &mut chains {
                if !ch.released {
                    let bounds = (ch.pos + Vec2::new(16.0, 0.0), Vec2::new(24.0, 8.0));
                    if strains_box(bounds, player, feet, landed, holds_up) {
                        let ChandelierChain { chain, bouncy, .. } = &mut *ch;
                        bouncy.step(std::slice::from_mut(chain), &mut link_sprites, &mut fb.sfx);
                    }
                }
            }
        }
    }

    // Bullets / explosions / blows hitting chain links snap the chandelier free.
    let mut strike_chains = |path: &[Vec2], reach: Vec2| {
        let near = |center: Vec2, half: Vec2| {
            path.iter()
                .any(|at| (*at - center).abs().cmplt(half + reach).all())
        };
        for (_, mut ch) in &mut chains {
            ch.chain.strike(near);
        }
    };
    for (pos, radius, _) in blasts {
        strike_chains(&[pos], Vec2::splat(radius));
    }
    for at in doodad_blows {
        strike_chains(&[at], Vec2::splat(DoodadBlow::REACH));
    }
    for (shot, tf, strike) in &shots {
        if spares_doodads(&shot.def, strike) {
            continue;
        }
        let from = tf.translation.truncate();
        let reach = strike.map_or(Vec2::splat(SHOT_REACH), |s| s.half);
        strike_chains(&[from, from + shot.vel * dt], reach);
    }
    for (shot, tf) in &enemy_shots {
        let from = tf.translation.truncate();
        strike_chains(&[from, from + shot.vel * dt], Vec2::splat(SHOT_REACH));
    }

    let chain_sheet = sprites
        .as_ref()
        .map(|s| s.chain.clone())
        .unwrap_or_default();
    let mut link_tfs = links.p1();
    for (entity, mut ch) in &mut chains {
        let lift = ch.bouncy.lift(dt);
        let snapped = ch
            .chain
            .update(&mut commands, &chain_sheet, &grid, &mut link_tfs, lift, dt);
        let still_stands = grid.crates.iter().any(|c| c.doodad == ch.doodad);
        if !ch.released && (snapped || !still_stands || ch.chain.is_empty()) {
            ch.released = true;
            grid.chained_crates.remove(&ch.doodad);
            if still_stands {
                grid.disturb(ch.col as i32, ch.row as i32);
            } else {
                ch.chain.let_go();
            }
        }
        if ch.released && ch.chain.is_gone() {
            commands.entity(entity).try_despawn();
        }
    }
}
