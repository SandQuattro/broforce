//! The skinless mook on the back of the hero (`SkinnedMook.RunJumpOnBack`), and
//! the enemies that the hero throws (`TestVanDammeAnim.ThrowBackMook`).

use super::movement::frame_rect;
use super::*;
use crate::dogs::{Feast, Growing};
use crate::doodads::{
    DoodadSprites, MOOK_HALF, Mook, MookExtra, MookGun, MookKind, ThrownMook, back_flying_cell,
    disarm_shield, feet_of, spawn_mook_corpse,
};
use crate::gore;
use crate::hanging::Strung;
use crate::terrain::move_and_collide;
use crate::undead::Rising;
use crate::undead_bomber::Fuse;
use crate::warlock::Lifted;

/// `skinnedMookOnMyBack`: how much of every step is left to the hero.
const LADEN_STEP: f32 = 0.95;
/// Frame 2 of `AnimateMeleeCommon`, on which the melee button is still down.
const GRIP_TIME: f32 = 0.133;
const THROW_FRAME_TIME: f32 = 0.0334;
/// `SetHeldObjectPos` of the frames 1 to 4 of the throw. The height counts by
/// half.
const HELD_AT: [Vec2; 4] = [
    Vec2::new(-8.0, 7.0),
    Vec2::new(-8.0, 15.0),
    Vec2::new(-3.0, 20.0),
    Vec2::new(7.0, 18.0),
];
const RELEASE_FRAME: usize = 4;
const LAST_THROW_FRAME: usize = 7;
const MURMUR_PAUSE: f32 = 0.6;
/// `Unit.zOffset` puts the enemies behind the heroes, and `SetHeldObjectPos`
/// puts a held one in front.
const Z_ON_BACK: f32 = Z_PLAYER - 0.2;
const Z_IN_HANDS: f32 = Z_PLAYER + 0.2;

/// The hero's side of it (`TestVanDammeAnim.skinnedMookOnMyBack`).
#[derive(Default)]
pub struct Rider {
    pub mook: Option<Entity>,
    /// `heldMook`: the hero holds him in his hands to throw him.
    pub(super) held: bool,
    /// `nearbyMook`: he stood in front of the hero when the melee began.
    pub(super) near: Option<Entity>,
    /// Time since the press of the melee button that is still held.
    grip: Option<f32>,
    /// Time since the start of `AnimateThrowingHeldObject`.
    throw: Option<f32>,
}

impl Rider {
    /// The part of a step that is left to the hero.
    pub(super) fn step_scale(&self) -> f32 {
        if self.mook.is_some() { LADEN_STEP } else { 1.0 }
    }

    pub(super) fn throw_frame(&self) -> Option<usize> {
        self.throw
            .map(|time| 1 + (time / THROW_FRAME_TIME) as usize)
    }

    /// `ThrowBackMook`: he takes the mook from his back into his hands.
    pub(super) fn hold(&mut self) {
        self.held = true;
        self.throw = Some(0.0);
    }

    fn let_go(&mut self) {
        self.mook = None;
        self.held = false;
    }

    /// A press of the melee button without a melee: the hands are full, or bro
    /// `id` throws the mook at once (`TheBrofessional.StartCustomMelee`).
    pub(super) fn takes_press(&mut self, id: usize) -> bool {
        if self.mook.is_some() && !self.held && id == 29 {
            self.hold();
        }
        self.held
    }
}

