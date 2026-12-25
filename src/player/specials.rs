//! Bro special types, timers, active buff/deflection updates, thrown grenades,
//! decoys, RC cars, teleport FX, and delayed/barrel explosions.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::input::PlayerInput;
use crate::terrain::{TerrainGrid, collides_solid_centered, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};

use super::weapons::chakram_def;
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
    BulletReturnZone,
    SummonTwinBro,
    MacheteFan,
    GroundShockwave,
    FlameWall,
    TimeSlow,
    SuperSoldierSerum,
    SomersaultRocket,
    Boomerang,
    SpyGadgets,
    StealthCloak,
    JetpackBlastOff,
    FreedomWarcry,
    QuickeningStorm,
    Chakram,
    RemoteSniper,
    TeleFrag,
    MariachiSerenade,
    StickySwarm,
    RcBuggy,
}

pub fn special_kind(def: &BroDef) -> BroSpecialKind {
    match def.id {
        // 0 Rambro (Grenade), 2 Broracus (Cluster), 3 Brodell (Airstrike),
        // 4 BroHard (FlashBang), 9 Snake (Hologram+Teleport), 21 Broddock (Cluster),
        // 32 DirtyBrory (Molotov), 36 DemolitionBro (FreezeBomb),
        // 39 Broffy (HolyWater), 46 TollBroad (Cluster), 47 TrentBroser (Airstrike)
        0 | 2 | 3 | 4 | 9 | 21 | 32 | 36 | 39 | 46 | 47 => BroSpecialKind::Grenade,
        1 | 33 | 44 => BroSpecialKind::DrunkRocketBarrage, // Brommando, TankBro, BroCaesar
        5 => BroSpecialKind::TurkeyBomb,                   // MacBrover: explosive TURKEY decoy
        6 | 24 | 30 | 34 | 45 => BroSpecialKind::KatanaDash, // Brade, TheBrode, Broden, BroLee, BroctorDeath
        7 => BroSpecialKind::RemoteRocket,                   // BroDredd: rocket_dredd homing
        8 => BroSpecialKind::Neuralyzer,                     // BroInBlack (Brononymous): Neuralyzer
        10 => BroSpecialKind::MetalMode,                     // Brominator: T-800 Metal Mode
        11 => BroSpecialKind::LockOnVolley,                  // Brobocop: Auto-lock burst
        12 => BroSpecialKind::IndianaRevolver, // Indiana: Revolver fan + indierope whip
        13 => BroSpecialKind::ChainsawRampage, // Ash: Chainsaw Rampage
        14 => BroSpecialKind::BulletReturnZone, // Anderbro (Nebro): Reflect enemy bullets
        15 => BroSpecialKind::SummonTwinBro,   // Boondock: Billy Connolly twin burst
        16 | 42 => BroSpecialKind::MacheteFan, // Brochete (6) & LeeBroxmas (4)
        17 => BroSpecialKind::GroundShockwave, // Bronan: Ground Wave + Huge Shockwave
        18 | 29 => BroSpecialKind::FlameWall,  // Ellen Ripbro & The Brofessional
        19 => BroSpecialKind::TimeSlow,        // TimeBro: Bullet Time
        20 => BroSpecialKind::SuperSoldierSerum, // Broniversal: Serum + ReviveBlast
        22 => BroSpecialKind::SomersaultRocket, // Cherry Broling: Flip + RocketGrenade
        23 => BroSpecialKind::Boomerang,       // BroMax: Boomerang return & catch
        25 => BroSpecialKind::SpyGadgets,      // DoubleBroSeven: 4 cycling gadgets
        26 => BroSpecialKind::StealthCloak,    // Brodator: Stealth + Shoulder Plasma
        27 => BroSpecialKind::JetpackBlastOff, // Brocketeer: Jetpack + FlameWall
        28 => BroSpecialKind::FreedomWarcry,   // Broveheart: FREEDOM scare + Claymore
        31 => BroSpecialKind::QuickeningStorm, // Brolander: Chain Lightning Storm
        35 => BroSpecialKind::Chakram,         // Xebro: Chakram boomerang
        37 => BroSpecialKind::RemoteSniper,    // Burt Brommer: Guided Remote Bullet
        38 => BroSpecialKind::TeleFrag,        // Seth Brondle: TeleFrag teleport
        40 => BroSpecialKind::MariachiSerenade, // Desperabro: Guitar serenade + barrage
        41 => BroSpecialKind::StickySwarm,     // Broney Ross: 3-sticky-grenade swarm
        43 => BroSpecialKind::RcBuggy,         // Bronnar Jensen: Dolph RC explosive car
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

/// Decoy spawned by `GrenadeHologram`; fades out after 2 s.
#[derive(Component)]
pub struct HologramDecoy {
    pub timer: f32,
}

/// Barrel chain-reaction explosion (short warning fuse after blast hits it).
#[derive(Component)]
pub struct BarrelExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
    pub fire: bool,
}

/// Delayed secondary explosion (airstrike/lingering fire/fire pools).
#[derive(Component)]
pub struct DelayExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
}

/// Explosion event emitted when a grenade fuse ends (`Grenade.Death`).
/// FlashBang stun pulse (does not damage, blinds Mooks in radius).
#[derive(Message)]
pub struct FlashStun {
    pub pos: Vec2,
    pub radius: f32,
}

/// Freeze pulse emitted by Demolition Bro's Freeze Bomb (`FreezeGrenade`).
#[derive(Message)]
pub struct FreezePulse {
    pub pos: Vec2,
    pub radius: f32,
}

