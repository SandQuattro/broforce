//! Main per-frame hero update system (`update_player`): movement, ladders,
//! wall-climb, melee knife, primary weapons, and special dispatch.

use crate::acid::Acid;
use crate::alien_flesh;
use crate::assets::PlayerSprites;
use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx, weapon_sfx};
use crate::doodads::MookKind;
use crate::footsteps::{Move, Walker, emit_tread};
use crate::hearing::{Whisper, emit_whisper};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    TerrainGrid, bump_into_floor, land_on_one_way_platforms, move_and_collide,
    standing_on_one_way_platform, standing_on_solid,
};
use crate::vfx::{
    DustKind, HARD_LANDING, LAND_DUST_MIN_FALL, VfxEvent, dash_dust, emit_vfx, foot_dust, puff_dust,
};
use crate::ziplines;

use super::bros::{
    self, BroCtx, anderbro, ash, boondock, brade, bro_lee, brobocop, brochete, brodell, brohard,
    broinblack, brominator, brommando, broracus, dredd, indiana, macbrover, rambro, seth_brondle,
    snake,
};
use super::movement::*;
use super::parachute::{self, Parachute};
use super::specials::execute_special_release;
use super::walker::LEAP_GRACE;
use super::weapons::*;
use super::*;

/// `Spikes.PlayCutSound` with the blood of the hero.
fn bleed_on_wire(fb: &mut PlayerFeedback, feet: Vec2, count: u8, vel: Vec2) {
    let blood = VfxEvent::Blood {
        kind: MookKind::Regular,
        pos: feet + Vec2::new(0.0, 10.0),
        count,
        force: 50.0,
        vel: Vec2::new(vel.x * 0.8, vel.y),
    };
    emit_vfx(&mut fb.vfx, blood);
    emit_sfx(&mut fb.sfx, Sfx::WireCut);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    sprites: Res<PlayerSprites>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut rng: Local<u32>,
    mut last_bro_id: Local<Option<usize>>,
    mut player_q: Query<(
        Entity,
        &mut Player,
        &mut Transform,
        &mut Sprite,
        Option<&mut Visibility>,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
        Option<&ImmuneToOutOfBounds>,
        Option<&mut PlayerStun>,
        Option<&mut PlayerMelee>,
        Option<&Acid>,
        &mut Parachute,
    )>,
    mut gun_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<GunVisual>, Without<Player>),
    >,
) {
    let Ok((
        player_entity,
        mut player,
        mut transform,
        mut body_sprite,
        mut body_vis,
        intro,
        mut life,
        immune_oob,
        player_stun,
        mut melee,
        acid,
        mut chute,
    )) = player_q.single_mut()
    else {
        return;
    };
    if intro.is_some_and(|i| i.pending) {
        return;
    }
    let def = active_bro.map(|a| a.0).unwrap_or(bro_defs::BROS[0]);
    if let Some(prev_id) = *last_bro_id
        && prev_id != def.id
    {
        if let Some(b) = fb.buffs.as_deref_mut() {
            bros::burt_brommer::despawn_markers(&mut commands, &mut b.burt_brommer);
            if life.as_deref().is_some_and(|l| l.dead) {
                b.clear_modes();
            } else {
                b.clear_modes_preserving_flex();
            }
        }
        player.using_special = false;
        player.special_thrown = false;
        if let Some(m) = melee.as_deref_mut() {
            *m = PlayerMelee::default();
        }
        if let Some(v) = body_vis.as_deref_mut()
            && *v == Visibility::Hidden
        {
            *v = Visibility::Inherited;
        }
        if body_sprite.color == Color::NONE {
            body_sprite.color = Color::WHITE;
        }
    }
    *last_bro_id = Some(def.id);
    let max_dt = if def.id == 19
        || fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.time_bro.boost_time > 0.0)
    {
        bros::time_bro::UNSCALED_MAX_DT
    } else {
        MAX_DT
    };
    let t = time.delta_secs().clamp(0.0, max_dt);
    let mut real_input = *input;
    if let Some(mut stun) = player_stun {
        if stun.0 > 0.0 {
            stun.0 = (stun.0 - t).max(0.0);
            player.vel.x = 0.0;
            real_input = PlayerInput::default();
            if stun.0 <= 0.0 {
                commands.entity(player_entity).remove::<PlayerStun>();
            }
        } else {
            commands.entity(player_entity).remove::<PlayerStun>();
        }
    }
    if let Some(acid) = acid {
        acid.hold(&mut real_input);
    }
    if life.as_deref().is_some_and(|l| l.dead) {
        if let Some(b) = fb.buffs.as_deref_mut() {
            ziplines::let_go(b, &mut player, &real_input);
        }
        let mut ctx = BroCtx {
            commands: &mut commands,
            player: &mut player,
            def: &def,
            sprites: &sprites,
            grid: &mut grid,
            fb: &mut fb,
            input: &real_input,
            life: life.as_deref_mut(),
            rng: &mut rng,
            pos: transform.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            t,
        };
        bros::run_dead(&mut ctx);
        transform.translation.x = ctx.pos.x;
        transform.translation.y = ctx.pos.y + SPRITE_OFFSET_Y;
        return;
    }
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.extraction.as_deref().is_some_and(|e| e.is_boarded())
    {
        return;
    }
    if let Some(ts) = fb.time_slow.as_deref_mut()
        && ts.timer > 0.0
    {
        ts.timer = (ts.timer - t).max(0.0);
    }

    // Quick respawn on `R`; falling into a bottomless chasm kills the hero.
    let mut pos = transform.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    if real_input.respawn_just_pressed {
        reset_to_spawn(&mut player, &mut transform);
        if let Some(m) = melee.as_deref_mut() {
            *m = PlayerMelee::default();
        }
        pos = player.spawn;
    } else if pos.y < -TILE * 3.0
        && immune_oob.is_none()
        && !fb.extraction.as_deref().is_some_and(|e| e.is_over())
    {
        if let Some(l) = life.as_deref_mut() {
            l.dead = true;
            l.timer = 1.8;
            l.hit_applied = false;
            if let Some(m) = melee.as_deref_mut() {
                *m = PlayerMelee::default();
            }
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.clear_modes();
            }
            return;
        }
        reset_to_spawn(&mut player, &mut transform);
        pos = player.spawn;
    }

    {
        let mut ctx = BroCtx {
            commands: &mut commands,
            player: &mut player,
            def: &def,
            sprites: &sprites,
            grid: &mut grid,
            fb: &mut fb,
            input: &real_input,
            life: life.as_deref_mut(),
            rng: &mut rng,
            pos,
            t,
        };
        bros::run_frame(&mut ctx);
        pos = ctx.pos;
    }
    let locked = fb
        .buffs
        .as_deref()
        .is_some_and(|b| bros::input_locked(def.id, b));
    let mut input = if locked {
        PlayerInput::default()
    } else {
        real_input
    };
    // `TestVanDammeAnim.CheckInput` / `Brobocop.CheckInput`: while BroDredd (7)
    // steers his RemoteRocket or Brobocop (11) his reticle, directions and jump
    // no longer reach the hero. After the rocket, `controllingProjectileDelay`
    // still holds back everything but the jump button.
    let (rocket_flying, remote_steering, brobocop_targeting) = fb
        .buffs
        .as_deref()
        .map(|b| {
            let flying = def.id == 7 && b.remote_rocket_active;
            (
                flying,
                flying || (def.id == 7 && b.remote_rocket_delay > 0.0),
                def.id == 11 && b.brobocop_targeting_active,
            )
        })
        .unwrap_or_default();
    if remote_steering || brobocop_targeting {
        let jump_free = !rocket_flying && !brobocop_targeting;
        input.jump_button_just_pressed &= jump_free;
        input.jump_just_pressed = input.jump_button_just_pressed;
        // `jump_held` is also set by Up.
        input.jump_held &= jump_free && input.move_y <= 0.0;
        input.move_x = 0.0;
        input.move_y = 0.0;
    }
    if input.fire_held && fb.buffs.as_deref().is_some_and(|b| b.seth_brondle.hanging) {
        // `StopLeftRightInputFromHanging`.
        input.move_x = 0.0;
    }
    if remote_steering {
        input.fire_held = false;
        input.fire_just_pressed = false;
        input.special_just_pressed = false;
    }
    if !locked {
        if def.id == 14
            && fb
                .buffs
                .as_deref()
                .is_some_and(|b| b.sprint.button_pressed(&input) && b.ride.is_none())
        {
            anderbro::start_airdash(&mut BroCtx {
                commands: &mut commands,
                player: &mut player,
                def: &def,
                sprites: &sprites,
                grid: &mut grid,
                fb: &mut fb,
                input: &input,
                life: life.as_deref_mut(),
                rng: &mut rng,
                pos,
                t,
            });
        }
        if let Some(b) = fb.buffs.as_deref_mut()
            && b.hug.hugger.is_none()
            && b.sprint.steer(&player, &input, b.seth_brondle.hanging, t)
        {
            emit_sfx(&mut fb.sfx, Sfx::BroDash);
            emit_vfx(&mut fb.vfx, dash_dust(pos, player.vel.x, player.facing));
        }
    }
    let (metal_on, rampage_on, boondock_enraged) = fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.metal_timer > 0.0,
                b.rampage_timer > 0.0,
                def.id == 15 && b.boondock_enraged_timer > 0.0,
            )
        })
        .unwrap_or((false, false, false));
    let (speed_scale, jump_scale) = fb
        .buffs
        .as_deref()
        .map(|b| bros::stat_scale(def.id, b))
        .unwrap_or((1.0, 1.0));
    let run_speed = (if rampage_on {
        def.speed.max(160.0)
    } else if boondock_enraged {
        def.speed * boondock::ENRAGED_SPEED_MULT
    } else if metal_on {
        // `Brominator.UseSpecialRPC`: heavy unstoppable T-800 walk (`originalSpeed * 0.7`).
        def.speed * 0.7
    } else {
        def.speed
    }) * speed_scale;
    let wire = grid.wire_at(pos).filter(|_| {
        let is_safe = life.as_deref().is_some_and(|life| life.invuln > 0.0)
            || fb.buffs.as_deref().is_some_and(|b| b.is_invulnerable());
        !is_safe && player.wall_dir == 0
    });
    let run_speed = run_speed * if wire.is_some() { 0.5 } else { 1.0 };
    let jump_force = def.jump_force * jump_scale;
    let max_fall_speed = def.max_fall_speed;
    let jump_time = def.jump_time;
    // Exact effective fire cadence matching `fireRate + fireDelay` in each
    // bro's original C# `UseFire()` (`Assembly-CSharp.dll`).
    let fire_rate = match def.id {
        1 => brommando::RPG_FIRE_CADENCE, // Brommando: fireDelay 0.60 + fireRate 0.10
        3 => brodell::SHOTGUN_CADENCE,    // BrodellWalker: fireDelay 0.20 + fireRate 0.10
        5 => 0.50,  // MacBrover: fireDelay 0.30 + fireRate 0.20 (sticky dynamite!)
        7 => 0.27,  // BroDredd: fireDelay 0.10 + fireRate 0.17 (Lawgiver!)
        8 => 0.30,  // BroInBlack: fireDelay 0.20 + fireRate 0.10 (Noisy Cricket!)
        12 => 0.30, // IndianaBrones: whip crack cadence
        13 => 0.15, // AshBrolliams: 0.15s between double-barrel shots (+ 0.50s reload)
        15 => {
            if boondock_enraged {
                boondock::BASE_FIRE_RATE / boondock::ENRAGED_FIRE_RATE_DIV
            } else {
                boondock::BASE_FIRE_RATE
            }
        }
        16 => 0.19, // Brochete: serialized fireRate 0.19 (+0.42s on even double-throws)
        _ => {
            if def.fire_rate > 0.0 {
                def.fire_rate.max(0.033)
            } else {
                0.25
            }
        }
    };
    let knife_stab_height = def.knife_climb_stab_height;

    // `SnakeBroskin.Update`: while fading to Hologram (`0.75 s`), freeze Snake,
    // hide body/gun, and warp to `(holo.x, holo.y)` with a 20-dmg telefrag on finish!
    if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_fade_to_holo) {
        let finished = if let Some(b) = fb.buffs.as_deref_mut() {
            b.snake_fade_timer -= t;
            b.snake_fade_timer <= 0.0
        } else {
            false
        };
        body_sprite.color = Color::NONE;
        if let Ok((_, _, mut gun_vis)) = gun_q.single_mut() {
            *gun_vis = Visibility::Hidden;
        }
        if finished {
            body_sprite.color = Color::WHITE;
            let mut dest = pos;
            snake::finish_teleport_to_hologram(&mut player, &mut fb, &mut dest);
            transform.translation.x = dest.x;
            transform.translation.y = dest.y + SPRITE_OFFSET_Y;
        }
        return;
    } else if def.id == 9 && body_sprite.color == Color::NONE {
        body_sprite.color = Color::WHITE;
    }

    // `BoondockBro.Update`: first 0.6 s of ENRAGED (`timer > 5.0`) freezes in
    // place with ±1 px rage-shake and pulsing crimson tint!
    if def.id == 15
        && let Some(b) = fb.buffs.as_deref()
        && b.boondock_enraged_timer > boondock::ENRAGED_FREEZE_ABOVE
    {
        let tint = boondock::enraged_tint(time.elapsed_secs());
        body_sprite.color = tint;
        let jx = (spread_next(&mut rng) / 20.0).clamp(-1.0, 1.0);
        let jy = (spread_next(&mut rng) / 20.0).clamp(-1.0, 1.0);
        transform.translation.x = b.boondock_enrage_pos.x + jx;
        transform.translation.y = b.boondock_enrage_pos.y + SPRITE_OFFSET_Y + jy;
        if let Ok((mut gun_tf, mut gun_sprite, _)) = gun_q.single_mut() {
            gun_tf.translation.x = transform.translation.x;
            gun_tf.translation.y = transform.translation.y;
            gun_sprite.color = tint;
        }
        return;
    }

    let held_mook = fb.buffs.as_deref().is_some_and(|b| b.rider.held);
    // --- Knife / custom melee slash timer & trigger (`V`/`F`/`U`/RMB). ---
    if let Some(m) = melee.as_deref_mut() {
        if m.cooldown > 0.0 {
            m.cooldown = (m.cooldown - t).max(0.0);
        }
        if m.timer > 0.0 {
            m.timer = (m.timer - t).max(0.0);
        }
        let hands_full = input.melee_just_pressed
            && !player.using_special
            && fb
                .buffs
                .as_deref_mut()
                .is_some_and(|b| b.rider.takes_press(def.id));
        if input.melee_just_pressed
            && !hands_full
            && m.cooldown <= 0.0
            && !player.using_special
            // `IndianaBrones.StartKnifeMelee`.
            && !(def.id == 12
                && fb
                    .buffs
                    .as_deref()
                    .is_some_and(|b| b.acrobatics.wall_climbing))
        {
            let threw_grenade = (bros::uses_knife(def.id) || matches!(def.id, 3 | 4 | 9 | 15 | 21))
                && fb
                    .buffs
                    .as_deref_mut()
                    .map(|b| std::mem::take(&mut b.rambro_threw_grenade))
                    .unwrap_or(false);
            let bro_melee_handled = if !threw_grenade {
                let mut ctx = BroCtx {
                    commands: &mut commands,
                    player: &mut player,
                    def: &def,
                    sprites: &sprites,
                    grid: &mut grid,
                    fb: &mut fb,
                    input: &real_input,
                    life: life.as_deref_mut(),
                    rng: &mut rng,
                    pos,
                    t,
                };
                let ok = bros::start_melee(&mut ctx);
                pos = ctx.pos;
                ok
            } else {
                false
            };
            if threw_grenade {
                m.cooldown = 0.14;
            } else if bro_melee_handled {
                m.cooldown = 0.0;
            } else if bros::uses_knife(def.id) && fb.buffs.is_some() {
                rambro::start_knife_melee(&player, &input, &mut fb);
                m.cooldown = 0.0;
            } else if def.id == 3 && fb.buffs.is_some() {
                brodell::start_roundhouse_kick(&player, &input, &mut fb);
                m.cooldown = 0.0;
            } else if matches!(def.id, 4 | 15) && fb.buffs.is_some() {
                brohard::start_pistol_whip(&player, &input, &mut fb);
                m.cooldown = 0.0;
            } else if def.id == 9 && fb.buffs.is_some() {
                snake::start_baseball_bat(&player, &input, &mut fb);
                m.cooldown = 0.0;
            } else if def.id == 16 && fb.buffs.is_some() {
                brochete::start_disembowel_melee(&player, &input, &mut fb);
                m.cooldown = 0.0;
            } else if def.id == 2 {
                broracus::start_custom_melee(&player, &mut fb);
                m.cooldown = 0.14;
            } else if def.id == 7
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                let strikes = fb.strikes.as_deref();
                dredd::start_tazer_melee(&player, &input, b, strikes, pos);
                m.cooldown = MELEE_COOLDOWN;
            } else if def.id == 6
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                brade::start_throwing_knife_melee(b);
                m.cooldown = 0.14;
            } else if def.id == 10 {
                brominator::start_custom_melee(&player, &mut fb);
                m.cooldown = 0.14;
            } else if def.id == 11 {
                brobocop::start_custom_melee(&player, &mut fb);
                m.cooldown = 0.14;
            } else if def.id == 13 {
                ash::start_chainsaw_melee(&player, &mut fb);
                m.cooldown = MELEE_COOLDOWN;
            } else {
                m.timer = MELEE_DURATION;
                m.cooldown = MELEE_COOLDOWN;
                m.struck = false;
                m.in_wall = false;
                emit_sfx(&mut fb.sfx, Sfx::Melee);
            }
        }
    }
    let mut throw_frame = None;
    if let Some(b) = fb.buffs.as_deref_mut() {
        rider::step_throw(def.id, b, melee.as_deref_mut(), &real_input, t);
        throw_frame = b.rider.throw_frame();
        if b.rider.held && !held_mook {
            emit_sfx(&mut fb.sfx, Sfx::BroThrow);
        }
    }
    let mut flex_cell = None;
    let mut flex_golden_burst = false;
    let mut flex_air_jumped = false;
    let mut flex_started_tp = false;
    let mut flex_invuln_active = false;
    let mut flex_trigger_sfx = false;
    let teleport_img = fb
        .supply
        .as_deref()
        .map(|s| s.teleport_target.clone())
        .unwrap_or_default();
    if let Some(b) = fb.buffs.as_deref_mut() {
        b.flex.tick_timers(&player, t);
        if real_input.flex_just_pressed {
            if b.flex.teleport_target.is_some() {
                b.flex.teleport_confirm = true;
            } else if !locked
                && b.flex.power == Some(FlexPower::Teleport)
                && b.flex.teleport_cooldown <= 0.0
            {
                let reticle = flex::spawn_teleport_target(&mut commands, teleport_img, pos);
                b.flex.teleport_target = Some(reticle);
                b.flex.teleport_confirm = false;
                flex_started_tp = true;
            } else if !locked && flex::try_air_flex_jump(&mut b.flex, &mut player, jump_force) {
                flex_air_jumped = true;
            }
        }
        if b.flex.step(&player, &input, t) {
            b.hug.throw_off();
            flex_trigger_sfx = true;
            flex_golden_burst = b.flex.power == Some(FlexPower::GoldenLight);
        }
        flex_invuln_active = b.flex.invuln_timer > 0.0;
        let is_busy = throw_frame.is_some()
            || player.using_special
            || melee.as_deref().is_some_and(|m| m.timer > 0.0)
            || bros::melee_running(def.id, b);
        flex_cell = b.flex.body_cell(def.id, &player).filter(|_| !is_busy);
    }
    if flex_started_tp {
        emit_sfx(&mut fb.sfx, Sfx::BroFlex);
    }
    if flex_air_jumped {
        emit_sfx(&mut fb.sfx, Sfx::BroFlex);
        let dust = puff_dust(DustKind::Land, pos, 0.0, 1.0, false);
        emit_vfx(&mut fb.vfx, dust);
    }
    if flex_trigger_sfx {
        emit_sfx(&mut fb.sfx, Sfx::BroFlex);
    }
    if flex_golden_burst {
        let img = fb
            .supply
            .as_deref()
            .map(|s| s.golden_light.clone())
            .unwrap_or_default();
        flex::spawn_golden_light_burst(&mut commands, img, pos, &mut rng);
    }
    if flex_invuln_active {
        flex::pulse_invulnerability_deflect(&mut fb, pos, player.facing);
    }
    let dredd_tazer_active =
        def.id == 7 && fb.buffs.as_deref().is_some_and(|b| b.dredd_tazer_active);
    let brade_knife_active =
        def.id == 6 && fb.buffs.as_deref().is_some_and(|b| b.brade_knife_active);
    let ash_melee_active = def.id == 13 && fb.buffs.as_deref().is_some_and(|b| b.ash_melee_active);
    let brominator_melee_active = def.id == 10
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brominator_melee_active);
    let brobocop_melee_active =
        def.id == 11 && fb.buffs.as_deref().is_some_and(|b| b.brobocop_melee_active);
    let broracus_melee_active =
        def.id == 2 && fb.buffs.as_deref().is_some_and(|b| b.broracus_melee_active);
    // `TestVanDammeAnim.UseFire`: pressing Fire cancels BroBase knife/kick melee immediately.
    if input.fire_held
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.rambro_knife_active
    {
        rambro::cancel_knife_melee(b);
    }
    if def.id == 3
        && input.fire_held
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.brodell_kick_active
    {
        brodell::cancel_roundhouse_kick(b);
    }
    if matches!(def.id, 4 | 15)
        && input.fire_held
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.brohard_whip_active
    {
        brohard::cancel_pistol_whip(b);
    }
    if def.id == 9
        && input.fire_held
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.snake_bat_active
    {
        snake::cancel_baseball_bat(b);
    }
    if def.id == 16
        && input.fire_held
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.brochete_melee_active
    {
        brochete::cancel_disembowel_melee(b);
    }
    let rambro_knife_active = fb.buffs.as_deref().is_some_and(|b| b.rambro_knife_active);
    let brodell_kick_active =
        def.id == 3 && fb.buffs.as_deref().is_some_and(|b| b.brodell_kick_active);
    let brohard_whip_active =
        matches!(def.id, 4 | 15) && fb.buffs.as_deref().is_some_and(|b| b.brohard_whip_active);
    let snake_bat_active = def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_bat_active);
    let brochete_melee_active =
        def.id == 16 && fb.buffs.as_deref().is_some_and(|b| b.brochete_melee_active);
    let melee_active = melee.as_deref().is_some_and(|m| m.timer > 0.0)
        || dredd_tazer_active
        || brade_knife_active
        || ash_melee_active
        || brominator_melee_active
        || brobocop_melee_active
        || broracus_melee_active
        || rambro_knife_active
        || brodell_kick_active
        || brohard_whip_active
        || snake_bat_active
        || brochete_melee_active
        || (def.id == 5 && fb.buffs.as_deref().is_some_and(|b| b.punch.active));

    // --- Frame counter (TestVanDammeAnim.Update). ---
    player.frame_counter += t;
    let mut frame_changed = false;
    while player.frame_counter > player.frame_rate {
        player.frame_counter -= player.frame_rate;
        player.frame += 1;
        frame_changed = true;
    }
    if let Some(b) = fb.buffs.as_deref_mut() {
        if b.acrobatics.tick(t) {
            emit_tread(&mut fb.treads, Walker::Hero, Move::Roll, pos);
        }
        // `RunFiring` and `AnimateMeleeCommon` cancel a roll.
        if input.fire_held || melee_active {
            b.acrobatics.stop_roll();
        }
    }
    let flipping = fb.buffs.as_deref().is_some_and(|b| b.acrobatics.flipping);

    let rambro_knife_locks_move = rambro_knife_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.rambro_knife_stance != RambroKnifeStance::Jumping);
    let brodell_kick_locks_move = brodell_kick_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brodell_kick_stance != ChuckKickStance::Jumping);
    let brohard_whip_locks_move = brohard_whip_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brohard_whip_stance != RambroKnifeStance::Jumping);
    let snake_bat_locks_move = snake_bat_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.snake_bat_stance != RambroKnifeStance::Jumping);
    let brochete_melee_locks_move =
        brochete_melee_active && fb.buffs.as_deref().is_some_and(|b| !b.brochete_melee_air);
    let brochete_spraying =
        def.id == 16 && fb.buffs.as_deref().is_some_and(|b| b.brochete_spray_active);
    let snake_gliding_now =
        def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active);
    let dredd_tazer_locks_move = dredd_tazer_active
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.dredd_tazer_stance != RambroKnifeStance::Jumping);
    let (move_x, run_speed) = if def.id == 13 && rampage_on {
        ash::rampage_move_and_speed(player.facing, input.move_x, def.speed)
    } else if dredd_tazer_locks_move
        || ash_melee_active
        || brominator_melee_active
        || brobocop_melee_active
        || broracus_melee_active
        || rambro_knife_locks_move
        || brodell_kick_locks_move
        || brohard_whip_locks_move
        || snake_bat_locks_move
        || brochete_melee_locks_move
        || brochete_spraying
        || snake_gliding_now
    {
        (0.0, run_speed)
    } else {
        (input.move_x, run_speed)
    };
    if def.id == 7
        && input.move_x != 0.0
        && let Some((_, count)) = (fb.buffs.as_deref_mut()).and_then(|b| b.dredd_tased.as_mut())
    {
        *count = 0;
    }

    // --- Facing. ---
    if flipping {
        // `CheckFacingDirection` waits for the end of a chimney flip.
    } else if move_x < 0.0 {
        player.facing = -1.0;
    } else if move_x > 0.0 {
        player.facing = 1.0;
    }

    // --- Special attack (PressSpecial / AnimateSpecial). ---
    let skind = special_kind(&def);
    let can_use_special = (skind != BroSpecialKind::Grenade || def.special.class != "None")
        && !(def.id == 10 && metal_on)
        && !brobocop_targeting;
    let retriggered = fb
        .buffs
        .as_deref_mut()
        .map(|b| std::mem::take(&mut b.retriggered_this_frame))
        .unwrap_or(false);
    let has_pocketed = fb
        .buffs
        .as_deref()
        .is_some_and(|b| !b.pocketed_specials.is_empty());
    if input.special_just_pressed
        && !retriggered
        && !player.using_special
        && !melee_active
        && has_pocketed
        && !brobocop_targeting
    {
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.using_pocketed_special = b.pocketed_specials.last().copied();
        }
        player.using_special = true;
        player.special_thrown = false;
        player.frame = 0;
        player.frame_counter = 0.0;
        player.frame_rate = SPECIAL_FRAME_RATE;
    } else if input.special_just_pressed
        && !retriggered
        && !player.using_special
        && !melee_active
        && player.special_ammo > 0
        && can_use_special
    {
        if skind == BroSpecialKind::IndianaRevolver {
            indiana::fire_magnum_special(
                &mut commands,
                &mut player,
                &def,
                &sprites,
                &mut fb,
                &mut rng,
                pos,
            );
        } else if def.id == 5 {
            macbrover::throw_turkey_special(
                &mut commands,
                &mut player,
                &def,
                &sprites,
                &grid,
                &input,
                &mut fb,
                pos,
            );
        } else if def.id == 6 {
            brade::try_start_dash(&mut player, &mut fb, pos);
        } else if def.id == 16
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            brochete::start_machete_spray(&mut player, b, &input);
        } else {
            player.using_special = true;
            player.special_thrown = false;
            player.frame = 0;
            player.frame_counter = 0.0;
            player.frame_rate = SPECIAL_FRAME_RATE;
        }
    }

    if def.id == 12
        && let Some(b) = fb.buffs.as_deref_mut()
    {
        indiana::tick_whip_lifecycle(&mut player, b, &grid, &input, t);
    }

    // A melee does not take the directions away on a ladder or a wall:
    // `RunMovement` handles `ClimbingLadder` before `RunMelee`, and
    // `ConstrainToWalls` runs after both.
    let climb_input = if locked
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| bros::climbs_while_locked(def.id, b))
    {
        real_input
    } else {
        input
    };
    let mut ladder_input = climb_input;
    let knife_spraying = brochete_spraying
        || (def.id == 42
            && fb
                .buffs
                .as_deref()
                .is_some_and(|b| b.lee_broxmas.spray_frame.is_some()));
    if knife_spraying {
        // `CalculateMovement` of `Brochete` and `LeeBroxmas` skips running and
        // jumping during the spray.
        ladder_input.move_x = 0.0;
        ladder_input.jump_just_pressed = false;
        ladder_input.jump_button_just_pressed = false;
        ladder_input.jump_held = false;
    } else if def.id == 13 && rampage_on {
        // `AshBrolliams.CalculateMovement` keeps running forward.
        ladder_input.move_x = move_x;
    }

    // --- Ladder engagement (climb up/down onto ladders, jump off cleanly). ---
    let mut ladder_col = grid.ladder_at_feet(pos);
    if ladder_col.is_none() && ladder_input.move_y < 0.0 {
        ladder_col = grid.ladder_below_feet(pos);
    }
    if !player.on_ladder {
        if let Some(col) = ladder_col
            && ladder_input.move_y != 0.0
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| b.ride.is_none() && bros::can_grab_ladder(def.id, b))
        {
            player.on_ladder = true;
            player.grounded = false;
            player.ducking = false;
            player.wall_dir = 0;
            player.vel = Vec2::ZERO;
            pos.x = col as f32 * TILE;
        }
    } else if ladder_col.is_none() {
        player.on_ladder = false;
    }

    let mut new_pos = pos;
    let mut wall_climbing = false;
    let mut touched_wall = 0;
    let brade_dashing = def.id == 6
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brade_dash_timer > 0.0);
    let anderbro_airdash = def.id == 14
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.anderbro_airdash_dir != AirDashDir::None);
    let indiana_swinging = def.id == 12
        && !player.grounded
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.whip_phase == WhipPhase::Attached);
    let mut on_cable = None;
    if let Some(b) = fb.buffs.as_deref_mut() {
        let in_slam = def.id == 17 && player.using_special;
        if !in_slam && !brade_dashing && b.tank_bro.piloting.is_none() {
            let gun_at = gun_offset(Action::Air, player.vel.y);
            let lines = fb.ziplines.as_deref();
            ziplines::take_hold(lines, b, &mut player, pos, &input, gun_at, t);
        }
        on_cable = ziplines::ride(b, &mut player, &input, jump_force, pos, t);
    }

    if let Some(feet) = on_cable {
        new_pos = feet;
    } else if brade_dashing {
        brade::step_dash_movement(
            &mut commands,
            &mut player,
            &sprites,
            &mut grid,
            &mut fb,
            life.as_deref_mut(),
            &mut new_pos,
            t,
        );
    } else if anderbro_airdash {
        anderbro::step_airdash_movement(
            &mut commands,
            &mut player,
            &sprites,
            &mut grid,
            &mut fb,
            life.as_deref_mut(),
            &mut new_pos,
            &def,
            t,
        );
    } else if player.on_ladder {
        // Original RunClimbingLadder: horizontal input moves the bro sideways
        // (so he can dismount off the ladder) while a 5/s decay keeps the
        // sideways drift gentle; only holding Down snaps to the ladder centre.
        if ladder_input.move_x != 0.0 {
            player.vel.x = run_towards(
                &player,
                fb.buffs.as_deref(),
                ladder_input.move_x,
                run_speed,
                t,
            );
        } else {
            player.vel.x = 0.0;
        }
        player.vel.x *= (1.0 - 5.0 * t).max(0.0);

        if ladder_input.move_y < 0.0
            && let Some(col) = ladder_col
        {
            let target_x = col as f32 * TILE;
            new_pos.x += (target_x - new_pos.x) * (20.0 * t).min(1.0);
        }

        // Vertical speed constants from RunClimbingLadder (speed = 110):
        // up accelerates 300/s to 159.9 then eases at 200/s, capped 249.9;
        // down accelerates 600/s, capped at 550, minimum 139.9.
        let speed = run_speed;
        if ladder_input.move_y > 0.0 {
            if player.vel.y < speed * 0.45 {
                player.vel.y = speed * 0.45;
            }
            if player.vel.y < speed * 1.454 {
                player.vel.y += 300.0 * t;
            } else {
                player.vel.y -= 200.0 * t;
            }
            player.vel.y = player.vel.y.min(speed * 2.272);
        } else if ladder_input.move_y < 0.0 {
            if player.vel.y > -speed * 1.272 {
                player.vel.y = -speed * 1.272;
            }
            player.vel.y -= 600.0 * t;
            player.vel.y = player.vel.y.max(-speed * 5.0);
        } else {
            player.vel.y = 0.0;
        }

        // `TestVanDammeAnim.IsOverLadder`: keeps `jumpTime = 0.07` armed while
        // on a ladder so climbing off the top while holding Up/Jump pops the
        // hero upward with a crisp jump above the ledge!
        player.jump_hold = 0.07;

        // Side-jump or explicit Space/C/K jumps cleanly off the ladder even
        // while Up/W is held.
        if ladder_input.jump_button_just_pressed
            || (ladder_input.jump_just_pressed && ladder_input.move_y <= 0.0)
        {
            player.on_ladder = false;
            player.vel.y = jump_force * 0.92;
            player.vel.x = ladder_input.move_x * run_speed;
            player.jump_hold = jump_time * 0.6;
            emit_tread(&mut fb.treads, Walker::Hero, Move::Jump, new_pos);
        } else {
            let (moved, hit_x, hit_y) =
                move_and_collide(&grid, new_pos, TERRAIN_HALF, player.vel * t);
            new_pos = moved;
            if hit_x {
                player.vel.x = 0.0;
            }
            if hit_y && player.vel.y < 0.0 {
                player.on_ladder = false;
                player.grounded = true;
                player.vel.y = 0.0;
                player.jump_hold = 0.0;
            } else if hit_y && player.vel.y > 0.0 {
                player.vel.y = 0.0;
                player.jump_hold = 0.0;
            } else if grid.ladder_at_feet(new_pos).is_none() {
                // Exited the ladder: if climbing up off the top while holding
                // Up/Jump, pop upward (`jumpTime = 0.07` -> `yI = jumpForce`,
                // matching `TestVanDammeAnim.IsOverLadder` + `CalculateMovement`).
                player.on_ladder = false;
                emit_tread(&mut fb.treads, Walker::Hero, Move::LeaveLadder, new_pos);
                if ladder_input.move_y > 0.0 || ladder_input.jump_held {
                    player.vel.y = player.vel.y.max(jump_force);
                } else {
                    player.jump_hold = 0.0;
                }
            }
        }
    } else if indiana_swinging {
        indiana::step_swing_movement(&mut player, &grid, &mut fb, &input, &mut new_pos, move_x, t);
    } else {
        // --- Ducking when grounded on solid terrain; holding Down on a
        // one-way platform drops straight through (`TestVanDammeAnim.GetGroundLayer`). ---
        let drop_through = input.move_y < 0.0;
        let on_solid_start = standing_on_solid(&grid, new_pos, TERRAIN_HALF.x);
        if drop_through && player.grounded && !on_solid_start {
            player.grounded = false;
            player.coyote = 0.0;
        }
        let allow_duck = def.can_duck
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| bros::can_duck(def.id, b));
        player.ducking = allow_duck && player.grounded && on_solid_start && input.move_y < 0.0;

        // --- Horizontal velocity (CalculateMovement: same AddSpeed in air,
        // RunGroundFriction only on the ground, RunAirFriction is a no-op). ---
        if move_x != 0.0 {
            let push = if chute.is_open() { 0.5 } else { 1.0 };
            let t = t * push;
            player.vel.x = run_towards(&player, fb.buffs.as_deref(), move_x, run_speed, t);
        } else if player.grounded
            && let Some(b) = fb.buffs.as_deref_mut()
            && b.acrobatics.roll_frames > 0
        {
            player.vel.x = b
                .acrobatics
                .slide(&grid, new_pos, player.facing, player.vel.x, t);
        } else if player.grounded {
            let minigun_recoiling = def.id == 10
                && input.fire_held
                && fb.buffs.as_deref().is_some_and(|b| b.minigun_delay <= 0.0);
            if !minigun_recoiling {
                player.vel.x = apply_ground_friction(player.vel.x, t);
            } else {
                player.vel.x *= (1.0 - 3.5 * t).max(0.0);
            }
        }

        // --- Wall-slide / wall-climb probe (essential Broforce mechanic). ---
        let mut blast_x = 0.0;
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.blast_x *= (1.0 - 4.0 * t).max(0.0);
            blast_x = b.blast_x;
        }
        let was_hanging = player.wall_dir != 0;
        let was_reaching = !was_hanging && player.action == Action::WallClimb;
        player.wall_dir = 0;
        let allow_wall_climb = def.can_wall_climb
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| bros::can_wall_climb(def.id, b));
        if allow_wall_climb && !player.grounded {
            let push_dir = if climb_input.move_x > 0.0 {
                1
            } else if climb_input.move_x < 0.0 {
                -1
            } else {
                0
            };
            let thrown_off = (player.vel.x + blast_x) * (push_dir as f32) < 0.0;
            if push_dir != 0 && !thrown_off && grid.wall_touching(new_pos, TERRAIN_HALF, push_dir) {
                touched_wall = push_dir;
            }
        }
        let holds_up = climb_input.move_y > 0.0 || climb_input.jump_held;
        // `ConstrainToWalls`: only a climbing hero hangs on while he rises fast.
        if touched_wall != 0
            && (player.vel.y <= WALL_GRIP_MAX_RISE || (was_hanging && holds_up))
            && !near_ground(
                &grid,
                fb.platforms.as_deref().map_or(&[], |p| p.0.as_slice()),
                new_pos,
                drop_through,
            )
        {
            player.wall_dir = touched_wall;
        }
        let holds_wall = player.wall_dir != 0 && holds_up;
        if def.id == 12
            && holds_wall
            && let Some(m) = melee.as_deref_mut()
        {
            // `IndianaBrones.SetGunSprite`.
            m.timer = 0.0;
        }
        let melee_running = melee.as_deref().is_some_and(|m| m.timer > 0.0)
            || fb
                .buffs
                .as_deref()
                .is_some_and(|b| bros::melee_running(def.id, b));
        // `AnimateWallClimb` waits for the end of an attack.
        let climbs = holds_wall && !melee_running && !player.using_special;
        // The shots do not stop the climb itself, only its animation.
        wall_climbing = climbs && !input.fire_held;
        let mut climb_starts = climbs;
        let mut wall_hold = 0.0;
        if let Some(b) = fb.buffs.as_deref_mut() {
            let grip = &mut b.acrobatics;
            grip.landed_ago += t;
            climb_starts &= !grip.wall_climbing;
            grip.wall_climbing = climbs;
            grip.wall_hold -= t;
            if !was_hanging || holds_wall {
                grip.wall_hold = WALL_HOLD_TIME;
            }
            wall_hold = grip.wall_hold;
            if input.fire_held {
                grip.wall_hold = WALL_FIRE_HOLD_TIME;
            }
        }

        // --- Coyote time and `pressedJumpInAirSoJumpIfTouchGroundGrace`. ---
        if player.grounded {
            player.coyote = jump_time;
        } else {
            player.coyote = (player.coyote - t).max(0.0);
        }
        if input.jump_just_pressed {
            player.jump_buffer = LEAP_GRACE;
        } else {
            player.jump_buffer = (player.jump_buffer - t).max(0.0);
        }
        let wants_jump = input.jump_just_pressed || player.jump_buffer > 0.0 && input.jump_held;

        // --- Jump execution (ground/coyote jump OR wall-jump). ---
        let rested = fb
            .buffs
            .as_deref()
            .is_none_or(|b| b.acrobatics.wall_jump_wait <= 0.0);
        let mut jumped = false;
        let mut wall_jumped = false;
        if wants_jump && (player.grounded || player.coyote > 0.0) {
            if player.grounded {
                emit_vfx(
                    &mut fb.vfx,
                    puff_dust(DustKind::Jump, new_pos, player.vel.x, player.facing, false),
                );
            }
            player.vel.y = jump_force;
            if player.grounded
                && let Some(block) = alien_flesh::springboard(&grid, new_pos)
            {
                if !grid.has_alien_cage(block) {
                    grid.flesh.bounce_on(block);
                }
                // `graceJumping`: Jump came before the landing, or at once after it.
                let landed_ago = fb.buffs.as_deref().map(|b| b.acrobatics.landed_ago);
                if landed_ago.is_some_and(|ago| ago < 0.1) {
                    player.vel.y *= alien_flesh::HIGH_JUMP;
                }
            }
            player.grounded = false;
            player.ducking = false;
            player.coyote = 0.0;
            player.jump_buffer = 0.0;
            player.jump_hold = jump_time;
            jumped = true;
            emit_tread(&mut fb.treads, Walker::Hero, Move::Jump, new_pos);
            if wire.is_some() {
                player.vel.y = jump_force * 0.8;
                player.jump_hold = 0.0;
                bleed_on_wire(&mut fb, new_pos, 3, player.vel);
            }
        } else if wants_jump
            && fb
                .buffs
                .as_deref()
                .is_none_or(|b| bros::can_wall_jump(def.id, b))
            && can_wall_jump(&grid, &player, new_pos, &input, rested)
        {
            // `Jump(wallJump: true)` has no push of its own: the held direction
            // carries the hero away or up along the wall.
            player.vel = Vec2::new(0.0, jump_force);
            player.wall_dir = 0;
            player.jump_buffer = 0.0;
            player.jump_hold = 0.0;
            player.frame = 0;
            player.last_knife_stab_y = new_pos.y + knife_stab_height;
            wall_jumped = true;
            emit_tread(&mut fb.treads, Walker::Hero, Move::WallJump, new_pos);
        }
        if let Some(b) = fb.buffs.as_deref_mut() {
            b.acrobatics.wall_jumped = wall_jumped;
            b.acrobatics.wall_jump_wait = if jumped || wall_jumped {
                WALL_JUMP_WAIT
            } else {
                b.acrobatics.wall_jump_wait - t
            };
            if player.wall_dir != 0 || wall_jumped {
                // `ConstrainToWalls` and `Jump` call `SetAirdashAvailable`.
                b.anderbro_airdash_used = UsedAirDashes::default();
                b.bro_lee.airdash.used = [false; 4];
            }
        }

        // Exact `TestVanDammeAnim.CalculateMovement` + `RunMovement` jump hold:
        // while Jump stays held during `jumpTime` (`def.jump_time` = 0.123 s for
        // Rambro, or `0.07 s` on ladder-top exit), `yI` is held at `jumpForce`
        // before gravity runs, producing the authentic ~3.5-tile full jump!
        let holding_jump = input.jump_held || (player.jump_hold > 0.0 && input.move_y > 0.0);
        let melee_now = melee.as_deref().is_some_and(|m| m.timer > 0.0);
        if holding_jump && !player.grounded && player.jump_hold > 0.0 && !melee_now {
            if player.vel.y < jump_force {
                player.vel.y = jump_force;
            }
            player.jump_hold = (player.jump_hold - t).max(0.0);
        } else {
            player.jump_hold = 0.0;
        }

        let motion = {
            let mut ctx = BroCtx {
                commands: &mut commands,
                player: &mut player,
                def: &def,
                sprites: &sprites,
                grid: &mut grid,
                fb: &mut fb,
                input: &real_input,
                life: life.as_deref_mut(),
                rng: &mut rng,
                pos: new_pos,
                t,
            };
            let m = bros::run_movement(&mut ctx, run_speed);
            new_pos = ctx.pos;
            m
        };

        // --- Gravity / knife wall-climb. ---
        if !player.grounded {
            if player.wall_dir != 0 && climbs {
                if climb_starts {
                    if !was_reaching {
                        player.frame = 0;
                        player.frame_counter = 0.0;
                    }
                    player.frame_rate = WALL_CLIMB_FRAME_RATE;
                    player.last_knife_stab_y = pos.y + knife_stab_height;
                }
                if wall_climbing {
                    animate_knife_wall_climb(&mut player, pos.y, knife_stab_height);
                }
                // Frames 0..7 decelerate to >= 0 (`ClampWallDragYI`), 8+ are the
                // slow boosted climb with a 30 px/s minimum upward speed.
                if player.frame <= 7 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(0.0);
                } else {
                    player.vel.y = (player.vel.y - GRAVITY * 0.66 * t).max(30.0);
                }
            } else if player.wall_dir != 0 {
                if !player.using_special {
                    if !(was_hanging || was_reaching) || melee_running {
                        player.frame = 0;
                        player.frame_counter = 0.0;
                    }
                    if player.vel.y > 100.0 && player.frame > 1 {
                        player.frame = 1;
                    }
                }
                // Knife wall-drag: hold to the wall, then slide down (`ClampWallDragYI`).
                let max_fall = if wall_hold > 0.0 {
                    0.0
                } else {
                    WALL_DRAG_MAX_FALL
                };
                player.vel.y = (player.vel.y - GRAVITY * t).max(max_fall);
            } else if def.id == 9
                && let Some(b) = fb.buffs.as_deref_mut()
                && snake::step_glider_gravity(&mut player, b, &input, t)
            {
                // Snake Broskin Hang Glider aerodynamic pitch/stall flight!
            } else if brochete_spraying {
                // `Brochete.CalculateMovement`: suspends mid-air (`xI = 0, yI = 0`) while spraying!
                player.vel = Vec2::ZERO;
            } else if chute.is_open() {
                parachute::fall(&mut player.vel, t);
            } else {
                // ApplyNormalGravity (via ApplyFallingGravity): constant 1100*t.
                player.vel.y = (player.vel.y - GRAVITY * motion.gravity * t)
                    .max(max_fall_speed * motion.max_fall);
                if def.id == 10
                    && let Some(b) = fb.buffs.as_deref()
                {
                    brominator::apply_smash_gravity(&mut player, b, t);
                }
            }
        }

        // Apply BroboCop's forward cyborg punch lunge (`Brobocop.RunCustomMeleeMovement`),
        // B.A. Broracus's Mr. T dash-punch (`BaBroracus.RunCustomMeleeMovement`),
        // and Rambro's dashing knife lunge (`TestVanDammeAnim.RunKnifeMeleeMovement`).
        if brobocop_melee_active && let Some(b) = fb.buffs.as_deref() {
            brobocop::apply_melee_lunge(&mut player, b, run_speed);
        } else if broracus_melee_active && let Some(b) = fb.buffs.as_deref() {
            broracus::apply_melee_dash(&mut player, b, run_speed);
        } else if rambro_knife_active && let Some(b) = fb.buffs.as_deref_mut() {
            rambro::apply_knife_movement(&mut player, b, run_speed);
        } else if brodell_kick_active && let Some(b) = fb.buffs.as_deref_mut() {
            brodell::apply_roundhouse_movement(&mut player, b, run_speed);
        } else if brohard_whip_active && let Some(b) = fb.buffs.as_deref_mut() {
            brohard::apply_pistol_whip_movement(&mut player, b, run_speed);
        } else if snake_bat_active && let Some(b) = fb.buffs.as_deref_mut() {
            snake::apply_baseball_bat_movement(&mut player, b, run_speed);
        } else if brochete_melee_active && let Some(b) = fb.buffs.as_deref() {
            brochete::apply_melee_movement(&mut player, b, run_speed);
        } else if dredd_tazer_active && let Some(b) = fb.buffs.as_deref_mut() {
            let strikes = fb.strikes.as_deref();
            dredd::apply_tazer_movement(&mut player, &input, b, strikes, new_pos, run_speed);
        }

        let speed = player.vel.x;
        if let Some(block) = wire
            && catch_on_wire(&mut player.vel, &mut blast_x, run_speed, move_x)
        {
            grid.wire.insert(block, true);
            bleed_on_wire(&mut fb, new_pos, 1, Vec2::new(speed, 70.0));
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.blast_x = blast_x;
            }
        }

        // --- Swept AABB move & collide against terrain grid + one-way platforms. ---
        // Terrain collision uses 10x14 (< 16px tile) so 1-tile-high tunnels
        // carved by bullets are always walkable/crawlable like original Broforce.
        let prev_pos = new_pos;
        let step_y = player.vel.y * t;
        let mut flip_drives = false;
        if !player.grounded
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            flip_drives = b
                .acrobatics
                .step_flip(&grid, &mut player, new_pos, &input, step_y, t);
            if b.acrobatics.flipping && !flipping {
                emit_tread(&mut fb.treads, Walker::Hero, Move::Flip, new_pos);
                emit_sfx(&mut fb.sfx, Sfx::BroDash);
            }
        }
        let laden = fb.buffs.as_deref().map_or(1.0, |b| b.rider.step_scale());
        let step = Vec2::new((player.vel.x + blast_x) * laden * t, step_y);
        let (moved, hit_x, mut hit_y) = move_and_collide(&grid, new_pos, TERRAIN_HALF, step);
        new_pos = moved;
        let plats = fb
            .platforms
            .as_deref()
            .map(|p| p.0.as_slice())
            .unwrap_or(&[]);
        if let Some(y) = bump_into_floor(plats, prev_pos, new_pos, TERRAIN_HALF) {
            new_pos.y = y;
            hit_y = true;
        }
        if hit_x {
            player.vel.x = 0.0;
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.blast_x = 0.0;
            }
        }
        // `BroBase.HitLeftWall` / `HitRightWall`: a melee that has already hit ends.
        if touched_wall != 0 && player.vel.x * touched_wall as f32 >= 0.0 {
            if let Some(b) = fb.buffs.as_deref_mut() {
                bros::end_spent_melee(def.id, b);
            }
            if let Some(m) = melee.as_deref_mut()
                && m.struck
            {
                m.timer = 0.0;
            }
        }
        if hit_y && player.vel.y > 0.0 && !flip_drives {
            // Head bonk on ceiling stops upward velocity and jump-hold boost immediately.
            let flips = fb.buffs.as_deref().is_some_and(|b| b.acrobatics.flipping);
            if player.vel.y > 100.0 && !flips {
                emit_tread(&mut fb.treads, Walker::Hero, Move::Bump, new_pos);
            }
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
            if def.id == 38
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                seth_brondle::hit_ceiling(b, &player, &input);
            }
        }

        let fall_speed = -player.vel.y;
        if player.vel.y <= 0.0 {
            let mut best_top =
                land_on_one_way_platforms(plats, prev_pos, new_pos, TERRAIN_HALF.x, drop_through);
            if let Some(ltop) =
                grid.land_on_ladder_top(prev_pos, new_pos, TERRAIN_HALF.x, drop_through)
            {
                best_top = Some(best_top.map_or(ltop, |b| b.max(ltop)));
            }
            if let Some(top) = best_top {
                new_pos.y = top;
                player.vel.y = 0.0;
            }
        }

        let on_solid = standing_on_solid(&grid, new_pos, TERRAIN_HALF.x);
        let on_plat = standing_on_one_way_platform(plats, new_pos, TERRAIN_HALF.x, drop_through)
            .is_some()
            || grid.standing_on_ladder_top(new_pos, TERRAIN_HALF.x, drop_through);
        let skims = fb.buffs.as_deref().is_some_and(bro_lee::skims_floor);
        let grounded = (on_solid || on_plat) && player.vel.y <= 0.0 && !skims;
        if grounded {
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
        }
        // `TestVanDammeAnim.Land`.
        if grounded && !player.grounded {
            if fall_speed > LAND_DUST_MIN_FALL {
                emit_vfx(
                    &mut fb.vfx,
                    puff_dust(DustKind::Land, new_pos, player.vel.x, player.facing, false),
                );
            }
            if fall_speed > HARD_LANDING {
                let landing = VfxEvent::HardLanding {
                    feet: new_pos,
                    who: Walker::Hero,
                };
                emit_vfx(&mut fb.vfx, landing);
            }
            if fall_speed > LOUD_LANDING {
                let landing = Whisper::Around {
                    at: new_pos,
                    reach: Vec2::new(24.0, 16.0),
                };
                emit_whisper(&mut fb.whispers, landing);
            }
            if input.move_x != 0.0 {
                emit_vfx(&mut fb.vfx, foot_dust(new_pos + Vec2::Y, Vec2::Y, false));
            }
            if let Some(b) = fb.buffs.as_deref_mut() {
                b.acrobatics.landed_ago = 0.0;
                let dashing = b.sprint.active;
                if input.move_x != 0.0 && b.sprint.land() {
                    if !dashing {
                        emit_sfx(&mut fb.sfx, Sfx::BroDash);
                    }
                    emit_vfx(&mut fb.vfx, dash_dust(new_pos, player.vel.x, player.facing));
                }
                let hard = fall_speed > ROLL_MIN_FALL && input.move_x != 0.0;
                b.acrobatics.stop_roll();
                // Desperabro (40) slides on frames of his own.
                if (def.roll_on_land && hard && def.id != 40 && b.rider.mook.is_none())
                    || (def.id == 22 && input.move_y < 0.0)
                {
                    b.acrobatics.start_roll();
                }
            }
        }
        player.grounded = grounded;
        if grounded {
            player.wall_dir = 0;
            if def.id == 9
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                b.snake_glider_active = false;
            }
        }
    }

    // Clamp horizontally within level bounds so the player can never leave the map.
    let world_w = grid.world_size().x;
    new_pos.x = new_pos
        .x
        .clamp(grid.left_edge() + TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);

    chute.check(&player, input.move_y < 0.0, life.as_deref_mut());
    if let Some(b) = fb.buffs.as_deref_mut() {
        if player.grounded || player.on_ladder {
            b.acrobatics.flipping = false;
        }
        if !player.grounded || player.on_ladder {
            b.acrobatics.stop_roll();
        }
        // `Brominator.BecomeExhausted` is empty.
        if !locked && b.sprint.tire(player.grounded, def.id == 10, t) {
            let chest = if player.ducking { 8.0 } else { 10.0 };
            emit_vfx(
                &mut fb.vfx,
                VfxEvent::Sweat {
                    pos: new_pos + Vec2::new(0.0, chest),
                    vel: player.vel,
                },
            );
        }
    }

    // --- Action state & animation cadence. ---
    // `AnimateWallAnticipation`: the knife is ready while the jump is still too
    // fast for a grip.
    let reaching = touched_wall != 0
        && player.wall_dir == 0
        && !player.grounded
        && (climb_input.jump_held || climb_input.move_y > 0.0 || player.vel.y > -30.0)
        && player.jump_hold <= 0.0
        && !input.fire_held;
    if reaching && !player.using_special && !melee_active {
        let pulled = new_pos.y + knife_stab_height - player.last_knife_stab_y;
        if pulled > -1.0 && pulled < 16.0 {
            player.frame = WALL_PULL_FRAME;
        } else {
            if player.frame < 0 {
                player.knife_hand += 1;
            }
            player.frame = player.frame.clamp(0, 1);
        }
        player.frame_rate = WALL_REACH_FRAME_RATE;
    }
    let new_action = if player.on_ladder {
        Action::Ladder
    } else if player.wall_dir != 0 {
        if wall_climbing {
            Action::WallClimb
        } else {
            Action::WallDrag
        }
    } else if reaching {
        Action::WallClimb
    } else if !player.grounded {
        Action::Air
    } else if player.ducking {
        if player.vel.x.abs() > 5.0 {
            Action::DuckRun
        } else {
            Action::DuckIdle
        }
    } else if player.vel.x.abs() > 5.0 {
        if fb.buffs.as_deref().is_some_and(|b| b.sprint.active) {
            Action::Sprint
        } else {
            Action::Run
        }
    } else {
        Action::Idle
    };
    let ride = fb.buffs.as_deref().and_then(|b| b.ride);
    let climbs_cable = ride.is_some_and(|ride| ride.climbs(&input));
    let action_changed = new_action != player.action;
    if action_changed {
        player.action = new_action;
        // The original keeps `frame`/`counter` running across state changes;
        // only the states that own a cadence write `frameRate`.
    }
    if player.using_special {
        player.frame_rate =
            if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_flipping_off) {
                snake::FLIP_OFF_FRAME_RATE
            } else {
                SPECIAL_FRAME_RATE
            };
    } else if ride.is_some() {
        player.frame_rate = if climbs_cable { IDLE_FRAME_RATE } else { 0.075 };
    } else {
        match player.action {
            Action::Idle | Action::DuckIdle => player.frame_rate = IDLE_FRAME_RATE,
            Action::Run | Action::Sprint => {
                let slow = if wire.is_some() { 2.0 } else { 1.0 };
                player.frame_rate = RUN_FRAME_RATE * slow;
            }
            Action::DuckRun => {
                player.frame_rate = if def.use_new_ducking_frames {
                    RUN_FRAME_RATE
                } else {
                    0.033
                };
            }
            Action::Ladder => {
                player.frame_rate = if !def.use_new_ladder_climbing_frames {
                    LADDER_FRAME_RATE
                } else if player.vel.y < 0.0 {
                    LADDER_DOWN_FRAME_RATE
                } else {
                    LADDER_UP_FRAME_RATE
                };
            }
            // Jumping and wall-drag keep whatever frameRate the previous state set.
            Action::Air | Action::WallDrag | Action::WallClimb => {}
        }
    }

    // --- Firing (BroBase.Update order: RunGun, then RunFiring). ---
    if def.id == 16 {
        brochete::tick_run_gun(
            &mut commands,
            &mut player,
            &def,
            &sprites,
            &mut fb,
            &mut rng,
            new_pos,
            t,
        );
    } else if player.wall_dir == 0 {
        player.gun_counter += t;
        while player.gun_counter > GUN_ANIM_STEP {
            player.gun_counter -= GUN_ANIM_STEP;
            if player.gun_frame > 0 {
                player.gun_frame -= 1;
                // `BroHard.RunGun`, `SnakeBroskin` & `BoondockBro`: back-gun frames 6->5->4 skip 3 straight back to 0!
                if matches!(def.id, 4 | 9 | 15) && player.gun_frame == 3 {
                    player.gun_frame = 0;
                }
            }
        }
    }
    let gun_ready = !player.using_special
        && !melee_active
        && !remote_steering
        && !brobocop_targeting
        && !brade_dashing
        && !anderbro_airdash;
    // `RunFiring` checks neither ladders nor walls: bros shoot while climbing.
    let fire = gun_ready && input.fire_held;
    let is_minigun = def.id == 10;
    let is_brobocop = def.id == 11;

    let primary_handled = {
        let mut ctx = BroCtx {
            commands: &mut commands,
            player: &mut player,
            def: &def,
            sprites: &sprites,
            grid: &mut grid,
            fb: &mut fb,
            input: &real_input,
            life: life.as_deref_mut(),
            rng: &mut rng,
            pos: new_pos,
            t,
        };
        let ok = bros::run_primary(&mut ctx);
        new_pos = ctx.pos;
        ok
    };

    if primary_handled {
        // Handled by per-bro primary hook.
    } else if is_minigun {
        brominator::run_minigun_firing(
            &mut commands,
            &mut player,
            &def,
            &sprites,
            &mut fb,
            &input,
            &mut rng,
            new_pos,
            fire,
            fire_rate,
            metal_on,
            t,
        );
    } else if is_brobocop {
        brobocop::run_auto9_firing(
            &mut commands,
            &mut player,
            &def,
            &sprites,
            &mut fb,
            &input,
            &mut rng,
            new_pos,
            fire,
            gun_ready,
            t,
        );
    } else if def.id == 13 {
        ash::run_boomstick_firing(
            &mut commands,
            &mut player,
            &def,
            &sprites,
            &mut fb,
            &mut rng,
            new_pos,
            fire,
            fire_rate,
            gun_ready,
            t,
        );
    } else {
        if fire && (!player.was_fire || input.fire_just_pressed) {
            player.fire_counter = fire_rate - GUN_ANIM_STEP;
        }
        let mut shots_to_fire = 0usize;
        if def.id == 12 {
            // `IndianaBrones.RunFiring`: one crack per press.
            shots_to_fire = usize::from(fire && !player.was_fire);
        } else if fire {
            player.fire_counter += t;
            while player.fire_counter >= fire_rate {
                player.fire_counter -= fire_rate;
                shots_to_fire += 1;
            }
        }
        for _ in 0..shots_to_fire {
            player.gun_frame = 3; // FireWeapon: gunFrame = 3, SetGunSprite(3, 0)
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
            let jitter_y = spread_next(&mut rng) * 0.12; // ±2.4 px muzzle jitter
            let mut pdef = def.projectile;
            let is_noisy = pdef.class == "NoisyCricket";
            let is_plasma = pdef.class == "PlasmaBullet";

            let origin = if is_noisy {
                new_pos + Vec2::new(player.facing * 14.0, if player.ducking { 6.5 } else { 9.5 })
            } else {
                new_pos + Vec2::new(player.facing * 10.0, muzzle_y + jitter_y)
            };

            if def.id == 0 {
                rambro::fire_m60(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    &mut rng,
                    new_pos,
                );
                continue;
            }

            if def.id == 1 {
                brommando::fire_rpg(&mut commands, &mut player, &def, &sprites, &mut fb, new_pos);
                continue;
            }

            if def.id == 3 {
                brodell::fire_shotgun(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    &mut rng,
                    new_pos,
                );
                continue;
            }

            if def.id == 4 {
                brohard::fire_dual_smg(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    &mut rng,
                    new_pos,
                );
                continue;
            }

            if def.id == 15 {
                boondock::fire_dual_pistols(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    &mut rng,
                    new_pos,
                );
                continue;
            }

            if def.id == 16
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                brochete::start_primary_throw(&mut player, b);
                continue;
            }

            if def.id == 6 {
                brade::start_katana_slash(&mut commands, &mut player, &mut grid, &mut fb, new_pos);
                continue;
            }

            if def.id == 5 {
                macbrover::fire_dynamite(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &grid,
                    &input,
                    &mut fb,
                    new_pos,
                );
                continue;
            }

            if def.id == 7 {
                let parity = fb
                    .buffs
                    .as_deref_mut()
                    .map(|b| {
                        b.dredd_shot_parity = b.dredd_shot_parity.wrapping_add(1);
                        b.dredd_shot_parity
                    })
                    .unwrap_or(0);
                dredd::fire_lawgiver(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    new_pos,
                    parity,
                );
                continue;
            }

            if def.id == 8 {
                broinblack::fire_noisy_cricket(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    new_pos,
                );
                continue;
            }

            if def.id == 9 {
                snake::fire_silenced_smgs(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    &mut rng,
                    new_pos,
                );
                continue;
            }

            if def.id == 12 {
                indiana::start_whip_windup(&mut player, &mut fb);
                continue;
            }

            if def.id == 14 && ride.is_some() {
                anderbro::dash_off_cable(&mut BroCtx {
                    commands: &mut commands,
                    player: &mut player,
                    def: &def,
                    sprites: &sprites,
                    grid: &mut grid,
                    fb: &mut fb,
                    input: &input,
                    life: life.as_deref_mut(),
                    rng: &mut rng,
                    pos: new_pos,
                    t,
                });
                continue;
            }

            if def.id == 14 {
                anderbro::start_kungfu_punch(
                    &mut commands,
                    &mut player,
                    &mut grid,
                    &mut fb,
                    new_pos,
                );
                continue;
            }

            if def.id == 2 {
                broracus::fire_flamethrower(
                    &mut commands,
                    &mut player,
                    &def,
                    &sprites,
                    &mut fb,
                    &mut rng,
                    new_pos,
                );
                continue;
            }

            if def.id == 14 {
                // Anderbro (`Nebro.FireWeapon`): kung-fu melee punch wave + bullet deflection
                // + mid-air forward punch air-dash!
                pdef.life = 0.085;
                pdef.damage = 5;
                pdef.max_penetrations = 4;
                pdef.affect_scenery = true;
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.24;
                }
                if !player.grounded {
                    player.vel.x = player.facing * 175.0;
                    player.vel.y = player.vel.y.max(40.0);
                }
            } else if def.id == 6 {
                // Brade (`Blade.FireWeapon`): katana slash deflects enemy bullets + brief boost!
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.22;
                }
                player.vel.x = (player.vel.x + player.facing * 45.0).clamp(-180.0, 180.0);
            }

            let image = sprites.projectile.clone();
            let bullet_vel = match def.id {
                1 => Vec2::new(player.facing * 150.0, 0.0), // Brommando RPG
                3 | 13 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 0.5),
                4 => Vec2::new(player.facing * 450.0, spread_next(&mut rng) * 1.4),
                5 => Vec2::new(player.facing * 100.0 + player.vel.x * 0.7, 105.0),
                6 => Vec2::new(player.facing * 250.0, 0.0),
                7 => Vec2::new(player.facing * 320.0, spread_next(&mut rng) * 0.5),
                8 => Vec2::new(player.facing * 700.0, 0.0), // NoisyCricket
                9 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 2.2),
                14 => Vec2::new(player.facing * 240.0, 0.0), // Anderbro punch
                16 => Vec2::new(player.facing * 270.0, 0.0), // Machete
                _ => Vec2::new(player.facing * BULLET_SPEED, spread_next(&mut rng) * 1.35),
            };
            let pierce = match pdef.class {
                "BulletSnakeBroskin" | "BulletShockWave" | "None" => {
                    pdef.max_penetrations.max(1) as i32
                }
                "FlameShotgunProjectile" => 6,
                _ => {
                    if def.id == 14 {
                        pdef.max_penetrations.max(3) as i32
                    } else {
                        1
                    }
                }
            };
            let (spawn_pos, vel, color) = if is_noisy || is_plasma || def.id == 14 {
                (origin, bullet_vel, Color::NONE)
            } else if pdef.sprite.is_some() {
                (origin, bullet_vel, Color::WHITE)
            } else {
                (
                    new_pos + Vec2::new(player.facing * 8.0, 6.0),
                    Vec2::ZERO,
                    Color::NONE,
                )
            };
            let facing_left = player.facing < 0.0;
            spawn_primary_shot(
                &mut commands,
                spawn_pos,
                vel,
                pdef,
                pierce,
                image.clone(),
                color,
                facing_left,
            );
            // Weapon recoil impulses matching original C# `FireWeapon` / `UseFire`:
            if is_noisy {
                player.vel.y = (player.vel.y + 150.0).min(260.0);
                player.vel.x = (player.vel.x - player.facing * 185.0).clamp(-260.0, 260.0);
                player.grounded = false;
            }
            let shot_sfx = if def.id == 14 {
                Sfx::Melee
            } else {
                match weapon_sfx(pdef.class, def.id) {
                    Sfx::Rifle => Sfx::BroPrimary,
                    other => other,
                }
            };
            emit_sfx(&mut fb.sfx, shot_sfx);
            // Brass shell casings for bullet/shotgun weapons.
            if matches!(def.id, 0 | 3) {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::ShellCasing {
                        pos: origin - Vec2::new(player.facing * 6.0, 0.0),
                        facing: player.facing,
                    },
                );
            }
            if is_noisy {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyMuzzleKick {
                        pos: origin,
                        facing: player.facing,
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyBeamSegment {
                        pos: origin + Vec2::new(player.facing * 8.0, 0.0),
                        frame_time: 0.025,
                    },
                );
            } else if is_plasma {
                emit_vfx(&mut fb.vfx, VfxEvent::PlasmaTrail { pos: origin });
            } else if pdef.sprite.is_some() && !matches!(def.id, 5 | 6 | 14 | 16) {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: player.facing,
                    },
                );
            }
            if matches!(def.id, 3 | 13) {
                // Shotgun bros (`BrodellWalker`, `AshBrolliams`):
                // authentic 5-pellet cone!
                let base_spd = 300.0;
                for (spd_m, vy) in [
                    (0.93_f32, -50.0_f32),
                    (0.96, -24.0),
                    (0.96, 24.0),
                    (0.93, 50.0),
                ] {
                    let pel_vel = Vec2::new(
                        player.facing * (base_spd * spd_m),
                        vy + spread_next(&mut rng) * 0.5,
                    );
                    spawn_primary_shot(
                        &mut commands,
                        origin,
                        pel_vel,
                        pdef,
                        pierce,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
            }
        }
    }
    player.was_fire = fire;

    if def.id == 12 {
        indiana::tick_whip_windup(
            &mut commands,
            &mut player,
            &mut grid,
            &mut fb,
            &input,
            new_pos,
            t,
        );
    }

    let special_handled = {
        let mut ctx = BroCtx {
            commands: &mut commands,
            player: &mut player,
            def: &def,
            sprites: &sprites,
            grid: &mut grid,
            fb: &mut fb,
            input: &real_input,
            life: life.as_deref_mut(),
            rng: &mut rng,
            pos: new_pos,
            t,
        };
        let ok = bros::run_special(&mut ctx);
        new_pos = ctx.pos;
        ok
    };
    if !special_handled {
        execute_special_release(
            &mut commands,
            &mut player,
            &def,
            &sprites,
            &mut fb,
            &input,
            life.as_deref_mut(),
            skind,
            &mut new_pos,
            world_w,
        );
    }

    {
        let mut ctx = BroCtx {
            commands: &mut commands,
            player: &mut player,
            def: &def,
            sprites: &sprites,
            grid: &mut grid,
            fb: &mut fb,
            input: &real_input,
            life: life.as_deref_mut(),
            rng: &mut rng,
            pos: new_pos,
            t,
        };
        bros::tick_melee(&mut ctx);
        new_pos = ctx.pos;
    }

    rambro::tick_knife_melee(&mut commands, &player, &mut grid, &mut fb, new_pos, t);

    if def.id == 3 {
        brodell::tick_roundhouse_kick(
            &mut commands,
            &mut player,
            &mut grid,
            &mut fb,
            &input,
            new_pos,
            t,
        );
    }

    if def.id == 2 {
        broracus::tick_custom_melee(&mut commands, &player, &mut grid, &mut fb, new_pos, t);
    }

    if matches!(def.id, 4 | 15) {
        brohard::tick_pistol_whip(&mut commands, &player, &mut grid, &mut fb, new_pos, t);
    }

    if def.id == 16 {
        brochete::tick_disembowel_melee(&mut commands, &player, &mut grid, &mut fb, new_pos, t);
    }

    if def.id == 6 {
        brade::tick_katana_passive(&player, &mut grid, &mut fb, new_pos, t);
        brade::tick_throwing_knife_melee(&mut commands, &player, &sprites, &mut fb, new_pos, t);
    }
    if def.id == 7 {
        dredd::tick_tazer_melee(
            &mut commands,
            &player,
            &mut grid,
            &mut fb,
            &input,
            new_pos,
            t,
        );
    }

    if def.id == 9 {
        snake::tick_baseball_bat(&mut commands, &player, &mut grid, &mut fb, new_pos, t);
    }

    if def.id == 10 {
        brominator::tick_custom_melee(
            &mut commands,
            &player,
            &mut grid,
            &mut fb,
            life.as_deref_mut(),
            new_pos,
            t,
        );
    }

    if def.id == 11 {
        brobocop::tick_custom_melee(&mut commands, &player, &mut grid, &mut fb, new_pos, t);
    }

    if def.id == 13 {
        ash::tick_rampage(
            &mut commands,
            &player,
            &mut grid,
            &mut fb,
            life.as_deref_mut(),
            new_pos,
            t,
        );
        ash::tick_chainsaw_melee(
            &mut commands,
            &mut player,
            &mut grid,
            &mut fb,
            &input,
            new_pos,
            t,
        );
    }

    if def.id == 14
        && let Some(b) = fb.buffs.as_deref_mut()
    {
        anderbro::tick_passive(&player, b, t);
    }

    // --- Indiana's pickaxe strike. ---
    if let Some(m) = melee.as_deref_mut()
        && m.timer > 0.0
        && m.timer <= MELEE_STRIKE_AT
        && !m.struck
    {
        m.struck = true;
        m.in_wall =
            indiana::strike_pickaxe(&mut commands, &mut grid, &mut fb, new_pos, player.facing);
    }

    // --- Apply transforms and sprite frames. ---
    transform.translation.x = new_pos.x;
    transform.translation.y = new_pos.y + SPRITE_OFFSET_Y;
    body_sprite.flip_x = player.facing < 0.0;
    let custom_body_look = fb
        .buffs
        .as_deref()
        .filter(|_| flex_cell.is_none())
        .and_then(|b| bros::body_look(def.id, b, &player));
    if let Some(look) = custom_body_look {
        if let Some(idx) = look.sheet
            && let Some(img) = sprites.extra.get(idx)
            && body_sprite.image != *img
        {
            body_sprite.image = img.clone();
        } else if look.sheet.is_none() && sprites.extra.iter().any(|h| *h == body_sprite.image) {
            body_sprite.image = sprites.body.clone();
        }
    } else if sprites.extra.iter().any(|h| *h == body_sprite.image) {
        body_sprite.image = sprites.body.clone();
    }
    // `IndianaBrones.SetWhipSprite` and `StartKnifeMelee`: `materialArmless`.
    let indiana_whip_windup = def.id == 12
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.whip_phase == WhipPhase::Windup && b.whip_gun_frame >= 1);
    let indiana_melee = melee
        .as_deref()
        .filter(|m| def.id == 12 && m.timer > 0.0)
        .map(|m| indiana::pickaxe_gun_frame(MELEE_DURATION - m.timer, m.in_wall));
    if (indiana_whip_windup || indiana_melee.is_some())
        && let Some(legs) = sprites.extra.get(indiana::EXTRA_ARMLESS)
    {
        body_sprite.image = legs.clone();
    }
    let (body_col, body_row) = if let Some(frame) = throw_frame {
        // `AnimateThrowingHeldObject`.
        (17 + frame, 4)
    } else if let Some(cell) = flex_cell {
        cell
    } else if let Some(look) = custom_body_look {
        look.cell
    } else if brade_dashing && let Some(b) = fb.buffs.as_deref() {
        brade::dash_body_frame(b)
    } else if brade_knife_active && let Some(b) = fb.buffs.as_deref() {
        brade::throwing_knife_body_frame(b)
    } else if ash_melee_active && let Some(b) = fb.buffs.as_deref() {
        ash::melee_body_frame(b)
    } else if brominator_melee_active && let Some(b) = fb.buffs.as_deref() {
        brominator::melee_body_frame(b)
    } else if brobocop_melee_active && let Some(b) = fb.buffs.as_deref() {
        brobocop::melee_body_frame(b)
    } else if broracus_melee_active && let Some(b) = fb.buffs.as_deref() {
        broracus::melee_body_frame(b)
    } else if bros::uses_knife(def.id)
        && let Some(b) = fb.buffs.as_deref()
        && b.rambro_knife_active
    {
        rambro::knife_body_frame(b)
    } else if def.id == 3
        && let Some(b) = fb.buffs.as_deref()
        && b.brodell_kick_active
    {
        brodell::roundhouse_body_frame(b)
    } else if matches!(def.id, 4 | 15)
        && let Some(b) = fb.buffs.as_deref()
        && b.brohard_whip_active
    {
        brohard::pistol_whip_body_frame(b)
    } else if def.id == 9
        && let Some(b) = fb.buffs.as_deref()
        && b.snake_bat_active
    {
        snake::bat_body_frame(b)
    } else if def.id == 16
        && let Some(b) = fb.buffs.as_deref()
        && b.brochete_melee_active
    {
        brochete::melee_body_frame(b)
    } else if dredd_tazer_active && let Some(b) = fb.buffs.as_deref() {
        dredd::tazer_body_frame(b)
    } else if def.id == 14
        && player.grounded
        && player.vel.x.abs() < 5.0
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.anderbro_stamp_timer > 0.0)
        && let Some(b) = fb.buffs.as_deref()
    {
        anderbro::stamp_body_frame(b)
    } else if player.using_special {
        if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_flipping_off) {
            snake::flip_off_body_frame(player.frame)
        } else if def.id == 16
            && let Some(b) = fb.buffs.as_deref()
            && b.brochete_spray_active
        {
            brochete::spray_body_frame(b)
        } else {
            // AnimateSpecial (useNewThrowingFrames = 1): cols 17..24 row 4.
            (17 + player.frame.clamp(0, 7) as usize, 4)
        }
    } else if climbs_cable {
        (11 + player.frame.max(0) as usize % 12, 3)
    } else if ride.is_some() {
        (23 + player.frame.clamp(0, 5) as usize, 3)
    } else if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active) {
        snake::glider_body_frame(player.vel)
    } else {
        match player.action {
            Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
            Action::WallClimb => {
                let climbed = new_pos.y + knife_stab_height - player.last_knife_stab_y;
                wall_climb_frame(player.frame, player.knife_hand, climbed)
            }
            // `AnimateClimbingLadder` without the new ladder frames: row 0
            // strides while any direction is held, else the idle frame.
            Action::Ladder if !def.use_new_ladder_climbing_frames => {
                if input.move_x != 0.0 || input.move_y != 0.0 {
                    ((player.frame.max(0) % 4) as usize, 0)
                } else {
                    (0, 0)
                }
            }
            _ => body_frame_with_flags(
                player.action,
                player.frame,
                player.vel,
                def.use_new_ducking_frames,
            ),
        }
    };
    let acrobatic = fb
        .buffs
        .as_deref()
        .and_then(|b| b.acrobatics.body_cell(&player));
    let (body_col, body_row) = match acrobatic {
        Some(cell)
            if custom_body_look.is_none()
                && !player.using_special
                && !melee_active
                && throw_frame.is_none() =>
        {
            cell
        }
        _ => (body_col, body_row),
    };
    let acrobatic_shown = acrobatic == Some((body_col, body_row));
    body_sprite.rect = Some(frame_rect(body_col, body_row));
    let piloting_tank = def.id == 33
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.tank_bro.piloting.is_some());
    if piloting_tank {
        if let Some(v) = body_vis.as_deref_mut() {
            *v = Visibility::Hidden;
        }
        body_sprite.color = Color::NONE;
    } else {
        if let Some(v) = body_vis.as_deref_mut()
            && *v == Visibility::Hidden
        {
            *v = Visibility::Inherited;
        }
        if boondock_enraged {
            body_sprite.color = boondock::enraged_tint(time.elapsed_secs());
        } else if (def.id == 15 || body_sprite.color == Color::NONE)
            && body_sprite.color != Color::WHITE
        {
            body_sprite.color = Color::WHITE;
        }
    }

    // One who touches a wall in the air is still jumping for the original (`ActionState`).
    let on_wall = matches!(player.action, Action::WallDrag | Action::WallClimb);
    let is_drawn_anew = frame_changed || action_changed && !on_wall;
    if is_drawn_anew
        && !piloting_tank
        && let Some(dust) = stride_dust(&player, &def, new_pos, (body_col, body_row))
    {
        emit_vfx(&mut fb.vfx, dust);
    }
    let holds_way = input.move_x != 0.0 || input.move_y != 0.0;
    if is_drawn_anew
        && !piloting_tank
        && let Some(what) = stride(&player, &def, (body_col, body_row), holds_way)
    {
        emit_tread(&mut fb.treads, Walker::Hero, what, new_pos);
    }
    if let Some(ride) = ride.filter(|ride| ride.is_sliding && frame_changed) {
        emit_vfx(&mut fb.vfx, ziplines::spray(&ride, new_pos, player.facing));
    }

    if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.single_mut() {
        // Only the new ladder frames put the gun away while climbing.
        let gun_on_ladder = !def.use_new_ladder_climbing_frames;
        let mut gun_player = player.clone();
        gun_player.on_ladder &= !gun_on_ladder;
        if reaching {
            gun_player.wall_dir = touched_wall;
        }
        let custom_gun_look = fb
            .buffs
            .as_deref()
            .and_then(|b| bros::gun_look(def.id, b, &gun_player));
        let off = ride.map_or_else(
            || gun_offset(player.action, player.vel.y),
            |ride| ride.gun_at,
        );
        let gun_cell_at = |cell| match ride {
            Some(_) => ziplines::free_hand(def.id, cell),
            None => cell,
        };
        if acrobatic_shown || throw_frame.is_some() || flex_cell.is_some() || climbs_cable {
            *gun_vis = Visibility::Hidden;
        } else if let Some(look) = custom_gun_look {
            if look.hidden {
                *gun_vis = Visibility::Hidden;
            } else {
                *gun_vis = Visibility::Inherited;
                let desired_img = look
                    .sheet
                    .and_then(|idx| sprites.extra.get(idx))
                    .unwrap_or(&sprites.gun);
                if gun_sprite.image != *desired_img {
                    gun_sprite.image = desired_img.clone();
                }
                gun_sprite.custom_size = Some(look.size);
                gun_sprite.flip_x = player.facing < 0.0;
                gun_tf.translation.x = new_pos.x + (off.x + look.offset.x) * player.facing;
                gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y + look.offset.y;
                let cell = gun_cell_at(look.cell);
                gun_sprite.rect = Some(Rect::new(
                    cell.0 as f32 * look.size.x,
                    cell.1 as f32 * look.size.y,
                    (cell.0 + 1) as f32 * look.size.x,
                    (cell.1 + 1) as f32 * look.size.y,
                ));
                if gun_sprite.color != Color::WHITE {
                    gun_sprite.color = Color::WHITE;
                }
            }
        } else {
            if sprites.extra.iter().any(|h| *h == gun_sprite.image) {
                gun_sprite.image = sprites.gun.clone();
            }
            let ash_rampage_gun = def.id == 13 && rampage_on;
            let snake_glider_hides_gun =
                def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active);
            let hands_in_dash = anderbro_airdash
                && !player.using_special
                && !melee_active
                && fb
                    .buffs
                    .as_deref()
                    .is_some_and(|b| anderbro::dash_shows_hands(b, &player));
            let gun_shown = (gun_ready || hands_in_dash)
                && gun_player.wall_dir == 0
                && (gun_on_ladder || !player.on_ladder);
            if (!gun_shown || snake_glider_hides_gun)
                && indiana_melee.is_none()
                && !indiana_whip_windup
                && !brade_dashing
                && !ash_rampage_gun
            {
                *gun_vis = Visibility::Hidden;
            } else if indiana_whip_windup && let Some(b) = fb.buffs.as_deref() {
                indiana::update_whip_gun_sprite(
                    &player,
                    b,
                    new_pos,
                    &mut gun_tf,
                    &mut gun_sprite,
                    &mut gun_vis,
                );
            } else {
                *gun_vis = Visibility::Inherited;
                gun_sprite.custom_size = Some(Vec2::splat(BODY_SIZE));
                let gun_x_bias = match def.id {
                    6 | 14 => 4.0,
                    16 => brochete::GUN_X_OFFSET,
                    _ => 0.0,
                };
                gun_tf.translation.x = new_pos.x + (off.x + gun_x_bias) * player.facing;
                gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y;
                gun_sprite.flip_x = player.facing < 0.0;
                let gun_cell = if let Some(cell) = indiana_melee {
                    cell
                } else if brade_dashing && let Some(b) = fb.buffs.as_deref() {
                    brade::dash_gun_frame(b)
                } else if ash_rampage_gun && let Some(b) = fb.buffs.as_deref() {
                    ash::rampage_gun_frame(b)
                } else if def.id == 14
                    && let Some(b) = fb.buffs.as_deref()
                    && let Some(f) = anderbro::gun_frame(&player, b)
                {
                    f
                } else if is_minigun && let Some(b) = fb.buffs.as_deref() {
                    brominator::minigun_gun_frame(&player, b, fire)
                } else if player.gun_frame > 0 {
                    (player.gun_frame as usize, 0)
                } else if matches!(player.action, Action::DuckRun) {
                    // AnimateActualDuckingRunning: SetGunSprite(8 + frame % 8, 1).
                    (8 + (player.frame.max(0) % 8) as usize, 1)
                } else if player.action.is_run() {
                    ((player.frame.max(0) % 8) as usize, 1)
                } else {
                    (0, 0)
                };
                let (gun_col, gun_row) = gun_cell_at(gun_cell);
                gun_sprite.rect = Some(frame_rect(gun_col, gun_row));
                if is_brobocop
                    && let Some(b) = fb.buffs.as_deref()
                    && b.brobocop_charging
                {
                    gun_sprite.color = brobocop::charge_gun_color(b, time.elapsed_secs());
                } else if boondock_enraged {
                    gun_sprite.color = boondock::enraged_tint(time.elapsed_secs());
                } else if gun_sprite.color != Color::WHITE {
                    gun_sprite.color = Color::WHITE;
                }
            }
        }
    }
}
