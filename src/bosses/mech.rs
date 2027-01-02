//! `MookArmouredGuy`: a walking machine that the hero can take from its pilot.

use bevy::prelude::*;

use super::{BossIo, GRAVITY, InteractiveSprites, ground_top_at};
use crate::audio::{Sfx, emit_sfx};
use crate::boss_strikes::Bulk;
use crate::coop::{Inputs, MAX_LOCAL_PLAYERS, PlayerSlot, all_slots, slot_of};
use crate::doodads::{
    DoodadSprites, EnemyBullet, EnemyClock, Mook, Z_ENEMY, Z_ENEMY_BULLET, feet_of, nearest,
};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox,
    UnitBlast, end_shot,
};
use crate::terrain::{TerrainGrid, move_and_collide};
use crate::vfx::{VfxEvent, emit_vfx};

pub(super) const Z_MECH: f32 = Z_ENEMY + 1.2;

/// The hijacked `MookMech` of each player.
#[derive(Resource, Default, Debug, Clone)]
pub struct PilotedMech([Pilot; MAX_LOCAL_PLAYERS]);

#[derive(Default, Debug, Clone)]
struct Pilot {
    mech: Option<Entity>,
    cooldown: f32,
}

impl PilotedMech {
    pub fn of(&self, slot: PlayerSlot) -> Option<Entity> {
        self.0[slot.index()].mech
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MechState {
    EnemyPiloted,
    Empty,
    PlayerPiloted,
    SelfDestruct,
}

/// `MookArmouredGuy` (`Mook` variation `6` / `22`): armored jetpack walking
/// mech that drops an empty hijackable shell when its enemy pilot dies, or
/// lets the hero walk, fly with jetpack, shred enemies with minigun, eject
/// (`Melee`), or trigger kamikaze self-destruct (`Special`)!
#[derive(Component, Debug, Clone)]
pub struct MookMech {
    pub state: MechState,
    pub hp: i32,
    pub vel: Vec2,
    pub grounded: bool,
    pub facing: f32,
    pub fuel: f32,
    pub fire_timer: f32,
    pub anim_timer: f32,
    pub anim_frame: usize,
    pub self_destruct_timer: f32,
    pub flash_timer: f32,
}

pub(super) fn spawn(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    grid: &TerrainGrid,
    pos: Vec2,
    z: f32,
) {
    let gy = ground_top_at(grid, pos);
    commands.spawn((
        Sprite {
            image: sprites.mook_armoured.clone(),
            rect: Some(Rect::new(0.0, 0.0, 48.0, 48.0)),
            custom_size: Some(Vec2::splat(48.0)),
            ..default()
        },
        Transform::from_xyz(pos.x, gy + 24.0, z),
        MookMech {
            state: MechState::EnemyPiloted,
            hp: 25,
            vel: Vec2::ZERO,
            grounded: true,
            facing: -1.0,
            fuel: 1.0,
            fire_timer: 0.7,
            anim_timer: 0.0,
            anim_frame: 0,
            self_destruct_timer: 0.0,
            flash_timer: 0.0,
        },
    ));
}

/// Drops an unoccupied American-painted pilotable `MookMech` from above the
/// screen (`GrenadeAirstrike.Death` when `callInMech == true`).
pub fn spawn_dropped_mech(
    commands: &mut Commands,
    sprites: Option<&InteractiveSprites>,
    x: f32,
    spawn_y: f32,
) {
    let image = sprites.map(|s| s.mook_armoured.clone()).unwrap_or_default();
    commands.spawn((
        Sprite {
            image,
            rect: Some(Rect::new(0.0, 0.0, 48.0, 48.0)),
            custom_size: Some(Vec2::splat(48.0)),
            // `MookArmouredGuy.SetAmericaMaterials`: blue-steel patriot tint.
            color: Color::srgb(0.75, 0.85, 1.0),
            ..default()
        },
        Transform::from_xyz(x, spawn_y, Z_MECH),
        MookMech {
            state: MechState::Empty,
            hp: 25,
            vel: Vec2::ZERO,
            grounded: false,
            facing: 1.0,
            fuel: 1.0,
            fire_timer: 0.0,
            anim_timer: 0.0,
            anim_frame: 0,
            self_destruct_timer: 0.0,
            flash_timer: 0.0,
        },
    ));
}

/// Steps pilotable `MookMech` (`MookArmouredGuy.cs`): enemy AI, dropping an
/// empty hijackable mech shell on pilot death, player hijack via `Melee`,
/// walking + Jetpack (`Jump`) + minigun (`Fire`), eject (`Melee`), and
/// kamikaze self-destruct (`Special`)!
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
pub fn update_pilotable_mechs(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    inputs: Inputs,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut piloted: ResMut<PilotedMech>,
    mut io: BossIo,
    mut boom_cursor: Local<bevy::ecs::message::MessageCursor<Explosion>>,
    mut player_q: Query<
        (
            Option<&PlayerSlot>,
            &mut Player,
            &mut Transform,
            &mut Visibility,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
        ),
        (Without<MookMech>, Without<Mook>, Without<Bullet>),
    >,
    mut bullets: Query<
        (Entity, &mut Bullet, &Transform),
        (Without<StrikeBox>, Without<MookMech>, Without<Mook>),
    >,
    mut mechs: Query<(Entity, &mut MookMech, &mut Transform, &mut Sprite), Without<Mook>>,
    mut mooks: Query<(Entity, &mut Mook, &Transform)>,
) {
    if clock.cutscene.is_some_and(|c| c.active) || clock.fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for pilot in &mut piloted.0 {
        pilot.cooldown = (pilot.cooldown - dt).max(0.0);
    }
    let blasts: Vec<Explosion> = boom_cursor.read(&io.booms).copied().collect();

    // Damage to EnemyPiloted / Empty mechs from player bullets & blasts.
    for (be, mut b, btf) in &mut bullets {
        let bp = btf.translation.truncate();
        let mech = mechs
            .iter_mut()
            .find(|(_, mech, mtf, _)| mech.is_hit(mtf, bp));
        if let Some((_, mut mech, ..)) = mech {
            mech.hurt(b.def.damage.max(1));
            b.pierce_left -= 1;
            if b.pierce_left <= 0 {
                end_shot(&mut commands, &mut io.sfx, &mut io.vfx, be, &b, bp);
            }
        }
    }
    for (_, mut mech, mtf, _) in &mut mechs {
        if mech.state == MechState::EnemyPiloted && mech.hp <= 0 {
            // Pilot knocked out -> Mech drops into hijackable `Empty` shell!
            mech.state = MechState::Empty;
            mech.hp = 35;
            let pos = mtf.translation.truncate();
            emit_sfx(&mut io.sfx, Sfx::MookDeath);
            emit_vfx(
                &mut io.vfx,
                VfxEvent::GibSplat {
                    pos: pos + Vec2::new(0.0, 12.0),
                    vel: Vec2::new(-mech.facing * 60.0, 140.0),
                },
            );
        }
    }
    for blast in &blasts {
        for (_, mut mech, mtf, _) in &mut mechs {
            if mech.state == MechState::EnemyPiloted
                && mtf.translation.truncate().distance(blast.pos) <= blast.radius + 20.0
            {
                mech.hp -= blast.damage.max(15);
                if mech.hp <= 0 {
                    mech.state = MechState::Empty;
                    mech.hp = 35;
                    emit_sfx(&mut io.sfx, Sfx::MookDeath);
                }
            }
        }
    }

    let mut heroes = Vec::new();
    for (slot, _, ptf, mut pvis, pintro, plife) in &mut player_q {
        if pintro.is_some_and(|i| i.pending) || plife.is_some_and(|l| l.dead) {
            continue;
        }
        let slot = slot_of(slot);
        let hero_feet = feet_of(&ptf, SPRITE_OFFSET_Y);
        heroes.push((slot, hero_feet));
        // Hijack an `Empty` mech when pressing Melee nearby!
        let pilot = &mut piloted.0[slot.index()];
        let presses = pilot.cooldown <= 0.0 && inputs.of(slot).melee_just_pressed;
        if pilot.mech.is_some() || !presses {
            continue;
        }
        for (me, mut mech, mtf, _) in &mut mechs {
            if mech.state == MechState::Empty {
                let mfeet = mtf.translation.truncate() - Vec2::new(0.0, 24.0);
                if mfeet.distance(hero_feet) <= 34.0 {
                    mech.state = MechState::PlayerPiloted;
                    *pilot = Pilot {
                        mech: Some(me),
                        cooldown: 0.25,
                    };
                    *pvis = Visibility::Hidden;
                    emit_sfx(&mut io.sfx, Sfx::Checkpoint);
                    break;
                }
            }
        }
    }

    let mech_half = Vec2::new(14.0, 22.0);
    for (me, mut mech, mut mtf, mut msp) in &mut mechs {
        let mut feet = mtf.translation.truncate() - Vec2::new(0.0, 24.0);
        match mech.state {
            MechState::EnemyPiloted => {
                let hero = nearest(heroes.iter().map(|(_, feet)| *feet), feet);
                let d = hero.map_or(Vec2::INFINITY, |hero| hero - feet);
                let alert = d.x.abs() <= 210.0 && d.y.abs() <= 110.0;
                let mut move_dir = 0.0;
                if alert {
                    if d.x.abs() > 4.0 {
                        mech.facing = d.x.signum();
                    }
                    if d.x.abs() > 92.0 {
                        move_dir = mech.facing;
                    }
                    mech.fire_timer -= dt;
                    if mech.fire_timer <= 0.0 {
                        mech.fire_timer = 0.11;
                        let muzzle = feet + Vec2::new(mech.facing * 20.0, 22.0);
                        let img = doodad_sprites
                            .as_deref()
                            .map(|s| s.bullet.clone())
                            .unwrap_or_default();
                        commands.spawn((
                            EnemyBullet {
                                vel: Vec2::new(
                                    mech.facing * 360.0,
                                    (mech.anim_timer * 31.0).sin() * 18.0,
                                ),
                                life: 1.0,
                            },
                            Sprite {
                                image: img,
                                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                                custom_size: Some(Vec2::splat(13.0)),
                                color: Color::srgb(1.0, 0.72, 0.25),
                                ..default()
                            },
                            Transform::from_xyz(muzzle.x, muzzle.y, Z_ENEMY_BULLET),
                        ));
                        emit_sfx(&mut io.sfx, Sfx::Rifle);
                    }
                }
                mech.vel.x = move_dir * 42.0;
                mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                msp.color = Color::WHITE;
            }
            MechState::Empty => {
                mech.vel.x *= (1.0 - dt * 10.0).max(0.0);
                mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                // Subtle golden pulse indicating hijackable Mech!
                mech.flash_timer += dt;
                let g = 0.85 + (mech.flash_timer * 6.0).sin() * 0.15;
                msp.color = Color::srgb(1.0, g, 0.65);
            }
            MechState::PlayerPiloted => {
                let slot = all_slots().find(|slot| piloted.of(*slot) == Some(me));
                let slot = slot.unwrap_or_default();
                let pilot = &mut piloted.0[slot.index()];
                let hero = (player_q.iter_mut())
                    .find(|(of, ..)| slot_of(*of) == slot)
                    .filter(|_| heroes.iter().any(|(living, _)| *living == slot));
                let Some((_, mut player, mut ptf, mut pvis, ..)) = hero else {
                    mech.state = MechState::Empty;
                    pilot.mech = None;
                    continue;
                };
                let inp = inputs.of(slot);
                if inp.move_x.abs() > 0.1 {
                    mech.facing = inp.move_x.signum();
                }
                mech.vel.x = inp.move_x * 115.0;
                // Hold Jump -> Jetpack (`jetPackForce = 1200`, `jetPackFuelConsumption = 0.2`).
                if inp.jump_held && mech.fuel > 0.0 {
                    mech.vel.y = (mech.vel.y + 1200.0 * dt).min(210.0);
                    mech.fuel = (mech.fuel - 0.35 * dt).max(0.0);
                    mech.grounded = false;
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::FlamePuff {
                            pos: feet + Vec2::new(-mech.facing * 8.0, 6.0),
                        },
                    );
                } else {
                    mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                    if mech.grounded {
                        mech.fuel = (mech.fuel + 0.65 * dt).min(1.0);
                    }
                }
                // Fire -> heavy Mech minigun!
                mech.fire_timer = (mech.fire_timer - dt).max(0.0);
                if inp.fire_held && mech.fire_timer <= 0.0 {
                    mech.fire_timer = 0.075;
                    let muzzle = feet + Vec2::new(mech.facing * 22.0, 22.0);
                    let img = doodad_sprites
                        .as_deref()
                        .map(|s| s.bullet.clone())
                        .unwrap_or_default();
                    let mut def = crate::assets::bro_defs::BROS[0].projectile;
                    def.damage = 4;
                    def.life = 0.45;
                    commands.spawn((
                        Bullet {
                            vel: Vec2::new(
                                mech.facing * 480.0,
                                (mech.anim_timer * 41.0).sin() * 20.0,
                            ),
                            life: 0.45,
                            anim_time: 0.0,
                            def,
                            pierce_left: 1,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                            custom_size: Some(Vec2::splat(14.0)),
                            color: Color::srgb(1.0, 0.90, 0.35),
                            flip_x: mech.facing < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(muzzle.x, muzzle.y, Z_MECH + 0.5),
                    ));
                    emit_sfx(&mut io.sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut io.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: muzzle,
                            facing: mech.facing,
                        },
                    );
                }
                // Crush enemy Mooks walked over by the piloted Mech!
                for (mke, mut mk, mktf) in &mut mooks {
                    if mk.alive
                        && mktf
                            .translation
                            .truncate()
                            .distance(feet + Vec2::new(0.0, 16.0))
                            <= 24.0
                    {
                        mk.alive = false;
                        let pos = mktf.translation.truncate();
                        commands.entity(mke).try_despawn();
                        commands.entity(mk.gun).try_despawn();
                        emit_sfx(&mut io.sfx, Sfx::GibSplat);
                        emit_vfx(&mut io.vfx, VfxEvent::GibSplat { pos, vel: mech.vel });
                    }
                }
                // Eject (`Melee`) or Kamikaze Self-Destruct (`Special`)!
                if pilot.cooldown <= 0.0 && (inp.melee_just_pressed || inp.special_just_pressed) {
                    let kamikaze = inp.special_just_pressed;
                    mech.state = if kamikaze {
                        mech.self_destruct_timer = 1.15;
                        MechState::SelfDestruct
                    } else {
                        MechState::Empty
                    };
                    *pilot = Pilot {
                        mech: None,
                        cooldown: 0.30,
                    };
                    *pvis = Visibility::Inherited;
                    ptf.translation.x = feet.x;
                    ptf.translation.y = feet.y + 32.0 + SPRITE_OFFSET_Y;
                    player.vel = Vec2::new(-mech.facing * 50.0, 185.0);
                    player.grounded = false;
                    emit_sfx(&mut io.sfx, Sfx::Jump);
                    if kamikaze {
                        emit_sfx(&mut io.sfx, Sfx::TargetBeep);
                    }
                } else {
                    // Keep hidden hero glued to Mech so camera follows smoothly.
                    ptf.translation.x = feet.x;
                    ptf.translation.y = feet.y + 16.0 + SPRITE_OFFSET_Y;
                    player.vel = Vec2::ZERO;
                    player.grounded = mech.grounded;
                    *pvis = Visibility::Hidden;
                }
                msp.color = Color::srgb(0.95, 1.0, 0.95);
            }
            MechState::SelfDestruct => {
                mech.self_destruct_timer -= dt;
                mech.flash_timer += dt;
                mech.vel.x = mech.facing * 155.0;
                mech.vel.y = (mech.vel.y - GRAVITY * dt).max(-420.0);
                msp.color = if ((mech.flash_timer * 18.0) as i32) % 2 == 0 {
                    Color::srgb(1.0, 0.25, 0.20)
                } else {
                    Color::WHITE
                };
                if mech.self_destruct_timer <= 0.0 {
                    let pos = feet + Vec2::new(0.0, 6.0);
                    let units = UnitBlast::new(72.0, 32.0, 200.0, 150.0);
                    commands.entity(me).try_despawn();
                    io.booms.write(Explosion {
                        pos,
                        radius: 72.0,
                        damage: 20,
                        units,
                        ..default()
                    });
                    if let Some(booms) = io.enemy_booms.as_deref_mut() {
                        booms.write(EnemyExplosion {
                            pos,
                            radius: units.kill,
                            damage: 20,
                        });
                    }
                    emit_sfx(&mut io.sfx, Sfx::Explosion);
                    emit_vfx(&mut io.vfx, VfxEvent::Explosion { pos, radius: 72.0 });
                    emit_vfx(&mut io.vfx, VfxEvent::HotFlash { pos, strength: 0.4 });
                    continue;
                }
            }
        }

        let (moved, hit_x, hit_y) = move_and_collide(&io.grid, feet, mech_half, mech.vel * dt);
        if hit_x {
            mech.vel.x = 0.0;
        }
        if hit_y {
            if mech.vel.y < 0.0 {
                mech.grounded = true;
            }
            mech.vel.y = 0.0;
        } else {
            mech.grounded = false;
        }
        feet = moved;
        mtf.translation.x = feet.x;
        mtf.translation.y = feet.y + 24.0;
        msp.flip_x = mech.facing < 0.0;

        mech.anim_timer += dt;
        let moving = mech.vel.x.abs() > 8.0;
        if moving {
            if mech.anim_timer >= 0.08 {
                mech.anim_timer = 0.0;
                mech.anim_frame = (mech.anim_frame + 1) % 6;
            }
        } else {
            mech.anim_frame = 0;
        }
        let row = if !mech.grounded {
            2
        } else if moving {
            1
        } else {
            0
        };
        msp.rect = Some(Rect::new(
            mech.anim_frame as f32 * 48.0,
            row as f32 * 48.0,
            (mech.anim_frame + 1) as f32 * 48.0,
            (row + 1) as f32 * 48.0,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{flat_grid, test_player};
    use super::*;
    use crate::input::PlayerInput;
    use std::time::Duration;

    #[test]
    fn pilotable_mech_hijack_jetpack_minigun_and_self_destruct() {
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<EnemyExplosion>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(flat_grid());
        app.insert_resource(PilotedMech::default());
        app.insert_resource(PlayerInput::default());
        app.add_systems(
            Update,
            (
                |mut t: ResMut<Time>| t.advance_by(Duration::from_secs_f64(1.0 / 60.0)),
                update_pilotable_mechs,
            )
                .chain(),
        );
        let mech = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(140.0, 40.0 + 24.0, Z_MECH),
                MookMech {
                    state: MechState::Empty,
                    hp: 35,
                    vel: Vec2::ZERO,
                    grounded: true,
                    facing: 1.0,
                    fuel: 1.0,
                    fire_timer: 0.0,
                    anim_timer: 0.0,
                    anim_frame: 0,
                    self_destruct_timer: 0.0,
                    flash_timer: 0.0,
                },
            ))
            .id();
        let player = app
            .world_mut()
            .spawn(test_player(Vec2::new(136.0, 40.0)))
            .id();

        // 1) Press Melee -> hijack Empty Mech!
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .melee_just_pressed = true;
        app.update();
        assert_eq!(
            app.world().resource::<PilotedMech>().of(PlayerSlot::P1),
            Some(mech)
        );
        assert_eq!(
            app.world().entity(mech).get::<MookMech>().unwrap().state,
            MechState::PlayerPiloted
        );

        // 2) Hold Jump + Fire -> Jetpack lifts Mech & fires minigun bullets!
        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.melee_just_pressed = false;
            inp.jump_held = true;
            inp.fire_held = true;
        }
        for _ in 0..20 {
            app.update();
        }
        let my = app
            .world()
            .entity(mech)
            .get::<Transform>()
            .unwrap()
            .translation
            .y;
        assert!(my > 70.0, "mech jetpack should lift off ground, y={my}");
        assert!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count() >= 2,
            "piloted mech should fire minigun rounds"
        );

        // 3) Press Special -> eject hero & arm kamikaze self-destruct!
        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.jump_held = false;
            inp.fire_held = false;
            inp.special_just_pressed = true;
        }
        app.update();
        assert_eq!(
            app.world().resource::<PilotedMech>().of(PlayerSlot::P1),
            None
        );
        assert_eq!(
            *app.world().entity(player).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );
        assert_eq!(
            app.world().entity(mech).get::<MookMech>().unwrap().state,
            MechState::SelfDestruct
        );
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .special_just_pressed = false;
        let mut blasts = vec![];
        let mut kills = vec![];
        for _ in 0..85 {
            app.update();
            let world = app.world_mut();
            blasts.extend(world.resource_mut::<Messages<Explosion>>().drain());
            kills.extend(world.resource_mut::<Messages<EnemyExplosion>>().drain());
        }
        assert!(
            app.world().get_entity(mech).is_err(),
            "self-destructing mech should detonate and despawn"
        );
        let ([blast], [kill]) = (&blasts[..], &kills[..]) else {
            panic!("{blasts:?} {kills:?}");
        };
        assert_eq!(blast.units, UnitBlast::new(72.0, 32.0, 200.0, 150.0));
        assert_eq!((blast.damage, kill.damage), (20, 20));
        assert_eq!((kill.pos, kill.radius), (blast.pos, 32.0));
        assert_eq!(blast.pos.y, 46.0);
    }
}
