//! `WallOfGuns`: a bunker that rises out of the ground and shoots.

use bevy::prelude::*;

use super::{BossIo, InteractiveSprites};
use crate::audio::{Sfx, emit_sfx};
use crate::boss_strikes::Bulk;
use crate::doodads::{DoodadSprites, EnemyBullet, EnemyClock, HeroPlace, Z_ENEMY_BULLET, nearest};
use crate::pathing::Cell;
use crate::player::{Bullet, Explosion, Player, StrikeBox, end_shot};
use crate::saw_blade::spawn_dropped_blade;
use crate::scenes::Role;
use crate::vfx::{VfxEvent, emit_vfx};

#[derive(Component, Debug, Clone)]
pub struct WallOfGunsTurret {
    pub hp: i32,
    pub destroyed: bool,
    /// Target vertical offset when opened (`+16.0` rising, `-16.0` descending).
    pub open_target: f32,
    /// `BossBlockSawBlade` turret (`var 5..=7`): drops spinning saw blades.
    pub is_saw: bool,
    /// `var 7, 9`: mirrored facing / reversed saw spin direction.
    pub reversed: bool,
    pub base_y: f32,
    pub open_y: f32,
    pub opened: bool,
    pub opening: bool,
    pub shake: f32,
    pub fire_timer: f32,
    pub burst_left: u8,
}

impl WallOfGunsTurret {
    /// `WallOfGuns.Activate`: opens the bunker immediately (e.g. via `ExecuteFunction("Activate")`),
    /// even while the player is outside proximity detection range.
    pub fn activate(&mut self, sfx: &mut Option<ResMut<Messages<Sfx>>>) {
        if !self.destroyed && !self.opening && !self.opened {
            self.opening = true;
            self.shake = 0.3;
            emit_sfx(sfx, Sfx::TargetLock);
        }
    }
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    cell: Cell,
    pos: Vec2,
    z: f32,
    variation: i32,
) {
    // Variations 1, 3, 5, 6, 7 (`*Down` / `Saw Single No Engine` / `Saw Reversed No Engine`)
    // descend from a ceiling (`openSpeed < 0`), whereas 0, 2, 4, 8, 9 rise upward.
    let opens_down = matches!(variation, 1 | 3 | 5..=7);
    let is_saw = matches!(variation, 5..=7);
    // Variations 7 & 9 (`*Reversed*`) flip horizontally (`scale.x = -1`).
    let reversed = matches!(variation, 7 | 9);
    let open_target = if opens_down { -16.0 } else { 16.0 };
    commands.spawn((
        Role(cell),
        Sprite {
            image: sprites.wall_of_guns.clone(),
            custom_size: Some(Vec2::new(56.0, 28.0)),
            flip_x: reversed,
            flip_y: opens_down,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y + 8.0, z),
        WallOfGunsTurret {
            hp: 25,
            destroyed: false,
            open_target,
            is_saw,
            reversed,
            base_y: pos.y + 8.0,
            open_y: 0.0,
            opened: false,
            opening: false,
            shake: 0.0,
            fire_timer: 0.9,
            burst_left: 0,
        },
    ));
}

