//! Per-frame system driving Tank Bro's [`BazookaBlast`] shockwaves and pilotable [`TankBroTank`].

use bevy::prelude::*;

use crate::audio::{Sfx, Turns, emit_sfx};
use crate::coop::{PlayerSlot, all_slots, slot_of};
use crate::doodads::{DoodadSprites, Mook, MookExtra};
use crate::parallax::TILE;
use crate::player::bros::bronan::SmashState;
use crate::player::bros::ground_wave::{WaveKind, spawn_ground_wave};
use crate::player::bros::tank_bro::{
    BLAST_DAMAGE, BLAST_FORCE, BLAST_GROUND_DAMAGE, BLAST_GROW_STEP, BLAST_MAX_SIZE,
    BLAST_MIN_SIZE, BLAST_RATE, BazookaBlast, TankInput,
};
use crate::player::bros::{damage_ground_range, spawn_strike};
use crate::player::movement::apply_ground_friction;
use crate::player::parachute::{Parachute, knock_hero};
use crate::player::specials::{Explosion, UnitBlast};
use crate::player::{
    ActiveBroDef, BroEntityEnv, GRAVITY, GunVisual, MAX_DT, Player, PlayerLife, SPRITE_OFFSET_Y,
};
use crate::terrain::{TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};

use super::spawn::{damage_mooks_in_rect, spawn_tank_cannon, spawn_tank_shell};
use super::turret::{TurretWork, step_tank_turrets};
use super::{
    BOOST_WINDUP_RATES, BOOST_WINDUP_TURRET_OFF, BoostPhase, TANK_DASH_TAP_WINDOW, TANK_HALF,
    TANK_HURT_THRESHOLD, TANK_JUMP_FORCE, TANK_MAX_FALL, TANK_OFFSET_Y, TANK_PILOT_LEAVE_DELAY,
    TANK_RUN_FRAME_RATE, TANK_SPEED, TankBroTank, TankTurret, cell_rect,
};

/// A hero as the tanks see him.
struct Crew {
    slot: PlayerSlot,
    feet: Vec2,
    alive: bool,
    /// The tank that he pilots, and for how long he has done so.
    tank: Option<Entity>,
    pilot_time: f32,
    just_entered: bool,
    drive: TankInput,
    eject: Option<f32>,
}

