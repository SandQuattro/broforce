//! The enemies: what they see, how they walk, and how they fight.

use bevy::prelude::*;

use super::brutes::{BruteHunt, brute_strikes};
use super::corpses::spawn_mook_corpse;
use super::enemy_bullets::{ENEMY_BULLET_LIFE, ENEMY_BULLET_SPEED, EnemyBullet};
use super::fire::{Blaze, FirePatch};
use super::mook_kinds::MookKind;
use super::mook_mind::{Foe, Mind, Nature, Senses, Word};
use super::mook_spawn::MOOK_CANOPY;
use super::reflexes::Reflexes;
use super::thrown_mooks::ThrownMook;
use super::{DoodadSprites, EnemyClock, Z_ENEMY_BULLET, feet_of};
use crate::acid::Acid;
use crate::alien_war::{JAWS, JAWS_AT, Sides};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::boomer;
use crate::climbers::Dangling;
use crate::dogs::{Feast, Growing};
use crate::doors::{HALF_WIDTH, door_on_way};
use crate::face_hugger::Leap;
use crate::footsteps::{Move, Tread, Walker, emit_tread};
use crate::gore;
use crate::hanging::Strung;
use crate::hearing::ask;
use crate::idle::Idle;
use crate::lost_soul;
use crate::lurker::Lurker;
use crate::melter;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::rider::OnBack;
use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::scenes::{Acting, Stance};
use crate::scout::{Led, Scout};
use crate::terrain::{
    OneWayPlatforms, TerrainGrid, move_and_collide, move_on_floors, standing_on_one_way_platform,
    sweep_solid_centered,
};
use crate::undead::Rising;
use crate::undead_bomber::{CHARGE_TIME, blow_up};
use crate::vehicles::is_near;
use crate::vfx::{
    DustKind, HARD_LANDING, LAND_DUST_MIN_FALL, VfxEvent, emit_vfx, foot_dust, puff_dust, run_dust,
};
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

/// The flames on a burning enemy, and `fireSpreadRate`.
const FLAME_RATE: f32 = 0.13;
const FIRE_SPREAD_RATE: f32 = 0.067;

/// A longer stun than this one is a flash in the eyes (`Mook.Blind`). A soldier forgets
/// the hero then. The shorter ones are blows.
const BLINDS: f32 = 0.5;

/// Where `Map.CanSeeNPCEnemyUnit` looks for a villager.
const VILLAGER_MIDDLE: f32 = 9.0;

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
    pub melee_cooldown: f32,
    pub jetpack_y: f32,
    /// For how long one with a jetpack has been alerted.
    pub alerted_for: f32,
    pub jetpack_vfx: f32,
    pub parachute: Option<Entity>,
    pub flash_timer: f32,
    pub suicide_armed: bool,
    /// A bomber who knows where the hero is without seeing him.
    pub roused: bool,
    pub suicide_timer: f32,
    pub panic: f32,
    pub panic_dir: f32,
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
    pub attracted: bool,
    /// The place where a corpse waits for a [`CorpseEater`]. He sees nothing else.
    pub lure: Option<Vec2>,
    pub dance: f32,
    /// The hero was in the line of fire, or in the sight of a dog, in
    /// the last frame.
    pub aiming: bool,
    /// Frames since the alert in which a trooper brings the weapon down:
    /// 0 upright, 1 to 6 on the way, 7 level (`MookTrooper.gunAlertFrames`).
    pub gun_lowering: i32,
    pub mind: Mind,
    pub reflexes: Reflexes,
    /// A scout has thrown his binoculars away.
    pub disarmed: bool,
    /// Only for an `AlienBrute`.
    pub brute: BruteHunt,
    /// How long he runs on without his head (`decapitationCounter`).
    pub headless: Option<f32>,
    pub acid: Option<Acid>,
    /// `xIBlast`: the wind of the exit portal takes him along.
    pub blast_x: f32,
}