#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_walls_of_guns(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<InteractiveSprites>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    hero: HeroPlace,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (Without<StrikeBox>, Without<WallOfGunsTurret>),
    >,
    mut turrets: Query<(&mut WallOfGunsTurret, &mut Transform, &mut Sprite), Without<Player>>,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();

    for (be, mut b, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let dmg = b.def.damage.max(1);
        let turret = turrets.iter_mut().find(|(tur, ttf, _)| tur.is_hit(ttf, bp));
        if let Some((mut tur, ..)) = turret {
            tur.hurt(dmg);
            b.pierce_left -= 1;
            if b.pierce_left <= 0 {
                end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &b, bp);
            }
        }
    }
    for (mut tur, ttf, mut tsp) in &mut turrets {
        if tur.hp <= 0 && !tur.destroyed {
            tur.destroyed = true;
            let pos = ttf.translation.truncate();
            if let Some(sp) = sprites.as_deref() {
                tsp.image = sp.wall_of_guns_destroyed.clone();
            }
            emit_sfx(&mut io.sfx, Sfx::Explosion);
            emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 42.0 });
        }
    }

    for blast in &blasts {
        for (mut tur, ttf, mut tsp) in &mut turrets {
            if !tur.destroyed
                && ttf.translation.truncate().distance(blast.pos) <= blast.radius + 22.0
            {
                tur.hp -= blast.damage.max(12);
                if tur.hp <= 0 {
                    tur.destroyed = true;
                    if let Some(sp) = sprites.as_deref() {
                        tsp.image = sp.wall_of_guns_destroyed.clone();
                    }
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                }
            }
        }
    }

    let heroes = hero.all_feet();
    for (mut tur, mut ttf, _) in &mut turrets {
        if tur.destroyed {
            continue;
        }
        let pos = ttf.translation.truncate();
        let hero_feet = nearest(heroes.iter().copied(), pos);
        if let Some(hf) = hero_feet {
            let d = hf - pos;
            if !tur.opened && !tur.opening && d.x.abs() <= 190.0 && d.y.abs() <= 130.0 {
                tur.opening = true;
                tur.shake = 0.28;
                emit_sfx(&mut io.sfx, Sfx::TargetLock);
            }
        }
        if tur.opening {
            if tur.shake > 0.0 {
                tur.shake -= dt;
                ttf.translation.x += (tur.shake * 80.0).sin() * 0.6;
            } else {
                let step = 120.0 * dt * tur.open_target.signum();
                tur.open_y = if tur.open_target >= 0.0 {
                    (tur.open_y + step).min(tur.open_target)
                } else {
                    (tur.open_y + step).max(tur.open_target)
                };
                ttf.translation.y = tur.base_y + tur.open_y;
                if (tur.open_y - tur.open_target).abs() <= 0.01 {
                    tur.opening = false;
                    tur.opened = true;
                }
            }
        }
        let Some(hf) = hero_feet else {
            continue;
        };
        let d = hf - ttf.translation.truncate();
        if tur.opened && d.x.abs() <= 230.0 && d.y.abs() <= 150.0 {
            tur.fire_timer -= dt;
            if tur.fire_timer <= 0.0 {
                if tur.is_saw {
                    tur.fire_timer = 2.2;
                    if let Some(ds) = doodad_sprites.as_deref() {
                        let drop_pos = ttf.translation.truncate() - Vec2::Y * 14.0;
                        let side = if tur.reversed { -1.0 } else { 1.0 };
                        spawn_dropped_blade(
                            &mut commands,
                            ds,
                            io.grid.is_hell,
                            drop_pos,
                            side,
                            Z_ENEMY_BULLET + 0.1,
                        );
                    }
                    emit_sfx(&mut io.sfx, Sfx::SawDetach);
                    continue;
                }
                if tur.burst_left == 0 {
                    tur.burst_left = 3;
                }
                tur.burst_left -= 1;
                tur.fire_timer = if tur.burst_left > 0 { 0.14 } else { 1.45 };
                let dir = d.normalize_or_zero();
                let muzzle = ttf.translation.truncate() + dir * 20.0;
                let bullet_img = doodad_sprites
                    .as_deref()
                    .map(|s| s.bullet.clone())
                    .unwrap_or_default();
                commands.spawn((
                    EnemyBullet {
                        vel: dir * 240.0,
                        life: 1.5,
                    },
                    Sprite {
                        image: bullet_img,
                        rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(13.0)),
                        color: Color::srgb(1.0, 0.45, 0.20),
                        ..default()
                    },
                    Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET + 0.2),
                ));
                emit_sfx(&mut io.sfx, Sfx::Rifle);
                emit_vfx(
                    &mut io.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: muzzle,
                        facing: dir.x.signum(),
                    },
                );
            }
        }
    }
}