/// Dedicated per-frame system for Tank Bro's [`BazookaBlast`] shockwaves and
/// pilotable [`TankBroTank`] + [`TankTurret`] entities.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_tankbro_tank(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut env: BroEntityEnv,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut set: ParamSet<(
        Query<
            (
                Entity,
                &mut TankBroTank,
                &mut Transform,
                &mut Sprite,
                &Children,
                Option<&PlayerSlot>,
            ),
            (
                Without<TankTurret>,
                Without<Player>,
                Without<GunVisual>,
                Without<Mook>,
                Without<BazookaBlast>,
            ),
        >,
        Query<
            (&mut TankTurret, &mut Transform, &mut Sprite),
            (
                Without<TankBroTank>,
                Without<Player>,
                Without<GunVisual>,
                Without<Mook>,
                Without<BazookaBlast>,
            ),
        >,
        Query<
            (
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&mut Visibility>,
                Option<&mut PlayerLife>,
                &mut Parachute,
                Option<&PlayerSlot>,
            ),
            (
                Without<TankBroTank>,
                Without<TankTurret>,
                Without<GunVisual>,
                Without<Mook>,
                Without<BazookaBlast>,
            ),
        >,
        Query<
            (&mut Visibility, Option<&PlayerSlot>),
            (
                With<GunVisual>,
                Without<Player>,
                Without<TankBroTank>,
                Without<TankTurret>,
            ),
        >,
        Query<
            (Entity, &mut BazookaBlast, &Transform),
            (
                Without<TankBroTank>,
                Without<TankTurret>,
                Without<Player>,
                Without<Mook>,
            ),
        >,
        Query<
            (Entity, &mut Mook, &Transform, Option<&mut MookExtra>),
            (
                Without<TankBroTank>,
                Without<TankTurret>,
                Without<Player>,
                Without<BazookaBlast>,
            ),
        >,
    )>,
) {
    if env.paused() {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    // The tank of a player goes when he plays another bro (but it stays when he dies).
    let gone: Vec<Entity> = (set.p0().iter())
        .filter(|(.., owner)| !env.bros.plays(slot_of(*owner), 33))
        .map(|(tank, ..)| tank)
        .collect();
    for &tank in &gone {
        commands.entity(tank).try_despawn();
    }
    env.for_each_player(|env| {
        let (me, is_tank_bro) = (env.slot(), env.plays(33));
        let Some(b) = env.fb.buffs.as_deref_mut() else {
            return;
        };
        let Some(tank) = b.tank_bro.piloting else {
            return;
        };
        if is_tank_bro && !gone.contains(&tank) {
            return;
        }
        b.tank_bro.leave_tank();
        for (_, _, mut body, vis, .., slot) in &mut set.p2() {
            if slot_of(slot) != me {
                continue;
            }
            if let Some(mut v) = vis {
                *v = Visibility::Inherited;
            }
            if body.color == Color::NONE {
                body.color = Color::WHITE;
            }
        }
        for (mut gun, slot) in &mut set.p3() {
            if slot_of(slot) == me {
                *gun = Visibility::Inherited;
            }
        }
    });
    if !all_slots().any(|slot| env.bros.plays(slot, 33)) {
        for (blast, ..) in &set.p4() {
            commands.entity(blast).try_despawn();
        }
        return;
    }

    // 1) Step all expanding BazookaBlast shockwaves.
    {
        let mut blasts_data: Vec<(Entity, Vec2)> = Vec::new();
        for (be, _, tf) in &set.p4() {
            blasts_data.push((be, tf.translation.truncate()));
        }
        if !blasts_data.is_empty() {
            // Collect blast updates without overlapping ParamSet borrows:
            // step ticks and gather pending blast areas first.
            let mut active_blasts: Vec<(Entity, Vec2, f32, Vec<Entity>, bool)> = Vec::new();
            for (be, mut blast, btf) in &mut set.p4() {
                let pos = btf.translation.truncate();
                let mut do_step = false;
                let mut finish = false;
                if blast.tick < 0.0 {
                    blast.tick = 0.0;
                    do_step = true;
                } else {
                    blast.tick += dt;
                    if blast.tick >= BLAST_RATE {
                        blast.tick -= BLAST_RATE;
                        blast.size += BLAST_GROW_STEP;
                        do_step = true;
                        if blast.size >= BLAST_MAX_SIZE {
                            finish = true;
                        }
                    }
                }
                if do_step {
                    active_blasts.push((
                        be,
                        pos,
                        blast.size,
                        std::mem::take(&mut blast.hit),
                        finish,
                    ));
                }
            }
            for (be, pos, size, mut hit_list, finish) in active_blasts {
                let half = Vec2::new(size, size * 0.55);
                damage_ground_range(&mut grid, &mut env.fb, pos, size, BLAST_GROUND_DAMAGE);
                for (mut hero, tf, .., mut life, mut chute, slot) in &mut set.p2() {
                    let slot = slot_of(slot);
                    let bro = env.bros.def(slot).map(ActiveBroDef);
                    let buffs = env.fb.buffs_for_mut(slot.0);
                    if (buffs.as_deref()).is_some_and(|b| b.tank_bro.piloting.is_some())
                        || life.as_deref().is_some_and(|l| l.dead || l.invuln > 0.0)
                    {
                        continue;
                    }
                    let feet = tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
                    // Nobody has fired the first one yet: both `ExplodeUnits` throw him.
                    let times = if size == BLAST_MIN_SIZE { 2.0 } else { 1.0 };
                    let reach = size.min(50.0);
                    let blast = UnitBlast::new(reach, reach, BLAST_FORCE.x, BLAST_FORCE.y);
                    if let Some(force) = blast.force_on_hero(pos, feet) {
                        let bro = bro.as_ref();
                        let (life, force) = (life.as_deref_mut(), force * times);
                        knock_hero(&mut hero, &mut chute, bro, buffs, life, force);
                    }
                }
                {
                    let mut mq = set.p5();
                    damage_mooks_in_rect(
                        &mut commands,
                        &mut mq,
                        doodad_sprites.as_deref(),
                        &mut env.fb.sfx,
                        &mut env.fb.vfx,
                        pos,
                        half,
                        BLAST_DAMAGE,
                        BLAST_FORCE,
                        Some(&mut hit_list),
                    );
                }
                spawn_strike(
                    &mut commands,
                    "bazooka_blast",
                    pos,
                    half,
                    BLAST_DAMAGE,
                    16,
                    BLAST_FORCE,
                );
                emit_vfx(
                    &mut env.fb.vfx,
                    VfxEvent::ExplosionRangePop { pos, radius: size },
                );
                if finish {
                    emit_sfx(&mut env.fb.sfx, Sfx::Explosion);
                    let strength = 1.0;
                    emit_vfx(&mut env.fb.vfx, VfxEvent::HotFlash { pos, strength });
                    emit_vfx(
                        &mut env.fb.vfx,
                        VfxEvent::Explosion {
                            pos,
                            radius: BLAST_MAX_SIZE,
                        },
                    );
                    emit_vfx(
                        &mut env.fb.vfx,
                        VfxEvent::Plumes {
                            pos,
                            count: 5,
                            speed: 240.0,
                        },
                    );
                    commands.entity(be).try_despawn();
                } else if let Ok((_, mut blast, _)) = set.p4().get_mut(be) {
                    blast.hit = hit_list;
                }
            }
        }
    }

    // 2) The heroes, and what their players do in the tanks.
    let mut crews: Vec<Crew> = Vec::new();
    for (_, tf, _, _, life, _, slot) in &set.p2() {
        let slot = slot_of(slot);
        let Some(b) = env.fb.buffs_for_mut(slot.0) else {
            continue;
        };
        let (st, alive) = (&mut b.tank_bro, life.is_none_or(|l| !l.dead));
        let eject = st.eject.take();
        crews.push(Crew {
            slot,
            feet: tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            alive,
            // If the hero died, drop piloting without harming the tank.
            tank: st.piloting.filter(|_| alive),
            pilot_time: st.pilot_time,
            just_entered: false,
            drive: st.drive,
            eject: eject.filter(|_| alive),
        });
    }

    // 3) Check entering a nearby pilotless tank on Melee press.
    for at in 0..crews.len() {
        let crew = &crews[at];
        let (slot, hero_feet) = (crew.slot, crew.feet);
        if crew.tank.is_some()
            || !crew.alive
            || !env.bros.plays(slot, 33)
            || !env.inputs.of(slot).melee_just_pressed
        {
            continue;
        }
        let hero_center = hero_feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
        let mut candidate: Option<(Entity, Vec2, f32)> = None;
        for (te, tank, tf, ..) in &set.p0() {
            if tank.hp <= 0 || gone.contains(&te) || crews.iter().any(|c| c.tank == Some(te)) {
                continue;
            }
            let tank_feet = tf.translation.truncate() - Vec2::new(0.0, TANK_OFFSET_Y);
            let switch_pos = tank_feet + Vec2::new(0.0, 28.0);
            let dx = (hero_feet.x - switch_pos.x).abs();
            let dy_center = (hero_center.y - switch_pos.y).abs();
            let dy_feet = (hero_feet.y - switch_pos.y).abs();
            if dx <= 20.0 && (dy_center <= 20.0 || dy_feet <= 20.0) {
                candidate = Some((te, tank_feet, tank.facing));
                break;
            }
        }
        let Some((te, tank_feet, tank_facing)) = candidate else {
            continue;
        };
        (crews[at].tank, crews[at].just_entered) = (Some(te), true);
        if let Some(b) = env.fb.buffs_for_mut(slot.0) {
            b.ride = None;
            b.tank_bro.piloting = Some(te);
            b.tank_bro.pilot_time = 0.0;
            b.tank_bro.smash = SmashState::default();
        }
        for (mut player, mut ptf, mut body, vis, .., hero) in &mut set.p2() {
            if slot_of(hero) != slot {
                continue;
            }
            player.vel = Vec2::ZERO;
            player.facing = tank_facing;
            player.grounded = true;
            player.using_special = false;
            player.special_thrown = false;
            ptf.translation.x = tank_feet.x;
            ptf.translation.y = tank_feet.y + 3.0 + SPRITE_OFFSET_Y;
            if let Some(mut v) = vis {
                *v = Visibility::Hidden;
            }
            body.color = Color::NONE;
        }
        for (mut gun, owner) in &mut set.p3() {
            if slot_of(owner) == slot {
                *gun = Visibility::Hidden;
            }
        }
        emit_sfx(&mut env.fb.sfx, Sfx::TileBreakWood);
    }

    // 4) Step each TankBroTank and collect turret / crush / eject / destruction actions.
    struct CrushWork {
        unit_center: Vec2,
        unit_radius: f32,
        unit_dmg: i32,
        unit_vx: f32,
        ground_hits: Vec<(Vec2, f32, i32)>,
    }

    let mut turret_work: Vec<TurretWork> = Vec::new();
    let mut crush_work: Vec<CrushWork> = Vec::new();
    let mut landed_waves: Vec<Vec2> = Vec::new();
    let mut destroyed_tanks: Vec<(Entity, Vec2, bool)> = Vec::new();
    let mut synced: Vec<(PlayerSlot, Vec2, f32)> = Vec::new();
    let mut ejected: Vec<(PlayerSlot, Vec2, Vec2)> = Vec::new(); // (feet, vel)

    let mut turns = Turns::start(&env.fb.sfx);
    for (te, mut tank, mut tf, mut sprite, children, owner) in &mut set.p0() {
        if gone.contains(&te) {
            continue;
        }
        let owner = slot_of(owner);
        turns.pass(&env.fb.sfx, &mut env.fb.voices, owner);
        let mut pilot = crews.iter().position(|crew| crew.tank == Some(te));
        let mut feet = tf.translation.truncate() - Vec2::new(0.0, TANK_OFFSET_Y);

        // Handle forced eject or voluntary leave (`pilot_time >= 0.2 s`).
        if let Some(at) = pilot {
            let crew = &mut crews[at];
            let leave_vy = if let Some(evy) = crew.eject {
                Some(evy)
            } else if tank.hp <= 0 {
                Some(150.0)
            } else if !crew.just_entered
                && crew.drive.leave
                && crew.pilot_time >= TANK_PILOT_LEAVE_DELAY
            {
                Some(130.0)
            } else {
                None
            };
            if let Some(vy) = leave_vy {
                ejected.push((
                    crew.slot,
                    Vec2::new(feet.x, (feet.y + 32.0).max(-6.0)),
                    Vec2::new(tank.vel.x, vy),
                ));
                (crew.tank, pilot) = (None, None);
                if tank.hp <= 0 {
                    destroyed_tanks.push((te, feet, true));
                    continue;
                }
            }
        } else if tank.hp <= 0 {
            destroyed_tanks.push((te, feet, false));
            continue;
        }

        let piloted_now = pilot.is_some();
        let t_input = pilot
            .map(|at| &crews[at])
            .filter(|crew| !crew.just_entered)
            .map_or_else(TankInput::default, |crew| crew.drive);

        // Hatch proximity check (`TankBroTank.cs:548-558`).
        tank.hatch_open = piloted_now
            || crews.iter().any(|crew| {
                let hcenter = crew.feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
                crew.alive
                    && (hcenter.x - feet.x).abs() < 24.0
                    && (hcenter.y - (feet.y + 22.0)).abs() < 16.0
            });

        // Double-tap dash detection while piloting (`TankBroTank.StartDashing`).
        let cur_dir: i8 = if t_input.move_x > 0.1 {
            1
        } else if t_input.move_x < -0.1 {
            -1
        } else {
            0
        };
        if tank.tap_timer > 0.0 {
            tank.tap_timer = (tank.tap_timer + dt).min(1.0);
        }
        let mut dash_triggered = false;
        if piloted_now && cur_dir != 0 && cur_dir != tank.was_move_dir {
            if cur_dir == tank.tap_dir
                && tank.tap_timer > 0.0
                && tank.tap_timer <= TANK_DASH_TAP_WINDOW
            {
                dash_triggered = true;
                tank.tap_timer = 0.0;
                tank.tap_dir = 0;
            } else {
                tank.tap_dir = cur_dir;
                tank.tap_timer = dt.max(0.001);
            }
        }
        tank.was_move_dir = cur_dir;

        // Track how long tank has faced the same direction (`facingDirectionTime > 0.2`).
        let prev_facing = tank.facing;
        if piloted_now && tank.boost == BoostPhase::None {
            if cur_dir > 0 {
                tank.facing = 1.0;
            } else if cur_dir < 0 {
                tank.facing = -1.0;
            }
        }
        if (tank.facing - prev_facing).abs() > 0.5 {
            tank.facing_time = 0.0;
        } else {
            tank.facing_time += dt;
        }

        // Start boost wind-up (`TankBroTank.cs:653-665`).
        if dash_triggered
            && tank.facing_time > 0.2
            && tank.boost == BoostPhase::None
            && tank.charges > 0
        {
            tank.boost = BoostPhase::WindUp;
            tank.frame = 0;
            tank.boost_hold = 0.0;
            tank.boost_dir = tank.facing;
            tank.vel.x = 0.0;
            emit_sfx(&mut env.fb.sfx, Sfx::Cannon);
        }

        let mut turret_offset = Vec2::ZERO;

        // Boost state machine (`TankBroTank.cs:277-325, 422-485`).
        match tank.boost {
            BoostPhase::WindUp => {
                tank.vel.x = 0.0;
                let holding_dir = (tank.boost_dir > 0.0 && t_input.move_x > 0.1)
                    || (tank.boost_dir < 0.0 && t_input.move_x < -0.1);
                if !holding_dir {
                    tank.boost = BoostPhase::None;
                    tank.frame = 0;
                    tank.boost_hold = 0.0;
                    tank.cur_speed = TANK_SPEED;
                } else {
                    let f = tank.frame.clamp(0, 4) as usize;
                    turret_offset = BOOST_WINDUP_TURRET_OFF[f];
                    tank.boost_hold += dt;
                    if tank.boost_hold >= BOOST_WINDUP_RATES[f] {
                        tank.boost_hold -= BOOST_WINDUP_RATES[f];
                        tank.frame += 1;
                        if tank.frame >= 5 {
                            tank.boost = BoostPhase::Boost;
                            tank.charges = tank.charges.saturating_sub(1);
                            tank.fuel = 1.0;
                            tank.cur_speed = TANK_SPEED * 2.0;
                            tank.vel.x = tank.cur_speed * tank.boost_dir;
                            tank.vel.y = 90.0;
                            tank.grounded = false;
                            tank.frame = 0;
                            tank.boost_hold = 0.0;
                            emit_sfx(&mut env.fb.sfx, Sfx::Rocket);
                        }
                    }
                }
            }
            BoostPhase::Boost => {
                tank.facing = tank.boost_dir;
                tank.vel.x = tank.cur_speed * tank.boost_dir;
                let dir = tank.boost_dir;
                crush_work.push(CrushWork {
                    unit_center: Vec2::new(feet.x + 8.0 * dir, feet.y + 2.0),
                    unit_radius: 15.0,
                    unit_dmg: 25,
                    unit_vx: tank.vel.x,
                    ground_hits: vec![(Vec2::new(feet.x + 10.0 * dir, feet.y + 20.0), 19.0, 15)],
                });
                if tank.fuel > 0.0 {
                    tank.cur_speed = (tank.fuel * TANK_SPEED * 2.5
                        + (1.0 - tank.fuel) * TANK_SPEED * 3.5)
                        .clamp(TANK_SPEED * 2.0, TANK_SPEED * 3.5);
                    tank.fuel = (tank.fuel - dt).max(0.0);
                } else {
                    tank.cur_speed -= TANK_SPEED * 4.0 * dt;
                    if tank.cur_speed <= TANK_SPEED {
                        tank.cur_speed = TANK_SPEED;
                        tank.boost = BoostPhase::None;
                        if !piloted_now {
                            tank.vel.x = 0.0;
                        }
                    }
                }
            }
            BoostPhase::None => {
                // Horizontal driving (`TankBroTank.AddSpeedLeft/Right`).
                if piloted_now && (!tank.landing || !tank.grounded) && cur_dir != 0 {
                    let target = cur_dir as f32 * TANK_SPEED;
                    let accel = TANK_SPEED * 4.0;
                    if cur_dir > 0 {
                        tank.vel.x = (tank.vel.x + accel * dt).min(target);
                    } else {
                        tank.vel.x = (tank.vel.x - accel * dt).max(target);
                    }
                } else if tank.grounded {
                    tank.vel.x = apply_ground_friction(tank.vel.x, dt);
                }

                // Jump take-off (`TankBroTank.Jump` / `ChangeFrame`).
                if piloted_now
                    && t_input.jump
                    && tank.grounded
                    && !tank.lifting_off
                    && !tank.landing
                {
                    tank.lifting_off = true;
                    tank.lift_frames = 1;
                    tank.counter = 0.0;
                    emit_sfx(&mut env.fb.sfx, Sfx::TankWindup);
                }
            }
        }

        // Liftoff & landing animation steps (`TankBroTank.ChangeFrame`).
        if tank.lifting_off {
            tank.counter += dt;
            if tank.counter >= 0.0667 {
                tank.counter -= 0.0667;
                tank.lift_frames += 1;
                if tank.lift_frames == 3 && t_input.jump {
                    emit_sfx(&mut env.fb.sfx, Sfx::TankLiftoff);
                }
                if tank.lift_frames == 3 && !t_input.jump {
                    tank.lifting_off = false;
                    tank.landing = true;
                    tank.land_frames = 3;
                    tank.lift_frames = 0;
                } else if tank.lift_frames > 3 || tank.boost == BoostPhase::Boost {
                    tank.lifting_off = false;
                    tank.lift_frames = 0;
                    if t_input.jump && standing_on_solid(&grid, feet, TANK_HALF.x) {
                        tank.vel.y = TANK_JUMP_FORCE;
                        tank.grounded = false;
                        if let Some(sh) = env.fb.shake.as_deref_mut() {
                            sh.add(0.2);
                        }
                    }
                }
            }
            if tank.lift_frames > 1 {
                turret_offset.y = -1.0;
            }
        } else if tank.landing {
            let step = if tank.land_frames <= 1 {
                0.0334
            } else {
                0.0667
            };
            tank.counter += dt;
            if tank.counter >= step {
                tank.counter -= step;
                tank.land_frames += 1;
                if tank.land_frames > 4 {
                    tank.landing = false;
                    tank.land_frames = 0;
                    tank.counter = 0.0;
                }
            }
            turret_offset.y = match tank.land_frames {
                2 => -1.0,
                4 => 1.0,
                _ => 0.0,
            };
        } else if tank.grounded && tank.boost == BoostPhase::None && tank.vel.x.abs() > 5.0 {
            tank.counter += dt;
            if tank.counter >= TANK_RUN_FRAME_RATE {
                tank.counter -= TANK_RUN_FRAME_RATE;
                tank.frame = (tank.frame + 1) % 3;
                tank.bob_frame += 1;
                if (tank.bob_frame / 2) % 2 == 0 {
                    turret_offset.y = 1.0;
                } else {
                    let dir = tank.facing;
                    crush_work.push(CrushWork {
                        unit_center: Vec2::new(feet.x + 8.0 * dir, feet.y + 2.0),
                        unit_radius: 10.0,
                        unit_dmg: 5,
                        unit_vx: tank.vel.x,
                        ground_hits: vec![
                            (Vec2::new(feet.x + 10.0 * dir, feet.y + 12.0), 11.0, 4),
                            (Vec2::new(feet.x + 10.0 * dir, feet.y + 21.0), 11.0, 1),
                        ],
                    });
                }
            }
        }

        // Gravity & terrain collision (no left or top culling!).
        let was_grounded = tank.grounded;
        let pre_vy = tank.vel.y;
        tank.vel.y = (tank.vel.y - GRAVITY * dt).max(TANK_MAX_FALL);
        let (moved, hit_x, hit_y) = move_and_collide(&grid, feet, TANK_HALF, tank.vel * dt);
        feet = moved;
        if hit_x && tank.boost != BoostPhase::Boost {
            tank.vel.x = 0.0;
        }
        if hit_y {
            if tank.vel.y < 0.0 {
                tank.grounded = true;
                tank.vel.y = 0.0;
                if !was_grounded && pre_vy < -60.0 {
                    if tank.boost != BoostPhase::Boost {
                        tank.vel.x = 0.0;
                    }
                    tank.landing = true;
                    tank.land_frames = 1;
                    tank.counter = 0.0;
                    landed_waves.push(feet);
                    emit_sfx(&mut env.fb.sfx, Sfx::TankLand);
                    if let Some(sh) = env.fb.shake.as_deref_mut() {
                        sh.add(0.2);
                    }
                } else if !was_grounded {
                    emit_sfx(&mut env.fb.sfx, Sfx::TankTouch);
                }
            } else {
                tank.vel.y = 0.0;
            }
        } else {
            tank.grounded = standing_on_solid(&grid, feet, TANK_HALF.x);
            if tank.grounded && tank.vel.y < 0.0 {
                tank.vel.y = 0.0;
            }
        }

        // Bottom chasm check only (never cull off-screen left or top!).
        // Threshold `-TILE * 2.5` (-40 px) sits above player chasm death
        // (`-TILE * 3.0`, -48 px) so a piloting Tank Bro ejects cleanly.
        if feet.y < -TILE * 2.5 {
            if let Some(at) = pilot {
                let crew = &mut crews[at];
                crew.tank = None;
                let (feet, vel) = (Vec2::new(feet.x, -6.0), Vec2::new(0.0, 150.0));
                ejected.push((crew.slot, feet, vel));
            }
            destroyed_tanks.push((te, feet, false));
            continue;
        }

        // Apply body transform, sprite cell & hurt look.
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + TANK_OFFSET_Y;
        sprite.flip_x = tank.facing < 0.0;
        let hurt = tank.shield_damage > TANK_HURT_THRESHOLD;
        sprite.color = if hurt {
            Color::srgb(1.0, 0.48, 0.48)
        } else {
            Color::WHITE
        };

        let (col, row) = if tank.boost == BoostPhase::WindUp {
            (tank.frame.clamp(0, 4) as usize, 2)
        } else if tank.landing {
            ((20 + tank.land_frames.clamp(1, 4)) as usize, 1)
        } else if tank.lifting_off {
            ((11 + tank.lift_frames.clamp(1, 3)) as usize, 1)
        } else if !tank.grounded {
            let air_col = if tank.vel.y > 100.0 {
                1
            } else if tank.vel.y > 66.0 {
                2
            } else if tank.vel.y > 33.0 {
                3
            } else if tank.vel.y > 0.0 {
                4
            } else if tank.vel.y > -33.0 {
                5
            } else if tank.vel.y > -66.0 {
                6
            } else {
                7
            };
            (air_col, 1)
        } else if tank.vel.x.abs() > 5.0 {
            ((tank.frame.rem_euclid(3)) as usize, 0)
        } else {
            (0, 0)
        };
        sprite.rect = Some(cell_rect(col, row));

        if let Some(at) = pilot {
            synced.push((crews[at].slot, feet, tank.facing));
        }

        for child in children.iter() {
            turret_work.push(TurretWork {
                turret_e: child,
                owner,
                tank_feet: feet,
                facing: tank.facing,
                offset: turret_offset,
                hurt,
                fire: piloted_now && t_input.fire,
                switch_gun: piloted_now && t_input.switch_gun,
            });
        }
    }

    turns.pass(&env.fb.sfx, &mut env.fb.voices, PlayerSlot::P1);

    // 5) Step child TankTurrets (`TankBroTankTurret.cs:57-360`).
    let (spawn_shells, spawn_cannons) = {
        let mut tq = set.p1();
        step_tank_turrets(dt, turret_work, &mut tq, &mut env.fb.sfx)
    };

    for (owner, pos, dir) in spawn_shells {
        spawn_tank_shell(
            &mut commands,
            pos,
            dir,
            env.bros.sprites(owner),
            &mut env.fb.sfx,
            &mut env.fb.vfx,
        );
    }
    for (owner, pos, dir) in spawn_cannons {
        spawn_tank_cannon(
            &mut commands,
            pos,
            dir,
            env.bros.sprites(owner),
            &mut env.fb.sfx,
            &mut env.fb.vfx,
        );
    }

    // 6) Apply driving/boosting crush against Mooks & terrain.
    for cw in crush_work {
        {
            let mut mq = set.p5();
            damage_mooks_in_rect(
                &mut commands,
                &mut mq,
                doodad_sprites.as_deref(),
                &mut env.fb.sfx,
                &mut env.fb.vfx,
                cw.unit_center,
                Vec2::splat(cw.unit_radius),
                cw.unit_dmg,
                Vec2::new(cw.unit_vx, 40.0),
                None,
            );
        }
        for (gpos, grad, gdmg) in cw.ground_hits {
            damage_ground_range(&mut grid, &mut env.fb, gpos, grad, gdmg);
        }
    }

    for wpos in landed_waves {
        spawn_ground_wave(
            &mut commands,
            WaveKind::Poof,
            wpos + Vec2::new(0.0, 10.0),
            64.0,
            true,
            true,
        );
    }

    // 7) Sync hero position while piloting OR eject on leave / destruction.
    for (slot, eject_feet, eject_vel) in ejected {
        if let Some(b) = env.fb.buffs_for_mut(slot.0) {
            b.tank_bro.leave_tank();
        }
        for (mut player, mut ptf, mut body, vis, life, _, hero) in &mut set.p2() {
            if slot_of(hero) != slot {
                continue;
            }
            player.vel = eject_vel;
            player.grounded = false;
            ptf.translation.x = eject_feet.x;
            ptf.translation.y = eject_feet.y + SPRITE_OFFSET_Y;
            if let Some(mut v) = vis {
                *v = Visibility::Inherited;
            }
            body.color = Color::WHITE;
            if let Some(mut l) = life {
                l.invuln = l.invuln.max(0.15);
            }
        }
        for (mut gun, owner) in &mut set.p3() {
            if slot_of(owner) == slot {
                *gun = Visibility::Inherited;
            }
        }
    }
    for (slot, tfeet, tfacing) in synced {
        for (mut player, mut ptf, mut body, vis, .., hero) in &mut set.p2() {
            if slot_of(hero) != slot {
                continue;
            }
            player.facing = tfacing;
            player.vel = Vec2::ZERO;
            ptf.translation.x = tfeet.x;
            ptf.translation.y = tfeet.y + 3.0 + SPRITE_OFFSET_Y;
            if let Some(mut v) = vis {
                *v = Visibility::Hidden;
            }
            body.color = Color::NONE;
        }
    }

    // 8) Explode and despawn destroyed tanks.
    for (te, tfeet, big_boom) in destroyed_tanks {
        let radius = if big_boom { 72.0 } else { 48.0 };
        if let Some(booms) = env.fb.booms.as_deref_mut() {
            booms.write(Explosion {
                pos: tfeet + Vec2::new(0.0, 12.0),
                radius,
                damage: 20,
                units: UnitBlast::new(radius, 32.0, 200.0, 150.0).raised(-6.0),
                ..default()
            });
        }
        if let Some(sh) = env.fb.shake.as_deref_mut() {
            sh.add(1.0);
        }
        emit_sfx(&mut env.fb.sfx, Sfx::Explosion);
        emit_vfx(
            &mut env.fb.vfx,
            VfxEvent::Plumes {
                pos: tfeet + Vec2::new(0.0, 12.0),
                count: 5,
                speed: 200.0,
            },
        );
        commands.entity(te).try_despawn();
    }
}
