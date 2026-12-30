//! What the shots and the blows of the hero hit.

use bevy::prelude::*;

use super::corpses::{CORPSE_LIFE, FRESH_BODY_TIME, MookCorpse, spawn_mook_corpse};
use super::fire::{Blaze, is_flame, set_alight};
use super::mook_kinds::MookKind;
use super::mooks::{Mook, MookExtra, SUICIDE_DAMAGE};
use super::pulses::disarm_shield;
use super::pure_evil::{PureEvil, SatanAi};
use super::thrown_mooks::ThrownMook;
use super::{DoodadSprites, EnemyClock, GAS_GRENADE, feet_of, rect_contains, unit_in_reach};
use crate::acid;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::{HEADSMAN, Victim, Wound, tear_head_off, wound};
use crate::boomer::Bursting;
use crate::gore;
use crate::hanging::{Strung, chance};
use crate::hearing::{Whisper, emit_whisper};
use crate::parallax::TILE;
use crate::player::bros::flame_wall::HELL_FLAME;
use crate::player::rider::OnBack;
use crate::player::{
    BOMBER_BLAST, KNIFE, Player, SPRITE_OFFSET_Y, StrikeBox, TAZER, blow_gap, end_shot,
};
use crate::terrain::{TerrainGrid, collides_solid_centered};
use crate::undead::{Undead, is_silent};
use crate::undead_bomber::Fuse;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::Credit;

/// `damagedDisableAttackTime` of `MookDog.Damage`.
const NUMB_TIME: f32 = 0.3;

/// Samples along `start..=end` (clipped by solid terrain when `affect_scenery`)
/// so fast bullets never tunnel through enemies and never hit through walls.
pub(super) fn bullet_sweep_samples(
    grid: Option<&TerrainGrid>,
    start: Vec2,
    end: Vec2,
    half: Vec2,
    affect_scenery: bool,
) -> Vec<Vec2> {
    let diff = end - start;
    let steps = ((diff.length() / 4.0).ceil() as usize).max(1);
    let mut out = Vec::with_capacity(steps + 1);
    out.push(start);
    if diff.length_squared() <= 1e-6 {
        return out;
    }
    for i in 1..=steps {
        let p = start + diff * (i as f32 / steps as f32);
        if affect_scenery
            && let Some(g) = grid
            && collides_solid_centered(g, p, half)
        {
            break;
        }
        out.push(p);
    }
    out
}

/// `DamageType.Fire`.
fn is_fire(class: &str, strike: Option<&StrikeBox>) -> bool {
    is_flame(class)
        || strike.is_some_and(|strike| {
            matches!(
                strike.tag,
                HELL_FLAME
                    | "flame_wall"
                    | "molotov"
                    | "molotov_contact"
                    | "molotov_fire"
                    | "toll_broad_fire"
                    | "air_strike"
                    | "brocketeer_blastoff"
            )
        })
}

/// How far a bullet reaches from its middle (`HitUnits` of the projectiles).
fn bullet_reach(def: &crate::assets::bro_defs::ProjectileDef) -> Vec2 {
    let size = def.size;
    match def.class {
        "BrocheteMachete" | "BroxmasSpecialKnife" | "PredabroSpear" | "ThrowingKnife" => {
            Vec2::splat(5.0)
        }
        "BulletGuidedRobrocop"
        | "BulletPredabroShoulderCannon"
        | "BulletShockWave"
        | "BulletSnakeBroskin"
        | "FlameBullet" => Vec2::splat(8.0),
        "Boomerang" => Vec2::new(size, size * 1.3),
        "Chakram" | "FlameShotgunProjectile" | "RemoteRocket" => Vec2::splat(size),
        _ => Vec2::new(size, size * 0.5),
    }
}

/// `Map.HitUnits`.
pub(super) fn bullet_strikes(at: Vec2, reach: Vec2, feet: Vec2, size: Vec2) -> bool {
    let gap = feet + Vec2::new(0.0, size.y * 0.5 + 4.0) - at;
    (gap.abs() - reach).cmplt(size).all()
}

/// Per-bullet hit list attached to `BulletShockWave` shots so each penetration
/// hits a given Mook at most once across frames without a `0.1 s` cooldown.
#[derive(Component, Default)]
pub struct ShockWaveHitList(Vec<Entity>);

