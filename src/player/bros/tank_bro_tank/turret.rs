//! Child [`TankTurret`] animation and dual-weapon (`Shell` / `Cannon`) firing state machine.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::coop::PlayerSlot;
use crate::doodads::Mook;
use crate::player::bros::tank_bro::BazookaBlast;
use crate::player::{GunVisual, Player};

use super::{TANK_TURRET_FRAME_RATE, TankBroTank, TankGun, TankTurret, cell_rect};

pub(super) struct TurretWork {
    pub(super) turret_e: Entity,
    pub(super) owner: PlayerSlot,
    pub(super) tank_feet: Vec2,
    pub(super) facing: f32,
    pub(super) offset: Vec2,
    pub(super) hurt: bool,
    pub(super) fire: bool,
    pub(super) switch_gun: bool,
}

/// Steps child `TankTurret` sprites and weapon switching/firing (`TankBroTankTurret.cs:57-360`),
/// returning queued `(owner, muzzle_pos, facing)` shots for shells and cannons.
#[allow(clippy::type_complexity)]
pub(super) fn step_tank_turrets(
    dt: f32,
    turret_work: Vec<TurretWork>,
    tq: &mut Query<
        (&mut TankTurret, &mut Transform, &mut Sprite),
        (
            Without<TankBroTank>,
            Without<Player>,
            Without<GunVisual>,
            Without<Mook>,
            Without<BazookaBlast>,
        ),
    >,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
) -> (Vec<(PlayerSlot, Vec2, f32)>, Vec<(PlayerSlot, Vec2, f32)>) {
    let mut spawn_shells = Vec::new();
    let mut spawn_cannons = Vec::new();
    for tw in turret_work {
        let Ok((mut turret, mut ttf, mut tsprite)) = tq.get_mut(tw.turret_e) else {
            continue;
        };
        ttf.translation.x = tw.offset.x * tw.facing;
        ttf.translation.y = tw.offset.y;
        tsprite.flip_x = tw.facing < 0.0;
        tsprite.color = if tw.hurt {
            Color::srgb(1.0, 0.48, 0.48)
        } else {
            Color::WHITE
        };

        if tw.switch_gun {
            let next_gun = match turret.gun {
                TankGun::Shell => TankGun::Cannon,
                TankGun::Cannon => TankGun::Shell,
            };
            if !turret.switching {
                turret.frame = match next_gun {
                    TankGun::Cannon => 0,
                    TankGun::Shell => 20,
                };
            }
            turret.gun = next_gun;
            turret.switching = true;
            turret.firing = false;
            turret.queued = false;
            turret.counter = 0.0;
            emit_sfx(sfx, Sfx::Reload);
        }

        if tw.fire {
            if turret.switching {
                turret.queued = true;
            } else if !turret.firing {
                turret.firing = true;
                turret.counter = 0.0;
                turret.frame = 0;
            } else {
                match turret.gun {
                    TankGun::Shell => {
                        if turret.frame >= 8 {
                            turret.counter = 0.0;
                            turret.frame = 0;
                        } else if turret.frame >= 6 {
                            turret.queued = true;
                        }
                    }
                    TankGun::Cannon => {
                        if turret.frame >= 9 {
                            turret.counter = 0.0;
                            turret.frame = 0;
                        } else if turret.frame >= 7 {
                            turret.queued = true;
                        }
                    }
                }
            }
        }

        if turret.switching {
            turret.counter += dt;
            while turret.counter >= TANK_TURRET_FRAME_RATE && turret.switching {
                turret.counter -= TANK_TURRET_FRAME_RATE;
                match turret.gun {
                    TankGun::Shell => {
                        turret.frame -= 1;
                        if turret.frame <= 0 {
                            turret.frame = 0;
                            turret.switching = false;
                        }
                    }
                    TankGun::Cannon => {
                        turret.frame += 1;
                        if turret.frame >= 20 {
                            turret.frame = 20;
                            turret.switching = false;
                        }
                    }
                }
                tsprite.rect = Some(cell_rect(turret.frame.clamp(0, 20) as usize, 1));
            }
            if !turret.switching && turret.queued {
                turret.queued = false;
                turret.firing = true;
                turret.frame = 0;
                turret.counter = 0.0;
            }
        } else if turret.firing {
            turret.counter += dt;
            while turret.counter >= TANK_TURRET_FRAME_RATE && turret.firing {
                turret.counter -= TANK_TURRET_FRAME_RATE;
                turret.frame += 1;
                match turret.gun {
                    TankGun::Shell => {
                        if turret.frame == 4 {
                            turret.counter -= TANK_TURRET_FRAME_RATE;
                        } else if turret.frame == 5 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 2.0;
                        } else if turret.frame == 6 {
                            spawn_shells.push((
                                tw.owner,
                                Vec2::new(tw.tank_feet.x + 17.0 * tw.facing, tw.tank_feet.y + 33.0),
                                tw.facing,
                            ));
                        } else if turret.frame == 9 && turret.queued {
                            turret.frame = 1;
                            turret.queued = false;
                        } else if turret.frame >= 10 {
                            if turret.queued {
                                turret.frame = 0;
                                turret.queued = false;
                            } else {
                                turret.frame = 0;
                                turret.firing = false;
                            }
                        }
                        tsprite.rect = Some(cell_rect(turret.frame.clamp(0, 9) as usize, 0));
                    }
                    TankGun::Cannon => {
                        if turret.frame == 3 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 2.0;
                        } else if turret.frame == 4 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 3.0;
                        } else if turret.frame == 5 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 4.0;
                        } else if turret.frame == 6 {
                            turret.counter -= TANK_TURRET_FRAME_RATE * 5.0;
                        } else if turret.frame == 7 {
                            spawn_cannons.push((
                                tw.owner,
                                Vec2::new(tw.tank_feet.x + 24.0 * tw.facing, tw.tank_feet.y + 22.0),
                                tw.facing,
                            ));
                        } else if turret.frame == 10 && turret.queued {
                            turret.frame = 1;
                            turret.queued = false;
                        } else if turret.frame >= 11 {
                            if turret.queued {
                                turret.frame = 0;
                                turret.queued = false;
                            } else {
                                turret.frame = 0;
                                turret.firing = false;
                            }
                        }
                        tsprite.rect = Some(cell_rect(turret.frame.clamp(0, 10) as usize, 2));
                    }
                }
            }
        } else {
            let idle_row = match turret.gun {
                TankGun::Shell => 0,
                TankGun::Cannon => 2,
            };
            tsprite.rect = Some(cell_rect(0, idle_row));
        }
    }
    (spawn_shells, spawn_cannons)
}