/// `AnimateMeleeCommon` and `AnimateThrowingHeldObject`: a melee whose button
/// stays down turns into a throw.
pub(super) fn step_throw(
    id: usize,
    b: &mut ActiveSpecialBuffs,
    melee: Option<&mut PlayerMelee>,
    input: &PlayerInput,
    t: f32,
) {
    if let Some(time) = &mut b.rider.throw {
        *time += t;
        if b.rider.throw_frame() >= Some(LAST_THROW_FRAME) {
            b.rider.throw = None;
        }
        return;
    }
    let swings = melee.as_deref().is_some_and(|m| m.timer > 0.0) || bros::melee_running(id, b);
    if input.melee_just_pressed || !swings || !input.melee_held {
        b.rider.near = None;
        b.rider.grip = (swings && input.melee_held).then_some(0.0);
        return;
    }
    let Some(grip) = &mut b.rider.grip else {
        return;
    };
    *grip += t;
    if *grip <= GRIP_TIME {
        return;
    }
    b.rider.grip = None;
    b.rider.mook = b.rider.mook.or(b.rider.near.take());
    if b.rider.mook.is_some() {
        bros::cancel_melee(id, b);
        if let Some(m) = melee {
            m.timer = 0.0;
        }
        b.rider.hold();
    }
}

/// `SetupThrownMookVelocity`.
fn throw_velocity(id: usize, player: &Player) -> Vec2 {
    let vel = Vec2::new(player.facing * 210.0, 120.0) + player.vel * Vec2::new(0.2, 0.3);
    if id == 2 {
        // `BaBroracus`.
        vel * Vec2::new(1.5, 1.2)
    } else {
        vel
    }
}

/// A mook on the back or in the hands of the hero. He has no [`Mook`]
/// meanwhile: no attack of the hero finds him.
#[derive(Component)]
pub struct OnBack {
    mook: Mook,
    /// His own depth, for the time after the ride.
    z: f32,
    /// The force of the enemy shot or blast that has killed him.
    killed_by: Option<Vec2>,
    /// The hero stood on the ground in the last frame.
    grounded: bool,
    since_murmur: f32,
}

impl OnBack {
    #[cfg(test)]
    pub fn gun(&self) -> Entity {
        self.mook.gun
    }

    pub fn kill(&mut self, force: Vec2) {
        self.killed_by = Some(force);
    }
}

fn take(
    commands: &mut Commands,
    guns: &mut Query<&mut Visibility, With<MookGun>>,
    hero: &Player,
    (entity, mook, tf): (Entity, &Mook, &Transform),
) {
    let back = OnBack {
        mook: mook.clone(),
        z: tf.translation.z,
        killed_by: None,
        grounded: hero.grounded,
        since_murmur: 0.0,
    };
    let mut unit = commands.entity(entity);
    unit.remove::<(Mook, ThrownMook, Strung, Feast)>()
        .insert(back);
    if let Ok(mut gun) = guns.get_mut(mook.gun) {
        *gun = Visibility::Hidden;
    }
}

