//! The enemies: what they see, how they walk, and how they fight.

mod ai;
mod animate;
pub mod jetpack;
mod movement;
mod weapons;

pub use jetpack::{
    JetpackSpiral, SPIRAL_DELAY_AIR, SPIRAL_DELAY_GROUND, SPIRAL_DELAY_HEADSHOT, explode_jetpack,
};

use bevy::prelude::*;

use super::fall_damage;
use super::fire::Blaze;
use super::mook_kinds::MookKind;
use super::mook_mind::{Foe, Mind, Nature};
use super::reflexes::Reflexes;
use super::shocks::Shock;
use super::tear_gas::Choke;
use super::thrown_mooks::ThrownMook;
use super::{DoodadSprites, EnemyClock, feet_of};
use crate::acid::Acid;
use crate::alien_war::Sides;
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::boomer;
use crate::climbers::Dangling;
use crate::dogs::{Feast, Growing};
use crate::face_hugger::Leap;
use crate::footsteps::Tread;
use crate::gore;
use crate::hanging::Strung;
use crate::hearing::Whisper;
use crate::idle::Idle;
use crate::lost_soul;
use crate::lurker::Lurker;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::rider::OnBack;
use crate::player::{BOMBER_BLAST, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, UnitBlast};
use crate::scenes::Acting;
use crate::scout::{Led, Scout};
use crate::terrain::{OneWayPlatform, OneWayPlatforms, TerrainGrid, move_and_collide};
use crate::undead::Rising;
use crate::undead_bomber::blow_up;
use crate::vehicles::is_near;
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::{ACTIVE_MARGIN, Villager};
use crate::warlock::Lifted;

pub(crate) const MOOK_HALF: Vec2 = Vec2::new(5.0, 9.5);
pub(crate) const MOOK_GRAVITY: f32 = 1100.0;
pub(crate) const MOOK_MAX_FALL: f32 = -400.0;

/// The blast of a `MookSuicide` and of a `MookJetpack`.
pub(crate) const SUICIDE_DAMAGE: i32 = 9;

#[derive(Component, Clone)]
#[require(Idle)]
pub struct Mook {
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub frame: i32,
    pub frame_counter: f32,
    /// Column of the shooting row of the gun sheet, counts down to 0 (`gunFrame`).
    pub gun_frame: i32,
    pub fire_timer: f32,
    /// Time since the last step of `gun_frame` (`gunCounter`).
    pub fire_anim: f32,
    pub alive: bool,
    pub gun: Entity,
    pub stun: f32,
}

#[derive(Component)]
pub struct MookGun;

#[derive(Component)]
pub struct MookParachute {
    pub owner: Entity,
}

/// Where `Map.CanSeeNPCEnemyUnit` looks for a villager.
const VILLAGER_MIDDLE: f32 = 9.0;

/// `TryLaughAtDeadPlayer`: how far from the picture they laugh.
const LAUGHS_WITHIN: Vec2 = Vec2::splat(24.0);

/// The frames of the walk in which an `AlienBrute` stands on his forelegs.
pub(super) fn stomps(frame: i32) -> bool {
    matches!(frame.rem_euclid(20), 0 | 1 | 10 | 11)
}

/// `TestVanDammeAnim.AddSpeedLeft`: he starts and turns at 25 px/s.
pub(super) fn stride(vel_x: f32, dir: f32, speed: f32, dt: f32) -> f32 {
    let mut vx = (vel_x * dir).max(25.0) + 2.0 * speed * dt;
    if vx < 50.0 {
        vx += 2.6 * speed * dt;
    }
    dir * vx.min(speed)
}

/// `TestVanDammeAnim.RunGroundFriction`.
pub(super) fn ground_friction(vel_x: f32, dt: f32) -> f32 {
    vel_x * (1.0 - 25.0 * dt).max(0.0)
}

