//! Per-frame melee press dispatch, rider throw, flex powers, fire-cancels-melee,
//! and per-bro melee / passive ticks.

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::BroDef;
use crate::audio::{Sfx, emit_sfx};
use crate::input::PlayerInput;
use crate::terrain::TerrainGrid;
use crate::vfx::{DustKind, emit_vfx, puff_dust};

use super::super::bros::{
    self, BroCtx, anderbro, ash, brade, brobocop, brochete, brodell, brohard, brominator, broracus,
    dredd, indiana, rambro, snake,
};
use super::super::*;
use super::FrameStats;

pub(super) struct MeleeState {
    pub(super) throw_frame: Option<usize>,
    pub(super) flex_cell: Option<(usize, usize)>,
    pub(super) dredd_tazer_active: bool,
    pub(super) brade_knife_active: bool,
    pub(super) ash_melee_active: bool,
    pub(super) brominator_melee_active: bool,
    pub(super) brobocop_melee_active: bool,
    pub(super) broracus_melee_active: bool,
    pub(super) rambro_knife_active: bool,
    pub(super) brodell_kick_active: bool,
    pub(super) brohard_whip_active: bool,
    pub(super) snake_bat_active: bool,
    pub(super) brochete_melee_active: bool,
    pub(super) melee_active: bool,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn step_melee_and_flex(
    commands: &mut Commands,
    slot: u8,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    real_input: &PlayerInput,
    input: &PlayerInput,
    life: Option<&mut PlayerLife>,
    mut melee: Option<&mut PlayerMelee>,
    rng: &mut u32,
    pos: &mut Vec2,
    stats: &FrameStats,
    t: f32,
) -> MeleeState {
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
                    commands,
                    player,
                    def,
                    sprites,
                    grid,
                    fb,
                    input: real_input,
                    life,
                    rng,
                    pos: *pos,
                    t,
                };
                let ok = bros::start_melee(&mut ctx);
                *pos = ctx.pos;
                ok
            } else {
                false
            };
            if threw_grenade {
                m.cooldown = 0.14;
            } else if bro_melee_handled {
                m.cooldown = 0.0;
            } else if bros::uses_knife(def.id) && fb.buffs.is_some() {
                rambro::start_knife_melee(player, input, fb);
                m.cooldown = 0.0;
            } else if def.id == 3 && fb.buffs.is_some() {
                brodell::start_roundhouse_kick(player, input, fb);
                m.cooldown = 0.0;
            } else if matches!(def.id, 4 | 15) && fb.buffs.is_some() {
                brohard::start_pistol_whip(player, input, fb);
                m.cooldown = 0.0;
            } else if def.id == 9 && fb.buffs.is_some() {
                snake::start_baseball_bat(player, input, fb);
                m.cooldown = 0.0;
            } else if def.id == 16 && fb.buffs.is_some() {
                brochete::start_disembowel_melee(player, input, fb);
                m.cooldown = 0.0;
            } else if def.id == 2 {
                broracus::start_custom_melee(player, fb);
                m.cooldown = 0.14;
            } else if def.id == 7
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                let strikes = fb.strikes.as_deref();
                dredd::start_tazer_melee(player, input, b, strikes, *pos);
                m.cooldown = MELEE_COOLDOWN;
            } else if def.id == 6
                && let Some(b) = fb.buffs.as_deref_mut()
            {
                brade::start_throwing_knife_melee(b);
                m.cooldown = 0.14;
            } else if def.id == 10 {
                brominator::start_custom_melee(player, fb);
                m.cooldown = 0.14;
            } else if def.id == 11 {
                brobocop::start_custom_melee(player, fb);
                m.cooldown = 0.14;
            } else if def.id == 13 {
                ash::start_chainsaw_melee(player, fb);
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
        rider::step_throw(def.id, b, melee.as_deref_mut(), real_input, t);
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
        b.flex.tick_timers(player, t);
        if real_input.flex_just_pressed {
            if b.flex.teleport_target.is_some() {
                b.flex.teleport_confirm = true;
            } else if !stats.locked
                && b.flex.power == Some(FlexPower::Teleport)
                && b.flex.teleport_cooldown <= 0.0
            {
                let reticle = flex::spawn_teleport_target(commands, teleport_img, *pos, slot);
                b.flex.teleport_target = Some(reticle);
                b.flex.teleport_confirm = false;
                flex_started_tp = true;
            } else if !stats.locked
                && flex::try_air_flex_jump(&mut b.flex, player, stats.jump_force)
            {
                flex_air_jumped = true;
            }
        }
        if b.flex.step(player, input, t) {
            b.hug.throw_off();
            flex_trigger_sfx = true;
            flex_golden_burst = b.flex.power == Some(FlexPower::GoldenLight);
        }
        flex_invuln_active = b.flex.invuln_timer > 0.0;
        let is_busy = throw_frame.is_some()
            || player.using_special
            || melee.as_deref().is_some_and(|m| m.timer > 0.0)
            || bros::melee_running(def.id, b);
        flex_cell = b.flex.body_cell(def.id, player).filter(|_| !is_busy);
    }
    if flex_started_tp {
        emit_sfx(&mut fb.sfx, Sfx::BroFlex);
    }
    if flex_air_jumped {
        emit_sfx(&mut fb.sfx, Sfx::BroFlex);
        let dust = puff_dust(DustKind::Land, *pos, 0.0, 1.0, false);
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
        flex::spawn_golden_light_burst(commands, img, *pos, rng);
    }
    if flex_invuln_active {
        flex::pulse_invulnerability_deflect(fb, *pos, player.facing);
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

    MeleeState {
        throw_frame,
        flex_cell,
        dredd_tazer_active,
        brade_knife_active,
        ash_melee_active,
        brominator_melee_active,
        brobocop_melee_active,
        broracus_melee_active,
        rambro_knife_active,
        brodell_kick_active,
        brohard_whip_active,
        snake_bat_active,
        brochete_melee_active,
        melee_active,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn tick_bro_melees(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    real_input: &PlayerInput,
    input: &PlayerInput,
    mut life: Option<&mut PlayerLife>,
    melee: Option<&mut PlayerMelee>,
    rng: &mut u32,
    new_pos: &mut Vec2,
    t: f32,
) {
    {
        let mut ctx = BroCtx {
            commands,
            player,
            def,
            sprites,
            grid,
            fb,
            input: real_input,
            life: life.as_deref_mut(),
            rng,
            pos: *new_pos,
            t,
        };
        bros::tick_melee(&mut ctx);
        *new_pos = ctx.pos;
    }

    rambro::tick_knife_melee(commands, player, grid, fb, *new_pos, t);

    if def.id == 3 {
        brodell::tick_roundhouse_kick(commands, player, grid, fb, input, *new_pos, t);
    }

    if def.id == 2 {
        broracus::tick_custom_melee(commands, player, grid, fb, *new_pos, t);
    }

    if matches!(def.id, 4 | 15) {
        brohard::tick_pistol_whip(commands, player, grid, fb, *new_pos, t);
    }

    if def.id == 16 {
        brochete::tick_disembowel_melee(commands, player, grid, fb, *new_pos, t);
    }

    if def.id == 6 {
        brade::tick_katana_passive(player, grid, fb, *new_pos, t);
        brade::tick_throwing_knife_melee(commands, player, sprites, fb, *new_pos, t);
    }
    if def.id == 7 {
        dredd::tick_tazer_melee(commands, player, grid, fb, input, *new_pos, t);
    }

    if def.id == 9 {
        snake::tick_baseball_bat(commands, player, grid, fb, *new_pos, t);
    }

    if def.id == 10 {
        brominator::tick_custom_melee(commands, player, grid, fb, life.as_deref_mut(), *new_pos, t);
    }

    if def.id == 11 {
        brobocop::tick_custom_melee(commands, player, grid, fb, *new_pos, t);
    }

    if def.id == 13 {
        ash::tick_rampage(commands, player, grid, fb, life, *new_pos, t);
        ash::tick_chainsaw_melee(commands, player, grid, fb, input, *new_pos, t);
    }

    if def.id == 14
        && let Some(b) = fb.buffs.as_deref_mut()
    {
        anderbro::tick_passive(player, b, t);
    }

    // --- Indiana's pickaxe strike. ---
    if let Some(m) = melee
        && m.timer > 0.0
        && m.timer <= MELEE_STRIKE_AT
        && !m.struck
    {
        m.struck = true;
        m.in_wall = indiana::strike_pickaxe(commands, grid, fb, *new_pos, player.facing);
    }
}