/// `Map.GetNearbyMook`: the nearest enemy up to 18 px in front of the hero and
/// up to 12 px behind his back.
fn find_near<'a>(
    hero_feet: Vec2,
    facing: f32,
    mooks: impl Iterator<Item = (Entity, &'a Mook, &'a MookExtra, &'a Transform)>,
) -> Option<Entity> {
    let from = hero_feet - Vec2::new(12.0 * facing, 0.0);
    mooks
        .filter_map(|(entity, mook, extra, tf)| {
            let gap = feet_of(tf, extra.kind.frame_dims().2) - from;
            let reached = gap.x * facing >= 0.0 && gap.abs().cmple(Vec2::new(30.0, 12.0)).all();
            let distance = gap.x.abs() + gap.y.abs();
            (mook.alive && reached).then_some((distance, entity, extra.kind))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .filter(|(.., kind)| kind.can_be_thrown())
        .map(|(_, entity, _)| entity)
}

/// `SkinnedMook.RunJumpOnBack`: a skinless mook jumps on the back of the hero
/// who faces him, and rides there until he is thrown off or one of them dies.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rider(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    active_bro: Option<Res<ActiveBroDef>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    sprites: Res<PlayerSprites>,
    mut fb: PlayerFeedback,
    hero: Query<(
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mooks: Query<
        (Entity, &Mook, &MookExtra, &Transform, Has<ThrownMook>),
        (Without<Rising>, Without<Growing>, Without<Lifted>),
    >,
    mut riders: Query<
        (
            Entity,
            &mut OnBack,
            &mut MookExtra,
            &mut Transform,
            &mut Sprite,
        ),
        (Without<Mook>, Without<Player>),
    >,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
    {
        return;
    }
    let (Some(buffs), Ok((player, hero_tf, intro, life))) =
        (fb.buffs.as_deref_mut(), hero.single())
    else {
        return;
    };
    let rider = &mut buffs.rider;
    let hero_feet = hero_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let hero_lives = !life.is_some_and(|l| l.dead);
    let id = active_bro.as_ref().map_or(0, |a| a.0.id);
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    if let Some(entity) = rider.mook.filter(|&mook| !riders.contains(mook)) {
        match mooks.get(entity) {
            Ok((_, mook, _, tf, _)) if rider.held => {
                take(&mut commands, &mut guns, player, (entity, mook, tf))
            }
            _ => rider.let_go(),
        }
    }
    if let (Some(bro), Some(mook), Some(0.0)) = (&active_bro, rider.mook, rider.throw) {
        let found = mooks.get(mook).map(|(_, _, extra, tf, _)| (extra, tf));
        let found = found.or_else(|_| riders.get(mook).map(|(_, _, extra, tf, _)| (extra, tf)));
        if let Ok((extra, tf)) = found {
            let feet = feet_of(tf, extra.kind.frame_dims().2);
            let center = tf.translation.truncate();
            bros::macbrover::stick_to_thrown(&mut commands, &bro.0, &sprites, (mook, center, feet));
        }
    }
    if rider.grip == Some(0.0) && rider.mook.is_none() && id != 29 {
        let all = mooks
            .iter()
            .map(|(e, mook, extra, tf, _)| (e, mook, extra, tf));
        rider.near = find_near(hero_feet, player.facing, all);
    }

    for (entity, mut back, mut extra, mut tf, mut sprite) in &mut riders {
        if let Some(force) = back.killed_by {
            let pos = tf.translation.truncate();
            commands.entity(entity).despawn();
            commands.entity(back.mook.gun).try_despawn();
            let sprites = doodad_sprites.as_deref();
            spawn_mook_corpse(
                &mut commands,
                sprites,
                pos,
                force,
                player.facing,
                extra.kind,
                None,
            );
            emit_sfx(&mut fb.sfx, Sfx::MookDeath);
            emit_sfx(&mut fb.sfx, Sfx::GibSplat);
            let feet = feet_of(&tf, extra.kind.frame_dims().2);
            gore::bleed(&mut fb.vfx, extra.kind, feet, force);
            continue;
        }

        let dir = player.facing;
        let rides = hero_lives && rider.mook == Some(entity);
        let held = rider.held && rider.mook == Some(entity);
        let in_hands = rider.throw_frame().filter(|_| held);
        let (offset, cell, side) = if let Some(frame) = in_hands {
            let at = HELD_AT[frame.min(RELEASE_FRAME) - 1];
            let offset = Vec2::new(at.x * dir, at.y * 0.5);
            let (col, row) = back_flying_cell(at);
            // `AlienFaceHugger.SetBackFlyingFrame`.
            let row = row - usize::from(extra.kind == MookKind::AlienFaceHugger);
            (offset, (col, row), dir * at.x.signum())
        } else {
            let bounce = match player.action {
                Action::Air if player.vel.y > 50.0 => -1.0,
                Action::Air if player.vel.y < -50.0 => 1.0,
                action if action.is_run() || action == Action::DuckRun => {
                    ((player.frame + 1).rem_euclid(4) / 2) as f32
                }
                _ => 0.0,
            };
            (Vec2::new(-5.0 * dir, 2.0 + bounce), (12, 1), dir)
        };
        let leaves = if !rides {
            // `ReleaseHeldObject` of a dead hero drops him behind.
            let dropped = Vec2::new(-2.0 * player.vel.x, 80.0);
            Some(in_hands.map_or(player.vel, |_| dropped))
        } else if in_hands >= Some(RELEASE_FRAME) {
            Some(throw_velocity(id, player))
        } else {
            None
        };
        let mut feet = hero_feet + offset;
        let mut z = if in_hands.is_some() {
            Z_IN_HANDS
        } else {
            Z_ON_BACK
        };
        if let Some(vel) = leaves {
            feet = move_and_collide(&grid, hero_feet, MOOK_HALF, offset).0;
            z = back.z;
            extra.was_grounded = false;
            extra.fall_start_y = feet.y;
            let mut mook = Mook {
                vel,
                facing: side,
                grounded: false,
                frame: 0,
                ..back.mook.clone()
            };
            let at = tf.translation.truncate();
            if in_hands.is_some() {
                // `Mook.ThrowMook`.
                extra.dance = 0.0;
                if extra.kind == MookKind::Suicide {
                    extra.mind.light_fuse();
                }
                if extra.has_shield {
                    disarm_shield(&mut mook, &mut extra, at, &mut fb.sfx, &mut fb.vfx);
                }
                if let Some(canopy) = extra.parachute.take() {
                    commands.entity(canopy).try_despawn();
                }
            }
            if in_hands.is_some() && extra.kind == MookKind::AlienMelter {
                // `AlienMelter.ThrowMook`: he is dead already.
                commands.entity(entity).despawn();
                commands.entity(mook.gun).try_despawn();
                let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
                let sprites = doodad_sprites.as_deref();
                let kind = extra.kind;
                let body = spawn_mook_corpse(&mut commands, sprites, at, vel, side, kind, None);
                if let Some(body) = body {
                    commands.entity(body).insert(Fuse::of_thrown_melter());
                }
                rider.let_go();
                continue;
            }
            let mut freed = commands.entity(entity);
            freed.remove::<OnBack>().insert(mook);
            if in_hands.is_some() && extra.kind != MookKind::AlienFaceHugger {
                freed.insert(ThrownMook::new(vel));
            }
            if rider.mook == Some(entity) {
                rider.let_go();
            }
        }
        tf.translation = Vec3::new(feet.x, feet.y + SPRITE_OFFSET_Y, z);
        sprite.rect = Some(frame_rect(cell.0, cell.1));
        sprite.flip_x = side < 0.0;

        back.since_murmur += dt;
        let jumped = back.grounded && !player.grounded && player.vel.y > 50.0;
        if jumped && back.since_murmur > MURMUR_PAUSE {
            back.since_murmur = 0.0;
            emit_sfx(&mut fb.sfx, Sfx::SkinlessMurmur);
        }
        back.grounded = player.grounded;
    }

    let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
    if rider.mook.is_some() || !hero_lives || boarded || intro.is_some_and(|i| i.pending) {
        return;
    }
    // `Map.GetNearestHero`: in front of him, within 8x16 px.
    let jumper = mooks.iter().find(|(_, mook, extra, tf, thrown)| {
        let gap = hero_feet + Vec2::new(0.0, 6.0 + SPRITE_OFFSET_Y) - tf.translation.truncate();
        extra.kind == MookKind::Skinless
            && (mook.alive && mook.grounded && mook.stun <= 0.0 && !thrown)
            && mook.facing != player.facing
            && (gap.x >= 0.0) == (mook.facing > 0.0)
            && gap.abs().cmplt(Vec2::new(8.0, 16.0)).all()
    });
    if let Some((entity, mook, _, tf, _)) = jumper {
        rider.mook = Some(entity);
        take(&mut commands, &mut guns, player, (entity, mook, tf));
        emit_sfx(&mut fb.sfx, Sfx::SkinlessGrab);
    }
}
