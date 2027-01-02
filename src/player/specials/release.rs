use crate::assets::PlayerSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::*;
use super::*;

#[allow(clippy::too_many_arguments)]
pub(in crate::player) fn execute_special_release(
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
                        crate::player::bros::brodell::spawn_airstrike_beacon_with_rocket(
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
                        crate::player::bros::bronnar_jensen::spawn_pocketed_rc_car(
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
                player.special_ammo = super::super::starting_ammo(def);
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
                    crate::player::bros::snake::start_teleport_to_hologram(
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
                        crate::player::bros::brommando::start_drunk_barrage(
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
                        fb.slot(),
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
                    crate::player::bros::dredd::spawn_remote_rocket(
                        commands, player, sdef, simage, fb, new_pos,
                    );
                }
                BroSpecialKind::Neuralyzer => {
                    crate::player::bros::broinblack::fire_neuraliser(
                        commands, sprites, fb, new_pos, sign,
                    );
                }
                BroSpecialKind::MetalMode => {
                    crate::player::bros::brominator::activate_metal_mode(fb, life, origin, sign);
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
                    commands.spawn((
                        BrobocopTargeting::new(new_pos + Vec2::new(0.0, 6.5), Vec2::new(sign, 0.0)),
                        fb.slot(),
                    ));
                }
                BroSpecialKind::IndianaRevolver => {
                    // Handled instantaneously in `PressSpecial` above so Indiana
                    // can fire his `.44 Magnum` while running, jumping, or swinging!
                }
                BroSpecialKind::ChainsawRampage => {
                    crate::player::bros::ash::start_rampage(player, fb, life);
                }
                BroSpecialKind::SummonTwinBro => {
                    // `BoondockBro.UseSpecial`: resurrects fallen brother if dead,
                    // otherwise summons Father Il Duce (`BillyConnolly`)!
                    if !crate::player::bros::boondock::activate_special(
                        commands, sprites, fb, new_pos, sign,
                    ) {
                        player.special_ammo = player.special_ammo.saturating_add(1);
                    }
                }
                BroSpecialKind::Grenade => {
                    if def.id == 0 {
                        crate::player::bros::rambro::spawn_frag_grenade(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if def.id == 2 {
                        crate::player::bros::broracus::spawn_flame_wave_grenade(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if matches!(def.id, 3 | 47) {
                        crate::player::bros::brodell::spawn_airstrike_beacon(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if def.id == 4 {
                        crate::player::bros::brohard::spawn_flashbang_grenade(
                            commands, player, sdef, simage, fb, new_pos, sign,
                        );
                    } else if def.id == 9 {
                        crate::player::bros::snake::spawn_holo_grenade(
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
                                fb.slot(),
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
                                .insert(crate::player::bros::tank_bro::TankBeacon);
                        } else if def.id == 36 {
                            commands
                                .entity(grenade_entity)
                                .insert(crate::player::bros::demolition_bro::FreezeBomb);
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