impl MookExtra {
    fn flies(&self) -> bool {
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
pub(super) fn crush(
    commands: &mut Commands,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    who: Victim,
    feet: Vec2,
) {
    let Victim { kind, headless, .. } = who;
    match kind {
        MookKind::UndeadBomber | MookKind::AlienMelter => blow_up(commands, kind, feet, true),
        MookKind::LostSoul => lost_soul::go_off(commands, feet, true),
        _ if kind.is_boomer() => boomer::squash(commands, kind, feet),
        _ => {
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

pub(super) fn trigger_suicide_detonation(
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
    let blast_pos = pos + Vec2::new(0.0, 10.0);
    if let Some(b) = booms.as_deref_mut() {
        b.write(crate::player::Explosion {
            pos: blast_pos,
            radius: 40.0,
            damage: SUICIDE_DAMAGE,
        });
    }
    if let Some(eb) = enemy_booms.as_deref_mut() {
        eb.write(crate::player::EnemyExplosion {
            pos: blast_pos,
            radius: 40.0,
            damage: SUICIDE_DAMAGE,
        });
    }
    commands.spawn(Blaze::new(70.0, 1).at(pos));
    commands.spawn((
        FirePatch::new(3.0, 2),
        Transform::from_xyz(pos.x, pos.y, 0.0),
    ));
    emit_vfx(
        vfx,
        VfxEvent::Explosion {
            pos: blast_pos,
            radius: 40.0,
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

/// `TryLaughAtDeadPlayer`: how far from the picture they laugh.
const LAUGHS_WITHIN: Vec2 = Vec2::splat(24.0);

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
    (mut booms, mut enemy_booms, mut mourning): (
        Option<ResMut<Messages<crate::player::Explosion>>>,
        Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
        Local<Mourning>,
    ),
) {
    if clock.cutscene.is_some_and(|c| c.active)
        || clock.fail.is_some_and(|f| f.active)
        || clock.hitstop.is_some_and(|h| h.active())
    {
        return;
    }
    let slow = if clock.time_slow.is_some_and(|ts| ts.timer > 0.0) {
        0.25
    } else {
        1.0
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334) * slow;
    let floors = platforms.as_deref().map_or(&[][..], |all| &all.0);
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
                ex.mind
                    .lose_sight(mook.facing, time.elapsed_secs() + tf.translation.x);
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
    if !boarded
        && !stealthed
        && let Ok((tf, intro, life)) = player_q.single()
        && !intro.is_some_and(|i| i.pending)
        && !life.is_some_and(|l| l.dead)
    {
        let hf = feet_of(tf, SPRITE_OFFSET_Y);
        targets.push(hf);
        hero_feet = Some(hf);
    }
    let is_dead = (player_q.single()).is_ok_and(|(_, _, life)| life.is_some_and(|life| life.dead));
    if is_dead && !mourning.was_dead {
        for (_, mook, mut extra, tf, ..) in &mut mook_q {
            if let Some(ex) = extra.as_deref_mut().filter(|_| mook.alive)
                && let Some(nature) = Nature::of(ex.kind, false)
            {
                let feet = feet_of(tf.as_ref(), ex.kind.frame_dims().2);
                let sees = view.is_none_or(|view| is_near(view, feet, LAUGHS_WITHIN));
                let turn = sees.then_some(&mut mourning.laughs);
                let seed = time.elapsed_secs() + feet.x;
                ex.mind.mourn(&nature, mook.facing, turn, seed);
            }
        }
    }
    mourning.was_dead = is_dead;
    let is_hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let mut hero_melee_hit = false;
    let mut rider_melee_hit = None;
    let rider_feet = riders
        .single()
        .ok()
        .map(|(_, tf)| feet_of(tf, SPRITE_OFFSET_Y));
    // `Map.HitLivingUnits`: a blow hits one unit, so it hurts the mook on the
    // hero's back only where it does not reach the hero.
    let meets = |reaches: &dyn Fn(Vec2) -> bool| {
        let hero = hero_feet.is_some_and(reaches);
        (hero, !hero && rider_feet.is_some_and(reaches))
    };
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

    for (entity, mut mook, mut extra, mut tf, mut sprite, mut idle, mut led, scout, mut acting) in
        &mut mook_q
    {
        if !mook.alive {
            continue;
        }
        let kind_init = extra.as_deref().map(|e| e.kind).unwrap_or_default();
        let mut pos = feet_of(&tf, kind_init.frame_dims().2);
        // `DisableWhenOffCamera`, which the warlock switches off.
        let is_still = mook.grounded || extra.as_deref().is_some_and(MookExtra::flies);
        if is_still
            && acting.is_none()
            && kind_init != MookKind::Warlock
            && view.is_some_and(|view| !is_near(view, pos, ACTIVE_MARGIN))
        {
            continue;
        }

        // Tick burning, panic & dance timers.
        let mut burning = false;
        let mut panicking = false;
        let mut dancing = false;
        let mut is_burnt = false;
        if let Some(ex) = extra.as_deref_mut() {
            if ex.burning > 0.0 {
                // The fire neither frightens nor stops an `AlienBrute`.
                burning = ex.kind != MookKind::AlienBrute;
                ex.burn_vfx -= dt;
                if ex.burn_vfx <= 0.0 {
                    ex.burn_vfx += FLAME_RATE;
                    let height = ex.kind.unit_size().y;
                    let pos = pos + Vec2::new(0.0, height);
                    emit_vfx(&mut vfx, VfxEvent::BodyFlame { pos });
                }
                // `BurnOthers`.
                ex.burn_spread -= dt;
                if ex.burn_spread <= 0.0 {
                    ex.burn_spread += FIRE_SPREAD_RATE;
                    commands.spawn(Blaze::new(16.0, 0).at(pos));
                }
                // `RunBurning` and `StopBurning`.
                ex.burning = (ex.burning - 2.0 * dt).max(0.0);
                if ex.burning <= 0.0 {
                    ex.panic = 0.0;
                    mook.vel.x = 0.0;
                    ex.hp -= ex.burn_damage;
                    is_burnt = ex.hp <= 0 || ex.kind.is_bomber();
                }
            }
            if ex.panic > 0.0 {
                panicking = true;
                ex.panic = (ex.panic - dt).max(0.0);
            }
            if ex.dance > 0.0 {
                dancing = true;
                ex.dance = (ex.dance - dt).max(0.0);
            }
        }
        let who = Victim::of(extra.as_deref());
        if is_burnt {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            if kind_init.is_bomber() {
                // `MookSuicide.StopBurning -> MakeEffects` (`MookSuicide.cs:496`):
                // ignited dynamite bomber detonates when its burn expires.
                trigger_suicide_detonation(
                    &mut commands,
                    who,
                    pos,
                    &mut booms,
                    &mut enemy_booms,
                    &mut sfx,
                    &mut vfx,
                );
            } else {
                let cpos = tf.translation.truncate();
                spawn_mook_corpse(
                    &mut commands,
                    Some(&sprites),
                    cpos,
                    Vec2::ZERO,
                    mook.facing,
                    who,
                    extra.as_deref().map(|ex| ex.hp),
                );
                emit_sfx(&mut sfx, kind_init.voice(Sfx::MookDeath));
                emit_sfx(&mut sfx, Sfx::GibSplat);
                gore::bleed(&mut vfx, kind_init, pos, Vec2::ZERO);
            }
            continue;
        }

        let stunned = mook.stun > 0.0;
        // [`super::apply_freeze_pulse`] paints him.
        let is_frozen = sprite.color != Color::WHITE;
        if stunned {
            mook.stun = (mook.stun - dt).max(0.0);
        } else if sprite.color != Color::WHITE {
            sprite.color = Color::WHITE;
        }
        if kind_init == MookKind::LostSoul {
            // [`lost_soul::fly_souls`] moves it.
            continue;
        }

        let mut deed = None;
        if let Some(actor) = acting.as_deref_mut() {
            let stance = Stance {
                feet: pos,
                facing: mook.facing,
                grounded: mook.grounded,
                half_width: Some(kind_init.half_width().unwrap_or(HALF_WIDTH)),
            };
            let is_upset = panicking || burning;
            if !(stunned || dancing || is_upset) {
                deed = actor.step(&grid, stance, dt);
            }
            if is_upset || deed.is_none() && !(stunned || dancing) {
                if let Some(ex) = extra.as_deref_mut() {
                    ex.mind.end_scene(actor.is_alerted);
                }
                commands.entity(entity).remove::<Acting>();
                acting = None;
            }
        }

        // `SachelPackTurkey` (`Map.AttractMooks(X, Y, 200f, 100f)`): Mooks within
        // 200×100 px enter `MentalState.Attracted`, forget the hero, do not shoot,
        // and walk straight up to the delicious turkey decoy!
        let lure = extra.as_deref().and_then(|e| e.lure);
        let attracted_turkey = if stunned || dancing || panicking || burning || acting.is_some() {
            None
        } else if lure.is_some() {
            lure
        } else {
            turkeys
                .iter()
                .copied()
                .filter(|t| {
                    (t.x - pos.x).abs() <= crate::player::bros::macbrover::TURKEY_ATTRACT_X + 8.0
                        && (t.y - (pos.y + 8.0)).abs()
                            <= crate::player::bros::macbrover::TURKEY_ATTRACT_Y + 8.0
                })
                .min_by(|a, b| {
                    a.distance_squared(pos)
                        .partial_cmp(&b.distance_squared(pos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        };
        // `AnimalAI.Attract` does nothing.
        let is_pig = kind_init == MookKind::Pig;
        let mut attracted_turkey = attracted_turkey.filter(|_| !is_pig);

        // `Map.CanSeeNPCEnemyUnit`.
        let foes = (sides.as_deref()).map_or(&[][..], |sides| sides.foes_of(kind_init));
        // A soldier looks for the others only when his mind tells him to.
        let nature = Nature::of(kind_init, is_hard);
        let mut thinks = false;
        if let (Some(nature), Some(ex)) = (&nature, extra.as_deref_mut()) {
            let seed = time.elapsed_secs() + pos.x;
            if panicking || burning {
                ex.mind.panic(true);
            } else {
                ex.mind.recover();
                if let Some(turkey) = attracted_turkey.take() {
                    ex.mind.attract(turkey, seed);
                }
                if mook.stun > BLINDS && !is_frozen {
                    ex.mind.blind();
                }
                let is_sent = led.is_some() && !ex.mind.is_busy();
                thinks = !(stunned || dancing || acting.is_some() || is_sent);
            }
            if thinks {
                let others: Vec<_> = (villagers.iter().copied())
                    .chain(foes.iter().map(|foe| (Foe::Alien, foe.middle())))
                    .collect();
                let senses = Senses {
                    grid: &grid,
                    feet: pos,
                    stands: is_still,
                    heroes: &heroes,
                    others: &others,
                    seed,
                };
                deed = Some(ex.mind.step(nature, &senses, mook.facing, dt));
                ex.attracted = ex.mind.is_attracted();
            }
            let sound = match ex.mind.says.take() {
                Some(Word::Greeting) => Some(kind_init.voice(Sfx::MookAlert)),
                Some(Word::Laugh) => Some(Sfx::MookLaugh),
                Some(Word::Question) => {
                    ask(&mut sfx, &mut vfx, entity, kind_init);
                    None
                }
                None => None,
            };
            if let Some(sound) = sound {
                emit_sfx(&mut sfx, sound);
                let pos = pos + Vec2::new(0.0, 28.0);
                emit_vfx(&mut vfx, VfxEvent::AlertBubble { pos });
            }
        }
        let targets = || {
            targets
                .iter()
                .copied()
                .chain(foes.iter().map(|foe| foe.feet))
        };

        // Hologram decoys and the hero are equally valid alert targets when
        // within range and unobstructed by solid terrain (superseded by turkey lure).
        let sight_x = match kind_init {
            MookKind::Scout | MookKind::AlienBrute => 300.0,
            MookKind::AlienMelter => 240.0,
            _ => 180.0,
        };
        // `sightRangeY` of the scout and the brute, who see only what is in front
        // of them.
        let facing = mook.facing;
        let is_lit = extra.as_deref().is_some_and(|ex| ex.suicide_armed);
        let notices = |d: Vec2| match kind_init {
            MookKind::Scout | MookKind::AlienBrute => {
                (d.y - 10.0).abs() <= 20.0 && d.x * facing > -5.0
            }
            MookKind::AlienMelter => {
                is_still && d.y.abs() <= 32.0 && (is_lit || d.x * facing > 0.0)
            }
            // [`crate::warlock::cast_spells`], [`boomer::vomit_at_hero`],
            // [`crate::hell_brute::raise_flames`], and
            // [`crate::alien_ai::run_climbers`] look for the hero.
            MookKind::Warlock
            | MookKind::HellBigGuy
            | MookKind::AlienFaceHugger
            | MookKind::AlienXenomorph
            | MookKind::Pig => false,
            kind => nature.is_none() && !kind.is_boomer(),
        };
        let target = if stunned
            || dancing
            || panicking
            || burning
            || attracted_turkey.is_some()
            || acting.is_some()
        {
            None
        } else {
            let eye = pos + Vec2::new(0.0, 10.0);
            targets()
                .filter(|p| {
                    let d = *p - pos;
                    d.x.abs() < sight_x
                        && d.y.abs() < 90.0
                        && notices(d)
                        && !sweep_solid_centered(
                            &grid,
                            eye,
                            *p + Vec2::new(0.0, 10.0),
                            Vec2::splat(2.0),
                        )
                        && door_on_way(&grid, eye, *p + Vec2::new(0.0, 10.0)).is_none()
                })
                .min_by(|a, b| {
                    a.distance_squared(pos)
                        .partial_cmp(&b.distance_squared(pos))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
        };
        let target = match (scout, target) {
            (Some(mut scout), Some(hero)) => {
                // `PolymorphicAI.LookForPlayer`.
                if view.is_none_or(|view| is_near(view, pos, Vec2::splat(-8.0))) {
                    scout.alert(hero, Some(hero));
                }
                None
            }
            (_, target) => target,
        };
        let is_alert = acting.is_none() && extra.as_deref().is_some_and(|ex| ex.mind.is_alert());
        let is_curious = extra.as_deref().is_some_and(|ex| ex.mind.is_curious());
        let (alert, dx) = match target {
            Some(p) => (true, p.x - pos.x),
            None => (is_alert, 0.0),
        };
        let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
        let on_chute = extra.as_deref().is_some_and(|e| e.parachute.is_some());
        let mut flies = false;
        if let Some(ex) = extra.as_deref_mut() {
            // `MookJetpack.Update`.
            if alert || is_curious {
                ex.alerted_for += dt;
            }
            flies = ex.flies();
        }
        let led_by = led.as_deref_mut().and_then(|led| led.keys.take());
        let led_by = led_by.filter(|_| !on_chute);
        let mut keys = None;
        let mut dir: f32 = 0.0;
        let mut detonate_suicide = false;
        let mut charging_suicide = false;
        let mut is_ball = false;
        let mut touches_hero = false;
        let mut touches_rider = false;
        let mut at_rest = false;
        let hunting = extra.as_deref().is_some_and(|e| e.brute.on);
        if stunned || dancing {
            // FlashBang / Freeze stun or Mariachi dance: stand still, no turning or firing.
            if hunting && let Some(ex) = extra.as_deref_mut() {
                ex.brute.halt((ex.brute.rest - dt).max(0.0));
            }
        } else if let Some(deed) = deed {
            dir = deed.side;
            if dir != 0.0 {
                mook.facing = dir;
            }
            at_rest = thinks && !alert;
        } else if kind.is_bomber()
            && (alert
                || extra
                    .as_deref()
                    .is_some_and(|e| e.suicide_armed || e.roused && hero_feet.is_some()))
        {
            // `MookSuicide` + `SuicideAI.cs`: screams, flashes red/white, charges
            // straight off ledges & ladder shafts at ~140 px/s with a 4.0 s fuse,
            // and detonates within 24 px of the hero (or when the fuse expires).
            charging_suicide = true;
            let is_undead = kind == MookKind::UndeadBomber;
            if let Some(ex) = extra.as_deref_mut() {
                if !ex.suicide_armed {
                    ex.suicide_armed = true;
                    ex.roused = false;
                    if !alert && let Some(hero) = hero_feet {
                        mook.facing = (hero.x - pos.x).signum();
                    }
                    ex.suicide_timer = 4.0;
                    emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                    if is_undead {
                        ex.suicide_timer = CHARGE_TIME;
                        emit_sfx(&mut sfx, Sfx::BomberCharge);
                    }
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::AlertBubble {
                            pos: pos + Vec2::new(0.0, 28.0),
                        },
                    );
                }
                ex.suicide_timer -= dt;
                if ex.suicide_timer <= 0.0 {
                    detonate_suicide = true;
                }
                let prev_flash = ex.flash_timer;
                ex.flash_timer += dt;
                if (prev_flash / 0.045).floor() != (ex.flash_timer / 0.045).floor() {
                    let spark_pos = pos
                        + if is_undead {
                            Vec2::new(4.0 * mook.facing, 10.0)
                        } else {
                            Vec2::new(0.0, 14.0)
                        };
                    if !is_undead {
                        emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: spark_pos });
                    }
                    emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos: spark_pos });
                }
                sprite.color = if !is_undead && ((ex.flash_timer * 14.0) as i32) % 2 == 0 {
                    Color::srgb(1.0, 0.32, 0.28)
                } else {
                    Color::WHITE
                };
            }
            if alert {
                if dx.abs() > 2.0 {
                    mook.facing = dx.signum();
                }
                if !is_undead
                    && dx.abs() <= 24.0
                    && target.is_some_and(|t| (t.y - pos.y).abs() <= 24.0)
                {
                    detonate_suicide = true;
                }
            }
            if panicking && let Some(ex) = extra.as_deref() {
                mook.facing = ex.panic_dir;
            }
            dir = if mook.facing != 0.0 {
                mook.facing
            } else {
                -1.0
            };
        } else if kind == MookKind::AlienMelter
            && let Some(ex) = extra.as_deref_mut()
            && (ex.suicide_armed || mook.grounded && (alert || ex.roused && hero_feet.is_some()))
        {
            // `AlienMelterAI.GetInput`.
            charging_suicide = true;
            is_ball = true;
            if !ex.suicide_armed {
                ex.suicide_armed = true;
                if let Some(hero) = hero_feet.filter(|_| ex.roused && !alert) {
                    mook.facing = (hero.x - pos.x).signum();
                }
                ex.suicide_timer = melter::FUSE_TIME;
                (mook.frame, mook.frame_counter) = (0, 0.0);
                emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                emit_sfx(&mut sfx, Sfx::MelterCurl);
                let bubble = VfxEvent::AlertBubble {
                    pos: pos + Vec2::new(0.0, 28.0),
                };
                emit_vfx(&mut vfx, bubble);
            }
            ex.suicide_timer -= dt * melter::FUSE_SPEED;
            detonate_suicide = ex.suicide_timer <= 0.0;
            if alert && dx.abs() > 2.0 {
                mook.facing = dx.signum();
            }
            if panicking {
                mook.facing = ex.panic_dir;
            }
            if !melter::curls(ex.suicide_timer) {
                dir = mook.facing;
                let is_near = targets().any(|hero| {
                    let way = hero - pos;
                    way.x * dir > 0.0 && way.abs().cmple(melter::NEAR).all()
                });
                if is_near {
                    ex.suicide_timer = ex.suicide_timer.min(melter::NEAR_FUSE);
                }
                if foes
                    .iter()
                    .any(|foe| foe.is_in_reach(pos, melter::FOE_NEAR))
                {
                    ex.suicide_timer = ex.suicide_timer.min(melter::FOE_FUSE);
                }
            }
        } else if kind == MookKind::AlienBrute
            && attracted_turkey.is_none()
            && let Some(ex) = extra.as_deref_mut()
            && (alert || hunting || ex.brute.rest > 0.0)
        {
            let prey = targets().min_by(|a, b| {
                let [a, b] = [a, b].map(|p| p.distance_squared(pos));
                a.total_cmp(&b)
            });
            if alert && !hunting {
                // `PolymorphicAI.FullyAlert`.
                ex.brute.on = true;
                ex.brute.halt(0.42);
                ex.brute.look_at = target.map(|p| p.x);
            }
            let chance = (mook.frame as f32 * 37.0 + pos.x * 0.7).sin() * 0.5 + 0.5;
            dir = ex.brute.think(&grid, &mut mook, pos, prey, chance, dt);
            if ex.brute.hurts() {
                let size = MookKind::Regular.unit_size();
                (touches_hero, touches_rider) =
                    meets(&|at| brute_strikes(pos, mook.facing, at, size));
            }
        } else if panicking || burning {
            if let Some(ex) = extra.as_deref_mut() {
                if ex.panic_dir == 0.0 {
                    ex.panic_dir = if mook.facing != 0.0 { mook.facing } else { 1.0 };
                }
                dir = ex.panic_dir;
                mook.facing = dir.signum();
            }
        } else if let Some(tpos) = attracted_turkey {
            if let Some(ex) = extra.as_deref_mut()
                && !ex.attracted
                && lure.is_none()
            {
                ex.attracted = true;
                emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
                emit_vfx(
                    &mut vfx,
                    VfxEvent::AlertBubble {
                        pos: pos + Vec2::new(0.0, 28.0),
                    },
                );
            }
            let tdx = tpos.x - pos.x;
            if tdx.abs() > 2.0 {
                mook.facing = tdx.signum();
            }
            if tdx.abs() > if lure.is_some() { 1.0 } else { 10.0 } {
                dir = mook.facing;
            }
        } else if alert {
            if let Some(ex) = extra.as_deref_mut() {
                ex.attracted = false;
                if ex.melee_cooldown > 0.0 {
                    ex.melee_cooldown = (ex.melee_cooldown - dt).max(0.0);
                }
            }
            // A skinless mook runs one column past the hero, or up to a wall.
            let charges = kind == MookKind::Skinless && mook.vel.x != 0.0;
            if dx.abs() > if charges { TILE } else { 2.0 } {
                mook.facing = dx.signum();
            }
            if kind.is_melee_charger() {
                // `MookDog`: he pounces toward the hero.
                if dx.abs() > 8.0 {
                    dir = mook.facing;
                }
                let dy_abs = target.map(|t| (t.y - pos.y).abs()).unwrap_or(999.0);
                let ready = extra.as_deref().is_none_or(|e| e.melee_cooldown <= 0.0);
                if ready && mook.grounded && dx.abs() <= 46.0 && dy_abs <= 30.0 {
                    emit_vfx(
                        &mut vfx,
                        puff_dust(DustKind::Jump, pos, mook.vel.x, mook.facing, false),
                    );
                    let lift = if kind == MookKind::MegaDog { 1.15 } else { 1.0 };
                    mook.vel = Vec2::new(mook.facing * 175.0, 155.0 * lift);
                    mook.grounded = false;
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.melee_cooldown = 0.75;
                    }
                    emit_sfx(&mut sfx, kind.leap_cry());
                }
                (touches_hero, touches_rider) =
                    meets(&|at| (at - pos).abs().cmple(Vec2::new(15.0, 24.0)).all());
            } else if kind == MookKind::Skinless {
                // `SkinlessMookAI.DoAlertedThink`: never stands still.
                dir = mook.facing;
            } else if dx.abs() > 72.0 {
                // `AlienMosquito`.
                dir = mook.facing;
            }
        } else if let Some(led_by) = led_by {
            dir = led_by.side();
            keys = Some(led_by);
            if kind == MookKind::AlienXenomorph && led.as_deref().is_some_and(|led| led.bites) {
                // `AlienXenomorph.RunFiring`.
                let jaws = pos + JAWS_AT * Vec2::new(mook.facing, 1.0);
                let size = MookKind::Regular.unit_size();
                (touches_hero, touches_rider) = meets(&|at| unit_in_reach(jaws, JAWS, at, size));
            }
        } else {
            if let Some(ex) = extra.as_deref_mut() {
                ex.attracted = false;
                if ex.melee_cooldown > 0.0 {
                    ex.melee_cooldown = (ex.melee_cooldown - dt).max(0.0);
                }
            }
            at_rest = true;
            dir = idle.step(dt, time.elapsed_secs(), &grid, kind, pos, &mut mook.facing);
            if std::mem::take(&mut idle.asks) {
                ask(&mut sfx, &mut vfx, entity, kind);
            }
        }

        if !at_rest {
            idle.forget();
        }
        if let Some(ex) = extra.as_deref().filter(|ex| ex.reflexes.stumbles())
            && dir == 0.0
            && mook.grounded
            && ex.blast_x != 0.0
        {
            // `MookTrooper.CheckFacingDirection`.
            mook.facing = -ex.blast_x.signum();
        }

        if touches_hero && !piloted_tank {
            if hero_metal && kind.is_dog() {
                // `Brominator.Damage`: the bite scares the dog itself.
                if let Some(ex) = extra.as_deref_mut() {
                    ex.panic = 2.0;
                    ex.panic_dir = -mook.facing;
                }
                emit_sfx(&mut sfx, kind.voice(Sfx::MookPanic));
            } else if hero_deflecting {
                mook.stun = mook.stun.max(0.6);
                mook.vel = Vec2::new(-mook.facing * 110.0, 120.0);
                mook.grounded = false;
                emit_sfx(&mut sfx, Sfx::Melee);
            } else if !hero_invuln {
                hero_melee_hit = true;
                emit_sfx(&mut sfx, kind.voice(Sfx::Melee));
            }
        }

        if touches_rider {
            rider_melee_hit = Some(mook.vel);
            emit_sfx(&mut sfx, kind.voice(Sfx::Melee));
        }

        if detonate_suicide {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            trigger_suicide_detonation(
                &mut commands,
                who,
                pos,
                &mut booms,
                &mut enemy_booms,
                &mut sfx,
                &mut vfx,
            );
            continue;
        }

        // Ledge & ladder-shaft edge check BEFORE horizontal acceleration
        // (`PolymorphicAI.SetupAvailableGridPoints` + `MookSuicide.GetGroundHeightGround`):
        // - Charging `MookSuicide`, panicking, burning, and turkey-attracted Mooks
        //   run straight off cliffs and ladder shafts!
        // - Alerted gun Mooks halt cleanly at the edge and shoot (no creeping).
        // - Calmly patrolling Mooks stop at the edge.
        // - A hunting brute walks and charges on over any edge.
        // - Whoever has a way to go jumps, climbs, and drops as it demands.
        let ignore_ledges = charging_suicide
            || panicking
            || burning
            || attracted_turkey.is_some()
            || hunting
            || keys.is_some()
            || thinks
            || is_pig;
        if !ignore_ledges && dir != 0.0 && mook.grounded {
            let lead_x = pos.x + dir * (MOOK_HALF.x + 2.0);
            let lead_col = ((lead_x + TILE * 0.5) / TILE).floor() as i32;
            let below_row = ((pos.y - 0.5 + TILE * 0.5) / TILE).floor() as i32;
            let on_floor =
                standing_on_one_way_platform(floors, Vec2::new(lead_x, pos.y), 0.1, true);
            if !grid.is_solid(lead_col, below_row) && on_floor.is_none() {
                if alert {
                    dir = 0.0;
                    mook.vel.x = 0.0;
                } else {
                    idle.give_up();
                    dir = 0.0;
                    mook.vel.x = 0.0;
                }
            }
        }

        // `MookHellBoomer.AddSpeedLeft`.
        let lifts_weight = kind.is_boomer() && matches!(mook.frame.rem_euclid(8), 5 | 6);
        // `SkinnedMook.GetFootPoofColor`.
        let bloody = kind == MookKind::Skinless;
        let was_grounded = mook.grounded;
        let (moved, landed_with) = if let (Some(led), Some(keys)) = (led.as_deref_mut(), &keys) {
            led.walk(&grid, &mut mook, pos, keys, dt)
        } else {
            if let Some(led) = led.as_deref_mut() {
                led.let_go();
            }
            // Gravity (gentle -48 px/s while parachuting; hover thrust for Jetpack / Mosquito).
            if flies && !stunned && !burning {
                let target_y = extra
                    .as_deref()
                    .map(|e| e.jetpack_y)
                    .filter(|&y| y > 0.0)
                    .unwrap_or(pos.y + 40.0);
                let bob = (time.elapsed_secs() * 4.0 + pos.x * 0.05).sin() * 6.0;
                mook.vel.y = ((target_y + bob - pos.y) * 5.0).clamp(-90.0, 110.0);
                if kind == MookKind::Jetpack
                    && let Some(ex) = extra.as_deref_mut()
                {
                    ex.jetpack_vfx -= dt;
                    if ex.jetpack_vfx <= 0.0 {
                        ex.jetpack_vfx = 0.09;
                        emit_vfx(
                            &mut vfx,
                            VfxEvent::FlamePuff {
                                pos: pos + Vec2::new(-mook.facing * 4.0, 4.0),
                            },
                        );
                    }
                }
            } else if on_chute {
                mook.vel.y = (mook.vel.y - MOOK_GRAVITY * 0.25 * dt).max(-48.0);
            } else {
                mook.vel.y = (mook.vel.y - MOOK_GRAVITY * dt).max(MOOK_MAX_FALL);
            }
            let (calm, alerted, scared) = kind.run_speeds();
            let mut speed = if kind == MookKind::Scout
                && let Some(led) = led.as_deref()
            {
                led.gait.speed
            } else if panicking || burning {
                scared
            } else if alert || charging_suicide {
                alerted
            } else {
                calm
            };
            if on_chute {
                // `Mook.AddSpeedLeft`.
                speed *= 0.4;
            }
            if lifts_weight {
                speed *= 0.3;
            }
            if grid.wire_at(pos).is_some() {
                speed *= 0.5;
            }
            mook.vel.x = if kind == MookKind::AlienBrute
                && let Some(ex) = extra.as_deref_mut()
            {
                ex.brute.pace(&mook, dir, speed, dt)
            } else if !mook.grounded || mook.vel.x.abs() > speed && !kind.is_boomer() {
                // In the air, in a pounce, or thrown by a blast.
                let target_vx = dir * speed;
                let accel = 260.0 * dt;
                if mook.vel.x < target_vx {
                    (mook.vel.x + accel).min(target_vx)
                } else {
                    (mook.vel.x - accel).max(target_vx)
                }
            } else if dir == 0.0 {
                ground_friction(mook.vel.x, dt)
            } else {
                stride(mook.vel.x, dir, speed, dt)
            };
            let mut delta = mook.vel * dt;
            if let Some(ex) = extra.as_deref_mut() {
                ex.blast_x *= (1.0 - 4.0 * dt).max(0.0);
                delta.x += ex.blast_x * dt;
            }
            let mut held = false;
            if let Some(half_width) = kind.half_width().filter(|_| delta.x != 0.0) {
                // `ConstrainToWalls`: the rays at `waistHeight` and below the head.
                let side = delta.x.signum();
                let reach = half_width + delta.x.abs();
                for height in [10.0, 20.0] {
                    let from = pos + Vec2::new(0.0, height);
                    if let Some((col, _)) = wall_ahead(&grid, from, side, reach) {
                        let face = col as f32 * TILE - side * TILE * 0.5;
                        let free = (face - pos.x) * side - half_width;
                        delta.x = side * free.clamp(0.0, delta.x.abs());
                        held = true;
                    }
                }
            }
            if at_rest && delta.x != 0.0 {
                // `Mook.ConstrainToFragileBarriers`: whoever is not calm runs
                // [`crate::doors::run_doors`] open.
                let side = delta.x.signum();
                let half_width = kind.half_width().unwrap_or(HALF_WIDTH);
                let ahead = |x: f32| pos + Vec2::new(x * side, 10.0);
                let reach = half_width + delta.x.abs();
                if let Some(gap) = door_on_way(&grid, ahead(-2.0), ahead(reach)) {
                    delta.x = side * (gap - 2.0 - half_width).clamp(0.0, delta.x.abs());
                    held = true;
                }
            }
            let (moved, hit_x, hit_y) = move_on_floors(&grid, floors, pos, kind.half(), delta);
            let hit_x = hit_x || held;
            let landed_with = (hit_y && !mook.grounded).then_some(-mook.vel.y);
            if hit_x {
                mook.vel.x = 0.0;
                if charging_suicide && !panicking {
                    // `SuicideAI.cs:148`: wall-blocked bomber burns fuse 3.5x faster
                    // and detonates against the wall instead of pacing away.
                    if let Some(ex) = extra.as_deref_mut() {
                        ex.suicide_timer -= dt * 2.5;
                    }
                } else {
                    idle.give_up();
                    if let Some(ex) = extra.as_deref_mut().filter(|_| !is_pig) {
                        ex.panic_dir = -ex.panic_dir;
                    }
                }
            }
            if hit_y {
                if mook.vel.y < 0.0 {
                    mook.grounded = true;
                    mook.vel.y = 0.0;
                } else {
                    mook.vel.y = 0.0;
                }
            } else {
                mook.grounded = false;
            }
            if is_ball
                && let Some(fall_speed) = landed_with
                && fall_speed > melter::BOUNCES_ABOVE
            {
                // `AlienMelter.Land`.
                mook.vel.y = fall_speed * melter::BOUNCE;
                mook.grounded = false;
                emit_sfx(&mut sfx, Sfx::MelterThump);
            }
            (moved, landed_with)
        };
        if let Some(led) = led.as_deref_mut() {
            led.landed_with = landed_with;
        }
        let climbs = led.as_deref().is_some_and(Led::climbs);

        // Fall damage (`Mook.FallDamage`).
        let mut died_from_fall = false;
        if let Some(ex) = extra.as_deref_mut() {
            if ex.was_grounded && !mook.grounded {
                ex.fall_start_y = pos.y;
            } else if !on_chute
                && !ex.was_grounded
                && mook.grounded
                && ex.fall_start_y - moved.y >= kind.deadly_fall()
            {
                died_from_fall = true;
            }
            ex.was_grounded = mook.grounded;
            if climbs {
                ex.fall_start_y = moved.y;
            }
        }
        // `MookSuicideUndead.Land` after the start of his charge.
        let ends_charge =
            kind == MookKind::UndeadBomber && charging_suicide && landed_with.is_some();
        if died_from_fall || ends_charge {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            if kind == MookKind::Suicide || ends_charge {
                trigger_suicide_detonation(
                    &mut commands,
                    who,
                    moved,
                    &mut booms,
                    &mut enemy_booms,
                    &mut sfx,
                    &mut vfx,
                );
            } else {
                let hp = extra.as_deref().map_or(1, |ex| ex.hp);
                let (left, vel) = if kind.is_heavy() {
                    // `FallDamage` of `MookHellBoomer`, `MookBigGuy`, and
                    // `MookHellBigGuy`.
                    let damage = if kind == MookKind::HellBigGuy { 41 } else { 30 };
                    (hp - damage, Vec2::new(0.0, 450.0))
                } else {
                    // `Mook.FallDamage`. `Death` does not touch the speed.
                    let slide = Vec2::new(mook.vel.x, 0.0);
                    (hp - 5, slide + gore::thrown_by(Vec2::ZERO))
                };
                spawn_mook_corpse(
                    &mut commands,
                    Some(&sprites),
                    moved + Vec2::new(0.0, kind.frame_dims().2),
                    vel,
                    mook.facing,
                    who,
                    Some(left),
                );
                gore::bleed(&mut vfx, kind, moved, vel);
                emit_sfx(&mut sfx, kind.voice(Sfx::MookDeath));
            }
            continue;
        }

        pos = moved;
        if pos.y < -TILE * 3.0 {
            mook.alive = false;
            if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
                commands.entity(para).try_despawn();
            }
            commands.entity(entity).try_despawn();
            commands.entity(mook.gun).try_despawn();
            continue;
        }
        // `TestVanDammeAnim.Land`.
        if let Some(fall_speed) = landed_with
            && fall_speed > LAND_DUST_MIN_FALL
        {
            emit_vfx(
                &mut vfx,
                puff_dust(DustKind::Land, moved, mook.vel.x, mook.facing, bloody),
            );
            if dir != 0.0 {
                emit_vfx(&mut vfx, foot_dust(moved + Vec2::Y, Vec2::Y, false));
            }
            if fall_speed > HARD_LANDING {
                let landing = VfxEvent::HardLanding {
                    feet: moved,
                    who: Walker::Unit(kind),
                };
                emit_vfx(&mut vfx, landing);
            }
        }
        if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref_mut()
        {
            let brute = &mut ex.brute;
            if let Some(fall_speed) = landed_with {
                // `AlienBrute.Land`.
                if fall_speed > 210.0 {
                    brute.halt(0.6);
                    brute.crouch = 6;
                    brute.slam = fall_speed > 260.0;
                    mook.vel.x = 0.0;
                    mook.frame_counter = 0.0;
                    dir = 0.0;
                }
                brute.shake = match fall_speed {
                    ..=60.0 => 0.0,
                    ..=210.0 => 0.3,
                    ..=260.0 => 0.5,
                    _ => 0.8,
                };
            }
            brute.skid_dust -= dt;
            if brute.skidding && mook.grounded && brute.skid_dust < 0.0 {
                brute.skid_dust = 0.03;
                brute.shake = brute.shake.max(0.05);
                for x in [12.0, -8.0] {
                    let at = pos + Vec2::new(x * mook.facing, 2.0);
                    emit_vfx(&mut vfx, foot_dust(at, mook.vel, false));
                }
            }
        }
        let (frame_w, frame_h, offset_y) = kind.frame_dims();
        tf.translation.x = pos.x;
        tf.translation.y = pos.y + offset_y;
        sprite.flip_x = mook.facing < 0.0;

        // Animation: idle col 0 / row 0, run row, airborne flailing row 2 when
        // falling, and raised hands in a panic, also under a parachute
        // (`Mook.AnimateJumping`).
        let moving = mook.vel.x.abs() > 5.0;
        let hurries = led.as_deref().is_some_and(|led| led.hurries);
        let (run_rate, run_frames, run_row, frames_per_puff) = kind.run_cycle(hurries);
        let raised_hands = if is_ball {
            None
        } else if who.headless {
            Some(kind.panic_cycle(false))
        } else if !(on_chute || moving && mook.grounded) {
            None
        } else if charging_suicide && !burning {
            // `MookSuicide.AnimateRunning` of an alerted bomber.
            let frames = if kind == MookKind::Suicide { 8 } else { 4 };
            Some((0.0334, 21, frames, 0))
        } else if hunting {
            // `willPanicWhenOnFire` of the brute is off.
            None
        } else {
            // `ScoutMook.AnimateRunning`.
            let waves = led.as_deref().is_some_and(|led| led.waves);
            (panicking || burning || waves).then(|| kind.panic_cycle(burning))
        };
        let airborne = !mook.grounded && !on_chute && !climbs;
        let stands = !moving && mook.grounded && !dancing;
        let pose = (extra.as_deref())
            .filter(|_| nature.is_some() && stands && raised_hands.is_none())
            .and_then(|ex| ex.reflexes.pose(kind, is_curious));
        // Against a wall too.
        let pig_runs = is_pig && dir != 0.0 && mook.grounded;
        let rate = if is_ball {
            melter::FRAME_TIME
        } else if pig_runs {
            run_rate
        } else if is_pig {
            if panicking || burning { 0.12 } else { 0.066 }
        } else if let Some((rate, ..)) = raised_hands {
            rate
        } else if dancing {
            0.066
        } else if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref()
        {
            ex.brute.pose(&mook, dir != 0.0).0
        } else if let Some(pose) = pose {
            pose.frame_time
        } else if moving && !airborne {
            run_rate * if lifts_weight { 1.65 } else { 1.0 }
        } else {
            0.0667
        };
        let is_crawler = matches!(kind, MookKind::AlienFaceHugger | MookKind::AlienMelter);
        if is_crawler && !is_ball && airborne && mook.vel.y > 20.0 {
            // `AlienFaceHugger.Jump` and `AnimateActualJumpingFrames`.
            mook.frame = if was_grounded { 0 } else { mook.frame.min(2) };
        }
        mook.frame_counter += dt;
        let mut frame_changed = false;
        while mook.frame_counter > rate {
            mook.frame_counter -= rate;
            mook.frame += 1;
            frame_changed = true;
            if let Some(ex) = extra.as_deref_mut().filter(|_| nature.is_some()) {
                let regains_feet = ex.reflexes.next_frame(kind, stands, is_curious);
                if regains_feet && ex.blast_x.abs() < 15.0 && kind.is_trooper() {
                    ex.blast_x = 0.0;
                }
            }
        }
        if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref_mut()
        {
            let brute = &mut ex.brute;
            if mook.grounded {
                brute.air_frames = [0, 0];
            } else if frame_changed {
                brute.air_frames[usize::from(mook.vel.y <= 50.0)] += 1;
            }
            if frame_changed {
                brute.crouch = (brute.crouch - 1).max(0);
                let steps = mook.grounded && dir != 0.0;
                let heavy = if brute.charge > 0.0 {
                    matches!(mook.frame % 7, 1 | 2 | 4 | 6)
                } else {
                    mook.frame % 10 == 0
                };
                if steps && heavy {
                    brute.shake = brute.shake.max(0.1);
                }
            }
        }
        // The panicking, burning, and charging frames raise no dust
        // (`Mook.AnimateRunning`, `MookSuicide.AnimateRunning`).
        if frame_changed
            && mook.frame % frames_per_puff == 0
            && moving
            && mook.grounded
            && kind.kicks_dust()
            && (is_pig || !(panicking || burning || charging_suicide))
        {
            emit_vfx(&mut vfx, run_dust(pos, mook.facing, bloody));
            emit_tread(&mut treads, Walker::Unit(kind), Move::Step, pos);
        }
        if is_ball
            && frame_changed
            && mook.frame % melter::FRAMES_PER_SOUND == 0
            && mook.grounded
            && mook.vel.x.abs() > 60.0
        {
            emit_sfx(&mut sfx, Sfx::MelterRoll);
        }
        let (body_col, body_row) = if is_ball {
            melter::ball_cell(mook.frame)
        } else if pig_runs {
            ((mook.frame.max(0) % run_frames) as usize, run_row)
        } else if is_pig {
            // `Animal.AnimateIdle`, also in the air.
            (25 + (mook.frame.max(0) % 6) as usize, 0)
        } else if let Some((_, first, frames, row)) = raised_hands {
            ((first + mook.frame.max(0) % frames) as usize, row)
        } else if dancing {
            // `AnimateDancingFrames`.
            let (first, row) = kind.dance_cell();
            ((first + mook.frame.max(0) % 12) as usize, row)
        } else if kind.is_dog() && !airborne {
            // `MookDog`: row 1 unaware run (`cols 0..7`), row 3 alerted charge (`cols 0..7`).
            if !mook.grounded {
                (2, 3)
            } else if moving {
                let row = if alert { 3 } else { 1 };
                ((mook.frame.max(0) % 8) as usize, row)
            } else {
                (0, 0)
            }
        } else if kind == MookKind::AlienBrute
            && let Some(ex) = extra.as_deref()
        {
            ex.brute.pose(&mook, dir != 0.0).1
        } else if climbs && let Some(led) = led.as_deref() {
            led.climbing_cell(pos)
        } else if airborne {
            kind.jump_cell(mook.vel, mook.frame)
        } else if let Some(pose) = pose {
            pose.cell
        } else if moving && mook.grounded {
            ((mook.frame.max(0) % run_frames) as usize, run_row)
        } else if kind == MookKind::AlienXenomorph {
            // `AnimateActualIdleFrames`.
            (19 + (mook.frame.max(0) % 7) as usize, 0)
        } else {
            (0, 0)
        };
        // Detach parachute canopy once the Mook touches solid ground.
        if let Some(ex) = extra.as_deref_mut()
            && let Some(para) = ex.parachute
        {
            if mook.grounded {
                commands.entity(para).try_despawn();
                ex.parachute = None;
                ex.fall_start_y = moved.y;
            } else if let Ok((_, _, mut ptf)) = para_q.get_mut(para) {
                ptf.translation.x = moved.x;
                ptf.translation.y = moved.y + MOOK_CANOPY;
            }
        }

        sprite.rect = Some(Rect::new(
            body_col as f32 * frame_w,
            body_row as f32 * frame_h,
            (body_col + 1) as f32 * frame_w,
            (body_row + 1) as f32 * frame_h,
        ));

        // `RunGun`.
        if mook.gun_frame > 0 {
            mook.fire_anim += dt;
            if mook.fire_anim > 0.0334 {
                mook.fire_anim -= 0.0334;
                mook.gun_frame -= 1;
            }
        }

        let can_fight = !(stunned || dancing || panicking || burning);
        let shoots = if nature.is_some() {
            // `UseFire`: `IsItVisible` and `IsItSortOfVisible`.
            let (height, margin) = match kind {
                MookKind::BigGuy => (8.0, Vec2::new(6.0, 13.0)),
                MookKind::Bazooka => (8.0, Vec2::new(4.0, 8.0)),
                _ => (0.0, Vec2::ZERO),
            };
            let at = pos + Vec2::Y * height;
            let is_in_picture = view.is_none_or(|view| is_near(view, at, margin));
            let holds = can_fight && deed.is_some_and(|deed| deed.fires);
            let delay = &mut mook.fire_timer;
            kind != MookKind::RiotShield
                && extra.as_deref_mut().is_some_and(|ex| {
                    let trigger = (holds, is_in_picture);
                    ex.reflexes.pull(kind, trigger, delay, dt)
                })
        } else if kind == MookKind::AlienMosquito && alert && can_fight {
            mook.fire_timer -= dt;
            let shoots = mook.fire_timer <= 0.0;
            if shoots {
                mook.fire_timer = if is_hard { 0.63 } else { 0.9 };
            }
            shoots
        } else {
            mook.fire_timer = mook.fire_timer.max(0.35);
            false
        };
        if shoots {
            if kind == MookKind::BigGuy {
                // `MookBigGuy`: rapid `0.07 s` minigun stream (`400 px/s`,
                // `ySpeed = random(-15..+30)`, brass shell ejection).
                if mook.gun_frame <= 1 {
                    mook.gun_frame = 3;
                }
                let muzzle = pos + Vec2::new(mook.facing * 17.0, 9.0);
                let spread_y = ((mook.frame as f32 * 37.0 + pos.x * 0.7).sin() * 22.5) + 7.5;
                commands.spawn((
                    EnemyBullet {
                        vel: Vec2::new(mook.facing * ENEMY_BULLET_SPEED, spread_y),
                        life: ENEMY_BULLET_LIFE,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(13.0)),
                        color: Color::srgb(1.0, 0.72, 0.30),
                        flip_x: mook.facing < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                ));
                emit_sfx(&mut sfx, Sfx::Rifle);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::MuzzleFlash {
                        pos: muzzle,
                        facing: mook.facing,
                    },
                );
                emit_vfx(
                    &mut vfx,
                    VfxEvent::ShellCasing {
                        pos: muzzle - Vec2::new(mook.facing * 6.0, 0.0),
                        facing: mook.facing,
                    },
                );
            } else if kind == MookKind::Grenadier {
                // `MookGrenadier`: lobs arcing grenade!
                let dx = hero_feet.map_or(0.0, |hero| hero.x - pos.x);
                let throw_vx = (dx.clamp(-160.0, 160.0) * 1.15).clamp(-190.0, 190.0);
                let muzzle = pos + Vec2::new(mook.facing * 8.0, 14.0);
                commands.spawn((
                    crate::enemies::EnemyBomb {
                        vel: Vec2::new(
                            if throw_vx.abs() < 40.0 {
                                mook.facing * 85.0
                            } else {
                                throw_vx
                            },
                            185.0,
                        ),
                        life: 2.2,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(12.0)),
                        color: Color::srgb(0.45, 0.85, 0.25),
                        ..default()
                    },
                    Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                ));
                emit_sfx(&mut sfx, Sfx::BroThrow);
            } else if kind == MookKind::Bazooka {
                // `MookBazooka`: fires `100 px/s` RPG rocket (`fireDelay = 1.4 s`, `-40` recoil).
                mook.gun_frame = 3;
                if let Some(ex) = extra.as_deref_mut() {
                    ex.blast_x = -40.0 * mook.facing;
                }
                let muzzle = pos + Vec2::new(mook.facing * 12.0, 8.0);
                let vel = Vec2::new(mook.facing * 100.0, 0.0);
                let wobble = crate::hanging::chance(time.elapsed_secs() + muzzle.x);
                crate::enemies::EnemyRocket::seeking(vel, wobble).launch(
                    &mut commands,
                    sprites.enemy_rocket.clone(),
                    muzzle.extend(Z_ENEMY_BULLET + 0.1),
                );
                emit_sfx(&mut sfx, Sfx::Rocket);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::MuzzleFlash {
                        pos: muzzle,
                        facing: mook.facing,
                    },
                );
            } else {
                mook.gun_frame = 3;
                let muzzle = pos + Vec2::new(mook.facing * 10.0, 8.0);
                commands.spawn((
                    EnemyBullet {
                        vel: Vec2::new(mook.facing * ENEMY_BULLET_SPEED, 0.0),
                        life: ENEMY_BULLET_LIFE,
                    },
                    Sprite {
                        image: sprites.bullet.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(12.0)),
                        color: Color::srgb(1.0, 0.55, 0.45),
                        flip_x: mook.facing < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                ));
                emit_sfx(&mut sfx, Sfx::Rifle);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::MuzzleFlash {
                        pos: muzzle,
                        facing: mook.facing,
                    },
                );
            }
        }
        let is_on_guard = acting.is_some_and(|acting| acting.is_alerted);
        // `PlayGreetingSound` of one without a [`Mind`].
        let greets = alert
            && nature.is_none()
            && !kind.is_bomber()
            && (kind.is_dog() || !kind.is_melee_charger() && can_fight);
        let was_aiming = extra
            .as_deref_mut()
            .is_none_or(|ex| std::mem::replace(&mut ex.aiming, greets));
        if greets && !was_aiming && !kind.is_alien() {
            emit_sfx(&mut sfx, kind.voice(Sfx::MookAlert));
            emit_vfx(
                &mut vfx,
                VfxEvent::AlertBubble {
                    pos: pos + Vec2::new(0.0, 28.0),
                },
            );
        }
        if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.get_mut(mook.gun) {
            let (gun_w, gun_x) = kind.gun_dims();
            let lift = match mook.vel.y {
                _ if !airborne => 0.0,
                y if y > 20.0 => 0.0,
                y if y < -55.0 => 2.0,
                _ => 1.0,
            };
            gun_tf.translation.x = pos.x + mook.facing * gun_x;
            gun_tf.translation.y = pos.y + SPRITE_OFFSET_Y + lift;
            gun_sprite.flip_x = mook.facing < 0.0;
            let running = moving && mook.grounded;
            // `DeactivateGun`: the arms of these frames are in the body sheet.
            let hidden = !kind.has_gun_sprite()
                || raised_hands.is_some()
                || pose.is_some_and(|pose| pose.hides_gun)
                || dancing
                || kind == MookKind::RiotShield && extra.as_deref().is_some_and(|e| !e.has_shield)
                || kind == MookKind::Skinless && alert && running;
            *gun_vis = if hidden {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
            // `MookTrooper.SetGunSprite`.
            let lowering = match extra.as_deref_mut() {
                Some(ex) if kind.is_trooper() => {
                    if mook.gun_frame > 0 {
                        ex.gun_lowering = 7;
                    } else if !(alert || is_on_guard || stunned) {
                        ex.gun_lowering = 0;
                    } else if (alert || is_on_guard) && frame_changed {
                        ex.gun_lowering = (ex.gun_lowering + 1).min(7);
                    }
                    ex.gun_lowering
                }
                _ => 7,
            };
            let run_col = if running { mook.frame.max(0) % 8 } else { 0 };
            let (gun_col, gun_row) = if kind == MookKind::RiotShield {
                (0, 0)
            } else if mook.gun_frame > 0 {
                (mook.gun_frame, 0)
            } else {
                match lowering {
                    0 => (run_col, 2),
                    1..=6 => (lowering, 3),
                    _ => (run_col, i32::from(running)),
                }
            };
            let corner = Vec2::new(gun_col as f32 * gun_w, gun_row as f32 * 32.0);
            gun_sprite.rect = Some(Rect::from_corners(corner, corner + Vec2::new(gun_w, 32.0)));
        }
    }

    if let Some(force) = rider_melee_hit
        && let Ok((mut back, _)) = riders.single_mut()
    {
        back.kill(force);
    }
    if hero_melee_hit
        && let Ok((_, intro, Some(mut life))) = player_q.single_mut()
        && !intro.is_some_and(|i| i.pending)
        && !life.dead
        && life.invuln <= 0.0
    {
        life.dead = true;
        life.timer = 1.8;
        life.hit_applied = false;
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
