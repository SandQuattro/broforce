//! Exact `FallDamage` and `Land` fall-impact rules ported 1-to-1 from
//! `Mook.cs`, `MookBigGuy.cs`, `MookSuicide.cs`, `MookDog.cs`, `MookHellBigGuy.cs`,
//! `MookHellBoomer.cs`, `SkinnedMook.cs`, `Alien.cs`, `AlienBrute.cs`, and `Animal.cs`.
//!
//! Unlike a raw drop-height check, Broforce evaluates downward landing speed
//! (`yI < -350f`, ~3.5 tiles from rest at `g = 1100 px/s²`), applies exact
//! per-class damage instead of instant death (so high-HP units like `Grenadier`
//! and `MegaDog` survive and fall on their face), stuns `MookBigGuy` between
//! 250 and 350 px/s, detonates `MookSuicideBig` (`explodeOnLand`) above 220 px/s,
//! and spares units whose parachute was shot close to the ground.

use bevy::prelude::*;

use super::DoodadSprites;
use super::corpses::spawn_mook_corpse;
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra, trigger_suicide_detonation};
use super::thrown_mooks::{DEADLY_FALL_SPEED, ThrownMook};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::gore;
use crate::player::{EnemyExplosion, Explosion};
use crate::vfx::VfxEvent;

/// `MookBigGuy.FallDamage` stun threshold (`yI < -250f`, 0.7 s stun).
const BIG_GUY_STUN_SPEED: f32 = 250.0;
const BIG_GUY_STUN_TIME: f32 = 0.7;
/// `MookBigGuy` / `MookHellBigGuy` / `MookHellBoomer` severe gib fall threshold (`yI < -550f`).
const HEAVY_GIB_SPEED: f32 = 550.0;
/// `MookSuicide.FallDamage` (`explodeOnLand && yI < -220f`, `ZMookSuicideBigGuy`).
const SUICIDE_BIG_LAND_SPEED: f32 = 220.0;
/// `AlienBrute.Land`: `groundHeight - lastTouchedGroundHeight <= -81f` combined with `yI <= -350f`.
const ALIEN_BRUTE_LETHAL_DROP: f32 = 81.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum FallOutcome {
    /// Safe landing: no damage or stun.
    None,
    /// `MookBigGuy.FallDamage`: stun in place with 0 damage.
    Stun(f32),
    /// Immediate suicide explosion (`MookSuicideUndead.Land` while charging, or
    /// `MookSuicide.FallDamage` with `explodeOnLand`).
    Detonate,
    /// Exact fall damage subtracted from HP; survives if `hp > 0`.
    Damage { amount: i32, heavy_bounce: bool },
}

