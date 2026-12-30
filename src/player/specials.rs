//! Bro special types, timers, active buff/deflection updates, thrown grenades,
//! decoys, RC cars, teleport FX, and delayed/barrel explosions.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::block_fires::Ignition;
use crate::cutscene::CutsceneState;
use crate::doodads::{Blaze, BlindPulse, GAS_GRENADE, MookKind, burst_gas, feet_of, unit_in_reach};
use crate::input::PlayerInput;
use crate::slime::SlimeSpill;
use crate::terrain::{TerrainGrid, collides_solid_centered, move_and_collide, standing_on_solid};
use crate::vfx::{CameraShake, SLIME, VfxEvent, emit_vfx};

use super::*;

/// Distinct per-bro special behaviors matching each hero's original C#
/// `UseSpecial()` / `PressSpecial()` in `Assembly-CSharp.dll`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroSpecialKind {
    Grenade,
    DrunkRocketBarrage,
    TurkeyBomb,
    KatanaDash,
    RemoteRocket,
    Neuralyzer,
    MetalMode,
    LockOnVolley,
    IndianaRevolver,
    ChainsawRampage,
    SummonTwinBro,
}

pub fn special_kind(def: &BroDef) -> BroSpecialKind {
    match def.id {
        // 0 Rambro (Grenade), 2 Broracus (Cluster), 3 Brodell (Airstrike),
        // 4 BroHard (FlashBang), 9 Snake (Hologram+Teleport), 21 Broddock (Cluster),
        // 32 DirtyBrory (Molotov), 33 TankBro (callInTank Beacon),
        // 36 DemolitionBro (FreezeBomb), 39 Broffy (HolyWater),
        // 41 BroneyRoss (GrenadeSticky), 46 TollBroad (Cluster),
        // 47 TrentBroser (Airstrike)
        0 | 2 | 3 | 4 | 9 | 21 | 32 | 33 | 36 | 39 | 41 | 46 | 47 => BroSpecialKind::Grenade,
        1 => BroSpecialKind::DrunkRocketBarrage, // Brommando
        5 => BroSpecialKind::TurkeyBomb,         // MacBrover: explosive TURKEY decoy
        6 => BroSpecialKind::KatanaDash,         // Brade
        7 => BroSpecialKind::RemoteRocket,       // BroDredd: rocket_dredd homing
        8 => BroSpecialKind::Neuralyzer,         // BroInBlack (Brononymous): Neuralyzer
        10 => BroSpecialKind::MetalMode,         // Brominator: T-800 Metal Mode
        11 => BroSpecialKind::LockOnVolley,      // Brobocop: Auto-lock burst
        12 => BroSpecialKind::IndianaRevolver,   // Indiana: Revolver fan + indierope whip
        13 => BroSpecialKind::ChainsawRampage,   // Ash: Chainsaw Rampage
        15 => BroSpecialKind::SummonTwinBro,     // Boondock: Billy Connolly twin burst
        _ => BroSpecialKind::Grenade,
    }
}

#[derive(Component)]
pub struct Grenade {
    pub vel: Vec2,
    pub life: f32,
    pub spin: f32,
    pub def: bro_defs::SpecialDef,
    pub stuck: bool,
}

/// Child projectile kind spawned by a multi-wave [`ClusterWaves`] grenade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClusterChild {
    MolotovFire,
    Shrapnel,
}

/// Multi-wave cluster state attached to `GrenadeCluster` specials from
/// Broddock (`id = 21`) and Toll Broad (`id = 46`) (`GrenadeCluster.cs:10-41`).
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct ClusterWaves {
    pub left: u8,
    pub delay: f32,
    pub force_m: f32,
    pub child: ClusterChild,
}

/// `GrenadeMolotovFire`: a flame that flies out of a Molotov.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct MolotovFire {
    /// `flameCounter` and `flameCount`.
    clock: f32,
    flames: u32,
}

/// Decoy spawned by `GrenadeHologram`; fades out after 2 s.
#[derive(Component)]
pub struct HologramDecoy {
    pub timer: f32,
}

/// `BarrelBlock.Explode`: 12 to the enemies, and 1 more to everyone.
pub const BARREL_DAMAGE: i32 = 13;

/// Among the variants of the barrels: a pipe.
pub const PIPE_BLAST: usize = 5;

/// A barrel that blows up here (`BarrelBlock.Explode`).
#[derive(Component)]
pub struct BarrelExplosion {
    /// See [`TerrainGrid::roll_barrels`].
    pub variant: usize,
}

/// A blast after a delay (`ExplodingHeartCountDown`).
#[derive(Component)]
pub struct DelayExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
    pub units: UnitBlast,
    pub blaze: Blaze,
}

/// Freeze pulse emitted by Demolition Bro's Freeze Bomb (`FreezeGrenade`).
#[derive(Message)]
pub struct FreezePulse {
    pub pos: Vec2,
    pub radius: f32,
}

/// Where a [`PanicPulse`] sends the enemies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flee {
    /// Away from the point of the pulse.
    Away,
    /// To the given side for every enemy.
    Side(f32),
    /// On in the direction in which the enemy walks (`runRandomDirection`).
    Onward,
}

/// Frightens the enemies around a point (`Map.PanicUnits`). Walls do not
/// protect from it.
#[derive(Message, Clone, Copy, Debug)]
pub struct PanicPulse {
    pub pos: Vec2,
    /// `xRange` and `yRange`; the size of the enemy is added to them.
    pub reach: Vec2,
    pub flee: Flee,
    pub time: f32,
    /// `forgetPlayer`: a soldier who has seen the hero is calm afterwards.
    pub forgets: bool,
}

/// `Map.HitProjectiles` of an attack without a bullet: it damages the enemy
/// missiles in a box. Without a `delay` a destroyed one explodes at once.
#[derive(Message, Clone, Copy, Debug)]
pub struct MissileHit {
    pub pos: Vec2,
    pub reach: Vec2,
    pub damage: i32,
    pub delay: f32,
}

pub(crate) fn emit_missile_hit(
    out: &mut Option<ResMut<Messages<MissileHit>>>,
    pos: Vec2,
    reach: Vec2,
    damage: i32,
    delay: f32,
) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(MissileHit {
            pos,
            reach,
            damage,
            delay,
        });
    }
}

pub(crate) fn emit_panic(
    out: &mut Option<ResMut<Messages<PanicPulse>>>,
    pos: Vec2,
    reach: Vec2,
    flee: Flee,
    (time, forgets): (f32, bool),
) {
    if let Some(msgs) = out.as_deref_mut() {
        msgs.write(PanicPulse {
            pos,
            reach,
            flee,
            time,
            forgets,
        });
    }
}

/// `Grenade.RunWarnings`: in the last half second of the fuse the enemies run
/// on in their own direction, sometimes over the grenade.
pub(crate) fn warn_of_grenade(out: &mut Option<ResMut<Messages<PanicPulse>>>, pos: Vec2) {
    emit_panic(out, pos, Vec2::splat(28.0), Flee::Onward, (0.9, false));
}

/// Bronnar Jensen's drivable RC Explosive Buggy (`Dolph_Buggy_anim`, 32×32,
/// `RemoteControlExplosiveCar.cs:1-113`).
#[derive(Component)]
pub struct RemoteControlCar {
    pub vel: Vec2,
    pub dir: f32,
    pub life: f32,
    pub anim_time: f32,
    pub noise_delay: f32,
    pub grounded: bool,
    pub jump_hold: f32,
    pub was_jump: bool,
    pub damage: i32,
    pub range: f32,
}

/// Short-lived special visual overlay (`BrondleFly_teleport`, `indierope`,
/// `boondockbro_leeroy_anim`).
#[derive(Component)]
pub struct TeleportFx {
    pub timer: f32,
    pub duration: f32,
    pub frames: u32,
    pub frame_w: f32,
    pub frame_h: f32,
}

#[derive(Message, Clone, Copy, Debug, Default)]
pub struct Explosion {
    pub pos: Vec2,
    /// Of what it shows, digs, and breaks.
    pub radius: f32,
    pub damage: i32,
    /// `DamageType.Fire` of its `DamageGround`: wood catches fire instead of breaking.
    pub is_fire: bool,
    /// By default it touches nobody.
    pub units: UnitBlast,
}

/// What `Map.ExplodeUnits` does to the units: it hurts the enemies nearby, and it throws
/// the others and the heroes whom it does not hurt.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UnitBlast {
    /// How near the middle of a unit must be.
    pub range: f32,
    /// `killRange`: nearer than that it hurts the enemies.
    pub kill: f32,
    pub force: f32,
    /// `yI`.
    pub lift: f32,
    /// How far its middle is above that of the [`Explosion`].
    pub rise: f32,
    /// The hero is its `damageSender`, whom it throws only within `killRange`.
    pub is_own: bool,
    /// `DamageType.Fire`: it sets the enemies alight.
    pub is_fire: bool,
    /// `DamageType.Plasma`: whomever it hurts blows up a moment later, too.
    pub is_plasma: bool,
}

impl UnitBlast {
    /// In the order of `Map.ExplodeUnits`.
    pub const fn new(range: f32, kill: f32, force: f32, lift: f32) -> Self {
        Self {
            range,
            kill,
            force,
            lift,
            rise: 0.0,
            is_own: false,
            is_fire: false,
            is_plasma: false,
        }
    }

    pub const fn raised(self, rise: f32) -> Self {
        Self { rise, ..self }
    }

    pub const fn own(self) -> Self {
        Self {
            is_own: true,
            ..self
        }
    }

    pub const fn fiery(self) -> Self {
        Self {
            is_fire: true,
            ..self
        }
    }

    pub const fn charging(self) -> Self {
        Self {
            is_plasma: true,
            ..self
        }
    }

    /// How a blast at `pos` throws a hero whom it does not hurt.
    pub fn force_on_hero(&self, pos: Vec2, feet: Vec2) -> Option<Vec2> {
        let way = feet + HERO_MIDDLE - Vec2::Y * self.rise - pos;
        let force = way / way.length().max(65.0) * self.force + Vec2::Y * self.lift;
        let reach = if self.is_own { self.kill } else { self.range };
        (way.length() < reach && self.force > 0.0).then_some(force)
    }
}

/// `Map.ExplodeUnits` of the end of a vehicle: it touches only the units and hurts only
/// the enemies.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct WreckBlast {
    pub pos: Vec2,
    pub damage: i32,
    pub units: UnitBlast,
    /// `GiveHeroesDeathGrace`.
    pub gives_grace: bool,
}

impl WreckBlast {
    pub const fn giving_grace(self) -> Self {
        Self {
            gives_grace: true,
            ..self
        }
    }
}

/// Hostile explosion emitted by enemy bombers (`MookSuicide.cs:204-260`) that
/// damages tanks and kills the hero unless invulnerable.
#[derive(Message, Clone, Copy, Debug)]
pub struct EnemyExplosion {
    pub pos: Vec2,
    pub radius: f32,
    pub damage: i32,
}