/// Bronnar Jensen's RC Explosive Buggy (`Dolph_Buggy_anim`, 32×32).
#[derive(Component)]
pub struct RemoteControlCar {
    pub vel: Vec2,
    pub dir: f32,
    pub life: f32,
    pub anim_time: f32,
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

#[derive(Message, Clone, Copy, Debug)]
pub struct Explosion {
    pub pos: Vec2,
    pub radius: f32,
    pub damage: i32,
}

/// Blue plasma sonic explosion emitted by Bro in Black's `NoisyCricket`.
#[derive(Message, Clone, Copy, Debug)]
pub struct NoisyExplosion(pub Explosion);

/// Handles 2nd-press triggers BEFORE `update_player` spends ammo:
/// - MacBrover (5): detonate active Turkey decoy immediately.
/// - Snake Broskin (9): teleport to active Hologram decoy.
/// - Brobocop (11): execute `Brobocop.FireSpecial` on all locked targets immediately.
/// - Bronnar Jensen (43): detonate active RC Buggy immediately.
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
        Query<(Entity, &RemoteControlCar, &Transform)>,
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
    if matches!(def_id, 0 | 1 | 3 | 4 | 9) && input.melee_just_pressed {
        let player_info = set
            .p0()
            .single()
            .ok()
            .filter(|(_, _, life)| !life.is_some_and(|l| l.dead))
            .map(|(p, tf, _)| {
                (
                    tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                    p.facing,
                    p.using_special || p.on_ladder || p.wall_dir != 0,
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
        let mut rq = set.p5();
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
        for mut tgt in &mut set.p4() {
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
    } else if def_id == 43 {
        let cars: Vec<(Entity, Vec2, f32, i32)> = set
            .p3()
            .iter()
            .map(|(e, c, tf)| (e, tf.translation.truncate(), c.range, c.damage))
            .collect();
        if !cars.is_empty() {
            for (e, pos, radius, damage) in cars {
                booms.write(Explosion {
                    pos,
                    radius,
                    damage,
                });
                commands.entity(e).try_despawn();
            }
            emit_sfx(&mut sfx, Sfx::Explosion);
            b.retriggered_this_frame = true;
        }
    }
}

/// Ticks timed special forms (`Brominator` Metal Mode, `Brodator` Stealth Cloak,
/// `Broniversal` Serum, `Ash` Chainsaw Rampage, `Anderbro` Bullet Return Zone),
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
    mut stuns: Option<ResMut<Messages<FlashStun>>>,
    mut neural_pulses: Option<ResMut<Messages<NeuraliserPulse>>>,
    mut set: ParamSet<(
        Query<
            (&Player, &Transform, &mut Sprite, Option<&mut PlayerLife>),
            (
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<ReturnZoneVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            &mut Sprite,
            (
                With<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<ReturnZoneVisual>,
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
                Without<ReturnZoneVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            (&mut Transform, &mut Sprite, &mut Visibility),
            (
                With<IndianaWhipVisual>,
                Without<Player>,
                Without<GunVisual>,
                Without<ReturnZoneVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            (Entity, &mut BradeAfterimage, &mut Sprite),
            (
                Without<Player>,
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<ReturnZoneVisual>,
                Without<NeuraliserBeam>,
            ),
        >,
        Query<
            (Entity, &mut ReturnZoneVisual, &mut Transform, &mut Sprite),
            (
                Without<Player>,
                Without<GunVisual>,
                Without<IndianaWhipVisual>,
                Without<BradeAfterimage>,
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
                Without<ReturnZoneVisual>,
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
    b.stealth_timer = (b.stealth_timer - dt).max(0.0);
    b.serum_timer = (b.serum_timer - dt).max(0.0);
    b.return_zone_timer = (b.return_zone_timer - dt).max(0.0);
    b.deflect_timer = (b.deflect_timer - dt).max(0.0);

    let (player_pos, facing) = {
        let mut pq = set.p0();
        let Ok((player, tf, mut body, mut life)) = pq.single_mut() else {
            return;
        };
        if let Some(l) = life.as_deref_mut() {
            if b.metal_timer > 0.0 {
                l.invuln = l.invuln.max(0.15);
            } else if metal_ended {
                // `Brominator.Update`: `SetInvulnerable(0.5f)` upon reverting to human.
                l.invuln = l.invuln.max(super::bros::brominator::METAL_END_INVULN);
            }
        }
        let use_alt = (b.metal_timer > 0.0 || b.stealth_timer > 0.0) && sprites.alt_body.is_some();
        let desired_body = if use_alt {
            sprites.alt_body.as_ref().unwrap()
        } else {
            &sprites.body
        };
        if body.image != *desired_body {
            body.image = desired_body.clone();
        }
        let desired_color = if b.stealth_timer > 0.0 {
            Color::srgba(0.75, 0.9, 1.0, 0.45)
        } else if b.return_zone_timer > 0.0 {
            Color::srgb(0.75, 1.0, 0.85)
        } else if b.serum_timer > 0.0 {
            Color::srgb(1.0, 0.92, 0.65)
        } else {
            Color::WHITE
        };
        if body.color != desired_color {
            body.color = desired_color;
        }
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            player.facing.signum(),
        )
    };
    {
        let mut gq = set.p1();
        if let Ok(mut gun) = gq.single_mut() {
            let use_alt =
                (b.metal_timer > 0.0 || b.stealth_timer > 0.0) && sprites.alt_gun.is_some();
            let desired_gun = if use_alt {
                sprites.alt_gun.as_ref().unwrap()
            } else {
                &sprites.gun
            };
            if gun.image != *desired_gun {
                gun.image = desired_gun.clone();
            }
            gun.color = if b.stealth_timer > 0.0 {
                Color::srgba(0.75, 0.9, 1.0, 0.45)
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
            &mut stuns,
            &mut rq,
            dt,
        );
    }

    // Fade out Brade / Anderbro afterimages (`CreateFaderTrailInstance`).
    {
        let mut aq = set.p5();
        super::bros::brade::update_afterimages(&mut commands, &mut aq, dt);
    }

    // Track Anderbro's glowing Matrix `ProjectileReturnZone` orb.
    {
        let mut zq = set.p6();
        super::bros::anderbro::update_return_zone_visual(
            &mut commands,
            &mut zq,
            player_pos,
            facing,
            b.return_zone_timer,
            dt,
        );
    }

    // `IndianaBrones.DrawWhip` (`IndianaBrones.cs:700-762`)
    {
        let is_indiana = active_bro.as_deref().is_some_and(|a| a.0.id == 12);
        let mut wq = set.p4();
        if let Ok((mut wtf, mut wsp, mut wvis)) = wq.single_mut() {
            super::bros::indiana::update_whip_visual(
                is_indiana, &b, &sprites, player_pos, &mut wtf, &mut wsp, &mut wvis,
            );
        }
    }

    // Anderbro (`Nebro`) ReturnZone OR Brade/Anderbro/Bronan/Indiana melee/whip
    // bullet deflection (`Blade.DeflectProjectiles`, `IndianaBrones.UseWhip`):
    if b.return_zone_timer > 0.0 || b.deflect_timer > 0.0 {
        let is_zone = b.return_zone_timer > 0.0;
        let is_indiana_whip = !is_zone
            && active_bro.as_deref().is_some_and(|a| a.0.id == 12)
            && b.whip_deflect_half > 0.0;
        let center = if is_zone {
            player_pos + Vec2::new(0.0, 9.0)
        } else if is_indiana_whip {
            b.whip_deflect_center
        } else {
            player_pos + Vec2::new(facing * 12.0, 9.0)
        };
        let rad = if is_zone {
            72.0
        } else if is_indiana_whip {
            b.whip_deflect_half + 8.0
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
            emit_sfx(&mut sfx, if is_zone { Sfx::Melee } else { Sfx::SwordSlash });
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

    // Step Bro in Black's growing, black/white strobing `Neuraliser` flash beam.
    {
        let mut nq = set.p7();
        super::bros::broinblack::tick_neuraliser_beams(
            &mut commands,
            grid.as_deref(),
            &mut neural_pulses,
            &mut nq,
            dt,
        );
    }
}

/// Drives Bronnar Jensen's RC Explosive Buggy along terrain and detonates on
/// enemy contact or fuse end.
#[allow(clippy::type_complexity)]
pub fn update_rc_cars(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut set: ParamSet<(
        Query<(Entity, &mut RemoteControlCar, &mut Transform, &mut Sprite)>,
        Query<&Transform, Or<(With<crate::doodads::Mook>, With<crate::doodads::PureEvil>)>>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    let enemies: Vec<Vec2> = set
        .p1()
        .iter()
        .map(|tf| tf.translation.truncate() - Vec2::new(0.0, 5.5))
        .collect();
    let car_half = Vec2::new(7.0, 6.0);
    for (entity, mut car, mut tf, mut sprite) in &mut set.p0() {
        car.life -= dt;
        car.anim_time += dt;
        car.vel.x = car.dir * 130.0;
        car.vel.y = (car.vel.y - GRAVITY * dt).max(-360.0);
        let feet = tf.translation.truncate() - Vec2::new(0.0, 16.0);
        let (moved, hit_x, hit_y) = move_and_collide(&grid, feet, car_half, car.vel * dt);
        if hit_x {
            car.dir = -car.dir;
        }
        if hit_y && car.vel.y < 0.0 {
            car.vel.y = 0.0;
        }
        let center = moved + Vec2::new(0.0, 8.0);
        let hit_enemy = enemies.iter().any(|&e| e.distance(center) <= 18.0);
        let out = moved.x < -32.0 || moved.y < -64.0 || moved.x > world.x + 32.0;
        if car.life <= 0.0 || hit_enemy || out {
            if car.life <= 0.0 || hit_enemy {
                booms.write(Explosion {
                    pos: center,
                    radius: car.range,
                    damage: car.damage,
                });
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation.x = moved.x;
        tf.translation.y = moved.y + 16.0;
        sprite.flip_x = car.dir < 0.0;
        let frame = ((car.anim_time / 0.05) as usize) % 4;
        sprite.rect = Some(Rect::new(
            frame as f32 * 32.0,
            0.0,
            (frame + 1) as f32 * 32.0,
            32.0,
        ));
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_grenades(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut stuns: MessageWriter<FlashStun>,
    mut freezes: Option<MessageWriter<FreezePulse>>,
    mut flash: Option<ResMut<crate::flow::ScreenFlash>>,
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
        ),
        (
            Without<super::bros::broracus::FlameWaveCloud>,
            Without<super::bros::brohard::FlashBangCloud>,
            Without<crate::doodads::Mook>,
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
    ) in &mut q
    {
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
                &mut flash,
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
                &mut mooks,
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
                &mut booms,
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
        if !g.stuck {
            g.vel.y -= GRAVITY * dt;
            next = prev + g.vel * dt;
            let hit_x = collides_solid_centered(&grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
            match def.class {
                "GrenadeSticky" => {
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                    if hit_x || hit_y {
                        g.stuck = true;
                        g.vel = Vec2::ZERO;
                        next = prev;
                    }
                }
                "GrenadeMolotov" | "MartiniGlass" | "GrenadeHolyWater" => {
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                    if hit_x || hit_y {
                        detonate = true;
                    }
                }
                _ => {
                    if hit_x {
                        g.vel.x = -g.vel.x * 0.4;
                        next.x = prev.x;
                    }
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(next.x, next.y), GRENADE_HALF);
                    if hit_y {
                        g.vel.y = -g.vel.y * 0.4;
                        if def.class == "SachelPackTurkey" {
                            g.vel.x *= 0.65;
                            if g.vel.y.abs() < 25.0 {
                                g.vel.y = 0.0;
                            }
                        }
                        next.y = prev.y;
                    }
                }
            }
        }
        g.life -= dt;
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
            if g.life <= 0.0 || detonate {
                if def.class == "FlashBang" {
                    if let Some(flash) = flash.as_mut() {
                        flash.timer = 0.25;
                    }
                    stuns.write(FlashStun {
                        pos: next,
                        radius: def.range,
                    });
                } else if def.class == "FreezeBomb" {
                    if let Some(flash) = flash.as_mut() {
                        flash.timer = 0.16;
                    }
                    stuns.write(FlashStun {
                        pos: next,
                        radius: def.range.max(64.0),
                    });
                    if let Some(fr) = freezes.as_mut() {
                        fr.write(FreezePulse {
                            pos: next,
                            radius: def.range.max(72.0),
                        });
                    }
                    booms.write(Explosion {
                        pos: next,
                        radius: 28.0,
                        damage: def.damage.max(10),
                    });
                } else {
                    booms.write(Explosion {
                        pos: next,
                        radius: def.range,
                        damage: def.damage,
                    });
                }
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
                    "GrenadeMolotov" | "GrenadeTearGas" | "MartiniGlass" | "GrenadeHolyWater" => {
                        if matches!(def.class, "GrenadeTearGas" | "GrenadeHolyWater") {
                            stuns.write(FlashStun {
                                pos: next,
                                radius: def.range.max(64.0),
                            });
                        }
                        for step in 1..=3 {
                            commands.spawn((
                                DelayExplosion {
                                    timer: 0.2 * step as f32,
                                    radius: 24.0,
                                    damage: 10,
                                },
                                Transform::from_xyz(next.x, next.y, Z_BULLET - 0.2),
                            ));
                        }
                        if def.class == "GrenadeMolotov" {
                            for dx in [-16.0_f32, 0.0, 16.0] {
                                commands.spawn((
                                    crate::doodads::FirePatch::new(2.8, 2),
                                    Transform::from_xyz(next.x + dx, next.y, 0.0),
                                ));
                            }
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
                &mut mooks,
                &mut stuns,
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
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut spark_tick: Local<f32>,
    mut q: Query<(Entity, &mut BarrelExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    *spark_tick -= dt;
    let emit_spark = *spark_tick <= 0.0;
    if emit_spark {
        *spark_tick = 0.06;
    }
    for (entity, mut b, tf) in &mut q {
        b.timer -= dt;
        let pos = tf.translation.truncate();
        if b.timer > 0.0 {
            if emit_spark {
                emit_vfx(&mut vfx, VfxEvent::BarrelSparks { pos });
            }
            continue;
        }
        booms.write(Explosion {
            pos,
            radius: b.radius,
            damage: b.damage,
        });
        if b.fire {
            for step in 1..=3 {
                commands.spawn((
                    DelayExplosion {
                        timer: 0.2 * step as f32,
                        radius: 24.0,
                        damage: 10,
                    },
                    Transform::from_xyz(pos.x, pos.y, 0.0),
                ));
            }
            for dx in [-16.0_f32, 0.0, 16.0] {
                commands.spawn((
                    crate::doodads::FirePatch::new(3.0, 2),
                    Transform::from_xyz(pos.x + dx, pos.y, 0.0),
                ));
            }
        }
        commands.entity(entity).try_despawn();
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
            });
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
    grid: &TerrainGrid,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    life: Option<&mut PlayerLife>,
    skind: BroSpecialKind,
    pos_out: &mut Vec2,
    world_w: f32,
) {
    let mut new_pos = *pos_out;
    if player.using_special {
        if player.frame >= 4 && !player.special_thrown {
            player.special_thrown = true;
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
            let pimage = sprites.projectile.clone().unwrap_or_else(|| simage.clone());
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
                    } else if def.id == 33 {
                        emit_sfx(&mut fb.sfx, Sfx::Rocket);
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::MuzzleFlash {
                                pos: origin,
                                facing: sign,
                            },
                        );
                        let rdef = bro_defs::ProjectileDef {
                            class: "DrunkRocket",
                            sprite: sdef.sprite,
                            frame_w: sdef.frame_w,
                            frame_h: sdef.frame_h,
                            frames: sdef.frames,
                            draw_w: sdef.draw_w,
                            draw_h: sdef.draw_h,
                            damage: sdef.damage.max(10),
                            life: 1.7,
                            size: 8.0,
                            affect_scenery: true,
                            wide: false,
                            horizontal: true,
                            explode_range: sdef.range.max(28.0),
                            gravity: 0.0,
                            bounce_x: 0.0,
                            bounce_y: 0.0,
                            friction: 0.0,
                            max_penetrations: 0,
                        };
                        // `TankBro.UseSpecial`: heavy 6-shell falling tank barrage (`barageCount`)!
                        for step in 0..6 {
                            let dx = sign * (42.0 + step as f32 * 26.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(sign * 35.0, -290.0),
                                    life: 1.5,
                                    anim_time: 0.0,
                                    def: rdef,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: simage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
                                    custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
                                    flip_x: sign > 0.0,
                                    ..default()
                                },
                                Transform::from_xyz(
                                    new_pos.x + dx,
                                    new_pos.y + 150.0 + step as f32 * 24.0,
                                    Z_BULLET,
                                ),
                            ));
                        }
                    } else {
                        emit_sfx(&mut fb.sfx, Sfx::Rocket);
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::MuzzleFlash {
                                pos: origin,
                                facing: sign,
                            },
                        );
                        let rdef = bro_defs::ProjectileDef {
                            class: "DrunkRocket",
                            sprite: sdef.sprite,
                            frame_w: sdef.frame_w,
                            frame_h: sdef.frame_h,
                            frames: sdef.frames,
                            draw_w: sdef.draw_w,
                            draw_h: sdef.draw_h,
                            damage: sdef.damage.max(10),
                            life: 1.7,
                            size: 8.0,
                            affect_scenery: true,
                            wide: false,
                            horizontal: true,
                            explode_range: sdef.range.max(28.0),
                            gravity: 0.0,
                            bounce_x: 0.0,
                            bounce_y: 0.0,
                            friction: 0.0,
                            max_penetrations: 0,
                        };
                        // `BroCeasar` (44): leaps forward (`210, 160`) + DrunkRocket salvo +
                        // bidirectional ground shockwave!
                        player.vel.x = sign * 210.0;
                        player.vel.y = 160.0;
                        player.grounded = false;
                        if let Some(l) = life {
                            l.invuln = l.invuln.max(0.45);
                        }
                        for (i, vy) in [-42.0_f32, -14.0, 14.0, 42.0].into_iter().enumerate() {
                            let pos = origin + Vec2::new(sign * (i as f32 * 4.0), 0.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(sign * 200.0, vy),
                                    life: rdef.life,
                                    anim_time: i as f32 * 0.22,
                                    def: rdef,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: simage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, rdef.frame_w, rdef.frame_h)),
                                    custom_size: Some(Vec2::new(rdef.draw_w, rdef.draw_h)),
                                    flip_x: sign > 0.0,
                                    ..default()
                                },
                                Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                            ));
                        }
                        if let Some(booms) = fb.booms.as_deref_mut() {
                            booms.write(Explosion {
                                pos: new_pos + Vec2::new(sign * 20.0, 6.0),
                                radius: 48.0,
                                damage: 20,
                            });
                        }
                        for dir in [-1.0_f32, 1.0] {
                            commands.spawn((
                                DelayExplosion {
                                    timer: 0.10,
                                    radius: 36.0,
                                    damage: 18,
                                },
                                Transform::from_xyz(new_pos.x + dir * 34.0, new_pos.y + 4.0, 0.0),
                            ));
                        }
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
                    // Brade (6), TheBrode (24 Five-Point Palm), Broden (30 Lightning Dash),
                    // BroLee (34 directional flurry kick), BroctorDeath (45 Knife Dash).
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let dash_speed = if def.id == 30 { 440.0 } else { 410.0 };
                    let dy = if def.id == 34 && input.move_y.abs() > 0.1 {
                        input.move_y.signum() * 240.0
                    } else {
                        player.vel.y.max(45.0)
                    };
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
                        Vec2::new(sign * dash_speed, if def.id == 34 { dy * 0.5 } else { 0.0 }),
                        dash_def,
                        12,
                        Handle::default(),
                        false,
                    );
                    if def.id == 24 {
                        // TheBrode: Five-Point Palm Exploding Heart delayed blast ahead.
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.45,
                                radius: 48.0,
                                damage: 28,
                            },
                            Transform::from_xyz(new_pos.x + sign * 56.0, new_pos.y + 8.0, 0.0),
                        ));
                    } else if def.id == 30 {
                        // Broden: Lightning Dash shocks & stuns along the path.
                        if let Some(fl) = fb.flash.as_deref_mut() {
                            fl.timer = fl.timer.max(0.14);
                        }
                        if let Some(stuns) = fb.stuns.as_deref_mut() {
                            stuns.write(FlashStun {
                                pos: new_pos + Vec2::new(sign * 40.0, 8.0),
                                radius: 72.0,
                            });
                        }
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.12,
                                radius: 44.0,
                                damage: 18,
                            },
                            Transform::from_xyz(new_pos.x + sign * 48.0, new_pos.y + 8.0, 0.0),
                        ));
                    }
                }
                BroSpecialKind::RemoteRocket => {
                    super::bros::dredd::spawn_remote_rocket(
                        commands, player, sdef, simage, fb, new_pos,
                    );
                }
                BroSpecialKind::Neuralyzer => {
                    super::bros::broinblack::fire_neuraliser(
                        commands, sprites, grid, fb, new_pos, sign,
                    );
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
                BroSpecialKind::BulletReturnZone => {
                    super::bros::anderbro::activate_return_zone(
                        commands, player, sprites, fb, life, new_pos,
                    );
                }
                BroSpecialKind::SummonTwinBro => {
                    // Boondock Bros (15): summons Billy Connolly buddy sprite + 6-round twin volley.
                    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    for vy in [-60.0_f32, -36.0, -12.0, 12.0, 36.0, 60.0] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(sign * 420.0, vy),
                            def.projectile,
                            2,
                            pimage.clone(),
                            true,
                        );
                    }
                    if sprites.special.is_some() {
                        commands.spawn((
                            TeleportFx {
                                timer: 1.8,
                                duration: 1.8,
                                frames: 1,
                                frame_w: 32.0,
                                frame_h: 32.0,
                            },
                            Sprite {
                                image: simage,
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                custom_size: Some(Vec2::splat(32.0)),
                                flip_x: sign < 0.0,
                                ..default()
                            },
                            Transform::from_xyz(
                                new_pos.x - sign * 16.0,
                                new_pos.y + SPRITE_OFFSET_Y,
                                Z_PLAYER - 0.1,
                            ),
                        ));
                    }
                }
                BroSpecialKind::MacheteFan => {
                    // Brochete (16: authentic `knifeSprayCount = 12` 180-degree fan at 320 px/s!)
                    // & LeeBroxmas (42: 4-knife spray).
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let mdef = bro_defs::ProjectileDef {
                        class: sdef.class,
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(5),
                        life: 0.65,
                        size: 8.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 4,
                    };
                    if def.id == 16 {
                        for i in 0..12 {
                            let ang = -0.82 + (i as f32 / 11.0) * 1.64;
                            let v = Vec2::from_angle(ang).rotate(Vec2::new(sign * 320.0, 0.0));
                            spawn_special_proj(origin, v, mdef, 4, simage.clone(), true);
                        }
                    } else {
                        // `LeeBroxmas` (42): authentic `knifeSprayCount = 12` at `520 px/s`!
                        for i in 0..12 {
                            let ang = -0.68 + (i as f32 / 11.0) * 1.36;
                            let v = Vec2::from_angle(ang).rotate(Vec2::new(sign * 520.0, 0.0));
                            spawn_special_proj(origin, v, mdef, 4, simage.clone(), true);
                        }
                    }
                }
                BroSpecialKind::GroundShockwave => {
                    // Bronan (17) `PressSpecial`/`UseSpecial`: leaps up & forward
                    // (`yI = 260, xIBlast = 180`), hot flash, and slams a huge
                    // bidirectional shockwave (`leftWave` + `rightWave`)!
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    player.vel.y = 240.0;
                    player.vel.x = sign * 165.0;
                    player.grounded = false;
                    if let Some(l) = life {
                        l.invuln = l.invuln.max(0.5);
                    }
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.18);
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: new_pos + Vec2::new(0.0, 6.0),
                            radius: 56.0,
                            damage: 25,
                        });
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 112.0,
                        });
                    }
                    for dir in [-1.0_f32, 1.0] {
                        for step in 1..=3 {
                            commands.spawn((
                                DelayExplosion {
                                    timer: 0.09 * step as f32,
                                    radius: 36.0,
                                    damage: 20,
                                },
                                Transform::from_xyz(
                                    new_pos.x + dir * (28.0 * step as f32),
                                    new_pos.y + 4.0,
                                    0.0,
                                ),
                            ));
                        }
                    }
                }
                BroSpecialKind::FlameWall => {
                    // Ellen Ripbro (18) & The Brofessional (29): marching FlameWallExplosion!
                    emit_sfx(&mut fb.sfx, Sfx::Flame);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    for step in 1..=5 {
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.08 * step as f32,
                                radius: 34.0,
                                damage: 22,
                            },
                            Transform::from_xyz(
                                new_pos.x + sign * (24.0 * step as f32),
                                new_pos.y + 6.0,
                                0.0,
                            ),
                        ));
                    }
                }
                BroSpecialKind::TimeSlow => {
                    // TimeBro (19): bullet-time slow-motion for 4.0 s.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    if let Some(ts) = fb.time_slow.as_deref_mut() {
                        ts.timer = 4.0;
                    }
                }
                BroSpecialKind::SuperSoldierSerum => {
                    // Broniversal Soldier (20): 6.0 s super-soldier serum + radial ReviveBlast.
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.serum_timer = 6.0;
                    }
                    if let Some(l) = life {
                        l.invuln = l.invuln.max(6.0);
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: new_pos + Vec2::new(0.0, 8.0),
                            radius: 56.0,
                            damage: 25,
                        });
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 88.0,
                        });
                    }
                }
                BroSpecialKind::SomersaultRocket => {
                    // Cherry Broling (22): invulnerable somersault + 2 RocketGrenades!
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    player.vel.y = 260.0;
                    player.vel.x = -sign * 80.0;
                    player.grounded = false;
                    if let Some(l) = life {
                        l.invuln = l.invuln.max(0.55);
                    }
                    let rdef = bro_defs::ProjectileDef {
                        class: "Rocket",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(15),
                        life: 0.75,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: false,
                        explode_range: sdef.range.max(48.0),
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 0,
                    };
                    for (vx, vy) in [(sign * 220.0, -180.0), (sign * 120.0, -240.0)] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(vx, vy),
                            rdef,
                            1,
                            simage.clone(),
                            true,
                        );
                    }
                }
                BroSpecialKind::Boomerang => {
                    // Bro Max (23): throws real `Boomerang` (16x16x8) that returns & is caught!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let bdef = bro_defs::ProjectileDef {
                        class: "Boomerang",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(6),
                        life: 1.5,
                        size: 8.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: false,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 8,
                    };
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * 240.0, 20.0),
                        bdef,
                        8,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::SpyGadgets => {
                    // DoubleBroSeven (25): cycles 4 authentic Bond gadgets:
                    // 0 = Martini Glass bomb, 1 = Tear Gas grenade,
                    // 2 = Laser Watch sweep, 3 = Jetpack BlastOff.
                    let gadget = fb
                        .buffs
                        .as_deref_mut()
                        .map(|b| {
                            let cur = b.bond_gadget % 4;
                            b.bond_gadget = (cur + 1) % 4;
                            cur
                        })
                        .unwrap_or(0);
                    match gadget {
                        0 => {
                            // Martini Glass explosive cocktail.
                            emit_sfx(&mut fb.sfx, Sfx::Melee);
                            let mdef = bro_defs::SpecialDef {
                                class: "MartiniGlass",
                                ..sdef
                            };
                            commands.spawn((
                                Grenade {
                                    vel: Vec2::new(sign * 210.0, 140.0),
                                    life: GRENADE_LIFE,
                                    spin: sign * 14.0,
                                    def: mdef,
                                    stuck: false,
                                },
                                Sprite {
                                    image: simage,
                                    rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                    custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                            ));
                        }
                        1 => {
                            // Tear Gas grenade (`special/25_teargas.rgba`).
                            emit_sfx(&mut fb.sfx, Sfx::Melee);
                            let tg_img = sprites.alt_special.clone().unwrap_or(simage);
                            let tg_def = bro_defs::SpecialDef {
                                class: "GrenadeTearGas",
                                range: 64.0,
                                ..sdef
                            };
                            commands.spawn((
                                Grenade {
                                    vel: Vec2::new(sign * 195.0, 145.0),
                                    life: 1.4,
                                    spin: sign * 12.0,
                                    def: tg_def,
                                    stuck: false,
                                },
                                Sprite {
                                    image: tg_img,
                                    rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                    custom_size: Some(Vec2::splat(16.0)),
                                    ..default()
                                },
                                Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                            ));
                        }
                        2 => {
                            // Laser Watch piercing beam sweep!
                            emit_sfx(&mut fb.sfx, Sfx::Rifle);
                            let ldef = bro_defs::ProjectileDef {
                                class: "BulletSnakeBroskin",
                                sprite: def.projectile.sprite,
                                frame_w: def.projectile.frame_w,
                                frame_h: def.projectile.frame_h,
                                frames: def.projectile.frames,
                                draw_w: 28.0,
                                draw_h: 6.0,
                                damage: 18,
                                life: 0.32,
                                size: 10.0,
                                affect_scenery: true,
                                wide: true,
                                horizontal: true,
                                explode_range: 24.0,
                                gravity: 0.0,
                                bounce_x: 0.0,
                                bounce_y: 0.0,
                                friction: 0.0,
                                max_penetrations: 10,
                            };
                            for vy in [-30.0_f32, 0.0, 30.0] {
                                spawn_special_proj(
                                    origin,
                                    Vec2::new(sign * 560.0, vy),
                                    ldef,
                                    10,
                                    pimage.clone(),
                                    true,
                                );
                            }
                        }
                        _ => {
                            // Jetpack Escape!
                            emit_sfx(&mut fb.sfx, Sfx::Rocket);
                            player.vel.y = 385.0;
                            player.grounded = false;
                            if let Some(booms) = fb.booms.as_deref_mut() {
                                booms.write(Explosion {
                                    pos: new_pos - Vec2::new(0.0, 6.0),
                                    radius: 40.0,
                                    damage: 20,
                                });
                            }
                        }
                    }
                }
                BroSpecialKind::StealthCloak => {
                    // Brodator (`Predabro`, 26): 4.5 s Stealth Cloak (swaps to stealth
                    // sheets & hides from Mooks) + fires blue shoulder plasma bolt (`Bullet4blue`)!
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    if let Some(b) = fb.buffs.as_deref_mut() {
                        b.stealth_timer = 4.5;
                    }
                    let bdef = bro_defs::ProjectileDef {
                        class: "BulletSeeking",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(12),
                        life: 1.0,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: true,
                        explode_range: 28.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 0,
                    };
                    spawn_special_proj(
                        origin + Vec2::new(0.0, 4.0),
                        Vec2::new(sign * 380.0, 0.0),
                        bdef,
                        1,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::JetpackBlastOff => {
                    // The Brocketeer (27): Jetpack BlastOff + downward flame wall.
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    player.vel.y = 390.0;
                    player.grounded = false;
                    if let Some(l) = life {
                        l.invuln = l.invuln.max(0.4);
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: new_pos - Vec2::new(0.0, 6.0),
                            radius: 44.0,
                            damage: 20,
                        });
                    }
                }
                BroSpecialKind::FreedomWarcry => {
                    // Broveheart (28): FREEDOM warcry scares/stuns enemies + throws 32x32 Claymore!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.12);
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 110.0,
                        });
                    }
                    let swdef = bro_defs::ProjectileDef {
                        class: "BroveheartSword",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(14),
                        life: 0.75,
                        size: 14.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 220.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 8,
                    };
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * 320.0, 70.0),
                        swdef,
                        8,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::QuickeningStorm => {
                    // The Brolander (31): Quickening lightning storm zaps enemies in 110 px!
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    if let Some(fl) = fb.flash.as_deref_mut() {
                        fl.timer = fl.timer.max(0.24);
                    }
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 120.0,
                        });
                    }
                    for (i, dx) in [-72.0_f32, -28.0, 28.0, 72.0].into_iter().enumerate() {
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.06 * (i as f32 + 1.0),
                                radius: 42.0,
                                damage: 28,
                            },
                            Transform::from_xyz(new_pos.x + dx, new_pos.y + 8.0, 0.0),
                        ));
                    }
                }
                BroSpecialKind::Chakram => {
                    // `Xebro.ThrowChakram` (35): boomerang disc that returns and is caught.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let pdef = chakram_def(sdef);
                    spawn_special_proj(
                        new_pos + Vec2::new(sign * 6.5, 6.5),
                        Vec2::new(sign * 140.0, 0.0),
                        pdef,
                        6,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::RemoteSniper => {
                    // Burt Brommer (`BroGummer`, 37): guided anti-materiel `Remote Bullet`
                    // (`remoteProjectileSpeed = 800`, piercing, `Sfx::Sniper`, heavy kickback!).
                    emit_sfx(&mut fb.sfx, Sfx::Sniper);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    let sn = bro_defs::ProjectileDef {
                        class: "BulletSeeking",
                        sprite: sdef.sprite,
                        frame_w: sdef.frame_w,
                        frame_h: sdef.frame_h,
                        frames: sdef.frames,
                        draw_w: sdef.draw_w,
                        draw_h: sdef.draw_h,
                        damage: sdef.damage.max(28),
                        life: 1.5,
                        size: 8.0,
                        affect_scenery: true,
                        wide: false,
                        horizontal: true,
                        explode_range: 20.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 10,
                    };
                    spawn_special_proj(origin, Vec2::new(sign * 800.0, 0.0), sn, 10, simage, true);
                    player.vel.x = (player.vel.x - sign * 110.0).clamp(-220.0, 220.0);
                }
                BroSpecialKind::TeleFrag => {
                    // Seth Brondle (`BrondleFly`, 38): teleports ~96 px forward with
                    // `BrondleFly_teleport` (64x32x6) VFX and TeleFrags enemies at destination!
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    let old_pos = new_pos;
                    let max_steps = 6;
                    let mut dest = old_pos;
                    for step in 1..=max_steps {
                        let cand = Vec2::new(
                            (old_pos.x + sign * 16.0 * step as f32)
                                .clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x),
                            old_pos.y,
                        );
                        if !collides_solid_centered(
                            grid,
                            cand + Vec2::new(0.0, TERRAIN_HALF.y),
                            TERRAIN_HALF,
                        ) {
                            dest = cand;
                        } else {
                            break;
                        }
                    }
                    new_pos = dest;
                    if let Some(l) = life {
                        l.invuln = l.invuln.max(0.4);
                    }
                    if sprites.special.is_some() {
                        for p in [old_pos, dest] {
                            commands.spawn((
                                TeleportFx {
                                    timer: 0.24,
                                    duration: 0.24,
                                    frames: sdef.frames.max(1),
                                    frame_w: sdef.frame_w,
                                    frame_h: sdef.frame_h,
                                },
                                Sprite {
                                    image: simage.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                    custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(p.x, p.y + SPRITE_OFFSET_Y, Z_BULLET),
                            ));
                        }
                    }
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: dest + Vec2::new(0.0, 8.0),
                            radius: sdef.range.max(36.0),
                            damage: sdef.damage.max(30),
                        });
                    }
                }
                BroSpecialKind::MariachiSerenade => {
                    // Desperabro (40): Mariachi guitar serenade charms/stuns enemies
                    // then unleashes a delayed barrage of blasts!
                    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: sdef.range.max(115.0),
                        });
                    }
                    for vy in [-48.0_f32, -16.0, 16.0, 48.0] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(sign * 360.0, vy),
                            def.projectile,
                            2,
                            pimage.clone(),
                            true,
                        );
                    }
                    for (i, dx) in [36.0_f32, 72.0, 108.0].into_iter().enumerate() {
                        commands.spawn((
                            DelayExplosion {
                                timer: 0.35 + 0.14 * i as f32,
                                radius: 36.0,
                                damage: 22,
                            },
                            Transform::from_xyz(new_pos.x + sign * dx, new_pos.y + 8.0, 0.0),
                        ));
                    }
                }
                BroSpecialKind::StickySwarm => {
                    // Broney Ross (41): throws a 3-grenade sticky swarm!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let st_def = bro_defs::SpecialDef {
                        class: "GrenadeSticky",
                        ..sdef
                    };
                    for (vx, vy) in [(160.0_f32, 130.0), (210.0, 160.0), (260.0, 120.0)] {
                        commands.spawn((
                            Grenade {
                                vel: Vec2::new(sign * vx, vy),
                                life: 1.4,
                                spin: sign * 12.0,
                                def: st_def,
                                stuck: false,
                            },
                            Sprite {
                                image: simage.clone(),
                                rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                                custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                                ..default()
                            },
                            Transform::from_xyz(origin.x, origin.y, Z_BULLET - 0.2),
                        ));
                    }
                }
                BroSpecialKind::RcBuggy => {
                    // Bronnar Jensen (43): deploys real `Dolph_Buggy_anim` (32x32x17) RC car
                    // that drives along terrain and detonates on enemies, fuse, or 2nd press!
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    commands.spawn((
                        RemoteControlCar {
                            vel: Vec2::new(sign * 130.0, 40.0),
                            dir: sign,
                            life: 4.5,
                            anim_time: 0.0,
                            damage: sdef.damage.max(50),
                            range: sdef.range.max(50.0),
                        },
                        Sprite {
                            image: simage,
                            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                            flip_x: sign < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(
                            new_pos.x + sign * 14.0,
                            new_pos.y + 16.0,
                            Z_BULLET - 0.1,
                        ),
                    ));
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
                    } else if def.id == 3 {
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
                        let launch_x = if def.id == 21 { 235.0 } else { 200.0 };
                        let (gx, gy, vx, vy) = if player.ducking {
                            (new_pos.x + sign * 6.0, new_pos.y + 3.0, sign * 30.0, 70.0)
                        } else {
                            (
                                new_pos.x + sign * 8.0,
                                new_pos.y + 8.0,
                                sign * launch_x,
                                150.0,
                            )
                        };
                        commands.spawn((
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
                        ));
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
