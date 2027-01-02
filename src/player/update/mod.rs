//! Main per-frame hero update system (`update_player`): orchestrates bro
//! lifecycle guards, melee/flex, movement/ladders/wall-climb, primary weapons,
//! special dispatch, and body/gun visuals across focused submodules.

mod combat;
mod melee;
mod motion;
mod visuals;

use crate::acid::Acid;
use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopArt, CoopInputs, MAX_LOCAL_PLAYERS, PlayerSlot};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::TerrainGrid;
use crate::vfx::{dash_dust, emit_vfx};
use crate::ziplines;

use super::bros::{self, BroCtx, anderbro, boondock, brodell, brommando, snake};
use super::parachute::Parachute;
use super::weapons::spread_next;
use super::*;

pub(super) struct FrameStats {
    pub(super) metal_on: bool,
    pub(super) rampage_on: bool,
    pub(super) boondock_enraged: bool,
    pub(super) run_speed: f32,
    pub(super) wire: Option<(i32, i32)>,
    pub(super) jump_force: f32,
    pub(super) max_fall_speed: f32,
    pub(super) jump_time: f32,
    pub(super) fire_rate: f32,
    pub(super) knife_stab_height: f32,
    pub(super) locked: bool,
    pub(super) remote_steering: bool,
    pub(super) brobocop_targeting: bool,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    coop_inputs: Option<Res<CoopInputs<PlayerInput>>>,
    sprites: Res<PlayerSprites>,
    coop_art: Option<Res<CoopArt>>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut rng: Local<u32>,
    mut last_bro_ids: Local<[Option<usize>; MAX_LOCAL_PLAYERS]>,
    mut player_q: Query<(
        Entity,
        Option<&PlayerSlot>,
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
        (
            Option<&PlayerSlot>,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        (With<GunVisual>, Without<Player>),
    >,
) {
    for (
        player_entity,
        slot_opt,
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
    ) in &mut player_q
    {
        if intro.is_some_and(|i| i.pending) {
            continue;
        }
        let slot = slot_opt.copied().unwrap_or(PlayerSlot::P1);
        let first_sound = fb.begin_turn(slot);
        let others: Vec<StrikeHit> = (fb.strikes.as_deref_mut()).map_or_else(default, |strikes| {
            strikes
                .hits
                .extract_if(.., |hit| hit.hero != slot)
                .collect()
        });
        update_one_player(
            &mut commands,
            &time,
            &input,
            coop_inputs.as_deref(),
            &sprites,
            coop_art.as_deref(),
            active_bro.as_deref(),
            &mut fb,
            &mut grid,
            &mut rng,
            &mut last_bro_ids,
            player_entity,
            slot,
            &mut player,
            &mut transform,
            &mut body_sprite,
            body_vis.as_deref_mut(),
            life.as_deref_mut(),
            immune_oob,
            player_stun.map(Mut::into_inner),
            melee.as_deref_mut(),
            acid,
            &mut chute,
            &mut gun_q,
        );
        if let Some(strikes) = fb.strikes.as_deref_mut() {
            strikes.hits.extend(others);
        }
        fb.end_turn(slot, first_sound);
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn update_one_player(
    commands: &mut Commands,
    time: &Time,
    input: &PlayerInput,
    coop_inputs: Option<&CoopInputs<PlayerInput>>,
    sprites: &PlayerSprites,
    coop_art: Option<&CoopArt>,
    active_bro: Option<&ActiveBroDef>,
    fb: &mut PlayerFeedback,
    grid: &mut TerrainGrid,
    rng: &mut u32,
    last_bro_ids: &mut [Option<usize>; MAX_LOCAL_PLAYERS],
    player_entity: Entity,
    slot: PlayerSlot,
    player: &mut Player,
    transform: &mut Transform,
    body_sprite: &mut Sprite,
    mut body_vis: Option<&mut Visibility>,
    mut life: Option<&mut PlayerLife>,
    immune_oob: Option<&ImmuneToOutOfBounds>,
    player_stun: Option<&mut PlayerStun>,
    mut melee: Option<&mut PlayerMelee>,
    acid: Option<&Acid>,
    chute: &mut Parachute,
    gun_q: &mut Query<
        (
            Option<&PlayerSlot>,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        (With<GunVisual>, Without<Player>),
    >,
) {
    {
        let slot_idx = slot.index();
        let def: BroDef = if slot.0 == 0 {
            active_bro.map(|a| a.0).unwrap_or(bro_defs::BROS[0])
        } else {
            coop_art
                .and_then(|a| a.def(slot.0))
                .or_else(|| active_bro.map(|a| a.0))
                .unwrap_or(bro_defs::BROS[0])
        };
        let sprites: &PlayerSprites = if slot.0 == 0 {
            sprites
        } else {
            coop_art.and_then(|a| a.sprites(slot.0)).unwrap_or(sprites)
        };
        if let Some(prev_id) = last_bro_ids[slot_idx]
            && prev_id != def.id
        {
            if let Some(b) = fb.buffs.as_deref_mut() {
                bros::burt_brommer::despawn_markers(commands, &mut b.burt_brommer);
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
        last_bro_ids[slot_idx] = Some(def.id);
        // `TestVanDammeAnim.SetHighFiveBoostDeltaTime` (`TestVanDammeAnim.cs:1434-1471`):
        // Time Bro's squad boost runs at full unscaled dt; High-Five / Broheart
        // boost scales dt by `1.4×` during slow-mo and `1.2×` at normal speed.
        let raw_dt = time.delta_secs();
        let time_slow_on = fb.time_slow.as_deref().is_some_and(|ts| ts.timer > 0.0);
        let t = if let Some(b) = fb.buffs.as_deref_mut() {
            if b.high_five_cooldown > 0.0 {
                b.high_five_cooldown = (b.high_five_cooldown - raw_dt.min(MAX_DT)).max(0.0);
            }
            if b.time_bro.boost_time > 0.0 {
                let dt = raw_dt.clamp(0.0, bros::time_bro::UNSCALED_MAX_DT);
                if def.id != 19 {
                    b.time_bro.boost_time = (b.time_bro.boost_time - dt).max(0.0);
                }
                dt
            } else if b.high_five_boost_time > 0.0 {
                let mult = if time_slow_on { 1.4 } else { 1.2 };
                let dt = (raw_dt * mult).clamp(0.0, bros::time_bro::UNSCALED_MAX_DT);
                b.high_five_boost_time = (b.high_five_boost_time - dt).max(0.0);
                dt
            } else {
                let cap = if def.id == 19 {
                    bros::time_bro::UNSCALED_MAX_DT
                } else {
                    MAX_DT
                };
                raw_dt.clamp(0.0, cap)
            }
        } else {
            let cap = if def.id == 19 {
                bros::time_bro::UNSCALED_MAX_DT
            } else {
                MAX_DT
            };
            raw_dt.clamp(0.0, cap)
        };
        let mut real_input = if let Some(coop) = coop_inputs {
            if slot.0 == 0 {
                // Honor tests that mutate `PlayerInput` directly without updating `CoopInputs`.
                *input
            } else {
                *coop.get(slot.0)
            }
        } else if slot.0 == 0 {
            *input
        } else {
            PlayerInput::default()
        };
        if let Some(stun) = player_stun {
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
                ziplines::let_go(b, player, &real_input);
            }
            let mut ctx = BroCtx {
                commands,
                player,
                def: &def,
                sprites,
                grid,
                fb,
                input: &real_input,
                life: life.as_deref_mut(),
                rng,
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
        if slot.0 == 0
            && let Some(ts) = fb.time_slow.as_deref_mut()
            && ts.timer > 0.0
        {
            ts.timer = (ts.timer - t).max(0.0);
        }

        // Quick respawn on `R`; falling into a bottomless chasm kills the hero.
        let mut pos = transform.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        if real_input.respawn_just_pressed {
            reset_to_spawn(player, transform);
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
            reset_to_spawn(player, transform);
            pos = player.spawn;
        }

        {
            let mut ctx = BroCtx {
                commands,
                player,
                def: &def,
                sprites,
                grid,
                fb,
                input: &real_input,
                life: life.as_deref_mut(),
                rng,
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
                    commands,
                    player,
                    def: &def,
                    sprites,
                    grid,
                    fb,
                    input: &input,
                    life: life.as_deref_mut(),
                    rng,
                    pos,
                    t,
                });
            }
            if let Some(b) = fb.buffs.as_deref_mut()
                && b.hug.hugger.is_none()
                && b.sprint.steer(player, &input, b.seth_brondle.hanging, t)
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
        let stats = FrameStats {
            metal_on,
            rampage_on,
            boondock_enraged,
            run_speed,
            wire,
            jump_force: def.jump_force * jump_scale,
            max_fall_speed: def.max_fall_speed,
            jump_time: def.jump_time,
            fire_rate,
            knife_stab_height: def.knife_climb_stab_height,
            locked,
            remote_steering,
            brobocop_targeting,
        };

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
            if let Some((_, _, _, mut gun_vis)) = gun_q
                .iter_mut()
                .find(|(gs, ..)| gs.copied().unwrap_or(PlayerSlot::P1) == slot)
            {
                *gun_vis = Visibility::Hidden;
            }
            if finished {
                body_sprite.color = Color::WHITE;
                let mut dest = pos;
                snake::finish_teleport_to_hologram(player, fb, &mut dest);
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
            let jx = (spread_next(rng) / 20.0).clamp(-1.0, 1.0);
            let jy = (spread_next(rng) / 20.0).clamp(-1.0, 1.0);
            transform.translation.x = b.boondock_enrage_pos.x + jx;
            transform.translation.y = b.boondock_enrage_pos.y + SPRITE_OFFSET_Y + jy;
            if let Some((_, mut gun_tf, mut gun_sprite, _)) = gun_q
                .iter_mut()
                .find(|(gs, ..)| gs.copied().unwrap_or(PlayerSlot::P1) == slot)
            {
                gun_tf.translation.x = transform.translation.x;
                gun_tf.translation.y = transform.translation.y;
                gun_sprite.color = tint;
            }
            return;
        }

        let melee_state = melee::step_melee_and_flex(
            commands,
            slot.0,
            player,
            &def,
            sprites,
            grid,
            fb,
            &real_input,
            &input,
            life.as_deref_mut(),
            melee.as_deref_mut(),
            rng,
            &mut pos,
            &stats,
            t,
        );

        let mf =
            motion::resolve_move_and_facing(player, &def, fb, &input, &stats, &melee_state, pos, t);

        let skind = combat::dispatch_special_press(
            commands,
            player,
            &def,
            sprites,
            grid,
            fb,
            &input,
            rng,
            pos,
            &stats,
            melee_state.melee_active,
        );

        let mut moved = motion::step_movement(
            commands,
            player,
            &def,
            sprites,
            grid,
            fb,
            &real_input,
            &input,
            life.as_deref_mut(),
            melee.as_deref_mut(),
            chute,
            rng,
            pos,
            &stats,
            &melee_state,
            &mf,
            t,
        );

        let action_out = visuals::update_action_and_cadence(
            player,
            &def,
            fb,
            &input,
            &stats,
            &melee_state,
            &moved,
        );

        let firing = combat::run_primary_firing(
            commands,
            player,
            &def,
            sprites,
            grid,
            fb,
            &real_input,
            &input,
            life.as_deref_mut(),
            rng,
            &stats,
            melee_state.melee_active,
            &mut moved,
            action_out.ride,
            t,
        );

        combat::run_special_release(
            commands,
            player,
            &def,
            sprites,
            grid,
            fb,
            &real_input,
            &input,
            life.as_deref_mut(),
            rng,
            skind,
            &mut moved.new_pos,
            moved.world_w,
            t,
        );

        melee::tick_bro_melees(
            commands,
            player,
            &def,
            sprites,
            grid,
            fb,
            &real_input,
            &input,
            life,
            melee.as_deref_mut(),
            rng,
            &mut moved.new_pos,
            t,
        );

        visuals::apply_body_and_gun_visuals(
            time,
            slot,
            player,
            &def,
            sprites,
            fb,
            &input,
            melee.as_deref(),
            transform,
            body_sprite,
            body_vis,
            gun_q,
            &stats,
            &melee_state,
            &mf,
            &moved,
            &action_out,
            &firing,
        );
    }
}
