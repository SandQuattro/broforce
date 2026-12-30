//! `WallOfGuns`: a bunker that rises out of the ground and shoots.

use bevy::prelude::*;

use super::{BossIo, InteractiveSprites};
use crate::audio::{Sfx, emit_sfx};
use crate::boss_strikes::Bulk;
use crate::doodads::{DoodadSprites, EnemyBullet, EnemyClock, HeroPlace, Z_ENEMY_BULLET};
use crate::player::{Bullet, Explosion, Player, StrikeBox, end_shot};
use crate::vfx::{VfxEvent, emit_vfx};

#[derive(Component, Debug, Clone)]
pub struct WallOfGunsTurret {
    pub hp: i32,
    pub destroyed: bool,
    pub base_y: f32,
    pub open_y: f32,
    pub opened: bool,
    pub opening: bool,
    pub shake: f32,
    pub fire_timer: f32,
    pub burst_left: u8,
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    pos: Vec2,
    z: f32,
    reversed: bool,
) {
    commands.spawn((
        Sprite {
            image: sprites.wall_of_guns.clone(),
            custom_size: Some(Vec2::new(56.0, 28.0)),
            flip_x: reversed,
            ..default()
        },
        Transform::from_xyz(pos.x, pos.y + 8.0, z),
        WallOfGunsTurret {
            hp: 26,
            destroyed: false,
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

    if let Some(hf) = hero.feet() {
        for (mut tur, mut ttf, _) in &mut turrets {
            if tur.destroyed {
                continue;
            }
            let pos = ttf.translation.truncate();
            let d = hf - pos;
            if !tur.opened && !tur.opening && d.x.abs() <= 190.0 && d.y.abs() <= 130.0 {
                tur.opening = true;
                tur.shake = 0.28;
                emit_sfx(&mut io.sfx, Sfx::TargetLock);
            }
            if tur.opening {
                if tur.shake > 0.0 {
                    tur.shake -= dt;
                    ttf.translation.x += (tur.shake * 80.0).sin() * 0.6;
                } else {
                    tur.open_y = (tur.open_y + 120.0 * dt).min(16.0);
                    ttf.translation.y = tur.base_y + tur.open_y;
                    if tur.open_y >= 16.0 {
                        tur.opening = false;
                        tur.opened = true;
                    }
                }
            }
            if tur.opened && d.x.abs() <= 230.0 && d.y.abs() <= 150.0 {
                tur.fire_timer -= dt;
                if tur.fire_timer <= 0.0 {
                    if tur.burst_left == 0 {
                        tur.burst_left = 3;
                    }
                    tur.burst_left -= 1;
                    tur.fire_timer = if tur.burst_left > 0 { 0.14 } else { 1.45 };
                    let dir = d.normalize_or_zero();
                    let muzzle = pos + dir * 20.0;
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
}