/// The first solid cell of a horizontal ray.
pub(crate) fn wall_ahead(
    grid: &TerrainGrid,
    from: Vec2,
    dir: f32,
    reach: f32,
) -> Option<(i32, i32)> {
    let cell = |v: f32| ((v + TILE * 0.5) / TILE).floor() as i32;
    let (first, row) = (cell(from.x), cell(from.y));
    let last = cell(from.x + dir * reach);
    (0..=(last - first).abs())
        .map(|i| (first + i * dir as i32, row))
        .find(|&(col, row)| grid.is_solid(col, row))
}

/// Extended Mook runtime state for enemy kind, parachute descent, panic,
/// burning, fire spread (`BurnOthers`), and fall damage.
#[derive(Component, Default, Debug, Clone)]
pub struct MookExtra {
    pub kind: MookKind,
    pub hp: i32,
    pub has_shield: bool,
    pub shield_damage: i32,
    /// `damagedDisableAttackTime`: a dog does not bite so soon after a blow.
    pub numb_jaws: f32,
    /// Whether a dog bites at the moment.
    pub bites: bool,
    pub jetpack_y: f32,
    /// For how long one with a jetpack has been alerted.
    pub alerted_for: f32,
    pub jetpack_vfx: f32,
    /// `MookJetpack.cs`: wounded / fire / decapitated jetpack malfunction spiral.
    pub jetpack_spiral: JetpackSpiral,
    pub parachute: Option<Entity>,
    /// Up to the next spark off the fuse of a bomber.
    pub spark_in: f32,
    /// A melter rolls, and it knows where the hero is without seeing him.
    pub suicide_armed: bool,
    pub roused: bool,
    pub suicide_timer: f32,
    pub panic: f32,
    pub panic_dir: f32,
    /// `blindTime`: how long he does not see the hero yet.
    pub blind: f32,
    /// How long he is dizzy yet after a `Stun`.
    pub dazed: f32,
    /// `blindCounter`: the time since the last star over his head.
    pub star_clock: f32,
    /// `stunVocalDelay`.
    pub moans_in: f32,
    /// `burnTime`.
    pub burning: f32,
    /// What the flames have gathered. He takes it when they are out.
    pub burn_damage: i32,
    /// `fireAmount` of one with a shield.
    pub fire_on_shield: i32,
    /// Up to the next flame on him, and up to the next look at the others.
    pub burn_vfx: f32,
    pub burn_spread: f32,
    pub was_grounded: bool,
    pub fall_start_y: f32,
    /// `MookDog.fallCount`: in Hard mode dogs take fall damage only on every 2nd fall.
    pub fall_count: u32,
    pub attracted: bool,
    /// The place to which [`crate::dogs`] leads him. He sees nothing else.
    pub lure: Option<Vec2>,
    pub dance: f32,
    /// Frames since the alert in which a trooper brings the weapon down:
    /// 0 upright, 1 to 6 on the way, 7 level (`MookTrooper.gunAlertFrames`).
    pub gun_lowering: i32,
    pub mind: Mind,
    pub reflexes: Reflexes,
    /// A scout has thrown his binoculars away.
    pub disarmed: bool,
    /// Only for an `AlienBrute`.
    pub brute: super::brutes::BruteHunt,
    /// How long he runs on without his head (`decapitationCounter`).
    pub headless: Option<f32>,
    pub acid: Option<Acid>,
    pub shock: Shock,
    /// Whether he chokes on the tear gas while he is [`Self::dazed`].
    pub choke: Option<Choke>,
    /// `xIBlast`: the wind of the exit portal takes him along.
    pub blast_x: f32,
}

impl MookExtra {
    fn flies(&self) -> bool {
        if self.jetpack_spiral.is_busy() {
            return false;
        }
        match self.kind {
            // `jetpacksDelay`.
            MookKind::Jetpack => self.alerted_for >= 0.55,
            kind => kind.is_hoverer(),
        }
    }

