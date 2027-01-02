//! The skinless mook on the back of the hero (`SkinnedMook.RunJumpOnBack`), and
//! the enemies that the hero throws (`TestVanDammeAnim.ThrowBackMook`).

use super::movement::frame_rect;
use super::*;
use crate::dogs::{Feast, Growing};
use crate::doodads::{
    DoodadSprites, MOOK_HALF, Mook, MookCorpse, MookExtra, MookGun, MookKind, PureEvil, SatanAi,
    ThrownMook, back_flying_cell, disarm_shield, feet_of, spawn_mook_corpse,
};
use crate::gore;
use crate::hanging::Strung;
use crate::spikes::Impaled;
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
    hero: PlayerSlot,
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

    pub fn hero(&self) -> PlayerSlot {
        self.hero
    }

    pub fn kill(&mut self, force: Vec2) {
        self.killed_by = Some(force);
    }
}

fn take(
    commands: &mut Commands,
    guns: &mut Query<&mut Visibility, With<MookGun>>,
    (slot, hero): (PlayerSlot, &Player),
    (entity, mook, tf): (Entity, &Mook, &Transform),
) {
    let back = OnBack {
        hero: slot,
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

/// A dead [`MookCorpse`] picked up in the hero's hands to be thrown
/// (`Map.GetNearbyMook(..., canBeDead: true)`).
#[derive(Component)]
pub struct HeldCorpse {
    hero: PlayerSlot,
    corpse: MookCorpse,
    z: f32,
}

/// Living [`PureEvil`] (Satan / MookGeneral) picked up in the hero's hands to be thrown.
#[derive(Component)]
pub struct HeldSatan {
    hero: PlayerSlot,
    evil: PureEvil,
    ai: SatanAi,
    z: f32,
}

/// `Map.GetNearbyMook`: the nearest throwable living mook, corpse, or Satan up
/// to 18 px in front of the hero and up to 12 px behind his back.
fn find_near(
    hero_feet: Vec2,
    facing: f32,
    candidates: impl Iterator<Item = (Entity, Vec2, bool)>,
) -> Option<Entity> {
    let from = hero_feet - Vec2::new(12.0 * facing, 0.0);
    candidates
        .filter_map(|(entity, feet, throwable)| {
            let gap = feet - from;
            let reached = gap.x * facing >= 0.0 && gap.abs().cmple(Vec2::new(30.0, 12.0)).all();
            let distance = gap.x.abs() + gap.y.abs();
            (throwable && reached).then_some((distance, entity))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, entity)| entity)
}

/// `SkinnedMook.RunJumpOnBack`: a skinless mook jumps on the back of the hero
/// who faces him, and rides there until he is thrown off or one of them dies.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rider(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    bros: Bros,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    heroes: Query<(
        Option<&PlayerSlot>,
        &Player,
        &Transform,
        Option<&PlayerIntro>,
        Option<&PlayerLife>,
    )>,
    mooks: Query<
        (Entity, &Mook, &MookExtra, &Transform, Has<ThrownMook>),
        (
            Without<Rising>,
            Without<Growing>,
            Without<Lifted>,
            Without<OnBack>,
            Without<HeldCorpse>,
            Without<HeldSatan>,
        ),
    >,
    corpses: Query<
        (Entity, &MookCorpse, &Transform),
        (
            Without<Strung>,
            Without<Impaled>,
            Without<Mook>,
            Without<OnBack>,
            Without<HeldCorpse>,
            Without<HeldSatan>,
            Without<Player>,
        ),
    >,
    satans: Query<
        (Entity, &PureEvil, &SatanAi, &Transform),
        (
            Without<Mook>,
            Without<MookCorpse>,
            Without<OnBack>,
            Without<HeldCorpse>,
            Without<HeldSatan>,
            Without<Player>,
        ),
    >,
    mut riders: Query<
        (
            Entity,
            &mut OnBack,
            &mut MookExtra,
            &mut Transform,
            &mut Sprite,
        ),
        (
            Without<Mook>,
            Without<MookCorpse>,
            Without<PureEvil>,
            Without<HeldCorpse>,
            Without<HeldSatan>,
            Without<Player>,
        ),
    >,
    mut held_corpses: Query<
        (Entity, &mut HeldCorpse, &mut Transform, &mut Sprite),
        (
            Without<Mook>,
            Without<MookCorpse>,
            Without<PureEvil>,
            Without<OnBack>,
            Without<HeldSatan>,
            Without<Player>,
        ),
    >,
    mut held_satans: Query<
        (Entity, &mut HeldSatan, &mut Transform, &mut Sprite),
        (
            Without<Mook>,
            Without<MookCorpse>,
            Without<PureEvil>,
            Without<OnBack>,
            Without<HeldCorpse>,
            Without<Player>,
        ),
    >,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let mut taken = Vec::new();
    for (slot, player, hero_tf, intro, life) in &heroes {
        let slot = slot_of(slot);
        let Some(buffs) = fb.buffs.as_deref_mut() else {
            return;
        };
        let rider = &mut CoopBuffs::get_mut(slot.0, buffs, fb.coop_buffs.as_deref_mut()).rider;
        let hero_feet = hero_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let hero_lives = !life.is_some_and(|l| l.dead);
        let bro = bros.def(slot);
        let id = bro.map_or(0, |bro| bro.id);
        let dt = time.delta_secs().clamp(0.0, MAX_DT);
        let carrier = |entity: Entity| {
            let rides = riders.get(entity).map(|(_, back, ..)| back.hero);
            let corpse = held_corpses.get(entity).map(|(_, held, ..)| held.hero);
            let satan = held_satans.get(entity).map(|(_, held, ..)| held.hero);
            rides.or(corpse).or(satan).ok()
        };
        if let Some(entity) = rider.mook.filter(|&entity| carrier(entity) != Some(slot)) {
            // Another hero may have been faster.
            if rider.held && carrier(entity).is_none() && !taken.contains(&entity) {
                taken.push(entity);
                if let Ok((_, mook, _, tf, _)) = mooks.get(entity) {
                    take(&mut commands, &mut guns, (slot, player), (entity, mook, tf));
                } else if let Ok((_, corpse, tf)) = corpses.get(entity) {
                    commands
                        .entity(entity)
                        .remove::<MookCorpse>()
                        .insert(HeldCorpse {
                            hero: slot,
                            corpse: corpse.clone(),
                            z: tf.translation.z,
                        });
                } else if let Ok((_, evil, ai, tf)) = satans.get(entity) {
                    commands
                        .entity(entity)
                        .remove::<(PureEvil, SatanAi)>()
                        .insert(HeldSatan {
                            hero: slot,
                            evil: evil.clone(),
                            ai: ai.clone(),
                            z: tf.translation.z,
                        });
                } else {
                    rider.let_go();
                }
            } else {
                rider.let_go();
            }
        }
        if let (Some(bro), Some(sprites), Some(mook), Some(0.0)) =
            (bro, bros.sprites(slot), rider.mook, rider.throw)
        {
            let found = mooks.get(mook).map(|(_, _, extra, tf, _)| (extra, tf));
            let found = found.or_else(|_| riders.get(mook).map(|(_, _, extra, tf, _)| (extra, tf)));
            if let Ok((extra, tf)) = found {
                let feet = feet_of(tf, extra.kind.frame_dims().2);
                let center = tf.translation.truncate();
                bros::macbrover::stick_to_thrown(
                    &mut commands,
                    &bro,
                    sprites,
                    (mook, center, feet),
                );
            }
        }
        if rider.grip == Some(0.0) && rider.mook.is_none() && id != 29 {
            let living = mooks.iter().map(|(e, mook, extra, tf, _)| {
                (
                    e,
                    feet_of(tf, extra.kind.frame_dims().2),
                    mook.alive && extra.kind.can_be_thrown(),
                )
            });
            let dead = corpses
                .iter()
                .map(|(e, corpse, tf)| (e, corpse.feet(tf), corpse.kind.can_be_thrown()));
            let evils = satans
                .iter()
                .map(|(e, evil, _, tf)| (e, feet_of(tf, SPRITE_OFFSET_Y), evil.alive));
            rider.near = find_near(hero_feet, player.facing, living.chain(dead).chain(evils));
        }

        for (entity, mut back, mut extra, mut tf, mut sprite) in &mut riders {
            if back.hero != slot {
                continue;
            }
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

        for (entity, held, mut tf, mut sprite) in &mut held_corpses {
            if held.hero != slot {
                continue;
            }
            let dir = player.facing;
            let rides = hero_lives && rider.held && rider.mook == Some(entity);
            let in_hands = rider.throw_frame().filter(|_| rides);
            let frame = in_hands.unwrap_or(1);
            let at = HELD_AT[frame.min(RELEASE_FRAME) - 1];
            let offset = Vec2::new(at.x * dir, at.y * 0.5);
            let (col, row) = back_flying_cell(at);
            let row = row - usize::from(held.corpse.kind == MookKind::AlienFaceHugger);
            let side = dir * at.x.signum();
            let leaves = if !rides {
                Some(Vec2::new(-2.0 * player.vel.x, 80.0))
            } else if in_hands >= Some(RELEASE_FRAME) {
                Some(throw_velocity(id, player))
            } else {
                None
            };
            let mut feet = hero_feet + offset;
            let mut z = Z_IN_HANDS;
            if let Some(vel) = leaves {
                feet = move_and_collide(&grid, hero_feet, MOOK_HALF, offset).0;
                z = held.z;
                let mut corpse = held.corpse.clone();
                corpse.vel = vel;
                corpse.blow = vel;
                corpse.grounded = false;
                corpse.time = 0.0;
                corpse.life = corpse.life.max(6.0);
                commands
                    .entity(entity)
                    .remove::<HeldCorpse>()
                    .insert(corpse);
                if rider.mook == Some(entity) {
                    rider.let_go();
                }
            }
            let (_, _, offset_y) = held.corpse.kind.frame_dims();
            tf.translation = Vec3::new(feet.x, feet.y + offset_y, z);
            sprite.rect = Some(frame_rect(col, row));
            sprite.flip_x = side < 0.0;
        }

        for (entity, held, mut tf, mut sprite) in &mut held_satans {
            if held.hero != slot {
                continue;
            }
            let dir = player.facing;
            let rides = hero_lives && rider.held && rider.mook == Some(entity);
            let in_hands = rider.throw_frame().filter(|_| rides);
            let frame = in_hands.unwrap_or(1);
            let at = HELD_AT[frame.min(RELEASE_FRAME) - 1];
            let offset = Vec2::new(at.x * dir, at.y * 0.5);
            let (col, row) = back_flying_cell(at);
            let side = dir * at.x.signum();
            let leaves = if !rides {
                Some(Vec2::new(-2.0 * player.vel.x, 80.0))
            } else if in_hands >= Some(RELEASE_FRAME) {
                Some(throw_velocity(id, player))
            } else {
                None
            };
            let mut feet = hero_feet + offset;
            let mut z = Z_IN_HANDS;
            if let Some(vel) = leaves {
                feet = move_and_collide(&grid, hero_feet, MOOK_HALF, offset).0;
                z = held.z;
                let mut evil = held.evil.clone();
                evil.vel_y = vel.y;
                let mut ai = held.ai.clone();
                ai.vel_x = vel.x;
                ai.facing = side;
                ai.flee_dir = if vel.x.abs() > 1.0 {
                    vel.x.signum()
                } else {
                    dir
                };
                ai.panic_timer = ai.panic_timer.max(2.0);
                ai.using_special = false;
                commands
                    .entity(entity)
                    .remove::<HeldSatan>()
                    .insert((evil, ai));
                if rider.mook == Some(entity) {
                    rider.let_go();
                }
            }
            tf.translation = Vec3::new(feet.x, feet.y + SPRITE_OFFSET_Y, z);
            sprite.rect = Some(frame_rect(col, row));
            sprite.flip_x = side < 0.0;
        }

        let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
        if rider.mook.is_some() || !hero_lives || boarded || intro.is_some_and(|i| i.pending) {
            continue;
        }
        // `Map.GetNearestHero`: in front of him, within 8x16 px.
        let jumper = mooks.iter().find(|(entity, mook, extra, tf, thrown)| {
            let gap = hero_feet + Vec2::new(0.0, 6.0 + SPRITE_OFFSET_Y) - tf.translation.truncate();
            extra.kind == MookKind::Skinless
                && !taken.contains(entity)
                && (mook.alive && mook.grounded && mook.stun <= 0.0 && !thrown)
                && mook.facing != player.facing
                && (gap.x >= 0.0) == (mook.facing > 0.0)
                && gap.abs().cmplt(Vec2::new(8.0, 16.0)).all()
        });
        if let Some((entity, mook, _, tf, _)) = jumper {
            rider.mook = Some(entity);
            taken.push(entity);
            take(&mut commands, &mut guns, (slot, player), (entity, mook, tf));
            emit_sfx(&mut fb.sfx, Sfx::SkinlessGrab);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::doodads::Shock;
    use crate::level::LevelData;

    fn rider_test_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )));
        app.init_resource::<PlayerInput>();
        app.init_resource::<ActiveSpecialBuffs>();
        app.insert_resource(PlayerSprites {
            body: Handle::default(),
            gun: Handle::default(),
            grenade: Handle::default(),
            projectile: None,
            special: None,
            alt_body: None,
            alt_gun: None,
            alt_special: None,
            indicator: Handle::default(),
            extra: Vec::new(),
        });
        let mut raw_terrain = vec![vec![0u8; 20]; 12];
        raw_terrain[0].fill(1);
        raw_terrain[1].fill(1);
        let level = LevelData {
            width: 20,
            height: 12,
            raw_back: vec![vec![0u8; 20]; 12],
            raw_terrain,
            ..Default::default()
        };
        app.insert_resource(TerrainGrid::from_level(&level));
        let feet = Vec2::new(64.0, 24.0);
        app.world_mut().spawn((
            Player::standing(feet),
            PlayerLife::default(),
            PlayerMelee::default(),
            Parachute::default(),
            Sprite::default(),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, Z_PLAYER),
        ));
        app.add_systems(Update, (update_player, update_rider).chain());
        app
    }

    #[test]
    fn held_melee_picks_up_and_throws_corpse() {
        let mut app = rider_test_app();
        let corpse_feet = Vec2::new(72.0, 24.0);
        let corpse = app
            .world_mut()
            .spawn((
                MookCorpse {
                    kind: MookKind::Regular,
                    headless: false,
                    hp: 0,
                    vel: Vec2::ZERO,
                    blow: Vec2::ZERO,
                    life: 10.0,
                    grounded: true,
                    time: 1.0,
                    is_hurt: false,
                    shock: Shock::default(),
                },
                Sprite::default(),
                Transform::from_xyz(corpse_feet.x, corpse_feet.y + SPRITE_OFFSET_Y, -91.0),
            ))
            .id();

        // Press and hold melee next to the corpse.
        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.melee_just_pressed = true;
            inp.melee_held = true;
        }
        app.update();
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .melee_just_pressed = false;
        let mut was_held = false;
        for _ in 0..24 {
            app.update();
            if app.world().get::<HeldCorpse>(corpse).is_some() {
                was_held = true;
            }
        }
        assert!(
            was_held,
            "corpse must enter HeldCorpse while hero winds up throw"
        );
        let thrown = app
            .world()
            .get::<MookCorpse>(corpse)
            .expect("corpse must be restored after release");
        assert!(
            thrown.vel.x > 150.0,
            "thrown corpse must launch forward, got {:?}",
            thrown.vel
        );
        assert!(
            thrown.vel.y > 80.0,
            "thrown corpse must launch upward, got {:?}",
            thrown.vel
        );
        assert!(!thrown.grounded);
    }

    #[test]
    fn held_melee_picks_up_and_throws_satan() {
        let mut app = rider_test_app();
        let satan_feet = Vec2::new(72.0, 24.0);
        let satan = app
            .world_mut()
            .spawn((
                PureEvil {
                    health: 1,
                    alive: true,
                    vel_y: 0.0,
                    anim_counter: 0.0,
                },
                SatanAi::new(satan_feet.x),
                Sprite::default(),
                Transform::from_xyz(satan_feet.x, satan_feet.y + SPRITE_OFFSET_Y, -91.0),
            ))
            .id();

        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.melee_just_pressed = true;
            inp.melee_held = true;
        }
        app.update();
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .melee_just_pressed = false;
        let mut was_held = false;
        for _ in 0..24 {
            app.update();
            if app.world().get::<HeldSatan>(satan).is_some() {
                was_held = true;
            }
        }
        assert!(
            was_held,
            "Satan must enter HeldSatan while hero winds up throw"
        );
        let evil = app
            .world()
            .get::<PureEvil>(satan)
            .expect("PureEvil must be restored on throw release");
        let ai = app
            .world()
            .get::<SatanAi>(satan)
            .expect("SatanAi must be restored on throw release");
        assert!(
            ai.vel_x > 150.0,
            "thrown Satan must launch forward, got {}",
            ai.vel_x
        );
        assert!(
            evil.vel_y > 80.0,
            "thrown Satan must launch upward, got {}",
            evil.vel_y
        );
        assert!(ai.panic_timer >= 1.9, "thrown Satan must panic on release");
    }
}