/// Pure `FallDamage(yI)` evaluation matching the original C# class hierarchy.
pub(super) fn evaluate_fall(
    kind: MookKind,
    fall_speed: f32,
    fall_drop: f32,
    hp: i32,
    has_screamed: bool,
    is_hard: bool,
    fall_count: &mut u32,
) -> FallOutcome {
    match kind {
        // `MookSuicideUndead.Land`: explodes on any landing once charging;
        // otherwise inherits `Mook.FallDamage`.
        MookKind::UndeadBomber => {
            if has_screamed {
                FallOutcome::Detonate
            } else if fall_speed > DEADLY_FALL_SPEED {
                FallOutcome::Damage {
                    amount: 5,
                    heavy_bounce: false,
                }
            } else {
                FallOutcome::None
            }
        }
        // `ZMookSuicideBigGuy`: `explodeOnLand = true` (`yI < -220f`).
        MookKind::SuicideBig => {
            if fall_speed > SUICIDE_BIG_LAND_SPEED {
                FallOutcome::Detonate
            } else {
                FallOutcome::None
            }
        }
        // `MookBigGuy.FallDamage`: stun 0.7 s at 250..=350, 30 dmg at 350..=550, 55 dmg > 550.
        MookKind::BigGuy => {
            if fall_speed > HEAVY_GIB_SPEED {
                FallOutcome::Damage {
                    amount: 55,
                    heavy_bounce: true,
                }
            } else if fall_speed > DEADLY_FALL_SPEED {
                FallOutcome::Damage {
                    amount: 30,
                    heavy_bounce: true,
                }
            } else if fall_speed > BIG_GUY_STUN_SPEED {
                FallOutcome::Stun(BIG_GUY_STUN_TIME)
            } else {
                FallOutcome::None
            }
        }
        // `MookHellBigGuy.FallDamage`: 41 dmg at 350..=550, 65 dmg > 550.
        MookKind::HellBigGuy => {
            if fall_speed > HEAVY_GIB_SPEED {
                FallOutcome::Damage {
                    amount: 65,
                    heavy_bounce: true,
                }
            } else if fall_speed > DEADLY_FALL_SPEED {
                FallOutcome::Damage {
                    amount: 41,
                    heavy_bounce: true,
                }
            } else {
                FallOutcome::None
            }
        }
        // `MookHellBoomer.FallDamage`: 30 dmg at 350..=550, 55 dmg > 550.
        MookKind::HellBoomer | MookKind::SoulCatcher => {
            if fall_speed > HEAVY_GIB_SPEED {
                FallOutcome::Damage {
                    amount: 55,
                    heavy_bounce: true,
                }
            } else if fall_speed > DEADLY_FALL_SPEED {
                FallOutcome::Damage {
                    amount: 30,
                    heavy_bounce: true,
                }
            } else {
                FallOutcome::None
            }
        }
        // `AlienBrute.Land`: lethal only when BOTH `yI <= -350f` AND drop >= 81 px.
        MookKind::AlienBrute => {
            if fall_speed >= DEADLY_FALL_SPEED && fall_drop >= ALIEN_BRUTE_LETHAL_DROP {
                FallOutcome::Damage {
                    amount: hp.max(1) + 30,
                    heavy_bounce: true,
                }
            } else {
                FallOutcome::None
            }
        }
        // `SkinnedMook.FallDamage` (> 750 px/s, unreachable) and `Alien.FallDamage`
        // (aliens only wait 0.4 s in `alien_ai` unless somersaulting/thrown).
        MookKind::Skinless
        | MookKind::AlienFaceHugger
        | MookKind::AlienXenomorph
        | MookKind::AlienMelter
        | MookKind::AlienMosquito
        | MookKind::LostSoul => FallOutcome::None,
        // `MookDog.FallDamage`: in Hard mode takes fall damage only on every 2nd fall.
        MookKind::Dog | MookKind::MegaDog | MookKind::HellDog => {
            *fall_count = fall_count.saturating_add(1);
            if is_hard && !(*fall_count).is_multiple_of(2) {
                return FallOutcome::None;
            }
            if fall_speed > DEADLY_FALL_SPEED {
                FallOutcome::Damage {
                    amount: 5,
                    heavy_bounce: false,
                }
            } else {
                FallOutcome::None
            }
        }
        // Standard `Mook.FallDamage` and `Animal.FallDamage`: 5 damage when `yI < -350f`.
        _ => {
            if fall_speed > DEADLY_FALL_SPEED {
                FallOutcome::Damage {
                    amount: 5,
                    heavy_bounce: false,
                }
            } else {
                FallOutcome::None
            }
        }
    }
}