/// `MookSuicide.MakeEffects` and `MookJetpack.Explode`, from his feet.
pub const BOMBER_BLAST: UnitBlast = UnitBlast::new(40.0, 40.0, 800.0, 300.0);

/// `unit.height / 2` of every hero and villager, from the feet.
pub const HERO_MIDDLE: Vec2 = Vec2::new(0.0, 3.0);

/// `blastForce` of all grenades.
pub const GRENADE_FORCE: f32 = 50.0;
/// `yI` of `Map.ExplodeUnits` in `Grenade.Death`.
pub const GRENADE_LIFT: f32 = 400.0;

/// `Grenade.Death` in the middle of its [`Explosion`]: how it looks and sounds.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct GrenadeBlast {
    pub pos: Vec2,
    pub radius: f32,
    /// `friendlyFire`: it strikes the enemies near it twice, and those farther away once.
    pub is_evil: bool,
}

/// `Grenade.Death` of a hero's grenade.
pub(crate) fn blow_up_grenade(
    booms: &mut MessageWriter<Explosion>,
    grenades: &mut Option<ResMut<Messages<GrenadeBlast>>>,
    boom: Explosion,
    lift: f32,
) {
    let units = UnitBlast::new(boom.radius * 1.3, boom.radius, GRENADE_FORCE, lift);
    booms.write(Explosion {
        units: units.own(),
        ..boom
    });
    if let Some(grenades) = grenades.as_deref_mut() {
        grenades.write(GrenadeBlast {
            pos: boom.pos,
            radius: boom.radius,
            is_evil: false,
        });
    }
}

/// Blue plasma sonic explosion emitted by Bro in Black's `NoisyCricket`.
#[derive(Message, Clone, Copy, Debug)]
pub struct NoisyExplosion(pub Explosion);

/// A blast that covers the units in acid.
#[derive(Message, Clone, Copy, Debug)]
pub struct AcidExplosion {
    pub blast: Explosion,
    /// How near the heroes must be.
    pub heroes: f32,
    /// Its middle for the ground, the range of `MapController.DamageGround`, and
    /// the damage.
    pub ground: (Vec2, f32, i32),
}

/// The middle of a pipe that blows up. It digs less than any other blast.
#[derive(Message, Clone, Copy, Debug)]
pub struct PipeBlast(pub Vec2);

/// Handles 2nd-press triggers BEFORE `update_player` spends ammo:
/// - MacBrover (5): detonate active Turkey decoy immediately.
/// - Snake Broskin (9): teleport to active Hologram decoy.
/// - Brobocop (11): execute `Brobocop.FireSpecial` on all locked targets immediately.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_special_retriggers(
    mut commands: Commands,
    input: Res<PlayerInput>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut booms: MessageWriter<Explosion>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut set: ParamSet<(
        Query<(&mut Player, &mut Transform, Option<&PlayerLife>)>,
        Query<(Entity, &mut Grenade, &mut Transform)>,
        Query<(Entity, &HologramDecoy, &Transform), Without<Grenade>>,
        Query<&mut BrobocopTargeting>,
        Query<(
            Entity,
            &mut Bullet,
            &Transform,
            Option<&mut RemoteRocketState>,
        )>,
    )>,
) {
    let Some(b) = buffs.as_deref_mut() else {
        return;
    };
    b.retriggered_this_frame = false;
    b.rambro_threw_grenade = false;
    let def_id = active_bro.map(|a| a.0.id).unwrap_or(0);
    // `TestVanDammeAnim.PressHighFiveMelee` -> `ThrowBackGrenade`: knife/kick/whip/bat bros
    // kick/throw a nearby live grenade within 20 px instead of slashing air.
    if (super::bros::uses_knife(def_id) || matches!(def_id, 3 | 4 | 9 | 21))
        && input.melee_just_pressed
    {
        let player_info = set
            .p0()
            .single()
            .ok()
            .filter(|(_, _, life)| !life.is_some_and(|l| l.dead))
            .map(|(p, tf, _)| {
                (
                    tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                    p.facing,
                    p.using_special,
                )
            });
        if let Some((ppos, dir, blocked)) = player_info
            && !blocked
        {
            let mut gq = set.p1();
            if super::bros::rambro::try_throw_back_grenade(ppos, dir, &mut gq, &mut sfx) {
                b.rambro_threw_grenade = true;
            }
        }
    }
    if !input.special_just_pressed {
        return;
    }
    if def_id == 7 {
        let mut rq = set.p4();
        if super::bros::dredd::trigger_remote_rocket_retrigger(
            &mut commands,
            b,
            &mut booms,
            &mut sfx,
            &mut vfx,
            &mut rq,
        ) {
            return;
        }
    }
    if def_id == 11 {
        let mut fired_any = false;
        for mut tgt in &mut set.p3() {
            if !tgt.firing {
                tgt.firing = true;
                tgt.fire_timer = 0.0;
                fired_any = true;
            }
        }
        if fired_any {
            b.retriggered_this_frame = true;
        }
        return;
    }
    if def_id == 5 {
        let turkeys: Vec<(Entity, Vec2)> = set
            .p1()
            .iter()
            .filter(|(_, g, _)| g.def.class == "SachelPackTurkey")
            .map(|(e, _, tf)| (e, tf.translation.truncate()))
            .collect();
        if !turkeys.is_empty() {
            for (e, pos) in turkeys {
                super::bros::macbrover::detonate_turkey(
                    &mut commands,
                    &mut booms,
                    &mut sfx,
                    &mut vfx,
                    pos,
                );
                commands.entity(e).try_despawn();
            }
            if let Ok((mut player, _, _)) = set.p0().single_mut() {
                player.gun_frame = 3;
                player.gun_counter = 0.0;
            }
            b.retriggered_this_frame = true;
        }
    } else if def_id == 9 {
        let decoy = set
            .p2()
            .iter()
            .next()
            .map(|(e, _, tf)| (e, tf.translation.truncate()));
        if let Some((_, dpos)) = decoy {
            // `SnakeBroskin.PressSpecial`: start flipping-off taunt (`row 10 cols 25..=28`)
            // even at 0 special ammo; frame 4 triggers `StartTeleportToHologram` (`0.75 s`)!
            b.snake_holo_active = true;
            b.snake_holo_pos = Vec2::new(dpos.x, (dpos.y - SPRITE_OFFSET_Y + 4.0).max(8.0));
            b.snake_glider_active = false;
            if !b.snake_fade_to_holo
                && let Ok((mut player, _, life)) = set.p0().single_mut()
                && !life.is_some_and(|l| l.dead)
                && !player.using_special
            {
                b.snake_flipping_off = true;
                player.using_special = true;
                player.special_thrown = false;
                player.frame = 0;
                player.frame_counter = 0.0;
                player.frame_rate = super::bros::snake::FLIP_OFF_FRAME_RATE;
            }
            b.retriggered_this_frame = true;
        }
    }
}

