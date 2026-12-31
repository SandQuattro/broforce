use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::doodads::BlindPulse;
use crate::input::PlayerInput;
use crate::terrain::TerrainGrid;
use crate::vfx::VfxEvent;

use super::super::*;
use super::*;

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
    if (crate::player::bros::uses_knife(def_id) || matches!(def_id, 3 | 4 | 9 | 21))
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
            if crate::player::bros::rambro::try_throw_back_grenade(ppos, dir, &mut gq, &mut sfx) {
                b.rambro_threw_grenade = true;
            }
        }
    }
    if !input.special_just_pressed {
        return;
    }
    if def_id == 7 {
        let mut rq = set.p4();
        if crate::player::bros::dredd::trigger_remote_rocket_retrigger(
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
                crate::player::bros::macbrover::detonate_turkey(
                    &mut commands,
                    &mut booms,
                    &mut sfx,
                    &mut vfx,
                    pos,
                );
                commands.entity(e).try_despawn();
            }
            if let Some((mut player, _, _)) = set.p0().iter_mut().next() {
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
                && let Some((mut player, _, life)) = set.p0().iter_mut().next()
                && !life.is_some_and(|l| l.dead)
                && !player.using_special
            {
                b.snake_flipping_off = true;
                player.using_special = true;
                player.special_thrown = false;
                player.frame = 0;
                player.frame_counter = 0.0;
                player.frame_rate = crate::player::bros::snake::FLIP_OFF_FRAME_RATE;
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
            With<crate::player::bros::broffy::BroffyHalo>,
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
        let Some((player, tf, mut body, mut life)) = pq.iter_mut().next() else {
            return;
        };
        let alive = life.as_deref().is_none_or(|l| !l.dead);
        if let Some(l) = life.as_deref_mut() {
            if b.metal_timer > 0.0 {
                l.invuln = l.invuln.max(0.15);
            } else if metal_ended {
                // `Brominator.Update`: `SetInvulnerable(0.5f)` upon reverting to human.
                l.invuln = l
                    .invuln
                    .max(crate::player::bros::brominator::METAL_END_INVULN);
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
            crate::player::bros::brodator::stealth_glitch_color(&b.brodator)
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
                crate::player::bros::brodator::stealth_glitch_color(&b.brodator)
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
        crate::player::bros::brommando::tick_drunk_barrage(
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
        crate::player::bros::dredd::update_remote_rocket(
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
        crate::player::bros::brade::update_afterimages(&mut commands, &mut aq, dt);
    }

    // `IndianaBrones.DrawWhip` (`IndianaBrones.cs:700-762`)
    {
        let is_indiana = active_bro.as_deref().is_some_and(|a| a.0.id == 12);
        let mut wq = set.p4();
        if let Ok((mut wtf, mut wsp, mut wvis)) = wq.single_mut() {
            crate::player::bros::indiana::update_whip_visual(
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
        .is_some_and(|a| crate::player::bros::uses_broc_deflect(a.0.id));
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
        crate::player::bros::broffy::sync_halo(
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
        crate::player::bros::broinblack::tick_neuraliser_beams(
            &mut commands,
            grid.as_deref(),
            &mut blinds,
            &mut nq,
            dt,
        );
    }
}