/// Evaluates and applies landing fall damage for a living non-thrown enemy.
/// Returns `true` if the enemy died or detonated (and has been despawned).
#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_landing(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    entity: Entity,
    mook: &mut Mook,
    mut extra: Option<&mut MookExtra>,
    who: Victim,
    moved: Vec2,
    landed_with: Option<f32>,
    on_chute: bool,
    is_hard: bool,
    booms: &mut Option<ResMut<Messages<Explosion>>>,
    enemy_booms: &mut Option<ResMut<Messages<EnemyExplosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) -> bool {
    let Some(fall_speed) = landed_with.filter(|_| !on_chute) else {
        return false;
    };
    let kind = who.kind;
    let outcome = match extra.as_deref_mut() {
        Some(ex) => {
            let drop = ex.fall_start_y - moved.y;
            let screamed = ex.mind.has_screamed();
            evaluate_fall(
                kind,
                fall_speed,
                drop,
                ex.hp,
                screamed,
                is_hard,
                &mut ex.fall_count,
            )
        }
        None => {
            let mut count = 0;
            evaluate_fall(kind, fall_speed, 0.0, 1, false, is_hard, &mut count)
        }
    };

    match outcome {
        FallOutcome::None => false,
        FallOutcome::Stun(secs) => {
            mook.stun = mook.stun.max(secs);
            mook.vel.x = 0.0;
            if let Some(ex) = extra.as_deref_mut() {
                ex.dazed = ex.dazed.max(secs);
            }
            false
        }
        FallOutcome::Detonate => {
            mook.alive = false;
            if let Some(para) = extra.and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            trigger_suicide_detonation(commands, who, moved, booms, enemy_booms, sfx, vfx);
            true
        }
        FallOutcome::Damage {
            amount,
            heavy_bounce,
        } => {
            let left = if let Some(ex) = extra.as_deref_mut() {
                ex.hp -= amount;
                if ex.hp > 0 {
                    // `Mook.FallDamage`: survivor stays alive and falls on face.
                    gore::bleed(vfx, kind, moved, Vec2::new(0.0, 120.0));
                    if kind.lands_on_face() {
                        mook.vel.x = 0.0;
                        ex.mind.fall_on_face();
                        commands.entity(entity).insert(ThrownMook::fallen_on_face());
                    }
                    return false;
                }
                ex.hp
            } else {
                1 - amount
            };

            mook.alive = false;
            if let Some(para) = extra.and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();

            let vel = if heavy_bounce {
                Vec2::new(0.0, 450.0)
            } else {
                // `Mook.FallDamage`. `Death` does not touch the speed.
                Vec2::new(mook.vel.x, 0.0) + gore::thrown_by(Vec2::ZERO)
            };
            spawn_mook_corpse(
                commands,
                Some(sprites),
                moved + Vec2::new(0.0, kind.frame_dims().2),
                vel,
                mook.facing,
                who,
                Some(left),
            );
            gore::bleed(vfx, kind, moved, vel);
            emit_sfx(sfx, kind.voice(Sfx::MookDeath));
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regular_and_grenadier_take_5_damage_only_above_350_px_per_sec() {
        let mut count = 0;
        for kind in [MookKind::Regular, MookKind::Grenadier, MookKind::Bazooka] {
            assert_eq!(
                evaluate_fall(kind, 349.0, 200.0, kind.health(), false, false, &mut count),
                FallOutcome::None,
                "{kind:?} below 350 px/s must take no damage even after a huge drop (e.g. shot parachute)"
            );
            assert_eq!(
                evaluate_fall(kind, 351.0, 56.0, kind.health(), false, false, &mut count),
                FallOutcome::Damage {
                    amount: 5,
                    heavy_bounce: false,
                },
                "{kind:?} above 350 px/s takes exactly 5 damage"
            );
        }
    }

    #[test]
    fn big_guy_stuns_at_250_to_350_dies_at_350_to_550_and_gibs_above_550() {
        let mut count = 0;
        assert_eq!(
            evaluate_fall(MookKind::BigGuy, 240.0, 30.0, 25, false, false, &mut count),
            FallOutcome::None
        );
        assert_eq!(
            evaluate_fall(MookKind::BigGuy, 300.0, 45.0, 25, false, false, &mut count),
            FallOutcome::Stun(0.7)
        );
        assert_eq!(
            evaluate_fall(MookKind::BigGuy, 380.0, 70.0, 25, false, false, &mut count),
            FallOutcome::Damage {
                amount: 30,
                heavy_bounce: true,
            }
        );
        assert_eq!(
            evaluate_fall(MookKind::BigGuy, 560.0, 150.0, 25, false, false, &mut count),
            FallOutcome::Damage {
                amount: 55,
                heavy_bounce: true,
            }
        );
    }

    #[test]
    fn dog_takes_fall_damage_only_every_second_fall_in_hard_mode() {
        let mut count = 0;
        assert_eq!(
            evaluate_fall(MookKind::Dog, 380.0, 70.0, 1, false, true, &mut count),
            FallOutcome::None,
            "1st fall in hard mode is spared"
        );
        assert_eq!(
            evaluate_fall(MookKind::Dog, 380.0, 70.0, 1, false, true, &mut count),
            FallOutcome::Damage {
                amount: 5,
                heavy_bounce: false,
            },
            "2nd fall in hard mode deals 5 damage"
        );
    }

    #[test]
    fn alien_brute_needs_both_350_speed_and_81px_drop() {
        let mut count = 0;
        assert_eq!(
            evaluate_fall(
                MookKind::AlienBrute,
                380.0,
                64.0,
                100,
                false,
                false,
                &mut count
            ),
            FallOutcome::None
        );
        assert_eq!(
            evaluate_fall(
                MookKind::AlienBrute,
                320.0,
                100.0,
                100,
                false,
                false,
                &mut count
            ),
            FallOutcome::None
        );
        assert_eq!(
            evaluate_fall(
                MookKind::AlienBrute,
                380.0,
                81.0,
                100,
                false,
                false,
                &mut count
            ),
            FallOutcome::Damage {
                amount: 130,
                heavy_bounce: true,
            }
        );
    }

    fn fall_app(
        kind: MookKind,
        drop_height: f32,
        start_vy: f32,
        start_y_record: f32,
    ) -> (App, Entity) {
        let mut raw = vec![vec![0u8; 20]; 20];
        raw[0].fill(1);
        raw[1].fill(1);
        let grid = crate::terrain::TerrainGrid::from_level(&crate::level::LevelData {
            width: 20,
            height: 20,
            raw_terrain: raw,
            raw_back: vec![vec![0u8; 20]; 20],
            ..default()
        });
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .insert_resource(grid)
            .insert_resource(DoodadSprites::default())
            .init_resource::<crate::terrain::OneWayPlatforms>()
            .add_message::<Explosion>()
            .add_message::<EnemyExplosion>()
            .add_message::<Sfx>()
            .add_message::<VfxEvent>()
            .add_systems(
                Update,
                (
                    super::super::mooks::update_mooks,
                    super::super::thrown_mooks::update_thrown_mooks,
                )
                    .chain(),
            );

        let floor_top = 24.0;
        let entity = {
            let mut commands = app.world_mut().commands();
            super::super::mook_spawn::spawn_mook_entity(
                &mut commands,
                &DoodadSprites::default(),
                Vec2::new(160.0, floor_top + drop_height),
                kind,
                false,
                false,
            )
        };
        app.world_mut().flush();
        {
            let mut m = app.world_mut().get_mut::<Mook>(entity).unwrap();
            m.grounded = false;
            m.vel = Vec2::new(0.0, start_vy);
        }
        {
            let mut ex = app.world_mut().get_mut::<MookExtra>(entity).unwrap();
            ex.was_grounded = false;
            ex.fall_start_y = start_y_record;
        }
        (app, entity)
    }

    fn tick(app: &mut App, frames: usize) {
        for _ in 0..frames {
            app.world_mut()
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
            app.update();
        }
    }

    #[test]
    fn regular_survives_3_block_drop_and_shot_parachute_but_dies_from_4_block_drop() {
        // 3 blocks (48 px) -> ~325 px/s < 350 -> survives with 3 HP!
        let (mut app, e) = fall_app(MookKind::Regular, 48.0, 0.0, 72.0);
        tick(&mut app, 45);
        assert_eq!(app.world().get::<MookExtra>(e).map(|ex| ex.hp), Some(3));

        // Parachute shot 1 block above ground (fall_start_y = 600, vy = -48) -> survives!
        let (mut app, e) = fall_app(MookKind::Regular, 16.0, -48.0, 600.0);
        tick(&mut app, 30);
        assert_eq!(app.world().get::<MookExtra>(e).map(|ex| ex.hp), Some(3));

        // 4 blocks (64 px) -> ~375 px/s > 350 -> dies, leaves intact corpse (hp = -2).
        let (mut app, e) = fall_app(MookKind::Regular, 64.0, 0.0, 88.0);
        tick(&mut app, 45);
        assert!(app.world().get_entity(e).is_err());
        let corpses: Vec<i32> = app
            .world_mut()
            .query::<&super::super::corpses::MookCorpse>()
            .iter(app.world())
            .map(|c| c.hp)
            .collect();
        assert_eq!(corpses, vec![-2], "3 HP - 5 fall dmg = -2 intact corpse");
    }

    #[test]
    fn grenadier_survives_5_block_fall_falls_on_face_and_stands_back_up() {
        let (mut app, e) = fall_app(MookKind::Grenadier, 80.0, 0.0, 104.0);
        tick(&mut app, 30);
        // Must still be alive with 15 - 5 = 10 HP and lying face-down (ThrownMook)!
        assert_eq!(app.world().get::<MookExtra>(e).map(|ex| ex.hp), Some(10));
        assert!(
            app.world().get::<ThrownMook>(e).is_some(),
            "surviving Grenadier must enter FallOnFace state"
        );
        // After 1.3 s (1.0 s lying + 6 getup frames), stands back up!
        tick(&mut app, 85);
        assert_eq!(app.world().get::<MookExtra>(e).map(|ex| ex.hp), Some(10));
        assert!(
            app.world().get::<ThrownMook>(e).is_none(),
            "Grenadier must stand back up after FallOnFace"
        );
    }

    #[test]
    fn big_guy_is_stunned_at_2_5_blocks_and_killed_at_5_blocks() {
        // 2.5 blocks (40 px) -> ~296 px/s (250..=350) -> 0 dmg + Stun(0.7 s)!
        let (mut app, e) = fall_app(MookKind::BigGuy, 40.0, 0.0, 64.0);
        tick(&mut app, 20);
        assert_eq!(app.world().get::<MookExtra>(e).map(|ex| ex.hp), Some(25));
        assert!(
            app.world().get::<Mook>(e).unwrap().stun > 0.3,
            "BigGuy must be stunned for 0.7 s on 250..=350 px/s landing"
        );

        // 5 blocks (80 px) -> ~400 px/s (> 350) -> 30 dmg -> dies with hp = -5 intact corpse!
        let (mut app, e) = fall_app(MookKind::BigGuy, 80.0, 0.0, 104.0);
        tick(&mut app, 30);
        assert!(app.world().get_entity(e).is_err());
        let corpses: Vec<i32> = app
            .world_mut()
            .query::<&super::super::corpses::MookCorpse>()
            .iter(app.world())
            .map(|c| c.hp)
            .collect();
        assert_eq!(corpses, vec![-5], "25 HP - 30 fall dmg = -5 intact corpse");
    }
}