/// Ticks timed special forms (`Brominator` Metal Mode, `Brodator` Stealth Cloak,
/// `Ash` Chainsaw Rampage, `Anderbro` Bullet Return Zone),
/// swaps body/gun sheets while active, shreds enemies in front during Ash's
/// rampage, and reflects `EnemyBullet`s during Anderbro's return zone.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_special_buffs(
    mut commands: Commands,
    time: Res<Time>,
    input: Option<Res<PlayerInput>>,
    sprites: Res<PlayerSprites>,
    active_bro: Option<Res<ActiveBroDef>>,
    grid: Option<Res<TerrainGrid>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut booms: Option<ResMut<Messages<Explosion>>>,
    mut panics: Option<ResMut<Messages<PanicPulse>>>,
    mut blinds: Option<ResMut<Messages<BlindPulse>>>,
    mut broffy_halos: Query<
        (Entity, &mut Transform, &mut Sprite),
        (
            With<super::bros::broffy::BroffyHalo>,
            Without<Player>,
            Without<GunVisual>,
            Without<crate::doodads::EnemyBullet>,
            Without<Bullet>,
            Without<IndianaWhipVisual>,
            Without<BradeAfterimage>,
            Without<NeuraliserBeam>,
        ),
    >,
    mut set: ParamSet<(
        Query<
            (&Player, &Transform, &mut Sprite, Option<&mut PlayerLife>),
            (
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            &mut Sprite,
            (
                With<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<(Entity, &crate::doodads::EnemyBullet, &Transform)>,
        Query<
            (
                Entity,
                &mut Bullet,
                &mut Transform,
                &mut Sprite,
                Option<&mut RemoteRocketState>,
            ),
            (
                Without<Player>,
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            (&mut Transform, &mut Sprite, &mut Visibility),
            (
                With<IndianaWhipVisual>,
                Without<Player>,
                Without<GunVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            (Entity, &mut BradeAfterimage, &mut Sprite),
            (
                Without<Player>,
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            (Entity, &mut NeuraliserBeam, &mut Transform, &mut Sprite),
            (
                Without<Player>,
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<BradeAfterimage>,
            ),
        >,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let Some(mut b) = buffs else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let was_metal = b.metal_timer > 0.0;
    b.metal_timer = (b.metal_timer - dt).max(0.0);
    let metal_ended = was_metal && b.metal_timer <= 0.0;
    b.deflect_timer = (b.deflect_timer - dt).max(0.0);

    let (player_pos, facing, hero_alive) = {
        let mut pq = set.p0();
        let Ok((player, tf, mut body, mut life)) = pq.single_mut() else {
            return;
        };
        let alive = life.as_deref().is_none_or(|l| !l.dead);
        if let Some(l) = life.as_deref_mut() {
            if b.metal_timer > 0.0 {
                l.invuln = l.invuln.max(0.15);
            } else if metal_ended {
                // `Brominator.Update`: `SetInvulnerable(0.5f)` upon reverting to human.
                l.invuln = l.invuln.max(super::bros::brominator::METAL_END_INVULN);
            }
        }
        let use_alt = b.metal_timer > 0.0 && sprites.alt_body.is_some();
        let is_extra_body = sprites.extra.iter().any(|h| *h == body.image);
        if use_alt {
            let desired = sprites.alt_body.as_ref().unwrap();
            if body.image != *desired {
                body.image = desired.clone();
            }
        } else if !is_extra_body && body.image != sprites.body {
            body.image = sprites.body.clone();
        }
        let desired_color = if b.brodator.stealth_time > 0.0 {
            super::bros::brodator::stealth_glitch_color(&b.brodator)
        } else {
            Color::WHITE
        };
        if body.color != desired_color {
            body.color = desired_color;
        }
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            player.facing.signum(),
            alive,
        )
    };
    {
        let mut gq = set.p1();
        if let Ok(mut gun) = gq.single_mut() {
            let use_alt = b.metal_timer > 0.0 && sprites.alt_gun.is_some();
            let is_extra_gun = sprites.extra.iter().any(|h| *h == gun.image);
            if use_alt {
                let desired = sprites.alt_gun.as_ref().unwrap();
                if gun.image != *desired {
                    gun.image = desired.clone();
                }
            } else if !is_extra_gun && gun.image != sprites.gun {
                gun.image = sprites.gun.clone();
            }
            gun.color = if b.brodator.stealth_time > 0.0 {
                super::bros::brodator::stealth_glitch_color(&b.brodator)
            } else {
                Color::WHITE
            };
        }
    }

    // Brommando (`id=1`): anchored staggered follow-up DrunkRockets (`0.1333 s`).
    if b.brommando_barrage_left > 0 {
        let sdef = active_bro
            .as_deref()
            .map(|a| a.0.special)
            .unwrap_or(bro_defs::BROS[1].special);
        let simage = sprites
            .special
            .clone()
            .unwrap_or_else(|| sprites.grenade.clone());
        super::bros::brommando::tick_drunk_barrage(
            &mut commands,
            &mut b,
            sdef,
            simage,
            &mut sfx,
            &mut vfx,
            dt,
        );
    }

    // BroDredd (`id=7`): 4-way crisp RemoteRocket steering, nose-forward rotation,
    // smoke trail, enemy panic, Fire-to-detonate after 0.56s, and 0.25s post-delay!
    {
        let mut rq = set.p3();
        super::bros::dredd::update_remote_rocket(
            &mut commands,
            &mut b,
            input.as_deref(),
            &mut sfx,
            &mut vfx,
            &mut booms,
            &mut panics,
            &mut rq,
            dt,
        );
    }

    // Fade out Brade / Anderbro afterimages (`CreateFaderTrailInstance`).
    {
        let mut aq = set.p5();
        super::bros::brade::update_afterimages(&mut commands, &mut aq, dt);
    }

    // `IndianaBrones.DrawWhip` (`IndianaBrones.cs:700-762`)
    {
        let is_indiana = active_bro.as_deref().is_some_and(|a| a.0.id == 12);
        let mut wq = set.p4();
        if let Ok((mut wtf, mut wsp, mut wvis)) = wq.single_mut() {
            super::bros::indiana::update_whip_visual(
                is_indiana, &b, &sprites, player_pos, facing, &mut wtf, &mut wsp, &mut wvis,
            );
        }
    }

    // Brolander Quickening deflect (half 48 at `(X, Y+24)`), Broden dash deflect
    // (radius 16 at `(X+dir, Y+6)`), BrocSnipes deflect (10 px / 16 px during dash
    // at `(X+6*dir, Y+6)`), OR Brade/Anderbro/Bronan melee bullet deflection:
    let broc_dash = b.broc_snipes.combo.dash.active;
    let broden_dash = b.broden.dash_time > 0.0;
    let is_broc = active_bro
        .as_deref()
        .is_some_and(|a| super::bros::uses_broc_deflect(a.0.id));
    if b.deflect_timer > 0.0 || b.brolander.zapping || broc_dash || broden_dash {
        let is_quickening = b.brolander.zapping;
        let center = if is_quickening {
            player_pos + Vec2::new(0.0, 24.0)
        } else if broden_dash {
            player_pos + Vec2::new(facing * 1.0, 6.0)
        } else if broc_dash || is_broc {
            player_pos + Vec2::new(facing * 6.0, 6.0)
        } else {
            player_pos + Vec2::new(facing * 12.0, 9.0)
        };
        let rad = if is_quickening {
            48.0
        } else if broden_dash || broc_dash {
            16.0
        } else if is_broc {
            10.0
        } else {
            28.0
        };
        let caught: Vec<(Entity, Vec2, Vec2)> = set
            .p2()
            .iter()
            .filter(|(_, _, tf)| tf.translation.truncate().distance(center) <= rad)
            .map(|(e, eb, tf)| (e, tf.translation.truncate(), eb.vel))
            .collect();
        if !caught.is_empty() {
            emit_sfx(&mut sfx, Sfx::SwordSlash);
            let rdef = bro_defs::ProjectileDef {
                class: "BulletRambro",
                sprite: None,
                frame_w: 16.0,
                frame_h: 16.0,
                frames: 1,
                draw_w: 16.0,
                draw_h: 16.0,
                damage: 8,
                life: 0.8,
                size: 8.0,
                affect_scenery: true,
                wide: false,
                horizontal: true,
                explode_range: 0.0,
                gravity: 0.0,
                bounce_x: 0.0,
                bounce_y: 0.0,
                friction: 0.0,
                max_penetrations: 1,
            };
            let img = sprites.projectile.clone().unwrap_or_default();
            for (e, pos, vel) in caught {
                commands.entity(e).try_despawn();
                let rvel = -vel.normalize_or_zero() * 420.0;
                commands.spawn((
                    Bullet {
                        vel: rvel,
                        life: rdef.life,
                        anim_time: 0.0,
                        def: rdef,
                        pierce_left: 2,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        image: img.clone(),
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        color: Color::srgb(0.6, 1.0, 0.7),
                        flip_x: rvel.x < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                ));
            }
        }
    }

    // Sync Broffy's `EXTRA_HALO` (`BroffyHalo`) while `blessed > 0`, and clean
    // it up on expiry, death, or bro switch (`BroHalo.cs:1-54`).
    {
        let active_id = active_bro.as_deref().map(|a| a.0.id).unwrap_or(0);
        super::bros::broffy::sync_halo(
            &mut commands,
            active_id,
            hero_alive,
            player_pos,
            &sprites,
            &mut b,
            &mut broffy_halos,
        );
    }

    // Step Bro in Black's growing, black/white strobing `Neuraliser` flash beam.
    {
        let mut nq = set.p6();
        super::bros::broinblack::tick_neuraliser_beams(
            &mut commands,
            grid.as_deref(),
            &mut blinds,
            &mut nq,
            dt,
        );
    }
}

/// Drives Bronnar Jensen's player-controlled RC Explosive Buggy along terrain,
/// panics nearby Mooks every `0.05 s`, and detonates on command, owner death,
/// enemy fire, or `10 s` fuse expiry (`RemoteControlExplosiveCar.cs:20-113`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rc_cars(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut booms: MessageWriter<Explosion>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut panics: Option<ResMut<Messages<PanicPulse>>>,
    mut missile_hits: Option<ResMut<Messages<MissileHit>>>,
    mut set: ParamSet<(
        Query<(Entity, &mut RemoteControlCar, &mut Transform, &mut Sprite)>,
        Query<
            (
                Entity,
                &crate::doodads::Mook,
                Option<&mut crate::doodads::MookExtra>,
                &Transform,
            ),
            Without<RemoteControlCar>,
        >,
        Query<(Entity, &Transform), With<crate::doodads::EnemyBullet>>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }

    // If `ActiveSpecialBuffs` says no car is owned (e.g., after a bro switch
    // calling `clear_modes`), despawn any leftover RC car immediately.
    if let Some(b) = buffs.as_deref_mut()
        && b.bronnar_jensen.car.is_none()
    {
        let stale: Vec<Entity> = set.p0().iter().map(|(e, _, _, _)| e).collect();
        for e in stale {
            commands.entity(e).try_despawn();
        }
        return;
    }

    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    let (drive, explode_req) = buffs
        .as_deref()
        .map(|b| (b.bronnar_jensen.drive, b.bronnar_jensen.explode))
        .unwrap_or_default();

    let enemy_shots: Vec<(Entity, Vec2)> = set
        .p2()
        .iter()
        .map(|(e, tf)| (e, tf.translation.truncate()))
        .collect();

    let car_half = Vec2::new(7.0, 6.0);
    let mut detonations: Vec<(Vec2, i32, f32)> = Vec::new();
    let mut any_live_car = false;

    for (entity, mut car, mut tf, mut sprite) in &mut set.p0() {
        car.life -= dt;
        car.anim_time += dt;

        // Player-driven horizontal acceleration & ground friction
        // (`TestVanDammeAnim.CalculateMovement`, `speed = 130`).
        if drive.left && !drive.right {
            car.dir = -1.0;
            car.vel.x =
                super::movement::accel_left(car.vel.x, super::bros::bronnar_jensen::CAR_SPEED, dt);
        } else if drive.right && !drive.left {
            car.dir = 1.0;
            car.vel.x =
                super::movement::accel_right(car.vel.x, super::bros::bronnar_jensen::CAR_SPEED, dt);
        } else if car.grounded {
            car.vel.x = apply_ground_friction(car.vel.x, dt);
        }

        // Player-driven jump (`_jumpForce = 260`, `jumpTime = 0.123`).
        let jump_pressed = drive.jump && !car.was_jump;
        if jump_pressed && car.grounded {
            car.vel.y = super::bros::bronnar_jensen::CAR_JUMP_FORCE;
            car.grounded = false;
            car.jump_hold = super::bros::bronnar_jensen::CAR_JUMP_TIME;
            emit_sfx(&mut sfx, Sfx::Jump);
        }
        if drive.jump && !car.grounded && car.jump_hold > 0.0 {
            car.vel.y = car.vel.y.max(super::bros::bronnar_jensen::CAR_JUMP_FORCE);
            car.jump_hold = (car.jump_hold - dt).max(0.0);
        } else {
            car.jump_hold = 0.0;
        }
        car.was_jump = drive.jump;

        car.vel.y = (car.vel.y - GRAVITY * dt).max(super::bros::bronnar_jensen::CAR_MAX_FALL_SPEED);

        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        let (moved, hit_x, hit_y) = move_and_collide(&grid, feet, car_half, car.vel * dt);
        if hit_x {
            car.vel.x = 0.0;
        }
        if hit_y && car.vel.y > 0.0 {
            car.vel.y = 0.0;
            car.jump_hold = 0.0;
        }
        let grounded = (hit_y && car.vel.y <= 0.0)
            || (standing_on_solid(&grid, moved, car_half.x) && car.vel.y <= 0.0);
        if grounded {
            car.vel.y = 0.0;
            car.jump_hold = 0.0;
        }
        car.grounded = grounded;

        let center = moved + Vec2::new(0.0, 6.0);
        let hit_by_shot = enemy_shots.iter().find_map(|&(se, sp)| {
            if (sp.x - center.x).abs() <= car_half.x + 3.0
                && (sp.y - center.y).abs() <= car_half.y + 3.0
            {
                Some(se)
            } else {
                None
            }
        });
        if let Some(se) = hit_by_shot {
            commands.entity(se).try_despawn();
        }

        let out = moved.x < -32.0 || moved.y < -64.0 || moved.x > world.x + 32.0;
        if explode_req || car.life <= 0.0 || hit_by_shot.is_some() || out {
            if !out {
                super::bros::bronnar_jensen::detonate_rc_car(
                    &mut commands,
                    center,
                    car.damage,
                    car.range,
                    &mut booms,
                    &mut sfx,
                    &mut vfx,
                    &mut shake,
                );
                detonations.push((center, car.damage, car.range));
            }
            commands.entity(entity).try_despawn();
            continue;
        }

        any_live_car = true;
        car.noise_delay -= dt;
        if car.noise_delay < 0.0 {
            emit_panic(
                &mut panics,
                moved,
                Vec2::splat(super::bros::bronnar_jensen::CAR_PANIC_RADIUS),
                Flee::Away,
                (super::bros::bronnar_jensen::CAR_PANIC_TIME, true),
            );
            car.noise_delay = super::bros::bronnar_jensen::CAR_PANIC_INTERVAL;
        }

        tf.translation.x = moved.x;
        tf.translation.y = moved.y + SPRITE_OFFSET_Y;
        sprite.flip_x = car.dir < 0.0;
        let frame = if car.vel.x.abs() > 5.0 {
            ((car.anim_time / 0.025) as usize) % 4
        } else {
            0
        };
        sprite.rect = Some(Rect::new(
            frame as f32 * 32.0,
            0.0,
            (frame + 1) as f32 * 32.0,
            32.0,
        ));
    }

    if !any_live_car && let Some(b) = buffs.as_deref_mut() {
        b.bronnar_jensen.car = None;
        b.bronnar_jensen.explode = false;
        b.bronnar_jensen.drive = super::bros::bronnar_jensen::DriveInput::default();
    }

    // `RemoteControlExplosiveCar.cs:107`.
    for (at, damage, range) in detonations {
        emit_missile_hit(&mut missile_hits, at, Vec2::splat(range), damage, 0.25);
    }
}

/// Animates and expires short-lived special VFX sprites (`BrondleFly_teleport`,
/// `indierope`, twin bro summon, and Brodell Walker's Red/White/Blue airstrike lasers).
#[allow(clippy::type_complexity)]
pub fn update_teleport_fx(
    mut commands: Commands,
    time: Res<Time>,
    mut q: Query<
        (Entity, &mut TeleportFx, &mut Sprite),
        Without<super::bros::brodell::AirstrikeLaserBeam>,
    >,
    mut airstrike_lasers: Query<
        (
            Entity,
            &mut super::bros::brodell::AirstrikeLaserBeam,
            &mut Sprite,
            &mut Transform,
        ),
        Without<TeleportFx>,
    >,
) {
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut fx, mut sprite) in &mut q {
        fx.timer -= dt;
        if fx.timer <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        if fx.frames > 1 && fx.duration > 0.0 {
            let progress = 1.0 - (fx.timer / fx.duration).clamp(0.0, 1.0);
            let f = ((progress * fx.frames as f32) as u32).min(fx.frames - 1);
            // `BrondleFly_teleport` is a vertical strip (64×256, 64×32 frames).
            sprite.rect = Some(Rect::new(
                0.0,
                f as f32 * fx.frame_h,
                fx.frame_w,
                (f + 1) as f32 * fx.frame_h,
            ));
        }
    }
    super::bros::brodell::tick_airstrike_lasers(&mut commands, &mut airstrike_lasers, dt);
}

/// Spawns 3 cluster children for one `GrenadeCluster.Death` wave
/// (`GrenadeCluster.cs:31-41`): angles `PI/2 + (±0.1, -0.2..-0.5, +0.2..+0.5)`
/// and speed `200 + (40..115) * force_m`.
fn cluster_child_def(
    parent_def: bro_defs::SpecialDef,
    child: ClusterChild,
) -> (bro_defs::SpecialDef, bool) {
    match child {
        ClusterChild::MolotovFire => (
            bro_defs::SpecialDef {
                class: "GrenadeMolotovFire",
                damage: 1,
                range: 48.0,
                ..parent_def
            },
            true,
        ),
        ClusterChild::Shrapnel => (
            bro_defs::SpecialDef {
                class: "GrenadeSmall",
                damage: 25,
                range: 25.0,
                ..parent_def
            },
            false,
        ),
    }
}

fn spawn_molotov_children(
    commands: &mut Commands,
    pos: Vec2,
    parent_def: bro_defs::SpecialDef,
    sprite: &Sprite,
    parent: Entity,
    elapsed: f32,
) {
    let mut seed = (parent.to_bits() as u32) ^ 0x4D4F_4C4F_u32 ^ elapsed.to_bits();
    let mut next_unit = || -> f32 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32) / ((1u32 << 24) as f32)
    };
    let (child_def, _) = cluster_child_def(parent_def, ClusterChild::MolotovFire);
    let base_angle = 0.3 - next_unit() * 0.5;
    let spawn_pos = Vec2::new(pos.x, pos.y + 2.0);
    // `GrenadeMolotov.Death` (`GrenadeMolotov.cs:54-65`): 4 `GrenadeMolotovFire`
    // children at `base + (0, 0.8 + rand*0.2, 1.6 + rand*0.2, 2.4 + rand*0.2)`
    // with speed `210..260`.
    for (i, offset) in [0.0_f32, 0.8, 1.6, 2.4].into_iter().enumerate() {
        let jitter = if i == 0 { 0.0 } else { next_unit() * 0.2 };
        let ang = base_angle + offset + jitter;
        let speed = 210.0 + next_unit() * 50.0;
        let vel = Vec2::new(ang.cos(), ang.sin()) * speed;
        commands.spawn((
            Grenade {
                vel,
                life: GRENADE_LIFE,
                spin: 10.0,
                def: child_def,
                stuck: false,
            },
            MolotovFire::default(),
            sprite.clone(),
            Transform::from_xyz(spawn_pos.x, spawn_pos.y, Z_BULLET - 0.2),
        ));
    }
}

fn spawn_cluster_wave_children(
    commands: &mut Commands,
    pos: Vec2,
    parent_def: bro_defs::SpecialDef,
    sprite: &Sprite,
    waves: ClusterWaves,
    parent: Entity,
    elapsed: f32,
) {
    let mut seed = (parent.to_bits() as u32)
        ^ (waves.left as u32).wrapping_mul(0x9E37_79B9)
        ^ elapsed.to_bits();
    let mut next_unit = || -> f32 {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((seed >> 8) as f32) / ((1u32 << 24) as f32)
    };
    let base_angle = std::f32::consts::FRAC_PI_2;
    let angles = [
        base_angle - 0.1 + next_unit() * 0.2,
        base_angle - 0.2 - next_unit() * 0.3,
        base_angle + 0.2 + next_unit() * 0.3,
    ];
    let (child_def, is_molotov) = cluster_child_def(parent_def, waves.child);
    for ang in angles {
        let speed = 200.0 + (40.0 + next_unit() * 75.0) * waves.force_m;
        let vel = Vec2::new(ang.cos(), ang.sin()) * speed;
        let child_entity = commands
            .spawn((
                Grenade {
                    vel,
                    life: GRENADE_LIFE,
                    spin: 10.0,
                    def: child_def,
                    stuck: false,
                },
                sprite.clone(),
                Transform::from_xyz(pos.x, pos.y, Z_BULLET - 0.2),
            ))
            .id();
        if is_molotov {
            commands.entity(child_entity).insert(MolotovFire::default());
        }
    }
}

/// `Grenade.Launch` (`Grenade.cs:214-285`): a grenade that starts inside a wall
/// moves back out of it and loses part of its speed. The original runs both
/// direction checks in a row, so a throw to the right is turned around twice.
pub(crate) fn launch_out_of_wall(grid: &TerrainGrid, mut pos: Vec2, mut vel: Vec2) -> (Vec2, Vec2) {
    let inside = |p: Vec2| collides_solid_centered(grid, p, GRENADE_HALF);
    if !inside(pos) {
        return (pos, vel);
    }
    for dir in [1.0, -1.0] {
        if vel.x * dir <= 0.0 {
            continue;
        }
        let back = pos - Vec2::new(8.0 * dir, 0.0);
        if inside(back) {
            let step = pos + vel * 0.03;
            if !inside(step) {
                pos = step;
            }
        } else {
            // `Map.ConstrainToBlocks`: stop flush against the wall.
            let (mut free, mut blocked) = (back, pos);
            for _ in 0..6 {
                let mid = free.midpoint(blocked);
                if inside(mid) {
                    blocked = mid;
                } else {
                    free = mid;
                }
            }
            pos = free;
        }
        vel.x *= -0.6;
    }
    (pos, vel)
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_grenades(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    (mut booms, mut grenades): (
        MessageWriter<Explosion>,
        Option<ResMut<Messages<GrenadeBlast>>>,
    ),
    mut blinds: Option<ResMut<Messages<BlindPulse>>>,
    mut panics: Option<ResMut<Messages<PanicPulse>>>,
    mut shake: Option<ResMut<CameraShake>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    sprites: Option<Res<PlayerSprites>>,
    vfx_sprites: Option<Res<crate::vfx::VfxSprites>>,
    mut q: Query<
        (
            Entity,
            &mut Grenade,
            &mut Transform,
            &mut Sprite,
            Option<&mut super::bros::macbrover::TurkeyLure>,
            Option<&super::bros::broracus::FlameWaveGrenade>,
            Option<&mut super::bros::rambro::RambroFragGrenade>,
            Option<&mut super::bros::brodell::AirstrikeBeacon>,
            Option<&mut super::bros::brohard::FlashBangGrenade>,
            Option<&super::bros::snake::SnakeHoloGrenade>,
            super::bros::BroGrenadeQuery,
        ),
        (
            Without<super::bros::broracus::FlameWaveCloud>,
            Without<super::bros::brohard::FlashBangCloud>,
            Without<crate::doodads::Mook>,
            Without<crate::doodads::EvilGrenade>,
        ),
    >,
    mut mooks: Query<
        (
            Entity,
            &mut crate::doodads::Mook,
            Option<&mut crate::doodads::MookExtra>,
            &Transform,
        ),
        (
            Without<Grenade>,
            Without<super::bros::broracus::FlameWaveCloud>,
        ),
    >,
    mut grid_waves: Query<
        (
            Entity,
            Option<&mut super::bros::broracus::FlameWaveCloud>,
            Option<&mut super::bros::brohard::FlashBangCloud>,
        ),
        (Without<Grenade>, Without<crate::doodads::Mook>),
    >,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    for (
        entity,
        mut g,
        mut tf,
        mut sprite,
        mut turkey,
        flame_wave_tag,
        mut rambro_frag,
        mut airstrike_beacon,
        mut flashbang_gren,
        snake_holo_tag,
        (
            mut cluster_waves,
            mut molotov_fire,
            freeze_bomb,
            swarm_sticky,
            mut sticky_unit,
            holy_water_vial,
            martini_shard,
            tank_beacon,
        ),
    ) in &mut q
    {
        // `SachelPackTurkey` is a `Projectile`: it sticks to the wall instead.
        if g.is_added() && turkey.is_none() {
            let (pos, vel) = launch_out_of_wall(&grid, tf.translation.truncate(), g.vel);
            tf.translation.x = pos.x;
            tf.translation.y = pos.y;
            g.vel = vel;
        }
        // `SachelPackTurkey` has no warning, it attracts the enemies.
        if turkey.is_none() && g.life < 0.5 {
            warn_of_grenade(&mut panics, tf.translation.truncate());
        }
        if snake_holo_tag.is_some() {
            super::bros::snake::step_holo_grenade(
                &mut commands,
                entity,
                &mut g,
                &mut tf,
                &mut sprite,
                &grid,
                sprites.as_deref(),
                vfx_sprites.as_deref(),
                &mut sfx,
                dt,
            );
            continue;
        }
        if let Some(fb_gren) = flashbang_gren.as_deref_mut() {
            super::bros::brohard::step_flashbang_grenade(
                &mut commands,
                entity,
                &mut g,
                fb_gren,
                &mut tf,
                &mut sprite,
                &grid,
                sprites.as_deref(),
                vfx_sprites.as_deref(),
                &mut mooks,
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        if let Some(beacon) = airstrike_beacon.as_deref_mut() {
            super::bros::brodell::step_airstrike_beacon(
                &mut commands,
                entity,
                &mut g,
                beacon,
                &mut tf,
                &mut sprite,
                &grid,
                sprites.as_deref(),
                vfx_sprites.as_deref(),
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        if let Some(frag) = rambro_frag.as_deref_mut() {
            super::bros::rambro::step_frag_grenade(
                &mut commands,
                entity,
                &mut g,
                frag,
                &mut tf,
                &mut sprite,
                &grid,
                sprites.as_deref(),
                vfx_sprites.as_deref(),
                &mut mooks,
                (&mut booms, &mut grenades),
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        if let Some(lure) = turkey.as_deref_mut() {
            super::bros::macbrover::step_turkey_grenade(
                &mut commands,
                entity,
                &mut g,
                lure,
                &mut tf,
                &mut sprite,
                &grid,
                &mut booms,
                &mut sfx,
                &mut vfx,
                dt,
            );
            continue;
        }
        let def = g.def;
        let prev = tf.translation.truncate();
        let mut next = prev;
        let mut detonate = false;
        // `GrenadeMolotov.RunMovement` (`GrenadeMolotov.cs:70-79`): detonate on
        // any living enemy unit within 24 px before running normal movement.
        if !g.stuck && def.class == "GrenadeMolotov" {
            let hit_unit = mooks.iter().any(|(_, mook, _, mtf)| {
                if !mook.alive {
                    return false;
                }
                let mcenter = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                mcenter.distance_squared(prev) <= 24.0 * 24.0
            });
            if hit_unit {
                super::bros::spawn_strike(
                    &mut commands,
                    "molotov_contact",
                    prev,
                    Vec2::splat(24.0),
                    1,
                    16,
                    Vec2::ZERO,
                );
                detonate = true;
            }
        }
        // `Grenade.BounceOffEnemies`, which is the end of this one (`GrenadeTearGas.Bounce`).
        // `bounceOffEnemies` of the holy water is off.
        if def.class == "GrenadeTearGas" && holy_water_vial.is_none() && g.vel.y < -120.0 {
            const DAMAGE: i32 = 4;
            const LIFT: f32 = 30.0;
            const SIZE: f32 = 3.0;
            let (probe, reach) = (prev + Vec2::Y * 2.0, Vec2::splat(SIZE));
            let is_hit = mooks.iter().any(|(_, mook, extra, mtf)| {
                let kind = extra.map_or(MookKind::Regular, |extra| extra.kind);
                let feet = feet_of(mtf, kind.frame_dims().2);
                mook.alive && unit_in_reach(probe, reach, feet, kind.unit_size())
            });
            if is_hit {
                let force = Vec2::new(g.vel.x, LIFT);
                let tag = GAS_GRENADE;
                super::bros::spawn_strike(&mut commands, tag, probe, reach, DAMAGE, 1, force);
                let pos = prev - Vec2::Y * SIZE * 0.5;
                emit_vfx(&mut vfx, VfxEvent::ProjectilePop { pos, large: false });
                detonate = true;
            }
        }
        // `GrenadeSticky` unit-tracking & terrain-support check (`GrenadeSticky.cs:38-168`).
        let mut attached_to_unit = false;
        if def.class == "GrenadeSticky" {
            if let Some(su) = sticky_unit.as_deref_mut()
                && let Some((target, offset)) = su.target
            {
                if let Ok((_, mook, _, mtf)) = mooks.get_mut(target)
                    && mook.alive
                {
                    next = mtf.translation.truncate() + offset;
                    g.vel = Vec2::ZERO;
                    g.spin = 0.0;
                    attached_to_unit = true;
                } else {
                    su.target = None;
                    su.sticky_to_units = false;
                }
            } else if g.stuck {
                // `GrenadeSticky.CheckStuck` (`GrenadeSticky.cs:54-95`): probes
                // `±size` with radius `size` (total reach `2 * size`) and unsticks
                // if supporting terrain was destroyed.
                if !collides_solid_centered(&grid, prev, GRENADE_HALF * 2.0) {
                    g.stuck = false;
                } else {
                    g.vel = Vec2::ZERO;
                    g.spin = 0.0;
                }
            }
        }
        if !g.stuck && !attached_to_unit && !detonate {
            let grav = if holy_water_vial.is_some() {
                super::bros::broffy::VIAL_GRAVITY
            } else if def.class == "GrenadeSticky" {
                super::bros::broney_ross::STICKY_GRAVITY
            } else {
                GRAVITY
            };
            g.vel.y -= grav * dt;
            next = prev + g.vel * dt;
            let hit_x = collides_solid_centered(&grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
            if holy_water_vial.is_some() {
                // `GrenadeTearGas.Bounce` (`GrenadeTearGas.cs:21-33`) with
                // `bounceOffWallsAndCeilings = 1`: bounce off walls & ceilings,
                // shatter on the first floor contact (`hit_y && vel.y <= 0`).
                if hit_x {
                    g.vel.x *= -0.6;
                    g.vel.y *= 0.8;
                    next.x = prev.x;
                    emit_sfx(&mut sfx, Sfx::GrenadeBounce);
                }
                let hit_y = collides_solid_centered(&grid, Vec2::new(next.x, next.y), GRENADE_HALF);
                if hit_y {
                    next.y = prev.y;
                    if g.vel.y > 0.0 {
                        g.vel.y *= -0.4;
                        g.vel.x *= 0.8;
                        emit_sfx(&mut sfx, Sfx::GrenadeBounce);
                    } else {
                        detonate = true;
                    }
                }
            } else {
                match def.class {
                    "GrenadeSticky" => {
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                        if hit_x || hit_y {
                            // Snap flush against the struck surface (`Map.ConstrainToBlocks`).
                            let mut lo = 0.0_f32;
                            let mut hi = 1.0_f32;
                            for _ in 0..4 {
                                let mid = 0.5 * (lo + hi);
                                let probe = prev.lerp(next, mid);
                                if collides_solid_centered(&grid, probe, GRENADE_HALF) {
                                    hi = mid;
                                } else {
                                    lo = mid;
                                }
                            }
                            g.stuck = true;
                            g.vel = Vec2::ZERO;
                            g.spin = 0.0;
                            next = prev.lerp(next, lo);
                            let fuse = 1.0
                                + 0.25 * swarm_sticky.map(|s| f32::from(s.index)).unwrap_or(0.0);
                            if g.life > fuse {
                                g.life = fuse;
                            }
                            emit_sfx(&mut sfx, Sfx::TileBreakWood);
                        }
                    }
                    "GrenadeMolotov" | "GrenadeMolotovFire" | "GrenadeSmall" => {
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                        if hit_x {
                            next.x = prev.x;
                        }
                        if hit_y {
                            next.y = prev.y;
                        }
                        if hit_x || hit_y {
                            detonate = true;
                        }
                    }
                    _ if molotov_fire.is_some()
                        || freeze_bomb.is_some()
                        || martini_shard.is_some()
                        || def.class == "GrenadeTearGas" =>
                    {
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                        if hit_x {
                            next.x = prev.x;
                        }
                        if hit_y {
                            next.y = prev.y;
                        }
                        if hit_x || hit_y {
                            detonate = true;
                        }
                    }
                    _ => {
                        let mut bounced = false;
                        if hit_x {
                            g.vel.x = -g.vel.x * 0.4;
                            next.x = prev.x;
                            bounced = g.vel.x.abs() > 15.0;
                        }
                        let hit_y =
                            collides_solid_centered(&grid, Vec2::new(next.x, next.y), GRENADE_HALF);
                        if hit_y {
                            let impact_vy = g.vel.y.abs();
                            g.vel.y = -g.vel.y * 0.4;
                            if def.class == "SachelPackTurkey" {
                                g.vel.x *= 0.65;
                                if g.vel.y.abs() < 25.0 {
                                    g.vel.y = 0.0;
                                }
                            } else if tank_beacon.is_some() {
                                // `GrenadeAirstrike.prefab` (`callInTank = 1`): `frictionM = 0.6`.
                                g.vel.x *= 0.6;
                                if g.vel.y.abs() < 25.0 {
                                    g.vel.y = 0.0;
                                    g.vel.x *= 0.5;
                                }
                            }
                            next.y = prev.y;
                            if impact_vy > 30.0 {
                                bounced = true;
                            }
                        }
                        if bounced {
                            emit_sfx(&mut sfx, Sfx::GrenadeBounce);
                        }
                    }
                }
            }
        }
        // `GrenadeSticky.TryStickToUnit` (`GrenadeSticky.cs:128-162`): stick to
        // a living Mook on contact, clamp fuse to `1 + 0.25 * index`, and panic it.
        if def.class == "GrenadeSticky"
            && !g.stuck
            && !attached_to_unit
            && !detonate
            && sticky_unit.as_deref().is_none_or(|su| su.sticky_to_units)
        {
            for (me, mook, extra, mtf) in mooks.iter_mut() {
                if !mook.alive {
                    continue;
                }
                let mcenter = mtf.translation.truncate() - Vec2::new(0.0, 5.5);
                if (next.x - mcenter.x).abs() <= 8.0 && (next.y - mcenter.y).abs() <= 12.0 {
                    let fuse = 1.0 + 0.25 * swarm_sticky.map(|s| f32::from(s.index)).unwrap_or(0.0);
                    if g.life > fuse {
                        g.life = fuse;
                    }
                    let panic_dir = if g.vel.x.abs() > 1.0 {
                        g.vel.x.signum()
                    } else {
                        1.0
                    };
                    if let Some(mut ex) = extra {
                        ex.mind.panic(false);
                        ex.panic = ex.panic.max(g.life + 0.2);
                        ex.panic_dir = panic_dir;
                    }
                    let offset = next - mtf.translation.truncate();
                    if let Some(su) = sticky_unit.as_deref_mut() {
                        su.target = Some((me, offset));
                    } else {
                        commands
                            .entity(entity)
                            .insert(super::bros::broney_ross::StickyUnit {
                                target: Some((me, offset)),
                                sticky_to_units: true,
                            });
                    }
                    g.vel = Vec2::ZERO;
                    g.spin = 0.0;
                    emit_sfx(&mut sfx, Sfx::TileBreakWood);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::AlertBubble {
                            pos: mtf.translation.truncate() + Vec2::new(0.0, 14.0),
                        },
                    );
                    break;
                }
            }
        }
        g.life -= dt;
        if let Some(fire) = molotov_fire.as_deref_mut()
            && g.life > 0.0
            && !detonate
        {
            // `GrenadeMolotovFire.Update`.
            fire.clock += dt;
            if fire.clock > 0.0334 {
                fire.clock -= 0.01667;
                fire.flames += 1;
                emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: next });
                if fire.flames % 4 == 0 {
                    let (tag, half) = ("molotov_fire", Vec2::splat(16.0));
                    super::bros::spawn_strike(&mut commands, tag, next, half, 1, 16, g.vel);
                    commands.spawn(Ignition::Lick(4).at(next));
                } else if fire.flames % 4 == 2 {
                    commands.spawn(Ignition::Lick(2).at(next));
                }
            }
        }
        // Animate multi-frame thrown specials (e.g. `TURKEY` 32×32×4, `HologramGrenade` 16×16×2).
        if def.frames > 1 {
            let f = (((GRENADE_LIFE - g.life).abs() / 0.12) as u32) % def.frames;
            sprite.rect = Some(Rect::new(
                f as f32 * def.frame_w,
                0.0,
                (f + 1) as f32 * def.frame_w,
                def.frame_h,
            ));
        }
        let out =
            next.x < -32.0 || next.y < -64.0 || next.x > world.x + 32.0 || next.y > world.y + 64.0;
        if g.life <= 0.0 || out || detonate {
            if !out && let Some(waves) = cluster_waves.as_deref_mut() {
                // Multi-wave `GrenadeCluster.Death` (`GrenadeCluster.cs:18-41`):
                // throws 3 children per wave (`PI/2 + (±0.1, -0.2..-0.5, +0.2..+0.5)`),
                // `force_m *= 1.6` and `life += delay` until the final wave ends with
                // the normal explosion.
                waves.left = waves.left.saturating_sub(1);
                let final_wave = waves.left == 0;
                if final_wave {
                    let boom = Explosion {
                        pos: next,
                        radius: def.range,
                        damage: def.damage,
                        ..default()
                    };
                    blow_up_grenade(&mut booms, &mut grenades, boom, GRENADE_LIFT);
                } else {
                    g.life += waves.delay;
                    waves.force_m *= 1.6;
                    emit_sfx(&mut sfx, Sfx::Explosion);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::Explosion {
                            pos: next,
                            radius: 16.0,
                        },
                    );
                }
                spawn_cluster_wave_children(
                    &mut commands,
                    next,
                    def,
                    &sprite,
                    *waves,
                    entity,
                    time.elapsed_secs(),
                );
                if !final_wave {
                    tf.translation.x = next.x;
                    tf.translation.y = next.y;
                    if !g.stuck {
                        tf.rotate_z(g.spin * dt);
                    }
                    continue;
                }
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && molotov_fire.is_some() {
                // `GrenadeMolotovFire.Death` (`GrenadeMolotovFire.cs:16-25, 48-55`):
                // 1 fire damage in radius 24, burns ground in radius 15, fire puffs + SFX.
                super::bros::spawn_strike(
                    &mut commands,
                    "molotov_fire",
                    next,
                    Vec2::splat(24.0),
                    1,
                    16,
                    g.vel,
                );
                commands.spawn(Ignition::Rays(15.0).at(next));
                for offset in [
                    Vec2::new(-8.0, 4.0),
                    Vec2::new(0.0, 8.0),
                    Vec2::new(8.0, 4.0),
                ] {
                    emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: next + offset });
                }
                emit_sfx(&mut sfx, Sfx::Flame);
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && def.class == "GrenadeMolotov" {
                // `GrenadeMolotov.Death` + `MakeEffects` (`GrenadeMolotov.cs:8-68`):
                // 3 fire damage in radius 12, burn ground in radius `def.range` (64),
                // fire/smoke/shrapnel VFX + 0.2 shake, then 4 `MolotovFire` children.
                super::bros::spawn_strike(
                    &mut commands,
                    "molotov",
                    next,
                    Vec2::splat(12.0),
                    3,
                    16,
                    Vec2::ZERO,
                );
                let burn_range = if def.range > 0.0 { def.range } else { 64.0 };
                commands.spawn(Ignition::Rays(burn_range).at(next));
                let fx_r = burn_range * 0.25;
                for offset in [
                    Vec2::new(-fx_r, 4.0),
                    Vec2::new(-fx_r * 0.5, 10.0),
                    Vec2::new(0.0, 6.0),
                    Vec2::new(fx_r * 0.5, 10.0),
                    Vec2::new(fx_r, 4.0),
                    Vec2::new(0.0, 14.0),
                ] {
                    emit_vfx(&mut vfx, VfxEvent::FlamePuff { pos: next + offset });
                }
                for offset in [
                    Vec2::new(-fx_r * 0.7, 12.0),
                    Vec2::new(0.0, 16.0),
                    Vec2::new(fx_r * 0.7, 12.0),
                ] {
                    emit_vfx(&mut vfx, VfxEvent::RocketSmoke { pos: next + offset });
                }
                emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos: next });
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.2);
                }
                emit_sfx(&mut sfx, Sfx::Flame);
                spawn_molotov_children(
                    &mut commands,
                    next,
                    def,
                    &sprite,
                    entity,
                    time.elapsed_secs(),
                );
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && holy_water_vial.is_some() {
                // `GrenadeTearGas.Death` + `MakeEffects` (`GrenadeTearGas.cs:38-59`):
                // shatters into a `HolyWaterExplosion` floor puddle without damaging
                // normal Mooks or terrain.
                super::bros::flame_wall::spawn_flame_wall(
                    &mut commands,
                    &super::bros::flame_wall::HOLY_WATER,
                    next + Vec2::new(0.0, 1.0),
                    super::bros::flame_wall::WallDir::Any,
                );
                emit_sfx(&mut sfx, Sfx::HolyWaterSmash);
                emit_vfx(&mut vfx, VfxEvent::WhitePop { pos: next });
                emit_vfx(&mut vfx, VfxEvent::ElectricSparks { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && martini_shard.is_some() {
                // `MartiniGlass.Death` + `MakeEffects` (`MartiniGlass.cs:16-26`):
                // shatters into harmless glass shards without damaging units or terrain.
                emit_sfx(&mut sfx, Sfx::TileBreakStone);
                emit_vfx(
                    &mut vfx,
                    VfxEvent::TileChip {
                        pos: next,
                        wood: false,
                        count: 6,
                    },
                );
                emit_vfx(&mut vfx, VfxEvent::WhitePop { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && def.class == "GrenadeTearGas" {
                burst_gas(&mut commands, next, &mut sfx, &mut vfx);
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && freeze_bomb.is_some() {
                // `FlashBang.MakeEffects` (`FlashBang.cs:13-21`) for Demolition Bro's
                // `DemolitionBroFreezeBomb` (`FreezeExplosion` prefab): spawns `FREEZE_CLOUD`
                // without damaging units or terrain.
                super::bros::flame_wall::spawn_flame_wall(
                    &mut commands,
                    &super::bros::flame_wall::FREEZE_CLOUD,
                    next + Vec2::new(0.0, 1.0),
                    super::bros::flame_wall::WallDir::Any,
                );
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.4);
                }
                emit_sfx(&mut sfx, Sfx::AirFreeze);
                emit_vfx(&mut vfx, VfxEvent::FreezeSpreadPuff { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if !out && tank_beacon.is_some() {
                // `GrenadeAirstrike.Death` (`callInTank = true`, `GrenadeAirstrike.cs:23-26, 65-163`):
                // spawns `TankBroTank` on the lowest equal-height pair of 5 columns,
                // emits pink smoke plumes without damaging terrain or spawning rockets.
                let dir = if g.vel.x < 0.0 { -1.0 } else { 1.0 };
                super::bros::tank_bro_tank::spawn_call_in_tank(
                    &mut commands,
                    &grid,
                    next,
                    dir,
                    sprites.as_deref(),
                );
                if let Some(sh) = shake.as_deref_mut() {
                    sh.add(0.1);
                }
                emit_sfx(&mut sfx, Sfx::Explosion);
                emit_vfx(&mut vfx, VfxEvent::PinkPlumes { pos: next });
                commands.entity(entity).try_despawn();
                continue;
            }
            if g.life <= 0.0 || detonate {
                let boom = Explosion {
                    pos: next,
                    radius: def.range,
                    damage: def.damage,
                    ..default()
                };
                blow_up_grenade(&mut booms, &mut grenades, boom, GRENADE_LIFT);
                match def.class {
                    "GrenadeCluster" if flame_wave_tag.is_some() => {
                        // B.A. Broracus `GrenadeFlameWave`: spawns BFS-flooding
                        // `flameWaveExplosion` cloud through open corridors!
                        super::bros::broracus::spawn_flame_wave_cloud(&mut commands, next, &grid);
                    }
                    "GrenadeCluster" => {
                        // GrenadeCluster splits into three short-fuse bomblets.
                        let child = bro_defs::SpecialDef {
                            class: "Grenade",
                            ..def
                        };
                        for ang in [0.6_f32, 1.57, 2.55] {
                            let vel = Vec2::new(ang.cos(), ang.sin()) * 180.0;
                            commands.spawn((
                                Grenade {
                                    vel,
                                    life: 0.5,
                                    spin: 10.0,
                                    def: child,
                                    stuck: false,
                                },
                                sprite.clone(),
                                Transform::from_xyz(next.x, next.y, Z_BULLET - 0.2),
                            ));
                        }
                    }
                    "GrenadeHologram" => {
                        let image = sprites.as_ref().map(|s| s.body.clone()).unwrap_or_default();
                        commands.spawn((
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                custom_size: Some(Vec2::splat(32.0)),
                                color: Color::srgba(0.6, 0.9, 1.0, 0.65),
                                ..default()
                            },
                            Transform::from_xyz(next.x, next.y + 15.0, Z_BULLET - 0.1),
                            HologramDecoy { timer: 5.0 },
                        ));
                    }
                    "GrenadeAirstrike" => {
                        // Three falling rockets from above the camera.
                        let world = grid.world_size();
                        let top = (next.y + 160.0).min(world.y - 16.0);
                        let airstrike_def = bro_defs::ProjectileDef {
                            class: "Rocket",
                            sprite: def.sprite,
                            frame_w: def.frame_w,
                            frame_h: def.frame_h,
                            frames: def.frames,
                            draw_w: def.draw_w,
                            draw_h: def.draw_h,
                            damage: 25,
                            life: 2.0,
                            size: 8.0,
                            affect_scenery: true,
                            wide: false,
                            horizontal: false,
                            explode_range: 48.0,
                            gravity: 0.0,
                            bounce_x: 0.0,
                            bounce_y: 0.0,
                            friction: 0.0,
                            max_penetrations: 0,
                        };
                        let image = sprites
                            .as_ref()
                            .and_then(|s| s.special.clone())
                            .unwrap_or_default();
                        for dx in [-40.0_f32, 0.0, 40.0] {
                            let x = (next.x + dx).clamp(8.0, world.x - 8.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(0.0, -420.0),
                                    life: airstrike_def.life,
                                    anim_time: 0.0,
                                    def: airstrike_def,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: image.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, def.frame_w, def.frame_h)),
                                    custom_size: Some(Vec2::new(def.draw_w, def.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(x, top, Z_BULLET).with_rotation(
                                    Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
                                ),
                            ));
                        }
                    }
                    _ => {}
                }
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if !g.stuck {
            tf.rotate_z(g.spin * dt);
        }
    }

    for (we, flame_wave, flash_cloud) in &mut grid_waves {
        if let Some(mut fw) = flame_wave {
            super::bros::broracus::step_flame_wave_cloud(
                &mut commands,
                we,
                &mut fw,
                &grid,
                &mut sfx,
                &mut vfx,
                dt,
            );
        }
        if let Some(mut fc) = flash_cloud {
            super::bros::brohard::step_flashbang_cloud(
                &mut commands,
                we,
                &mut fc,
                &grid,
                &mut blinds,
                &mut vfx,
                dt,
            );
        }
    }
}

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
pub fn update_hologram_decoys(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut q: Query<
        (
            Entity,
            &mut HologramDecoy,
            &Transform,
            Option<(&mut super::bros::snake::SnakeHoloDance, &mut Sprite)>,
        ),
        (
            Without<super::bros::snake::SnakeHoloGhost>,
            Without<super::bros::snake::SnakeHoloBg>,
        ),
    >,
    mut bgs: Query<
        &mut Sprite,
        (
            With<super::bros::snake::SnakeHoloBg>,
            Without<HologramDecoy>,
            Without<super::bros::snake::SnakeHoloGhost>,
        ),
    >,
    mut ghosts: Query<
        (Entity, &mut super::bros::snake::SnakeHoloGhost, &mut Sprite),
        (
            Without<HologramDecoy>,
            Without<super::bros::snake::SnakeHoloBg>,
        ),
    >,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let consume = buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.snake_holo_consume))
        .unwrap_or(false);
    let mut live_pos: Option<Vec2> = None;
    for (entity, mut decoy, tf, dance_opt) in &mut q {
        decoy.timer -= dt;
        if consume || decoy.timer <= 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        if live_pos.is_none() {
            let p = tf.translation.truncate();
            live_pos = Some(Vec2::new(p.x, (p.y - SPRITE_OFFSET_Y - 2.0).max(8.0)));
        }
        if let Some((mut dance, mut sprite)) = dance_opt {
            dance.anim_time += dt;
            let tick = (dance.anim_time / super::bros::snake::HOLO_DANCE_FRAME_RATE) as usize;
            let bg_frame = if tick < super::bros::snake::HOLO_INTRO_FRAMES {
                // `DecoyHologram.SetFrame`: intro beam frames `0..5`, Snake hidden.
                sprite.color = Color::srgba(0.15, 1.0, 0.25, 0.0);
                tick
            } else {
                // Active dance: Snake `row 11 cols 0..=27`, projector cone `6..=7`.
                let f = (tick - super::bros::snake::HOLO_INTRO_FRAMES)
                    % super::bros::snake::HOLO_DANCE_FRAMES;
                sprite.rect = Some(super::movement::frame_rect(f, 11));
                sprite.color = super::bros::snake::HOLO_GREEN;
                6 + (f % 2)
            };
            if let Some(bg_ent) = dance.bg
                && let Ok(mut bg_sprite) = bgs.get_mut(bg_ent)
            {
                let sz = super::bros::snake::HOLO_BG_SIZE;
                bg_sprite.rect = Some(Rect::new(
                    bg_frame as f32 * sz,
                    0.0,
                    (bg_frame + 1) as f32 * sz,
                    sz,
                ));
            }
        }
    }
    if let Some(b) = buffs.as_deref_mut() {
        if let Some(p) = live_pos {
            b.snake_holo_active = true;
            b.snake_holo_pos = p;
        } else {
            b.snake_holo_active = false;
        }
    }
    for (ge, mut ghost, mut sprite) in &mut ghosts {
        ghost.life -= dt;
        if ghost.life <= 0.0 {
            commands.entity(ge).try_despawn();
            continue;
        }
        let a = (ghost.life / ghost.max_life).clamp(0.0, 1.0) * 0.90;
        sprite.color = Color::srgba(0.15, 1.0, 0.25, a);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn update_barrel_explosions(
    mut commands: Commands,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    mut acid_blasts: Option<ResMut<Messages<AcidExplosion>>>,
    mut pipe_blasts: Option<ResMut<Messages<PipeBlast>>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut shake: Option<ResMut<CameraShake>>,
    barrels: Query<(Entity, &BarrelExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    for (entity, barrel, tf) in &barrels {
        let pos = tf.translation.truncate();
        commands.entity(entity).try_despawn();
        if barrel.variant == PIPE_BLAST {
            // `PipeBlock.Explode`.
            if let Some(blasts) = pipe_blasts.as_deref_mut() {
                blasts.write(PipeBlast(pos));
            }
            if let Some(blasts) = enemy_booms.as_deref_mut() {
                blasts.write(EnemyExplosion {
                    pos: pos - Vec2::new(0.0, 4.0),
                    radius: 20.0,
                    damage: 1,
                });
            }
            commands.spawn(Blaze::new(20.0, 1).lighting_blocks().at(pos));
            if let Some(shake) = shake.as_deref_mut() {
                shake.add(0.33);
            }
            continue;
        }
        emit_vfx(&mut vfx, VfxEvent::DistortionRing { pos });
        let is_oil = barrel.variant == 1;
        let is_acid = barrel.variant == 3;
        if barrel.variant == crate::eggs::BLAST {
            // `AlienEggExplosive.Explode`.
            if let Some(blasts) = acid_blasts.as_deref_mut() {
                blasts.write(AcidExplosion {
                    blast: Explosion {
                        pos: pos - Vec2::new(0.0, 6.0),
                        radius: 32.0,
                        damage: 12,
                        units: UnitBlast::new(44.8, 32.0, 200.0, 300.0),
                        ..default()
                    },
                    heroes: 32.0,
                    ground: (pos, 32.0, 12),
                });
            }
            emit_vfx(&mut vfx, VfxEvent::Explosion { pos, radius: 32.0 });
            commands.spawn(Blaze::of_mooks(64.0).lighting_blocks().at(pos));
            commands.spawn(SlimeSpill::new(48.0, 15).at(pos));
            let drops = VfxEvent::Dots {
                color: SLIME,
                pos: pos + Vec2::new(0.0, 6.0),
                spread: Vec2::ONE,
                force: 400.0,
                vel: Vec2::new(0.0, 250.0),
                count: 250,
            };
            emit_vfx(&mut vfx, drops);
            emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos });
            let (count, speed) = (3, 315.0);
            emit_vfx(&mut vfx, VfxEvent::Plumes { pos, count, speed });
            if let Some(shake) = shake.as_deref_mut() {
                shake.add(1.0);
            }
            emit_sfx(&mut sfx, Sfx::EggDeath);
            continue;
        }
        let radius = if is_oil || is_acid { 44.0 } else { 50.0 };
        let blast = Explosion {
            pos,
            radius,
            damage: BARREL_DAMAGE,
            units: UnitBlast::new(radius * 1.2, radius, 200.0, 300.0),
            ..default()
        };
        if is_acid {
            // `BarrelAcidBlock.Explode`.
            if let Some(blasts) = acid_blasts.as_deref_mut() {
                blasts.write(AcidExplosion {
                    blast: Explosion {
                        pos: pos + Vec2::new(0.0, 8.0),
                        ..blast
                    },
                    heroes: radius,
                    ground: (pos, radius, 12),
                });
            }
            let flash = VfxEvent::Explosion {
                pos: pos + Vec2::new(0.0, 8.0),
                radius: 12.0,
            };
            emit_vfx(&mut vfx, flash);
            emit_sfx(&mut sfx, Sfx::Explosion);
            commands.spawn(SlimeSpill::new(radius + 24.0, 1).at(pos));
            let drops = VfxEvent::Dots {
                color: SLIME,
                pos: pos + Vec2::new(0.0, 6.0),
                spread: Vec2::ONE,
                force: 400.0,
                vel: Vec2::new(0.0, 250.0),
                count: 76,
            };
            emit_vfx(&mut vfx, drops);
            continue;
        }
        // `Y - 6f`.
        let units = blast.units.raised(-6.0);
        booms.write(Explosion {
            is_fire: is_oil,
            units: if is_oil { units.fiery() } else { units },
            ..blast
        });
        // `BarrelOil 1` is not a `fullExplosion`.
        let speed = if is_oil { 270.0 } else { 315.0 };
        let count = 3;
        emit_vfx(&mut vfx, VfxEvent::Plumes { pos, count, speed });
        if let Some(shake) = shake.as_deref_mut() {
            shake.add(1.0);
        }
        // `BarrelBlock.Explode` (`BarrelBlock.cs:131`): barrels also deal lethal
        // `playerNum = -1` blast damage to heroes within `range`.
        if let Some(eb) = enemy_booms.as_deref_mut() {
            eb.write(EnemyExplosion {
                pos: pos - Vec2::new(0.0, 6.0),
                radius,
                damage: 1,
            });
        }
        if is_oil {
            commands.spawn(Blaze::of_mooks(radius * 2.0).lighting_blocks().at(pos));
        }
    }
}

pub fn update_delay_explosions(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut q: Query<(Entity, &mut DelayExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut d, tf) in &mut q {
        d.timer -= dt;
        if d.timer <= 0.0 {
            booms.write(Explosion {
                pos: tf.translation.truncate(),
                radius: d.radius,
                damage: d.damage,
                units: d.units,
                ..default()
            });
            commands.spawn(d.blaze.at(tf.translation.truncate()));
            commands.entity(entity).try_despawn();
        }
    }
}

/// Execute the frame-4 special release for all 48 bros (`BroBase.UseSpecial`).
#[allow(clippy::too_many_arguments)]
pub(super) fn execute_special_release(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    _input: &PlayerInput,
    life: Option<&mut PlayerLife>,
    skind: BroSpecialKind,
    pos_out: &mut Vec2,
    _world_w: f32,
) {
    let new_pos = *pos_out;
    if player.using_special {
        if player.frame >= 4 && !player.special_thrown {
            player.special_thrown = true;
            // `BroBase.UsePockettedSpecial`: pocketed supply drops take priority
            // over the bro's native special and refill native special ammo after use!
            if let Some(drop) = fb
                .buffs
                .as_deref_mut()
                .and_then(|b| b.using_pocketed_special.take())
            {
                let sign = player.facing.signum();
                let supply = fb.supply.as_deref().cloned();
                match drop {
                    crate::ammo_box::SupplyDrop::Standard
                    | crate::ammo_box::SupplyDrop::Flex(_) => {}
                    crate::ammo_box::SupplyDrop::TimeSlow => {
                        if let Some(ts) = fb.time_slow.as_deref_mut() {
                            ts.timer = ts.timer.max(1.2);
                        }
                        if let Some(b) = fb.buffs.as_deref_mut() {
                            b.time_bro.boost_time = b.time_bro.boost_time.max(1.5);
                        }
                        emit_sfx(&mut fb.sfx, Sfx::Electric);
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::PuffRing {
                                pos: new_pos + Vec2::Y * 8.0,
                            },
                        );
                    }
                    crate::ammo_box::SupplyDrop::Airstrike => {
                        let sdef = crate::assets::bro_defs::BROS[3].special;
                        let rocket_img = supply.as_ref().map(|s| s.airstrike_rocket.clone());
                        super::bros::brodell::spawn_airstrike_beacon_with_rocket(
                            commands,
                            player,
                            sdef,
                            sprites.grenade.clone(),
                            rocket_img,
                            fb,
                            new_pos,
                            sign,
                        );
                    }
                    crate::ammo_box::SupplyDrop::RemoteControlCar => {
                        let img = supply
                            .as_ref()
                            .map(|s| s.rc_car.clone())
                            .unwrap_or_else(|| sprites.grenade.clone());
                        super::bros::bronnar_jensen::spawn_pocketed_rc_car(
                            commands, img, fb, new_pos, sign,
                        );
                    }
                    crate::ammo_box::SupplyDrop::MechDrop => {
                        emit_sfx(&mut fb.sfx, Sfx::Melee);
                        crate::ammo_box::spawn_mech_drop_beacon(
                            commands,
                            sprites.grenade.clone(),
                            player.ducking,
                            player.grounded,
                            new_pos,
                            sign,
                        );
                    }
                    crate::ammo_box::SupplyDrop::AlienPheromones => {
                        emit_sfx(&mut fb.sfx, Sfx::Melee);
                        let img = supply
                            .as_ref()
                            .map(|s| s.grenade_pheromones.clone())
                            .unwrap_or_else(|| sprites.grenade.clone());
                        crate::ammo_box::spawn_pheromone_lure(
                            commands,
                            img,
                            player.ducking,
                            player.grounded,
                            new_pos,
                            sign,
                        );
                    }
                    crate::ammo_box::SupplyDrop::Steroids => {
                        // `HeroController.AllBrosUseSteroids` + `BroBase.UseSteroids` (`10 s`).
                        if let Some(b) = fb.buffs.as_deref_mut() {
                            b.steroids_timer = 10.0;
                            b.steroids_counter = 0.0;
                            b.steroids_grunts = 0;
                        }
                        if let Some(ts) = fb.time_slow.as_deref_mut() {
                            ts.timer = ts.timer.max(0.4);
                        }
                        emit_sfx(&mut fb.sfx, Sfx::BroFlex);
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::PuffRing {
                                pos: new_pos + Vec2::Y * 8.0,
                            },
                        );
                    }
                }
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.pocketed_specials.pop();
                }
                // `BroBase.cs:1386`: `ResetSpecialAmmo()` refills the bro's own special.
                player.special_ammo = super::starting_ammo(def);
                *pos_out = new_pos;
                return;
            }
            if def.id == 9
                && fb
                    .buffs
                    .as_deref()
                    .is_some_and(|b| b.snake_flipping_off && b.snake_holo_active)
            {
                if let Some(b) = fb.buffs.as_deref_mut() {
                    super::bros::snake::start_teleport_to_hologram(
                        commands, player, b, sprites, life, new_pos,
                    );
                }
                *pos_out = new_pos;
                return;
            }
            player.special_ammo = player.special_ammo.saturating_sub(1);
            let sign = player.facing.signum();
            let origin = new_pos + Vec2::new(sign * 10.0, 8.0);
            let sdef = def.special;
            let simage = sprites
                .special
                .clone()
                .unwrap_or_else(|| sprites.grenade.clone());
            let mut spawn_special_proj = |pos: Vec2,
                                          vel: Vec2,
                                          pdef: bro_defs::ProjectileDef,
                                          pierce: i32,
                                          img: Handle<Image>,
                                          visible: bool| {
                commands.spawn((
                    Bullet {
                        vel,
                        life: pdef.life,
                        anim_time: 0.0,
                        def: pdef,
                        pierce_left: pierce,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        image: img,
                        rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
                        custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
                        color: if visible { Color::WHITE } else { Color::NONE },
                        flip_x: vel.x < 0.0 || (vel.x == 0.0 && sign < 0.0),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                ));
            };

            match skind {
                BroSpecialKind::DrunkRocketBarrage => {
                    if def.id == 1 {
                        super::bros::brommando::start_drunk_barrage(
                            commands, sdef, simage, fb, new_pos, sign,
                        );
                    }
                }
                BroSpecialKind::TurkeyBomb => {
                    // MacBrover (5): throws real 32x32 TURKEY decoy that lures Mooks
                    // and detonates on 2nd Special press or after 3.5 s in an 80 px blast.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let (gx, gy, vx, vy) = (
                        new_pos.x + sign * 10.0,
                        new_pos.y + 12.0,
                        sign * 150.0,
                        130.0,
                    );
                    commands.spawn((
                        Grenade {
                            vel: Vec2::new(vx, vy),
                            life: 3.5,
                            spin: 0.0,
                            def: sdef,
                            stuck: false,
                        },
                        HologramDecoy { timer: 3.5 },
                        Sprite {
                            image: simage,
                            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                            flip_x: sign < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(gx, gy, Z_BULLET - 0.1),
                    ));
                }
                BroSpecialKind::KatanaDash => {
                    // Brade (6).
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let dash_speed = 410.0;
                    let dy = player.vel.y.max(45.0);
                    player.vel.x = sign * dash_speed;
                    player.vel.y = dy;
                    player.grounded = false;
                    if let Some(l) = life {
                        l.invuln = l.invuln.max(0.5);
                    }
                    let dash_def = bro_defs::ProjectileDef {
                        class: "None",
                        sprite: None,
                        frame_w: 16.0,
                        frame_h: 16.0,
                        frames: 1,
                        draw_w: 28.0,
                        draw_h: 22.0,
                        damage: sdef.damage.max(14),
                        life: 0.24,
                        size: 16.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 12,
                    };
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * dash_speed, 0.0),
                        dash_def,
                        12,
                        Handle::default(),
                        false,
                    );
                }
                BroSpecialKind::RemoteRocket => {
                    super::bros::dredd::spawn_remote_rocket(
                        commands, player, sdef, simage, fb, new_pos,
                    );
                }
                BroSpecialKind::Neuralyzer => {
                    super::bros::broinblack::fire_neuraliser(commands, sprites, fb, new_pos, sign);
                }
                BroSpecialKind::MetalMode => {
                    super::bros::brominator::activate_metal_mode(fb, life, origin, sign);
                }
                BroSpecialKind::LockOnVolley => {
                    // Brobocop (11): `RobrocopTargetingSystem`! Spawns the sweeping
                    // neon-green RoboCop crosshair + laser scan lines that lock onto
                    // enemies/cages and fire a homing volley on 2nd Special press
                    // or after 5.0 s (`Brobocop.UseSpecial` / `FireSpecial`).
                    emit_sfx(&mut fb.sfx, Sfx::TargetBeep);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.brobocop_targeting_active = true;
                    }
                    commands.spawn(BrobocopTargeting::new(
                        new_pos + Vec2::new(0.0, 6.5),
                        Vec2::new(sign, 0.0),
                    ));
                }
                BroSpecialKind::IndianaRevolver => {
                    // Handled instantaneously in `PressSpecial` above so Indiana
                    // can fire his `.44 Magnum` while running, jumping, or swinging!
                }
                BroSpecialKind::ChainsawRampage => {
                    super::bros::ash::start_rampage(player, fb, life);
                }
                BroSpecialKind::SummonTwinBro => {
                    // `BoondockBro.UseSpecial`: resurrects fallen brother if dead,
                    // otherwise summons Father Il Duce (`BillyConnolly`)!
                    if !super::bros::boondock::activate_special(
                        commands, sprites, fb, new_pos, sign,
                    ) {
                        player.special_ammo = player.special_ammo.saturating_add(1);
                    }
                }
                BroSpecialKind::Grenade => {
                    if def.id == 0 {
                        super::bros::rambro::spawn_frag_grenade(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if def.id == 2 {
                        super::bros::broracus::spawn_flame_wave_grenade(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if matches!(def.id, 3 | 47) {
                        super::bros::brodell::spawn_airstrike_beacon(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if def.id == 4 {
                        super::bros::brohard::spawn_flashbang_grenade(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if def.id == 9 {
                        super::bros::snake::spawn_holo_grenade(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else {
                        emit_sfx(&mut fb.sfx, Sfx::Melee);
                        let (gx, gy, vx, vy) = if player.ducking {
                            (new_pos.x + sign * 6.0, new_pos.y + 3.0, sign * 30.0, 70.0)
                        } else {
                            (new_pos.x + sign * 8.0, new_pos.y + 8.0, sign * 200.0, 150.0)
                        };
                        let grenade_entity = commands
                            .spawn((
                                Grenade {
                                    vel: Vec2::new(vx, vy),
                                    life: GRENADE_LIFE,
                                    spin: sign * 12.0,
                                    def: sdef,
                                    stuck: false,
                                },
                                Sprite {
                                    image: simage,
                                    rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                    custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
                            ))
                            .id();
                        if def.id == 33 {
                            commands
                                .entity(grenade_entity)
                                .insert(super::bros::tank_bro::TankBeacon);
                        } else if def.id == 36 {
                            commands
                                .entity(grenade_entity)
                                .insert(super::bros::demolition_bro::FreezeBomb);
                        } else if def.id == 46 {
                            commands.entity(grenade_entity).insert(ClusterWaves {
                                left: 3,
                                delay: 0.2,
                                force_m: 0.5,
                                child: ClusterChild::MolotovFire,
                            });
                        }
                    }
                }
            }
        }
        if player.frame >= 7 {
            player.using_special = false;
            player.special_thrown = false;
            player.frame = 0;
            player.frame_counter = 0.0;
        }
    }
    *pos_out = new_pos;
}