    /// `Damage` of a bullet or a blade that he survives: he looks to where it came
    /// from.
    pub(super) fn flinch(&mut self, mook: &mut Mook, damage: i32, force: f32) {
        let has_reflexes = self.kind.is_trooper() || self.kind == MookKind::BigGuy;
        if !has_reflexes || mook.vel.y.abs() >= 12.0 || self.blast_x.abs() >= 25.0 {
            return;
        }
        let push = self.reflexes.flinch(self.kind, self.hp, damage);
        mook.frame_counter = 0.0;
        if !self.kind.is_trooper() && !(mook.grounded && mook.vel.x.abs() < 12.0) {
            return;
        }
        if force != 0.0 {
            mook.vel.x = 0.0;
            mook.facing = -force.signum();
            if push > 0.0 {
                self.blast_x = push * force.signum();
            }
        }
    }

    /// `BackSomersault`: not of a facehugger and of a melter who rolls already.
    pub(super) fn tumbles(&self) -> bool {
        self.kind.can_be_thrown()
            && self.kind != MookKind::AlienFaceHugger
            && !(self.kind == MookKind::AlienMelter && self.suicide_armed)
    }
}

/// `Gib` of an enemy under a heavy load.
pub(crate) fn crush(
    commands: &mut Commands,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    who: Victim,
    feet: Vec2,
) {
    let Victim { kind, headless, .. } = who;
    match kind {
        MookKind::Suicide
        | MookKind::SuicideBig
        | MookKind::UndeadBomber
        | MookKind::AlienMelter => {
            blow_up(commands, who, feet, true);
        }
        MookKind::LostSoul => lost_soul::go_off(commands, feet, true),
        _ if kind.is_boomer() => boomer::squash(commands, kind, feet),
        _ => {
            if kind == MookKind::Grenadier {
                super::evil_grenades::drop_grenade(commands, feet, Vec2::ZERO);
            }
            let gibs = VfxEvent::Gibs {
                kind,
                headless,
                feet,
                vel: Vec2::ZERO,
                crushed: true,
            };
            emit_vfx(vfx, gibs);
        }
    }
}

pub(crate) fn trigger_suicide_detonation(
    commands: &mut Commands,
    who: Victim,
    pos: Vec2,
    booms: &mut Option<ResMut<Messages<crate::player::Explosion>>>,
    enemy_booms: &mut Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) {
    if matches!(who.kind, MookKind::UndeadBomber | MookKind::AlienMelter) {
        blow_up(commands, who.kind, pos, false);
        return;
    }
    let (radius, units, burn_radius) = if who.kind == MookKind::SuicideBig {
        // `ZMookSuicideBigGuy`: `range = 60`, `blastForce = 30` (`* 40 = 1200`),
        // `BurnUnitsAround` `range + 30 = 90`.
        (60.0, UnitBlast::new(60.0, 60.0, 1200.0, 300.0), 90.0)
    } else {
        (40.0, BOMBER_BLAST, 70.0)
    };
    let blast_pos = pos + Vec2::new(0.0, 10.0);
    if let Some(b) = booms.as_deref_mut() {
        b.write(crate::player::Explosion {
            pos,
            radius,
            damage: SUICIDE_DAMAGE,
            units,
            ..default()
        });
    }
    if let Some(eb) = enemy_booms.as_deref_mut() {
        eb.write(crate::player::EnemyExplosion {
            pos,
            radius,
            damage: SUICIDE_DAMAGE,
        });
    }
    commands.spawn(Blaze::new(burn_radius, 1).lighting_blocks().at(pos));
    emit_vfx(
        vfx,
        VfxEvent::Explosion {
            pos: blast_pos,
            radius,
        },
    );
    emit_vfx(vfx, VfxEvent::BarrelSparks { pos: blast_pos });
    gore::blow_apart(vfx, who, pos);
    emit_sfx(sfx, Sfx::MookDeath);
}

/// `Map.ForgetPlayer` after the death of a hero.
#[derive(Default)]
pub struct Mourning {
    was_dead: bool,
    /// `laughIndex`: they do not laugh all at once.
    laughs: u32,
}

