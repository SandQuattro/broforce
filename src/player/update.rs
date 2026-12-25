//! Main per-frame hero update system (`update_player`): movement, ladders,
//! wall-climb, melee knife, primary weapons, and special dispatch.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx, weapon_sfx};
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::terrain::{
    CellDamageResult, TerrainGrid, damage_terrain_cell, land_on_one_way_platforms,
    move_and_collide, standing_on_one_way_platform, standing_on_solid, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::bros::{
    self, BroCtx, anderbro, ash, boondock, brade, brobocop, brochete, brodell, brohard, broinblack,
    brominator, brommando, broracus, dredd, indiana, macbrover, rambro, snake,
};
use super::movement::*;
use super::specials::execute_special_release;
use super::weapons::*;
use super::*;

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
    mut player_q: Query<(
        &mut Player,
        &mut Transform,
        &mut Sprite,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
        Option<&mut PlayerMelee>,
    )>,
    mut gun_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<GunVisual>, Without<Player>),
    >,
) {
    let Ok((mut player, mut transform, mut body_sprite, intro, mut life, mut melee)) =
        player_q.single_mut()
    else {
        return;
    };
    if intro.is_some_and(|i| i.pending) {
        return;
    }
    let def = active_bro.map(|a| a.0).unwrap_or(bro_defs::BROS[0]);
    let t = time.delta_secs().clamp(0.0, MAX_DT);
    let real_input = *input;
    if life.as_deref().is_some_and(|l| l.dead) {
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
        || fb.hitstop.as_deref().is_some_and(|h| h.active())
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
    } else if pos.y < -TILE * 3.0 {
        if let Some(l) = life.as_deref_mut() {
            l.dead = true;
            l.timer = 1.8;
            l.hit_applied = false;
            if let Some(m) = melee.as_deref_mut() {
                *m = PlayerMelee::default();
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
    let input = if locked {
        PlayerInput::default()
    } else {
        real_input
    };
    let (metal_on, serum_on, rampage_on, boondock_enraged) = fb
        .buffs
        .as_deref()
        .map(|b| {
            (
                b.metal_timer > 0.0,
                b.serum_timer > 0.0,
                b.rampage_timer > 0.0,
                def.id == 15 && b.boondock_enraged_timer > 0.0,
            )
        })
        .unwrap_or((false, false, false, false));
    let (speed_scale, jump_scale) = fb
        .buffs
        .as_deref()
        .map(|b| bros::stat_scale(def.id, b))
        .unwrap_or((1.0, 1.0));
    let run_speed = (if rampage_on {
        def.speed.max(160.0)
    } else if boondock_enraged {
        def.speed * boondock::ENRAGED_SPEED_MULT
    } else if serum_on {
        def.speed.max(135.0)
    } else if metal_on {
        // `Brominator.UseSpecialRPC`: heavy unstoppable T-800 walk (`originalSpeed * 0.7`).
        def.speed * 0.7
    } else {
        def.speed
    }) * speed_scale;
    let jump_force = (if serum_on {
        def.jump_force * 1.12
    } else {
        def.jump_force
    }) * jump_scale;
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
        19 => 0.24, // TimeBro: 3-round burst cycle
        20 => 0.33, // Broniversal: 3-round burst cycle
        21 => 0.48, // ColJamesBrodock: grenade launcher
        23 => 0.48, // BroMax: heavy sawed-off shotgun (`TollBroad` fireDelay 0.40)
        26 => 0.36, // Brodator: chargeable throwing spear
        28 => 0.26, // Broheart: Claymore sword slashes
        30 => 0.22, // Broden: chain-lightning bolts
        32 => 0.25, // DirtyBrory: 6-shot .44 Magnum (+ 0.90s reload)
        33 => 0.95, // TankBro: heavy tank cannon (`fireDelay = 1.1`)
        34 => 0.16, // BroLee: rapid martial-arts flurry
        35 => 0.24, // Xebro: fast sword slashes (`RunGun` melee cadence)
        36 => 0.55, // DemolitionBro: bouncing time-bomb launcher
        37 => 0.78, // BurtBrommer: .50 cal elephant gun (`fireDelay = 0.80`)
        40 => 0.45, // Desperabro: alternating dual sawed-off shotguns
        42 => 0.42, // LeeBroxmas: 3-knife throwing burst (`fireDelay = 0.42`)
        43 => 0.58, // BronnarJensen: sticky grenade launcher (`fireDelay = 0.60`)
        46 => 0.48, // TollBroad: AA-12 explosive shotgun (`fireDelay = 0.40`)
        47 => 0.15, // TrentBroser: 800 px/s heavy rifle (`fireDelay = 0.05`)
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

    // --- Knife / custom melee slash timer & trigger (`V`/`F`/`U`/RMB). ---
    if let Some(m) = melee.as_deref_mut() {
        if m.cooldown > 0.0 {
            m.cooldown = (m.cooldown - t).max(0.0);
        }
        if m.timer > 0.0 {
            m.timer = (m.timer - t).max(0.0);
        }
        if input.melee_just_pressed
            && m.cooldown <= 0.0
            && !player.using_special
            && !player.on_ladder
            && player.wall_dir == 0
        {
            let threw_grenade = matches!(def.id, 0 | 1 | 3 | 4 | 9 | 15)
                && fb
                    .buffs
                    .as_deref_mut()
                    .map(|b| std::mem::take(&mut b.rambro_threw_grenade))
                    .unwrap_or(false);
            if threw_grenade {
                m.cooldown = 0.14;
            } else if matches!(def.id, 0 | 1) && fb.buffs.is_some() {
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
                dredd::start_tazer_melee(&player, b);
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
            } else if def.id == 14 && anderbro::try_start_airdash(&mut player, &mut fb, &input) {
                m.cooldown = MELEE_COOLDOWN;
            } else {
                let handled = {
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
                };
                if handled {
                    m.cooldown = 0.0;
                } else {
                    m.timer = MELEE_DURATION;
                    m.cooldown = MELEE_COOLDOWN;
                    m.struck = false;
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                }
            }
        }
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
    if matches!(def.id, 0 | 1)
        && input.fire_held
        && !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.rambro_knife_active
    {
        rambro::cancel_knife_melee(b);
    }
    if def.id == 3
        && input.fire_held
        && !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.brodell_kick_active
    {
        brodell::cancel_roundhouse_kick(b);
    }
    if matches!(def.id, 4 | 15)
        && input.fire_held
        && !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.brohard_whip_active
    {
        brohard::cancel_pistol_whip(b);
    }
    if def.id == 9
        && input.fire_held
        && !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.snake_bat_active
    {
        snake::cancel_baseball_bat(b);
    }
    if def.id == 16
        && input.fire_held
        && !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && let Some(b) = fb.buffs.as_deref_mut()
        && b.brochete_melee_active
    {
        brochete::cancel_disembowel_melee(b);
    }
    let rambro_knife_active =
        matches!(def.id, 0 | 1) && fb.buffs.as_deref().is_some_and(|b| b.rambro_knife_active);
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
        || brochete_melee_active;

    // --- Frame counter (TestVanDammeAnim.Update). ---
    player.frame_counter += t;
    while player.frame_counter > player.frame_rate {
        player.frame_counter -= player.frame_rate;
        player.frame += 1;
    }

    // While BroDredd (7) is steering his RemoteRocket (or during the 0.25 s
    // post-control delay), arrows steer the missile instead of walking Dredd.
    let remote_steering = def.id == 7
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.remote_rocket_active || b.remote_rocket_delay > 0.0);
    let brobocop_targeting = def.id == 11
        && fb
            .buffs
            .as_deref()
            .is_some_and(|b| b.brobocop_targeting_active);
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
    let (move_x, run_speed) = if def.id == 13 && rampage_on {
        ash::rampage_move_and_speed(player.facing, input.move_x, def.speed)
    } else if remote_steering
        || brobocop_targeting
        || dredd_tazer_active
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
        && move_x.abs() > 0.1
        && let Some(b) = fb.buffs.as_deref_mut()
    {
        b.dredd_tazer_hits = 0;
    }

    // --- Facing. ---
    if move_x < 0.0 {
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
    if input.special_just_pressed
        && !retriggered
        && !player.using_special
        && !melee_active
        && player.special_ammo > 0
        && can_use_special
        && !player.on_ladder
        && player.wall_dir == 0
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

    // --- Ladder engagement (climb up/down onto ladders, jump off cleanly). ---
    let mut ladder_col = grid.ladder_at_feet(pos);
    if ladder_col.is_none() && input.move_y < 0.0 {
        ladder_col = grid.ladder_below_feet(pos);
    }
    if !player.on_ladder {
        if let Some(col) = ladder_col
            && input.move_y != 0.0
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

    if brade_dashing {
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
            def.speed,
            jump_force,
            t,
        );
    } else if player.on_ladder {
        // Original RunClimbingLadder: horizontal input moves the bro sideways
        // (so he can dismount off the ladder) while a 5/s decay keeps the
        // sideways drift gentle; only holding Down snaps to the ladder centre.
        if input.move_x < 0.0 {
            player.vel.x = accel_left(player.vel.x, run_speed, t);
        } else if input.move_x > 0.0 {
            player.vel.x = accel_right(player.vel.x, run_speed, t);
        } else {
            player.vel.x = 0.0;
        }
        player.vel.x *= (1.0 - 5.0 * t).max(0.0);

        if input.move_y < 0.0
            && let Some(col) = ladder_col
        {
            let target_x = col as f32 * TILE;
            new_pos.x += (target_x - new_pos.x) * (20.0 * t).min(1.0);
        }

        // Vertical speed constants from RunClimbingLadder (speed = 110):
        // up accelerates 300/s to 159.9 then eases at 200/s, capped 249.9;
        // down accelerates 600/s, capped at 550, minimum 139.9.
        let speed = run_speed;
        if input.move_y > 0.0 {
            if player.vel.y < speed * 0.45 {
                player.vel.y = speed * 0.45;
            }
            if player.vel.y < speed * 1.454 {
                player.vel.y += 300.0 * t;
            } else {
                player.vel.y -= 200.0 * t;
            }
            player.vel.y = player.vel.y.min(speed * 2.272);
        } else if input.move_y < 0.0 {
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
        if input.jump_button_just_pressed || (input.jump_just_pressed && input.move_y <= 0.0) {
            player.on_ladder = false;
            player.vel.y = jump_force * 0.92;
            player.vel.x = input.move_x * run_speed;
            player.jump_hold = jump_time * 0.6;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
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
                if input.move_y > 0.0 || input.jump_held {
                    player.vel.y = player.vel.y.max(jump_force);
                    emit_sfx(&mut fb.sfx, Sfx::Jump);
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
        player.ducking = def.can_duck && player.grounded && on_solid_start && input.move_y < 0.0;

        // --- Horizontal velocity (CalculateMovement: same AddSpeed in air,
        // RunGroundFriction only on the ground, RunAirFriction is a no-op). ---
        if move_x < 0.0 {
            player.vel.x = accel_left(player.vel.x, run_speed, t);
        } else if move_x > 0.0 {
            player.vel.x = accel_right(player.vel.x, run_speed, t);
        } else if player.grounded {
            let minigun_recoiling = matches!(def.id, 10 | 44)
                && input.fire_held
                && fb.buffs.as_deref().is_some_and(|b| b.minigun_delay <= 0.0);
            if !minigun_recoiling {
                player.vel.x = apply_ground_friction(player.vel.x, t);
            } else {
                player.vel.x *= (1.0 - 3.5 * t).max(0.0);
            }
        }

        // --- Wall-slide / wall-climb probe (essential Broforce mechanic). ---
        player.wall_dir = 0;
        if def.can_wall_climb && !player.grounded {
            let push_dir = if input.move_x > 0.0 {
                1
            } else if input.move_x < 0.0 {
                -1
            } else {
                0
            };
            if push_dir != 0 && grid.wall_touching(new_pos, TERRAIN_HALF, push_dir) {
                player.wall_dir = push_dir;
            }
            wall_climbing = player.wall_dir != 0 && (input.move_y > 0.0 || input.jump_held);
        }

        // --- Coyote time & jump buffering (0.123 s). ---
        if player.grounded {
            player.coyote = jump_time;
        } else {
            player.coyote = (player.coyote - t).max(0.0);
        }
        if input.jump_just_pressed && !brobocop_targeting {
            player.jump_buffer = jump_time;
        } else {
            player.jump_buffer = (player.jump_buffer - t).max(0.0);
        }

        // --- Jump execution (ground/coyote jump OR wall-jump). ---
        let explicit_wall_jump =
            input.jump_button_just_pressed || (player.jump_buffer > 0.0 && input.move_y <= 0.0);
        if player.jump_buffer > 0.0 && (player.grounded || player.coyote > 0.0) {
            player.vel.y = jump_force;
            player.grounded = false;
            player.ducking = false;
            player.coyote = 0.0;
            player.jump_buffer = 0.0;
            player.jump_hold = jump_time;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
        } else if player.jump_buffer > 0.0 && player.wall_dir != 0 && explicit_wall_jump {
            // Broforce wall-kick: launch up & away from the cliff face.
            let away = -(player.wall_dir as f32);
            player.vel.x = away * WALL_JUMP_X;
            player.vel.y = WALL_JUMP_Y;
            player.facing = away;
            player.wall_dir = 0;
            player.jump_buffer = 0.0;
            player.jump_hold = 0.0;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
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

        // --- Gravity / knife wall-climb / Brocketeer (27) jetpack hover. ---
        if player.grounded
            && def.id == 27
            && let Some(b) = fb.buffs.as_deref_mut()
        {
            b.jetpack_fuel = 1.5;
        }
        if !player.grounded {
            let mut jetpack_hovering = false;
            if def.id == 27
                && input.jump_held
                && player.wall_dir == 0
                && player.vel.y <= 140.0
                && let Some(b) = fb.buffs.as_deref_mut()
                && b.jetpack_fuel > 0.0
            {
                jetpack_hovering = true;
                b.jetpack_fuel = (b.jetpack_fuel - t).max(0.0);
                player.vel.y = (player.vel.y + 1350.0 * t).min(115.0);
                b.jetpack_fx_tick -= t;
                if b.jetpack_fx_tick <= 0.0 {
                    b.jetpack_fx_tick = 0.06;
                    emit_sfx(&mut fb.sfx, Sfx::Jetpack);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::RocketSmoke {
                            pos: new_pos + Vec2::new(-player.facing * 3.0, 1.0),
                        },
                    );
                }
            }
            if jetpack_hovering {
                // Buoyant jetpack thrust replaces gravity while fuel lasts.
            } else if player.wall_dir != 0 && wall_climbing {
                if player.action != Action::WallClimb {
                    player.frame = 0;
                    player.frame_counter = 0.0;
                    player.frame_rate = WALL_CLIMB_FRAME_RATE;
                    player.last_knife_stab_y = pos.y + knife_stab_height;
                }
                animate_knife_wall_climb(&mut player, pos.y, knife_stab_height);
                // Frames 0..1 fall, 2..7 decelerate to >= 0, 8+ are the slow
                // boosted climb with a 30 px/s minimum upward speed.
                if player.frame <= 1 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(max_fall_speed);
                } else if player.frame <= 7 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(0.0);
                } else {
                    player.vel.y = (player.vel.y - GRAVITY * 0.66 * t).max(30.0);
                }
            } else if player.wall_dir != 0 {
                if player.action != Action::WallDrag {
                    player.frame = 0;
                    player.frame_counter = 0.0;
                }
                // Knife wall-drag: hold to the wall while sliding down.
                if player.vel.y > 100.0 && player.frame > 1 {
                    player.frame = 1;
                }
                player.vel.y = (player.vel.y - GRAVITY * t).max(WALL_DRAG_MAX_FALL);
            } else if def.id == 9
                && let Some(b) = fb.buffs.as_deref_mut()
                && snake::step_glider_gravity(&mut player, b, &input, t)
            {
                // Snake Broskin Hang Glider aerodynamic pitch/stall flight!
            } else if brochete_spraying {
                // `Brochete.CalculateMovement`: suspends mid-air (`xI = 0, yI = 0`) while spraying!
                player.vel = Vec2::ZERO;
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
        }

        // --- Swept AABB move & collide against terrain grid + one-way platforms. ---
        // Terrain collision uses 10x14 (< 16px tile) so 1-tile-high tunnels
        // carved by bullets are always walkable/crawlable like original Broforce.
        let prev_pos = new_pos;
        let (moved, hit_x, hit_y) = move_and_collide(&grid, new_pos, TERRAIN_HALF, player.vel * t);
        new_pos = moved;
        if hit_x {
            player.vel.x = 0.0;
        }
        if hit_y && player.vel.y > 0.0 {
            // Head bonk on ceiling stops upward velocity and jump-hold boost immediately.
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
        }

        let plats = fb
            .platforms
            .as_deref()
            .map(|p| p.0.as_slice())
            .unwrap_or(&[]);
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
        let grounded = (on_solid || on_plat) && player.vel.y <= 0.0;
        if grounded {
            player.vel.y = 0.0;
            player.jump_hold = 0.0;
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
    new_pos.x = new_pos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);

    // --- Action state & animation cadence. ---
    let new_action = if player.on_ladder {
        Action::Ladder
    } else if player.wall_dir != 0 {
        if wall_climbing {
            Action::WallClimb
        } else {
            Action::WallDrag
        }
    } else if !player.grounded {
        Action::Air
    } else if player.ducking {
        if player.vel.x.abs() > 5.0 {
            Action::DuckRun
        } else {
            Action::DuckIdle
        }
    } else if player.vel.x.abs() > 5.0 {
        Action::Run
    } else {
        Action::Idle
    };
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
    } else {
        match player.action {
            Action::Idle | Action::DuckIdle => player.frame_rate = IDLE_FRAME_RATE,
            Action::Run => player.frame_rate = RUN_FRAME_RATE,
            Action::DuckRun => {
                player.frame_rate = if def.use_new_ducking_frames {
                    RUN_FRAME_RATE
                } else {
                    0.033
                };
            }
            Action::Ladder => {
                player.frame_rate = if player.vel.y < 0.0 {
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
    } else {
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
    let can_fire = !player.on_ladder
        && player.wall_dir == 0
        && !player.using_special
        && !melee_active
        && !remote_steering
        && !brobocop_targeting
        && !brade_dashing
        && !anderbro_airdash;
    let fire = can_fire && input.fire_held;
    let is_minigun = matches!(def.id, 10 | 44);
    let is_brobocop = def.id == 11;
    let is_bronan = def.id == 17;
    let is_brodator = def.id == 26;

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
            can_fire,
            t,
        );
    } else if is_bronan {
        // `BronanTheBrobarian.RunGun` / `FireWeapon`:
        // - Tap Fire: quick great-sword slash + `BulletShockWave` (`250 px/s`)
        //   that deflects enemy bullets (`Blade.DeflectProjectiles`).
        // - Hold Fire (`>= 0.55s`) & release: CHARGED GREAT-SWORD WAVE — huge
        //   piercing shockwave + minor ground blast + screen shake!
        let mut release_slash: Option<bool> = None;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if fire {
                if !b.bronan_charging {
                    b.bronan_charging = true;
                    b.bronan_charge_time = 0.0;
                }
                b.bronan_charge_time = (b.bronan_charge_time + t).min(1.0);
            } else if b.bronan_charging {
                let charged = b.bronan_charge_time >= 0.55;
                b.bronan_charging = false;
                b.bronan_charge_time = 0.0;
                b.deflect_timer = 0.25;
                release_slash = Some(charged);
            }
        } else if fire && (!player.was_fire || input.fire_just_pressed) {
            release_slash = Some(false);
        }
        if let Some(charged) = release_slash {
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let origin = new_pos + Vec2::new(player.facing * 14.0, 9.0);
            let mut sdef = def.projectile;
            if charged {
                sdef.damage = 18;
                sdef.draw_w = 34.0;
                sdef.draw_h = 34.0;
                sdef.life = 0.34;
                sdef.explode_range = 32.0;
                sdef.max_penetrations = 8;
                emit_sfx(&mut fb.sfx, Sfx::Explosion);
                if let Some(booms) = fb.booms.as_deref_mut() {
                    booms.write(Explosion {
                        pos: origin + Vec2::new(player.facing * 20.0, -2.0),
                        radius: 28.0,
                        damage: 14,
                    });
                }
            } else {
                sdef.damage = sdef.damage.max(6);
                emit_sfx(&mut fb.sfx, Sfx::SwordSlash);
            }
            spawn_primary_shot(
                &mut commands,
                origin,
                Vec2::new(player.facing * if charged { 320.0 } else { 250.0 }, 0.0),
                sdef,
                sdef.max_penetrations.max(4) as i32,
                sprites.projectile.clone(),
                if charged {
                    Color::srgb(1.0, 0.9, 0.5)
                } else {
                    Color::WHITE
                },
                player.facing < 0.0,
            );
        }
    } else if is_brodator {
        // `Predabro.RunFiring` (26): hold Fire to charge throwing spear (`>= 0.45s`),
        // release to hurl a high-velocity skewering spear (`560 px/s`, `damage = 18`,
        // `pierce = 8`); quick tap throws a standard `400 px/s` spear!
        let mut release_spear: Option<bool> = None;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if fire {
                if !b.spear_charging {
                    b.spear_charging = true;
                    b.spear_charge_time = 0.0;
                }
                b.spear_charge_time = (b.spear_charge_time + t).min(0.8);
            } else if b.spear_charging {
                let charged = b.spear_charge_time >= 0.45;
                b.spear_charging = false;
                b.spear_charge_time = 0.0;
                release_spear = Some(charged);
            }
        } else if fire && (!player.was_fire || input.fire_just_pressed) {
            release_spear = Some(false);
        }
        if let Some(charged) = release_spear {
            player.gun_frame = 3;
            player.gun_counter = 0.0;
            let origin = new_pos + Vec2::new(player.facing * 12.0, 9.0);
            let mut sp = def.projectile;
            let speed = if charged {
                sp.damage = 18;
                sp.max_penetrations = 8;
                sp.life = 0.9;
                560.0
            } else {
                sp.damage = sp.damage.max(8);
                sp.max_penetrations = 2;
                400.0
            };
            spawn_primary_shot(
                &mut commands,
                origin,
                Vec2::new(player.facing * speed, 0.0),
                sp,
                sp.max_penetrations as i32,
                sprites.projectile.clone(),
                if charged {
                    Color::srgb(0.6, 0.92, 1.0)
                } else {
                    Color::WHITE
                },
                player.facing < 0.0,
            );
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        }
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
            can_fire,
            t,
        );
    } else {
        // Tick Dirty Brory's (32) 6-shot Magnum cylinder reload, and
        // TimeBro (19) / Broniversal (20) 3-round bursts.
        let mut reload_blocked = false;
        let mut extra_burst_fire = false;
        if let Some(b) = fb.buffs.as_deref_mut() {
            if def.id == 32 {
                if b.dirty_reload_timer > 0.0 {
                    b.dirty_reload_timer = (b.dirty_reload_timer - t).max(0.0);
                    reload_blocked = true;
                    if b.dirty_reload_timer <= 0.0 {
                        b.dirty_shots_left = 6;
                    }
                } else if b.dirty_shots_left == 0 {
                    b.dirty_shots_left = 6;
                }
            }
            if matches!(def.id, 19 | 20) && b.burst_left > 0 && can_fire {
                b.burst_timer -= t;
                if b.burst_timer <= 0.0 {
                    b.burst_timer = if def.id == 19 { 0.035 } else { 0.07 };
                    b.burst_left -= 1;
                    extra_burst_fire = true;
                }
            }
        }
        if fire && (!player.was_fire || input.fire_just_pressed) {
            player.fire_counter = fire_rate - GUN_ANIM_STEP;
        }
        let mut shots_to_fire = usize::from(extra_burst_fire);
        if fire && !reload_blocked {
            player.fire_counter += t;
            while player.fire_counter >= fire_rate {
                player.fire_counter -= fire_rate;
                shots_to_fire += 1;
                if let Some(b) = fb.buffs.as_deref_mut() {
                    if def.id == 32 {
                        b.dirty_shots_left = b.dirty_shots_left.saturating_sub(1);
                        if b.dirty_shots_left == 0 {
                            b.dirty_reload_timer = 0.90;
                            emit_sfx(&mut fb.sfx, Sfx::Reload);
                            break;
                        }
                    } else if matches!(def.id, 19 | 20) {
                        // Queue 2 follow-up shots for an authentic 3-round burst!
                        b.burst_left = 2;
                        b.burst_timer = if def.id == 19 { 0.035 } else { 0.07 };
                    }
                }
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

            // Dual-wielding alternating muzzles (`Desperabro` 40, `BroneyRoss` 41).
            let dual_x = if matches!(def.id, 40 | 41) {
                let alt = fb
                    .buffs
                    .as_deref_mut()
                    .map(|b| {
                        b.dual_muzzle_alt = !b.dual_muzzle_alt;
                        b.dual_muzzle_alt
                    })
                    .unwrap_or(false);
                if def.id == 41 {
                    if alt { 16.5 } else { 5.5 }
                } else if alt {
                    12.5
                } else {
                    4.5
                }
            } else {
                10.0
            };

            let origin = if is_noisy {
                new_pos + Vec2::new(player.facing * 14.0, if player.ducking { 6.5 } else { 9.5 })
            } else {
                new_pos + Vec2::new(player.facing * dual_x, muzzle_y + jitter_y)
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

            if def.id == 21 {
                // `ColJamesBrodock`: authentic arcing bouncing Grenade Launcher
                // (`shootGrenadeSpeedX = 250, shootGrenadeSpeedY = 60`), NOT a shotgun!
                pdef.gravity = 380.0;
                pdef.bounce_x = 0.55;
                pdef.bounce_y = 0.55;
                pdef.friction = 0.85;
                pdef.explode_range = 42.0;
                pdef.damage = pdef.damage.max(18);
                pdef.life = 1.15;
                pdef.affect_scenery = true;
            } else if def.id == 36 {
                // `DemolitionBro`: arcing bouncing time-bomb (`vx = 165, vy = 115`).
                pdef.gravity = 380.0;
                pdef.bounce_x = 0.6;
                pdef.bounce_y = 0.65;
                pdef.friction = 0.88;
                pdef.explode_range = pdef.explode_range.max(40.0);
                pdef.damage = pdef.damage.max(18);
                pdef.life = 1.35;
                pdef.affect_scenery = true;
            } else if def.id == 43 {
                // `BronnarJensen`: arcing sticky grenade launcher (`300, 60`).
                pdef.gravity = 380.0;
                pdef.bounce_x = 0.2;
                pdef.bounce_y = 0.2;
                pdef.explode_range = pdef.explode_range.max(38.0);
                pdef.damage = pdef.damage.max(18);
                pdef.life = 1.15;
                pdef.affect_scenery = true;
            } else if def.id == 38 {
                // `BrondleFly`: arcing corrosive acid slime spit.
                pdef.gravity = 320.0;
                pdef.life = 0.85;
            } else if def.id == 32 {
                // `DirtyHarry`: high-impact piercing .44 Magnum round.
                pdef.damage = pdef.damage.max(14);
                pdef.max_penetrations = 4;
            } else if def.id == 37 {
                // `BroGummer`: devastating `.50 cal` Elephant Gun round.
                pdef.damage = pdef.damage.max(20);
                pdef.max_penetrations = 8;
            } else if def.id == 30 {
                // `Broden`: chain-lightning electric bolts + mini-zap stun!
                pdef.damage = pdef.damage.max(6);
                pdef.max_penetrations = 4;
                pdef.life = 0.26;
                if let Some(stuns) = fb.stuns.as_deref_mut() {
                    stuns.write(FlashStun {
                        pos: origin + Vec2::new(player.facing * 26.0, 0.0),
                        radius: 44.0,
                    });
                }
            } else if def.id == 46 {
                // `TollBroad.FireWeapon` sets main projectile damage to 5.
                pdef.damage = 5;
            } else if matches!(def.id, 24 | 28 | 31 | 34 | 35 | 45) {
                // Melee & blade masters (`TheBrode` 24, `BroveHeart` 28,
                // `TheBrolander` 31, `BroLee` 34, `Xebro` 35, `BrocSnipes` 45):
                // fast piercing melee arc + bullet deflection (`DeflectProjectiles`)!
                pdef.life = if matches!(def.id, 28 | 31) {
                    0.14
                } else {
                    0.09
                };
                pdef.damage = pdef.damage.max(6);
                pdef.max_penetrations = 6;
                pdef.wide = true;
                if let Some(b) = fb.buffs.as_deref_mut() {
                    b.deflect_timer = 0.24;
                }
                player.vel.x = (player.vel.x + player.facing * 45.0).clamp(-185.0, 185.0);
                if def.id == 34 && !player.grounded {
                    player.vel.y = player.vel.y.max(45.0);
                }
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
            let cherry_air_hover = def.id == 22 && !player.grounded;
            let bullet_vel = if cherry_air_hover {
                // `CherryBroling.UseFire`: mid-air prosthetic leg machine-gun
                // aims downward (`(0, -370)` or angled `(±240, -300)`) and
                // hovers Cherry upward on recoil!
                Vec2::new(input.move_x * 240.0 + spread_next(&mut rng) * 1.4, -370.0)
            } else {
                match def.id {
                    1 => Vec2::new(player.facing * 150.0, 0.0), // Brommando RPG
                    3 | 13 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 0.5),
                    4 | 41 => Vec2::new(player.facing * 450.0, spread_next(&mut rng) * 1.4),
                    5 => Vec2::new(player.facing * 100.0 + player.vel.x * 0.7, 105.0),
                    6 | 28 | 31 => Vec2::new(player.facing * 250.0, 0.0),
                    7 | 19 => Vec2::new(player.facing * 320.0, spread_next(&mut rng) * 0.5),
                    8 => Vec2::new(player.facing * 700.0, 0.0), // NoisyCricket
                    9 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 2.2),
                    14 => Vec2::new(player.facing * 240.0, 0.0), // Anderbro punch
                    16 | 42 => Vec2::new(player.facing * 270.0, 0.0), // Machete/knife
                    18 => Vec2::new(player.facing * 700.0, spread_next(&mut rng) * 0.4),
                    20 => Vec2::new(player.facing * 420.0, spread_next(&mut rng) * 0.8),
                    21 => Vec2::new(player.facing * 250.0 + player.vel.x * 0.4, 65.0),
                    23 | 46 => Vec2::new(player.facing * 300.0, spread_next(&mut rng) * 0.6),
                    24 | 34 | 35 | 45 => Vec2::new(player.facing * 360.0, 0.0),
                    25 => Vec2::new(player.facing * 320.0, 0.0), // Suppressed PPK
                    29 => Vec2::new(player.facing * 340.0, 0.0), // Brofessional pistol
                    30 => Vec2::new(player.facing * 380.0, spread_next(&mut rng) * 0.6),
                    32 => Vec2::new(player.facing * 750.0, 0.0), // Dirty Brory .44
                    33 => Vec2::new(player.facing * 280.0, 0.0), // Tank Bro cannon
                    36 => Vec2::new(player.facing * 165.0 + player.vel.x * 0.5, 115.0),
                    37 => Vec2::new(player.facing * 1100.0, 0.0), // Burt .50 cal
                    38 => Vec2::new(
                        player.facing * 165.0 + player.vel.x * 0.6,
                        55.0 + spread_next(&mut rng) * 0.8,
                    ),
                    39 => Vec2::new(player.facing * 400.0, 0.0), // Broffy stake
                    40 => Vec2::new(player.facing * 360.0, spread_next(&mut rng) * 0.6),
                    43 => Vec2::new(player.facing * 300.0 + player.vel.x * 0.3, 65.0),
                    47 => Vec2::new(player.facing * 800.0, spread_next(&mut rng) * 0.4),
                    _ => Vec2::new(player.facing * BULLET_SPEED, spread_next(&mut rng) * 1.35),
                }
            };
            let pierce = match pdef.class {
                "BulletSnakeBroskin" | "BulletShockWave" | "None" => {
                    pdef.max_penetrations.max(1) as i32
                }
                "FlameShotgunProjectile" => 6,
                _ => {
                    if matches!(def.id, 14 | 24 | 28 | 30 | 31 | 34 | 35 | 39 | 45) {
                        pdef.max_penetrations.max(3) as i32
                    } else {
                        1
                    }
                }
            };
            let (spawn_pos, vel, color) = if is_noisy || is_plasma || matches!(def.id, 14 | 34) {
                (origin, bullet_vel, Color::NONE)
            } else if cherry_air_hover {
                (new_pos + Vec2::new(0.0, 2.0), bullet_vel, Color::WHITE)
            } else if def.id == 30 {
                (origin, bullet_vel, Color::srgb(0.45, 0.92, 1.0))
            } else if pdef.sprite.is_some() {
                (origin, bullet_vel, Color::WHITE)
            } else {
                (
                    new_pos + Vec2::new(player.facing * 8.0, 6.0),
                    if def.id == 35 { bullet_vel } else { Vec2::ZERO },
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
            } else if cherry_air_hover {
                player.vel.y = (player.vel.y + 48.0).min(175.0);
            } else if def.id == 37 {
                // Burt Brommer `.50 cal` Elephant Gun massive kickback (`xIBlast = 110`).
                player.vel.x = (player.vel.x - player.facing * 135.0).clamp(-220.0, 220.0);
            } else if def.id == 33 {
                // Tank Bro heavy cannon recoil.
                player.vel.x = (player.vel.x - player.facing * 110.0).clamp(-200.0, 200.0);
            } else if matches!(def.id, 23 | 32 | 46) {
                // Heavy shotgun / .44 Magnum kickback.
                player.vel.x = (player.vel.x - player.facing * 55.0).clamp(-180.0, 180.0);
            }
            emit_sfx(
                &mut fb.sfx,
                if def.id == 14 {
                    Sfx::Melee
                } else {
                    weapon_sfx(pdef.class, def.id)
                },
            );
            // Brass shell casings for bullet/shotgun weapons.
            if matches!(
                def.id,
                0 | 3 | 20 | 22 | 23 | 25 | 27 | 29 | 32 | 37 | 40 | 41 | 46 | 47
            ) {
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
            } else if def.id == 30 {
                // Broden electric arc crackle!
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::NoisyBeamSegment {
                        pos: origin + Vec2::new(player.facing * 10.0, 0.0),
                        frame_time: 0.02,
                    },
                );
            } else if is_plasma {
                emit_vfx(&mut fb.vfx, VfxEvent::PlasmaTrail { pos: origin });
            } else if pdef.sprite.is_some()
                && !matches!(
                    def.id,
                    5 | 6 | 14 | 16 | 24 | 28 | 31 | 34 | 35 | 38 | 39 | 42 | 45
                )
            {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: player.facing,
                    },
                );
            }
            if def.id == 46 {
                for (pel_vel, pel_damage) in toll_broad_pellets(player.facing) {
                    let mut pd = pdef;
                    pd.damage = pel_damage;
                    spawn_primary_shot(
                        &mut commands,
                        origin,
                        pel_vel,
                        pd,
                        6,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
            } else if def.id == 42 {
                // `LeeBroxmas.FireWeapon`: throws 3-knife spread (`0, +20, -20`).
                for vy in [-22.0_f32, 22.0] {
                    spawn_primary_shot(
                        &mut commands,
                        origin,
                        Vec2::new(player.facing * 270.0, vy),
                        pdef,
                        pierce,
                        image.clone(),
                        Color::WHITE,
                        facing_left,
                    );
                }
            } else if matches!(def.id, 3 | 13 | 23 | 40) {
                // Shotgun bros (`BrodellWalker`, `AshBrolliams`, `BroMax`, `Desperabro`):
                // authentic 5-pellet cone!
                let base_spd = if def.id == 40 { 360.0 } else { 300.0 };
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
            &grid,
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

    if matches!(def.id, 0 | 1) {
        rambro::tick_knife_melee(&mut commands, &player, &mut grid, &mut fb, new_pos, t);
    }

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
        brade::tick_katana_passive(&mut commands, &player, &mut grid, &mut fb, new_pos, t);
        brade::tick_throwing_knife_melee(&mut commands, &player, &sprites, &mut fb, new_pos, t);
    }
    if def.id == 7 {
        dredd::tick_tazer_melee(
            &mut commands,
            &mut player,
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

    // --- Knife melee strike at peak of slash arc. ---
    if let Some(m) = melee.as_deref_mut()
        && m.timer > 0.0
        && m.timer <= MELEE_STRIKE_AT
        && !m.struck
    {
        m.struck = true;
        let slash_pos = new_pos + Vec2::new(player.facing * 12.0, 9.0);
        let slash_def = bro_defs::ProjectileDef {
            class: "MeleeKnife",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 20.0,
            draw_h: 20.0,
            damage: 5,
            life: 0.06,
            size: 10.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 8,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: slash_def.life,
                anim_time: 0.0,
                def: slash_def,
                pierce_left: 8,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(slash_pos.x, slash_pos.y, Z_BULLET),
        ));
        // Knife also carves adjacent soft blocks / ignites barrels right in front.
        if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
            &grid,
            new_pos + Vec2::new(0.0, 9.0),
            slash_pos + Vec2::new(player.facing * 4.0, 0.0),
            Vec2::splat(3.5),
        ) {
            if grid.raw(tx as i32, ty as i32) == 16 {
                let variant = crate::terrain::barrel_variant_at(&grid, fb.level.as_deref(), tx, ty);
                grid.cells[ty][tx] = 0;
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                let (radius, fire) = match variant {
                    2 => (64.0, false),
                    1 => (48.0, true),
                    _ => (48.0, false),
                };
                commands.spawn((
                    BarrelExplosion {
                        timer: 0.24,
                        radius,
                        damage: 25,
                        fire,
                    },
                    Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                ));
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::BarrelSparks {
                        pos: Vec2::new(tx as f32 * TILE, ty as f32 * TILE),
                    },
                );
            } else if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                match damage_terrain_cell(&mut grid, hp, tx, ty, 3) {
                    CellDamageResult::Destroyed(raw) => {
                        if let Some(d) = fb.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        if let Some(pending) = fb.bridges.as_deref_mut() {
                            crate::terrain::schedule_bridge_crumble(
                                &grid,
                                pending,
                                tx,
                                ty,
                                raw == 4,
                            );
                        }
                        if let Some(pending) = fb.collapses.as_deref_mut() {
                            crate::terrain::schedule_collapse_above(
                                &grid, pending, tx, ty, raw, 0.55,
                            );
                        }
                        let wood = matches!(raw, 4 | 18);
                        emit_sfx(
                            &mut fb.sfx,
                            if wood {
                                Sfx::TileBreakWood
                            } else if matches!(raw, 2 | 8 | 21) {
                                Sfx::TileBreakStone
                            } else {
                                Sfx::TileBreakDirt
                            },
                        );
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: hit_pos,
                                wood,
                                count: 5,
                            },
                        );
                    }
                    CellDamageResult::Chipped(raw) => {
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: hit_pos,
                                wood: matches!(raw, 4 | 18),
                                count: 2,
                            },
                        );
                    }
                    CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                }
            }
        }
    }

    // --- Apply transforms and sprite frames. ---
    transform.translation.x = new_pos.x;
    transform.translation.y = new_pos.y + SPRITE_OFFSET_Y;
    body_sprite.flip_x = player.facing < 0.0;
    let custom_body_look = fb
        .buffs
        .as_deref()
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
    let (body_col, body_row) = if let Some(look) = custom_body_look {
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
    } else if matches!(def.id, 0 | 1)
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
    } else if let Some(m) = melee.as_deref()
        && m.timer > 0.0
    {
        // Universal knife melee slash: row 10 cols 0..5.
        let elapsed = (MELEE_DURATION - m.timer).max(0.0);
        let col = ((elapsed / MELEE_DURATION) * 6.0).floor().clamp(0.0, 5.0) as usize;
        (col, 10)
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
    } else if def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active) {
        snake::glider_body_frame(player.vel)
    } else {
        match player.action {
            Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
            Action::WallClimb => {
                let climbed = new_pos.y + knife_stab_height - player.last_knife_stab_y;
                wall_climb_frame(player.frame, player.knife_hand, climbed)
            }
            _ => body_frame_with_flags(
                player.action,
                player.frame,
                player.vel,
                def.use_new_ducking_frames,
            ),
        }
    };
    body_sprite.rect = Some(frame_rect(body_col, body_row));
    if boondock_enraged {
        body_sprite.color = boondock::enraged_tint(time.elapsed_secs());
    } else if def.id == 15 && body_sprite.color != Color::WHITE {
        body_sprite.color = Color::WHITE;
    }

    if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.single_mut() {
        let custom_gun_look = fb
            .buffs
            .as_deref()
            .and_then(|b| bros::gun_look(def.id, b, &player));
        if let Some(look) = custom_gun_look {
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
                let off = gun_offset(player.action, player.vel.y);
                gun_sprite.custom_size = Some(look.size);
                gun_sprite.flip_x = player.facing < 0.0;
                gun_tf.translation.x = new_pos.x + (off.x + look.offset.x) * player.facing;
                gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y + look.offset.y;
                gun_sprite.rect = Some(Rect::new(
                    look.cell.0 as f32 * look.size.x,
                    look.cell.1 as f32 * look.size.y,
                    (look.cell.0 + 1) as f32 * look.size.x,
                    (look.cell.1 + 1) as f32 * look.size.y,
                ));
                if gun_sprite.color != Color::WHITE {
                    gun_sprite.color = Color::WHITE;
                }
            }
        } else {
            if sprites.extra.iter().any(|h| *h == gun_sprite.image) {
                gun_sprite.image = sprites.gun.clone();
            }
            let indiana_whip_windup = def.id == 12
                && fb
                    .buffs
                    .as_deref()
                    .is_some_and(|b| b.whip_phase == WhipPhase::Windup && b.whip_gun_frame >= 1);
            let ash_rampage_gun = def.id == 13 && rampage_on;
            let snake_glider_hides_gun =
                def.id == 9 && fb.buffs.as_deref().is_some_and(|b| b.snake_glider_active);
            if (!can_fire || snake_glider_hides_gun)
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
                let off = gun_offset(player.action, player.vel.y);
                let gun_x_bias = match def.id {
                    6 | 14 => 4.0,
                    16 => brochete::GUN_X_OFFSET,
                    _ => 0.0,
                };
                gun_tf.translation.x = new_pos.x + (off.x + gun_x_bias) * player.facing;
                gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y;
                gun_sprite.flip_x = player.facing < 0.0;
                let (gun_col, gun_row) = if brade_dashing && let Some(b) = fb.buffs.as_deref() {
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
                } else if player.action == Action::Run {
                    ((player.frame.max(0) % 8) as usize, 1)
                } else {
                    (0, 0)
                };
                gun_sprite.rect = Some(frame_rect(gun_col, gun_row));
                if is_brobocop
                    && let Some(b) = fb.buffs.as_deref()
                    && b.brobocop_charging
                {
                    gun_sprite.color = brobocop::charge_gun_color(b, time.elapsed_secs());
                } else if is_bronan
                    && let Some(b) = fb.buffs.as_deref()
                    && b.bronan_charging
                {
                    gun_sprite.color = if b.bronan_charge_time >= 0.55 {
                        Color::srgb(1.0, 0.92, 0.4)
                    } else {
                        Color::srgb(1.0, 0.95, 0.78)
                    };
                } else if is_brodator
                    && let Some(b) = fb.buffs.as_deref()
                    && b.spear_charging
                {
                    gun_sprite.color = if b.spear_charge_time >= 0.45 {
                        Color::srgb(0.45, 0.92, 1.0)
                    } else {
                        Color::srgb(0.8, 0.95, 1.0)
                    };
                } else if boondock_enraged {
                    gun_sprite.color = boondock::enraged_tint(time.elapsed_secs());
                } else if gun_sprite.color != Color::WHITE {
                    gun_sprite.color = Color::WHITE;
                }
            }
        }
    }
}