/// Bullet handling for mooks and PureEvil.
#[allow(clippy::too_many_arguments)]
pub fn resolve_doodad_hits(
    mut commands: Commands,
    time: Option<Res<Time>>,
    grid: Option<Res<TerrainGrid>>,
    sprites: Option<Res<DoodadSprites>>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut whispers: Option<ResMut<Messages<Whisper>>>,
    mut booms: MessageWriter<crate::player::Explosion>,
    mut bullets: Query<
        (
            Entity,
            &mut Transform,
            &mut crate::player::Bullet,
            Option<&mut crate::player::SachelPackSticky>,
            Option<&crate::player::StrikeBox>,
            Option<&mut crate::player::ShockWaveState>,
            Option<&mut ShockWaveHitList>,
            Option<&mut crate::player::DragonPellet>,
            Option<&mut crate::player::PredabroSpearState>,
        ),
        (
            Without<Player>,
            Without<Mook>,
            Without<PureEvil>,
            Without<MookCorpse>,
        ),
    >,
    (mut mooks, mut bodies, thrown): (
        Query<
            (Entity, &mut Mook, &Transform, Option<&mut MookExtra>),
            (With<Mook>, Without<Player>),
        >,
        Query<(
            Entity,
            &mut MookCorpse,
            &Transform,
            Option<&mut Undead>,
            Option<&mut Bursting>,
            Has<Strung>,
        )>,
        Query<
            (Entity, &Transform, Has<MookCorpse>),
            (
                Or<(With<OnBack>, With<MookCorpse>)>,
                Without<crate::player::Bullet>,
            ),
        >,
    ),
    mut evils: Query<
        (Entity, &mut PureEvil, &Transform, Option<&mut SatanAi>),
        (With<PureEvil>, Without<Player>),
    >,
    mut strikes: Option<ResMut<crate::player::StrikeHits>>,
    mut credit: Credit,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    if let Some(sh) = strikes.as_deref_mut() {
        sh.hits.clear();
    }
    let dt = time
        .as_deref()
        .map(|t| t.delta_secs().clamp(0.0, 0.0334))
        .unwrap_or(0.0);
    for (
        bullet_entity,
        mut bullet_tf,
        mut bullet,
        mut sachel,
        strike_box,
        mut shock_wave,
        mut sw_hits,
        mut dragon_pellet,
        mut predabro_spear,
    ) in &mut bullets
    {
        if let Some(sticky) = sachel.as_deref_mut() {
            // `SachelPack`: either rides on its stuck Mook (`HitWalls` transform
            // follow + detach on death) or tries to stick to a living Mook in
            // flight (`TryStickToUnit` -> `StickToUnit` panic/alert), never
            // instant-killing on contact before its 1.0 s fuse expires.
            if let Some(me) = sticky.stuck_unit {
                let center = bullet_tf.translation.truncate() - sticky.stuck_local_offset;
                // The body of a thrown mook who has just died is a new entity.
                let body = |(_, tf, dead): &(Entity, &Transform, bool)| {
                    *dead && tf.translation.truncate().distance(center) < TILE
                };
                let carrier = thrown
                    .get(me)
                    .ok()
                    .or_else(|| thrown.iter().find(body).filter(|_| !mooks.contains(me)));
                if let Some((unit, tf, _)) = carrier.filter(|_| sticky.stick_to_dead) {
                    sticky.stuck_unit = Some(unit);
                    let at = tf.translation.truncate() + sticky.stuck_local_offset;
                    bullet_tf.translation = at.extend(bullet_tf.translation.z);
                } else if let Ok((_, mook, mtf, _)) = mooks.get(me)
                    && mook.alive
                {
                    let mpos = mtf.translation.truncate();
                    let sign = if mook.facing < 0.0 { -1.0 } else { 1.0 };
                    bullet_tf.translation.x = mpos.x + sticky.stuck_local_offset.x * sign;
                    bullet_tf.translation.y = mpos.y + sticky.stuck_local_offset.y;
                    bullet.vel = mook.vel;
                } else {
                    sticky.stuck_unit = None;
                    sticky.sticky_to_units = false;
                }
                continue;
            }
            if sticky.sticky_to_units {
                let p = bullet_tf.translation.truncate();
                let samples = bullet_sweep_samples(
                    grid.as_deref(),
                    p,
                    p + bullet.vel * dt,
                    Vec2::splat(2.0),
                    true,
                );
                let throw_vx = bullet.vel.x;
                'sachel_scan: for &sp in &samples {
                    for (entity, mook, tf, mut extra) in &mut mooks {
                        if !mook.alive {
                            continue;
                        }
                        let mpos = tf.translation.truncate();
                        if rect_contains(mpos - Vec2::new(0.0, 2.0), Vec2::new(10.0, 12.0), sp) {
                            let sign = if mook.facing < 0.0 { -1.0 } else { 1.0 };
                            sticky.stuck_unit = Some(entity);
                            sticky.stuck_local_offset = Vec2::new(
                                ((sp.x - mpos.x) * sign).clamp(-6.0, 6.0),
                                (sp.y - mpos.y).clamp(-8.0, 10.0),
                            );
                            bullet_tf.translation.x = mpos.x + sticky.stuck_local_offset.x * sign;
                            bullet_tf.translation.y = mpos.y + sticky.stuck_local_offset.y;
                            bullet.vel = Vec2::ZERO;
                            if let Some(ex) = extra.as_deref_mut() {
                                ex.mind.panic(false);
                                ex.panic = ex.panic.max(bullet.life + 0.25);
                                ex.panic_dir = if throw_vx.abs() > 1.0 {
                                    throw_vx.signum()
                                } else {
                                    mook.facing
                                };
                            }
                            emit_sfx(&mut sfx, Sfx::TileBreakWood);
                            let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                            emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::AlertBubble {
                                    pos: mpos + Vec2::new(0.0, 14.0),
                                },
                            );
                            break 'sachel_scan;
                        }
                    }
                }
            }
            continue;
        }
        if bullet.hit_cooldown > 0.0 || predabro_spear.as_deref().is_some_and(|s| s.stuck) {
            continue;
        }
        let p = bullet_tf.translation.truncate();
        let def = bullet.def;
        let bhalf = if let Some(sb) = strike_box {
            sb.half
        } else if def.sprite.is_none() {
            // Melee sword swing hitbox (Xebro): full 20x20 arc.
            Vec2::new(10.0, 10.0)
        } else {
            Vec2::new(
                3.0 * (def.size / 8.0) * if def.wide { 1.6 } else { 1.0 },
                2.5 * (def.size / 8.0),
            )
        };
        let samples = bullet_sweep_samples(
            grid.as_deref(),
            p,
            p + bullet.vel * dt,
            bhalf,
            def.affect_scenery,
        );
        let is_blade = strike_box.is_some() || def.sprite.is_none();
        let blow = strike_box.map_or(bullet.vel, |sb| sb.force);
        let reach = bullet_reach(&def);
        let is_shot = |feet: Vec2, size: Vec2, at: Vec2| bullet_strikes(at, reach, feet, size);
        // `Map.HitClosestUnit`: a knife and a baton take one unit, and the living
        // before the dead.
        let is_knife = strike_box.is_some_and(|sb| sb.tag == KNIFE);
        let baton = strike_box.filter(|sb| sb.tag == TAZER);
        let is_grenade = strike_box.is_some_and(|sb| sb.tag == GAS_GRENADE);
        let takes_one = is_knife || baton.is_some();
        let gap = |feet: Vec2, size: Vec2| blow_gap(grid.as_deref()?, (p, bhalf), feet, size);
        let prey = takes_one.then(|| {
            let closest = |a: &(f32, Entity), b: &(f32, Entity)| a.0.total_cmp(&b.0);
            let living = mooks.iter().filter(|(_, mook, ..)| mook.alive);
            let living = living.filter_map(|(entity, _, tf, extra)| {
                let kind = extra.map(|e| e.kind).unwrap_or_default();
                let feet = feet_of(tf, kind.frame_dims().2);
                Some((gap(feet, kind.unit_size())?, entity))
            });
            let dead = bodies.iter().filter_map(|(entity, corpse, tf, ..)| {
                Some((gap(corpse.feet(tf), corpse.kind.unit_size())?, entity))
            });
            let prey = living.min_by(closest).or_else(|| dead.min_by(closest));
            prey.map(|(_, entity)| entity)
        });
        if let (Some(baton), Some(Some(prey))) = (baton, prey) {
            // [`super::run_shocks`] does the rest.
            if let Some(sh) = strikes.as_deref_mut() {
                sh.hits.push(baton.hit(prey, p, 1));
            }
            end_shot(&mut commands, &mut sfx, &mut vfx, bullet_entity, &bullet, p);
            continue;
        }
        let is_acid = bullet.def.class == "SlimeDrop";
        let seconds = time.as_deref().map_or(0.0, |t| t.elapsed_secs());
        let mut consumed = false;
        let mut any_hit = false;
        let mut hit_pos = p;
        let mut hit_mooks: Vec<Entity> = Vec::new();
        let mut hit_evils: Vec<Entity> = Vec::new();
        for &sp in &samples {
            if consumed || predabro_spear.as_deref().is_some_and(|s| s.stuck) {
                break;
            }
            for (entity, mut mook, tf, mut extra) in &mut mooks {
                if consumed
                    || !mook.alive
                    || hit_mooks.contains(&entity)
                    || sw_hits.as_deref().is_some_and(|hl| hl.0.contains(&entity))
                    || dragon_pellet
                        .as_deref()
                        .is_some_and(|dp| dp.hit.contains(&entity))
                {
                    continue;
                }
                // `BrocheteMachete` & `BroxmasSpecialKnife` impale & drag non-heavy Mooks via `update_brochete_machetes`!
                if matches!(def.class, "BrocheteMachete" | "BroxmasSpecialKnife")
                    && !extra.as_deref().is_some_and(|e| e.kind.is_heavy())
                {
                    continue;
                }
                // `Map.DecapitateUnits`.
                if strike_box.is_some_and(|sb| sb.tag == HEADSMAN)
                    && extra.as_deref().is_some_and(|e| e.headless.is_some())
                {
                    continue;
                }
                if strike_box.is_some_and(|sb| sb.tag == HELL_FLAME)
                    && extra
                        .as_deref()
                        .is_some_and(|e| e.kind == MookKind::HellBigGuy)
                {
                    continue;
                }
                let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
                let feet = feet_of(tf, kind.frame_dims().2);
                let is_in_reach = if is_grenade {
                    unit_in_reach(sp, bhalf, feet, kind.unit_size())
                } else if is_blade {
                    let middle = tf.translation.truncate() - Vec2::new(0.0, 2.0);
                    rect_contains(middle, Vec2::new(9.0, 11.0) + bhalf, sp)
                } else {
                    is_shot(feet, kind.unit_size(), sp)
                };
                if prey.map_or(is_in_reach, |prey| prey == Some(entity)) {
                    hit_mooks.push(entity);
                    let pre_hp = extra.as_deref().map(|e| e.hp).unwrap_or(1);
                    let max_hp = kind.health().max(pre_hp);
                    let is_dragon_main =
                        dragon_pellet.is_some() && bullet.def.class == "FlameShotgunProjectile";
                    let is_fire = !is_dragon_main && is_fire(bullet.def.class, strike_box);
                    // `MookHellBoomer.Damage`.
                    let is_stabbed = pre_hp > 6
                        && extra.as_deref().is_some_and(|e| e.kind.is_boomer())
                        && is_silent(bullet.def.class, strike_box);
                    let unit_dmg = if is_dragon_main {
                        crate::player::bros::toll_broad::MAIN_UNIT_DAMAGE
                    } else {
                        bullet.def.damage.max(1)
                    } + if is_stabbed { 4 } else { 0 };
                    let wound = extra.as_deref().map_or(Wound::Body(unit_dmg), |ex| {
                        let shot = (bullet.def.class, strike_box);
                        wound(ex, shot, unit_dmg, sp.y - feet.y, seconds + sp.x)
                    });
                    let unit_dmg = match wound {
                        Wound::Body(damage) => damage,
                        Wound::Falls | Wound::Runs(_) => pre_hp,
                    };
                    // `MookRiotShield.Damage` (`MookRiotShield.cs:20-38`): frontal
                    // bullets are blocked by the shield (`shieldDamage += dmg`,
                    // metallic spark + tiny knockback) until `shieldDamage > 35`,
                    // melee/knife strike, explosion, or flanking from behind.
                    let hit_dir = if bullet.vel.x.abs() > 1.0 {
                        bullet.vel.x.signum()
                    } else if let Some(sb) = strike_box {
                        if sb.force.x.abs() > 1.0 {
                            sb.force.x.signum()
                        } else {
                            -mook.facing
                        }
                    } else {
                        -mook.facing
                    };
                    let shielded_front = extra.as_deref().is_some_and(|ex| {
                        ex.kind == MookKind::RiotShield
                            && ex.has_shield
                            && ex.panic <= 0.0
                            && hit_dir != mook.facing
                    });
                    let burnt = extra.as_deref_mut().filter(|_| is_fire);
                    let felt = burnt.map(|ex| ex.feel_fire(unit_dmg, hit_dir != mook.facing));
                    let is_kept_off = felt == Some(None);
                    let unit_dmg = felt.map_or(unit_dmg, Option::unwrap_or_default);
                    let fire_side = if blow.x >= 0.0 { 1.0 } else { -1.0 };
                    if shielded_front && !is_fire {
                        let mpos = tf.translation.truncate();
                        let disarm = if let Some(ex) = extra.as_deref_mut() {
                            ex.shield_damage += unit_dmg;
                            strike_box.is_some() && !is_grenade || ex.shield_damage > 35
                        } else {
                            false
                        };
                        if disarm && let Some(ex) = extra.as_deref_mut() {
                            disarm_shield(&mut mook, ex, mpos, &mut sfx, &mut vfx);
                            ex.mind.panic(false);
                            ex.panic = 1.4;
                            ex.panic_dir = hit_dir;
                            mook.vel.x += hit_dir * 75.0;
                            emit_sfx(&mut sfx, Sfx::MookPanic);
                        } else {
                            mook.vel.x += hit_dir * 12.0;
                            mook.vel.y = mook.vel.y.max(15.0);
                            emit_sfx(&mut sfx, Sfx::TileBreakStone);
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::BarrelSparks {
                                    pos: mpos + Vec2::new(mook.facing * 8.0, 4.0),
                                },
                            );
                        }
                        if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                            sh.hits.push(sb.hit(entity, mpos, max_hp));
                        }
                        any_hit = true;
                        hit_pos = sp;
                        consumed = true;
                        continue;
                    }
                    if is_acid
                        && !kind.is_alien()
                        && let Some(ex) = extra.as_deref_mut()
                    {
                        let enemy = (entity, &mut *mook, ex, tf);
                        let seed = seconds + sp.x;
                        let sprites = sprites.as_deref();
                        acid::cover_enemy(&mut commands, sprites, &mut vfx, enemy, blow, seed);
                    } else if is_fire && unit_dmg == 0 {
                        if !is_kept_off && let Some(ex) = extra.as_deref_mut() {
                            let unit = (&mut *mook, ex, tf.translation.truncate());
                            set_alight(unit, true, fire_side, &mut sfx, &mut vfx);
                        }
                        if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                            sh.hits.push(sb.hit(entity, feet, max_hp));
                        }
                    } else if let Wound::Runs(run) = wound
                        && let Some(ex) = extra.as_deref_mut()
                    {
                        tear_head_off(&mut vfx, &mut sfx, kind, feet, blow);
                        ex.hp = 1;
                        ex.headless = Some(run);
                        ex.suicide_armed = false;
                        if matches!(kind, MookKind::Jetpack | MookKind::JetpackBazooka)
                            && (ex.alerted_for >= 0.55 || kind == MookKind::JetpackBazooka)
                        {
                            ex.jetpack_spiral
                                .trigger_delay(super::mooks::SPIRAL_DELAY_HEADSHOT);
                        }
                        ex.panic = 2.5;
                        ex.panic_dir = match kind {
                            MookKind::Skinless
                            | MookKind::Grenadier
                            | MookKind::Suicide
                            | MookKind::SuicideBig => blow.x.signum(),
                            _ if chance(run) < 0.5 => -1.0,
                            _ => 1.0,
                        };
                        // `Knock`.
                        if is_blade && blow.y >= 100.0 {
                            let weight = if kind.is_big_guy() {
                                Vec2::new(0.05, 0.2)
                            } else if kind == MookKind::SuicideBig {
                                Vec2::splat(0.66)
                            } else {
                                Vec2::ONE
                            };
                            let limit = Vec2::new(200.0, 400.0);
                            mook.vel = (mook.vel + blow * weight).clamp(-limit, limit);
                            mook.grounded = false;
                        }
                        if blow.y > 400.0 && !kind.is_big_guy() {
                            commands.entity(entity).insert(ThrownMook::knocked());
                        }
                        credit.give(bullet_entity);
                        if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                            sh.hits.push(crate::player::StrikeHit {
                                killed: true,
                                ..sb.hit(entity, feet, max_hp)
                            });
                        }
                    } else {
                        let mpos = tf.translation.truncate();
                        let mut survived = false;
                        if let Some(ex) = extra.as_deref_mut() {
                            ex.hp -= unit_dmg;
                            survived = ex.hp > 0;
                            if matches!(wound, Wound::Falls) {
                                tear_head_off(&mut vfx, &mut sfx, kind, feet, blow);
                                ex.headless = Some(0.0);
                            }
                        }
                        let bleeds = extra.as_deref().is_none_or(|ex| ex.acid.is_none());
                        if !bleeds {
                            // Nothing but bones is left of him.
                        } else if is_blade {
                            gore::cut(&mut vfx, kind, feet, unit_dmg, blow);
                        } else if !is_fire {
                            gore::gush(&mut vfx, kind, feet, sp.y, bullet.vel);
                        }
                        let splat = if survived {
                            kind.voice(Sfx::GibSplat)
                        } else {
                            Sfx::GibSplat
                        };
                        emit_sfx(&mut sfx, splat);
                        if survived {
                            let force = strike_box.map_or(bullet.vel, |strike| strike.force);
                            let whisper = if is_silent(bullet.def.class, strike_box) {
                                Whisper::Prick(entity)
                            } else {
                                Whisper::Blow {
                                    whom: entity,
                                    by: force.x,
                                }
                            };
                            emit_whisper(&mut whispers, whisper);
                            // `MookBigGuy.Knock`: heavy resistance (`xI / 20`, `yI / 5`).
                            if kind.is_heavy() {
                                mook.vel.x = (mook.vel.x + hit_dir * 8.0).clamp(-200.0, 200.0);
                            }
                            if let Some(ex) = extra.as_deref_mut() {
                                if matches!(kind, MookKind::Jetpack | MookKind::JetpackBazooka)
                                    && ex.headless.is_none()
                                    && (is_fire || hit_dir == mook.facing)
                                {
                                    let delay = if mook.grounded {
                                        super::mooks::SPIRAL_DELAY_GROUND
                                    } else {
                                        super::mooks::SPIRAL_DELAY_AIR
                                    };
                                    ex.jetpack_spiral.trigger_delay(delay);
                                }
                                if is_blade && !is_fire {
                                    ex.numb_jaws = NUMB_TIME;
                                }
                                if is_fire {
                                    let unit = (&mut *mook, ex, mpos);
                                    set_alight(unit, true, fire_side, &mut sfx, &mut vfx);
                                } else if !is_silent(bullet.def.class, strike_box) {
                                    ex.flinch(&mut mook, unit_dmg, force.x);
                                }
                            }
                        } else {
                            mook.alive = false;
                            let who = Victim::of(extra.as_deref());
                            credit.give(bullet_entity);
                            if let Some(para) =
                                extra.as_deref_mut().and_then(|e| e.parachute.take())
                            {
                                commands.entity(para).try_despawn();
                            }
                            let silent = is_silent(bullet.def.class, strike_box);
                            let impulse = if strike_box.is_some() {
                                blow
                            } else if is_dragon_main {
                                Vec2::new(
                                    bullet.vel.x,
                                    crate::player::bros::toll_broad::MAIN_KNOCK_Y,
                                )
                            } else if is_blade {
                                Vec2::new(hit_dir * (140.0 + unit_dmg as f32 * 18.0), 130.0)
                            } else if silent {
                                Vec2::ZERO
                            } else {
                                gore::thrown_by(bullet.vel)
                            };
                            if !silent && bleeds {
                                gore::bleed(&mut vfx, kind, feet, impulse);
                            }
                            if kind == MookKind::Jetpack {
                                booms.write(crate::player::Explosion {
                                    pos: feet,
                                    radius: 40.0,
                                    damage: SUICIDE_DAMAGE,
                                    units: BOMBER_BLAST,
                                    ..default()
                                });
                                // `MookJetpack.Explode`.
                                commands.spawn(Blaze::new(64.8, 1).lighting_blocks().at(feet));
                                gore::blow_apart(&mut vfx, who, feet);
                            } else {
                                let body = spawn_mook_corpse(
                                    &mut commands,
                                    sprites.as_deref(),
                                    mpos,
                                    impulse,
                                    mook.facing,
                                    who,
                                    (!silent).then_some(pre_hp - unit_dmg),
                                );
                                if let (Some(body), Some("broden_unimpale")) =
                                    (body, strike_box.map(|sb| sb.tag))
                                {
                                    let mut body = commands.entity(body);
                                    body.entry::<Fuse>().and_modify(|mut fuse| fuse.befriend());
                                }
                            }
                            commands.entity(entity).try_despawn();
                            commands.entity(mook.gun).try_despawn();
                            emit_sfx(&mut sfx, kind.voice(Sfx::MookDeath));
                        }
                        if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                            sh.hits.push(crate::player::StrikeHit {
                                tag: sb.tag,
                                target: entity,
                                pos: feet_of(tf, SPRITE_OFFSET_Y),
                                killed: !survived,
                                max_hp,
                            });
                        }
                    }
                    any_hit = true;
                    hit_pos = sp;
                    let is_heavy_mook = extra.as_deref().is_some_and(|e| e.kind.is_heavy());
                    if let Some(spear) = predabro_spear.as_deref_mut() {
                        if is_heavy_mook {
                            // `PredabroSpear.HitUnits` (`PredabroSpear.cs:135-146`):
                            // stick 5 px deep into heavy units instead of despawning.
                            let dir = if bullet.vel.x >= 0.0 { 1.0 } else { -1.0 };
                            spear.stuck = true;
                            spear.stuck_cell = None;
                            spear.stuck_victim = Some(entity);
                            spear.just_stuck_at = Some(sp);
                            bullet.vel = Vec2::ZERO;
                            bullet.life = f32::INFINITY;
                            bullet.pierce_left = 0;
                            bullet_tf.translation.x =
                                sp.x - dir * crate::player::bros::brodator::SPEAR_STICK_OFFSET;
                            bullet_tf.translation.y = sp.y;
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::ProjectilePop {
                                    pos: sp,
                                    large: false,
                                },
                            );
                            break;
                        }
                        bullet.life += crate::player::bros::brodator::SPEAR_UNIT_LIFE_BONUS;
                    }
                    bullet.pierce_left -= 1;
                    if let Some(sw) = shock_wave.as_deref_mut() {
                        bullet.def.damage = (bullet.def.damage - 1).max(1);
                        sw.last_pierce = bullet.pierce_left;
                    }
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
            }
            for (entity, mut evil, tf, mut sai) in &mut evils {
                if consumed
                    || !evil.alive
                    || hit_evils.contains(&entity)
                    || sw_hits.as_deref().is_some_and(|hl| hl.0.contains(&entity))
                    || dragon_pellet
                        .as_deref()
                        .is_some_and(|dp| dp.hit.contains(&entity))
                {
                    continue;
                }
                if sai.as_deref().is_some_and(|s| s.invuln > 0.0) {
                    continue;
                }
                let is_in_reach = rect_contains(
                    tf.translation.truncate() - Vec2::new(0.0, 2.0),
                    Vec2::new(11.0, 13.0) + bhalf,
                    sp,
                );
                let size = MookKind::Regular.unit_size();
                let is_near = || gap(feet_of(tf, SPRITE_OFFSET_Y), size).is_some();
                if is_in_reach && (!takes_one || is_near()) {
                    hit_evils.push(entity);
                    let pre_hp = evil.health.max(3);
                    let dmg = if dragon_pellet.is_some()
                        && bullet.def.class == "FlameShotgunProjectile"
                    {
                        crate::player::bros::toll_broad::MAIN_UNIT_DAMAGE
                    } else {
                        bullet.def.damage.max(1)
                    };
                    let force_vel = strike_box.map(|sb| sb.force).unwrap_or(bullet.vel);
                    evil.health -= dmg;
                    if evil.health <= 0 {
                        evil.alive = false;
                        emit_sfx(&mut sfx, Sfx::SatanDeath);
                        let pos = tf.translation.truncate();
                        if dmg >= 6 || sai.is_none() {
                            // `Satan.Gib`: overkill/heavy shot gibs instantly with 8 EvilParticles.
                            commands.entity(entity).try_despawn();
                            emit_sfx(&mut sfx, Sfx::GibSplat);
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::GibSplat {
                                    pos,
                                    vel: force_vel * 0.4,
                                },
                            );
                            emit_vfx(&mut vfx, VfxEvent::EvilSpunk { pos, count: 8 });
                        } else if let Some(s) = sai.as_deref_mut() {
                            // `Satan.AnimateDeath`: falls to ground then plays 22-frame
                            // dramatic soul-disintegration animation (`cols 25..45`).
                            s.using_special = false;
                            s.vel_x = if force_vel.x.abs() > 1.0 {
                                force_vel.x.signum() * 55.0
                            } else {
                                -s.facing * 45.0
                            };
                            evil.vel_y = 95.0;
                            s.dead_frames = 0;
                            s.death_frame = 0;
                            s.death_counter = 0.0;
                            emit_vfx(
                                &mut vfx,
                                VfxEvent::BloodBurst {
                                    pos,
                                    count: 8,
                                    big: false,
                                },
                            );
                        }
                    } else if let Some(s) = sai.as_deref_mut() {
                        // `Satan.BackSomersault`: cancels laugh, panics and flees away!
                        s.using_special = false;
                        s.panic_timer = 1.6;
                        if force_vel.x.abs() > 1.0 {
                            s.flee_dir = force_vel.x.signum();
                        } else {
                            s.flee_dir = -s.facing;
                        }
                        if evil.vel_y == 0.0 {
                            evil.vel_y = 135.0;
                        }
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::BloodBurst {
                                pos: tf.translation.truncate(),
                                count: 3,
                                big: false,
                            },
                        );
                    }
                    if let (Some(sb), Some(sh)) = (strike_box, strikes.as_deref_mut()) {
                        sh.hits.push(crate::player::StrikeHit {
                            tag: sb.tag,
                            target: entity,
                            pos: feet_of(tf, SPRITE_OFFSET_Y),
                            killed: !evil.alive,
                            max_hp: pre_hp,
                        });
                    }
                    any_hit = true;
                    hit_pos = sp;
                    bullet.pierce_left -= 1;
                    if let Some(sw) = shock_wave.as_deref_mut() {
                        bullet.def.damage = (bullet.def.damage - 1).max(1);
                        sw.last_pierce = bullet.pierce_left;
                    }
                    if bullet.pierce_left <= 0 {
                        consumed = true;
                    }
                }
            }
            // `Map.HitUnits` does not leave out the dead. A blow that goes on
            // has hit a fresh body already. Slime flies past them.
            if consumed || is_acid {
                continue;
            }
            let goes_on = !is_knife && (is_blade || bullet.pierce_left > 1);
            for (entity, mut corpse, tf, undead, bursting, hangs) in &mut bodies {
                let feet = corpse.feet(tf);
                if goes_on && !hangs && corpse.time < FRESH_BODY_TIME
                    || bursting.as_deref().is_some_and(Bursting::is_safe)
                    || hit_mooks.contains(&entity)
                    || sw_hits.as_deref().is_some_and(|hl| hl.0.contains(&entity))
                    || dragon_pellet
                        .as_deref()
                        .is_some_and(|dp| dp.hit.contains(&entity))
                {
                    continue;
                }
                let size = corpse.kind.unit_size();
                let is_in_reach = if is_blade {
                    rect_contains(feet + Vec2::new(0.0, 7.0), size + bhalf, sp)
                } else {
                    is_shot(feet, size, sp)
                };
                if !prey.map_or(is_in_reach, |prey| prey == Some(entity)) {
                    continue;
                }
                hit_mooks.push(entity);
                let damage = bullet.def.damage.max(1);
                // `canGib`: a knife does the dead no harm.
                let harm = if is_knife { 0 } else { damage };
                if is_blade {
                    gore::cut(&mut vfx, corpse.kind, feet, damage, blow);
                } else {
                    gore::gush(&mut vfx, corpse.kind, feet, sp.y, bullet.vel);
                }
                if let Some(mut bursting) = bursting {
                    bursting.hurt(harm);
                } else {
                    corpse.vel = if strike_box.is_some() {
                        blow
                    } else {
                        gore::thrown_by(blow)
                    };
                    corpse.blow = blow;
                    corpse.grounded = false;
                    corpse.time = 0.0;
                }
                corpse.hurt(harm);
                gore::bleed(&mut vfx, corpse.kind, feet, corpse.vel);
                if let (Some(sb), true) = (strike_box, is_knife)
                    && let Some(sh) = strikes.as_deref_mut()
                {
                    sh.hits.push(sb.hit(entity, feet, 1));
                }
                if let Some(mut undead) = undead {
                    undead.doze();
                    if is_silent(bullet.def.class, strike_box) {
                        commands.entity(entity).remove::<Undead>();
                        corpse.life = CORPSE_LIFE;
                    }
                }
                emit_sfx(&mut sfx, Sfx::GibSplat);
                any_hit = true;
                hit_pos = sp;
                bullet.pierce_left -= 1;
                consumed |= bullet.pierce_left <= 0;
            }
        }
        if consumed && !predabro_spear.as_deref().is_some_and(|s| s.stuck) {
            end_shot(
                &mut commands,
                &mut sfx,
                &mut vfx,
                bullet_entity,
                &bullet,
                hit_pos,
            );
        } else if any_hit {
            if let Some(dp) = dragon_pellet.as_deref_mut() {
                dp.hit.extend(hit_mooks);
                dp.hit.extend(hit_evils);
            } else if shock_wave.is_some() {
                if let Some(hl) = sw_hits.as_deref_mut() {
                    hl.0.extend(hit_mooks);
                    hl.0.extend(hit_evils);
                } else {
                    let mut list = hit_mooks;
                    list.extend(hit_evils);
                    commands
                        .entity(bullet_entity)
                        .insert(ShockWaveHitList(list));
                }
            } else {
                bullet.hit_cooldown = 0.1;
            }
        }
    }

    if let Some(sh) = strikes.as_deref_mut() {
        sh.enemies.clear();
        sh.soldiers.clear();
        for (entity, mook, tf, extra) in &mooks {
            if mook.alive {
                sh.enemies.push((entity, feet_of(tf, SPRITE_OFFSET_Y)));
                let kind = extra.map_or(MookKind::Regular, |extra| extra.kind);
                if !kind.is_enemy_of_mooks() {
                    let feet = feet_of(tf, kind.frame_dims().2);
                    sh.soldiers.push((entity, feet, kind.unit_size()));
                }
            }
        }
    }
}