#[allow(clippy::too_many_arguments)]
pub fn update_mooks(
    mut commands: Commands,
    time: Res<Time>,
    (grid, platforms, sides, mut treads): (
        Res<TerrainGrid>,
        Option<Res<OneWayPlatforms>>,
        Option<Res<Sides>>,
        Option<ResMut<Messages<Tread>>>,
    ),
    sprites: Res<DoodadSprites>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut player_q: Query<
        (&Transform, Option<&PlayerIntro>, Option<&mut PlayerLife>),
        (With<Player>, Without<crate::player::TurkeyLure>),
    >,
    decoy_q: Query<
        (&Transform, Option<&Villager>),
        (
            Or<(With<crate::player::HologramDecoy>, With<Villager>)>,
            Without<Player>,
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    turkey_q: Query<
        &Transform,
        (
            With<crate::player::TurkeyLure>,
            Without<Player>,
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<crate::player::HologramDecoy>,
        ),
    >,
    mut mook_q: Query<
        (
            Entity,
            &mut Mook,
            Option<&mut MookExtra>,
            &mut Transform,
            &mut Sprite,
            &mut Idle,
            Option<&mut Led>,
            Option<&mut Scout>,
            Option<&mut Acting>,
        ),
        (
            With<Mook>,
            Without<ThrownMook>,
            Without<Strung>,
            Without<Rising>,
            Without<Feast>,
            Without<Growing>,
            Without<Lifted>,
            Without<Leap>,
            Without<Lurker>,
            Without<Dangling>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<Player>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    mut gun_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (
            With<MookGun>,
            Without<Mook>,
            Without<MookParachute>,
            Without<Player>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    mut para_q: Query<
        (Entity, &MookParachute, &mut Transform),
        (
            Without<Mook>,
            Without<MookGun>,
            Without<Player>,
            Without<crate::player::HologramDecoy>,
            Without<crate::player::TurkeyLure>,
        ),
    >,
    mut riders: Query<
        (&mut OnBack, &Transform),
        (
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
            Without<Player>,
        ),
    >,
    camera: Query<
        &Transform,
        (
            With<ParallaxCamera>,
            Without<Mook>,
            Without<MookGun>,
            Without<MookParachute>,
        ),
    >,
    (mut booms, mut enemy_booms, mut whispers, mut mourning): (
        Option<ResMut<Messages<crate::player::Explosion>>>,
        Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
        Option<ResMut<Messages<Whisper>>>,
        Local<Mourning>,
    ),
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let elapsed = time.elapsed_secs();
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let floors = platforms.as_deref().map_or(&[][..], |all| &all.0);
    // `MookSuicide.GetGroundHeightGround`: an alerted one falls through the others.
    let slabs: Vec<OneWayPlatform> = floors.iter().copied().filter(|p| p.is_floor).collect();
    let view = camera.single().ok();
    let boarded = clock.extraction.is_some_and(|e| e.is_boarded());
    let stealthed = clock.buffs.as_ref().is_some_and(|b| b.hides_player());
    let forget_player = clock
        .buffs
        .as_ref()
        .is_some_and(|b| b.double_bro_seven.forget_mooks_pending || b.has_just_hid);
    if forget_player {
        for (_, mut mook, mut extra, tf, _, _, _, scout, _) in &mut mook_q {
            if !mook.alive {
                continue;
            }
            mook.fire_timer = mook.fire_timer.max(1.2);
            if let Some(ex) = extra.as_deref_mut() {
                ex.attracted = false;
                ex.suicide_armed = false;
                ex.mind.lose_sight(mook.facing, elapsed + tf.translation.x);
            }
            if let Some(mut scout) = scout {
                scout.forget();
            }
        }
    }
    let mut targets: Vec<Vec2> = Vec::new();
    let mut hero_feet: Option<Vec2> = None;
    let piloted_tank = clock
        .buffs
        .as_deref()
        .and_then(|b| b.tank_bro.piloting)
        .is_some();
    let hero_invuln = clock.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
    let hero_metal = clock.buffs.as_deref().is_some_and(|b| b.metal_timer > 0.0);
    let hero_deflecting = clock
        .buffs
        .as_deref()
        .is_some_and(|b| b.deflect_timer > 0.0);
    let mut alive_hero_count = 0usize;
    let mut total_hero_count = 0usize;
    for (tf, intro, life) in &player_q {
        total_hero_count += 1;
        if intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead) {
            continue;
        }
        alive_hero_count += 1;
        if !boarded && !stealthed {
            let hf = feet_of(tf, SPRITE_OFFSET_Y);
            targets.push(hf);
            if hero_feet.is_none() {
                hero_feet = Some(hf);
            }
        }
    }
    let is_dead = total_hero_count > 0 && alive_hero_count == 0;
    if is_dead && !mourning.was_dead {
        for (_, mook, mut extra, tf, ..) in &mut mook_q {
            if let Some(ex) = extra.as_deref_mut().filter(|_| mook.alive)
                && let Some(nature) = Nature::of(ex.kind, false)
            {
                let feet = feet_of(tf.as_ref(), ex.kind.frame_dims().2);
                let sees = view.is_none_or(|view| is_near(view, feet, LAUGHS_WITHIN));
                let turn = sees.then_some(&mut mourning.laughs);
                let seed = elapsed + feet.x;
                ex.mind.mourn(&nature, mook.facing, turn, seed);
            }
        }
    }
    mourning.was_dead = is_dead;
    let is_hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let mut melee_hit_positions: Vec<Vec2> = Vec::new();
    let mut rider_melee_hit = None;
    let rider_feet = riders
        .single()
        .ok()
        .map(|(_, tf)| feet_of(tf, SPRITE_OFFSET_Y));
    let mut heroes = targets.clone();
    let mut villagers = vec![];
    for (tf, villager) in &decoy_q {
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        match villager {
            None => heroes.push(feet),
            Some(villager) if villager.is_on_screen => {
                villagers.push((Foe::Villager, feet + Vec2::Y * VILLAGER_MIDDLE));
            }
            Some(_) => continue,
        }
        targets.push(feet);
    }
    let turkeys: Vec<Vec2> = turkey_q
        .iter()
        .map(|tf| tf.translation.truncate())
        .collect();

    let world = ai::WorldContext {
        grid: &grid,
        view,
        elapsed,
        dt,
        is_hard,
        targets: &targets,
        heroes: &heroes,
        villagers: &villagers,
        turkeys: &turkeys,
        hero_feet,
        rider_feet,
        piloted_tank,
        hero_invuln,
        hero_metal,
        hero_deflecting,
    };

    for (entity, mut mook, mut extra, mut tf, mut sprite, mut idle, mut led, scout, mut acting) in
        &mut mook_q
    {
        if !mook.alive {
            continue;
        }
        let kind_init = extra.as_deref().map(|e| e.kind).unwrap_or_default();
        let pos = feet_of(&tf, kind_init.frame_dims().2);
        // `DisableWhenOffCamera`, which the warlock switches off.
        let is_still = mook.grounded || extra.as_deref().is_some_and(MookExtra::flies);
        if is_still
            && acting.is_none()
            && kind_init != MookKind::Warlock
            && view.is_some_and(|view| !is_near(view, pos, ACTIVE_MARGIN))
        {
            continue;
        }

        let Some((who, status)) = ai::tick_status(
            &mut commands,
            &sprites,
            entity,
            kind_init,
            pos,
            tf.translation.truncate(),
            dt,
            &mut mook,
            extra.as_deref_mut(),
            &mut sprite,
            &mut booms,
            &mut enemy_booms,
            &mut sfx,
            &mut vfx,
        ) else {
            continue;
        };

        // `Map.CanSeeNPCEnemyUnit`.
        let foes = (sides.as_deref()).map_or(&[][..], |sides| sides.foes_of(kind_init));
        let Some(decision) = ai::decide_behavior(
            &world,
            foes,
            entity,
            kind_init,
            pos,
            is_still,
            who,
            status,
            &mut mook,
            extra.as_deref_mut(),
            &mut idle,
            led.as_deref_mut(),
            scout,
            &mut acting,
            &mut commands,
            &mut booms,
            &mut enemy_booms,
            &mut sfx,
            &mut vfx,
            &mut whispers,
        ) else {
            continue;
        };
        if decision.hero_melee_hit {
            let off_y = extra
                .as_deref()
                .map_or(SPRITE_OFFSET_Y, |e| e.kind.frame_dims().2);
            let mook_pos = feet_of(tf.as_ref(), off_y);
            melee_hit_positions.push(mook_pos);
        }
        if let Some(force) = decision.rider_melee_hit {
            rider_melee_hit = Some(force);
        }

        let Some(moved) = movement::step_movement(
            &grid,
            floors,
            &slabs,
            &sprites,
            elapsed,
            dt,
            is_hard,
            entity,
            who,
            pos,
            status,
            &decision,
            &mut mook,
            extra.as_deref_mut(),
            &mut idle,
            led.as_deref_mut(),
            &mut commands,
            &mut booms,
            &mut enemy_booms,
            &mut sfx,
            &mut vfx,
        ) else {
            continue;
        };

        let anim = animate::update_animation(
            dt,
            who,
            status,
            &decision,
            &moved,
            &mut mook,
            extra.as_deref_mut(),
            led.as_deref(),
            &mut tf,
            &mut sprite,
            &mut commands,
            &mut para_q,
            &mut treads,
            &mut sfx,
            &mut vfx,
        );

        let is_on_guard = acting.is_some_and(|acting| acting.is_alerted);
        weapons::update_weapons(
            &grid,
            &sprites,
            view,
            elapsed,
            dt,
            is_hard,
            hero_feet,
            entity,
            moved.pos,
            status,
            &decision,
            &anim,
            is_on_guard,
            &mut mook,
            extra.as_deref_mut(),
            &mut commands,
            &mut gun_q,
            &mut sfx,
            &mut vfx,
        );
    }

    if let Some(force) = rider_melee_hit
        && let Ok((mut back, _)) = riders.single_mut()
    {
        back.kill(force);
    }
    for hit_pos in melee_hit_positions {
        let victim = player_q
            .iter_mut()
            .filter(|(_, intro, life)| {
                !intro.is_some_and(|i| i.pending)
                    && life.as_deref().is_some_and(|l| !l.dead && l.invuln <= 0.0)
            })
            .min_by(|(a, ..), (b, ..)| {
                let da = feet_of(a, SPRITE_OFFSET_Y).distance_squared(hit_pos);
                let db = feet_of(b, SPRITE_OFFSET_Y).distance_squared(hit_pos);
                da.total_cmp(&db)
            });
        if let Some((_, _, Some(mut life))) = victim {
            life.dead = true;
            life.timer = 1.8;
            life.hit_applied = false;
        }
    }

    // `Parachute.Update`: never allow an orphaned canopy to hang in midair after
    // its owning Mook has landed, exploded, been crushed, or despawned.
    for (para_e, para, _) in &para_q {
        let attached = mook_q
            .get(para.owner)
            .is_ok_and(|(_, m, ex, ..)| m.alive && ex.is_some_and(|e| e.parachute == Some(para_e)));
        if !attached {
            commands.entity(para_e).try_despawn();
        }
    }
}

/// Lets an enemy who does not walk fall to the ground.
pub(crate) fn settle(
    grid: &TerrainGrid,
    mook: &mut Mook,
    tf: &mut Transform,
    offset_y: f32,
    dt: f32,
) {
    let feet = feet_of(tf, offset_y);
    let fall = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
    mook.vel = Vec2::new(0.0, fall);
    let (moved, _, landed) = move_and_collide(grid, feet, MOOK_HALF, mook.vel * dt);
    mook.grounded = landed;
    if landed {
        mook.vel.y = 0.0;
    }
    tf.translation.y = moved.y + offset_y;
}

/// `Map.HitLivingUnits`: whether a unit with these feet and this size is within
/// `reach` of a point.
pub(crate) fn unit_in_reach(point: Vec2, reach: Vec2, feet: Vec2, size: Vec2) -> bool {
    let gap = feet + Vec2::new(0.0, size.y * 0.5 + 3.0) - point;
    (gap.abs() - reach).cmplt(size).all()
}
