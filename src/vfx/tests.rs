use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;

use super::*;
use crate::cutscene::CutsceneState;
use crate::gore::RED;
use crate::level::BiomeTheme;
use crate::parallax::ParallaxCamera;
use crate::player::Bullet;

use std::time::Duration;

fn test_sprites() -> VfxSprites {
    VfxSprites::default()
}

#[test]
fn camera_shake_adds_trauma_and_decays_to_zero() {
    let mut shake = CameraShake::default();
    shake.add(0.8);
    let first = shake.step(1.0 / 60.0);
    assert!(
        first.length() > 0.5,
        "shake produces visible offset: {first:?}"
    );
    for _ in 0..60 {
        shake.step(1.0 / 60.0);
    }
    assert_eq!(shake.trauma, 0.0);
    assert_eq!(shake.step(1.0 / 60.0), Vec2::ZERO);
}

/// Spawns one dust event and returns the app after its first frame.
fn dust_app(ev: VfxEvent) -> App {
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(test_sprites());
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            spawn_vfx,
            update_vfx,
        )
            .chain(),
    );
    app.world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .write(ev);
    app.update();
    app
}

fn dust_sprite(app: &mut App) -> Option<(Sprite, Vec3)> {
    let mut q = app
        .world_mut()
        .query_filtered::<(&Sprite, &Transform), With<AnimatedVfx>>();
    q.iter(app.world())
        .next()
        .map(|(s, tf)| (s.clone(), tf.translation))
}

#[test]
fn dust_uses_the_prefab_cells_offsets_and_lifetimes() {
    let feet = Vec2::new(100.0, 8.0);
    // (kind, cell side, prefab offset y, frames x rate)
    for (kind, side, offset_y, life) in [
        (DustKind::Foot, 8.0, 0.0, 8.0 * 0.0334),
        (DustKind::Jump, 16.0, 8.0, 8.0 * 0.045),
        (DustKind::Land, 32.0, 16.0, 12.0 * 0.033),
        (DustKind::Dash, 32.0, 16.0, 12.0 * 0.0334),
    ] {
        let mut app = dust_app(VfxEvent::Dust {
            kind,
            pos: feet,
            vel: Vec2::ZERO,
            flip: true,
            bloody: false,
        });
        let (sprite, pos) = dust_sprite(&mut app).expect("dust sprite");
        assert_eq!(sprite.custom_size, Some(Vec2::splat(side)), "{kind:?}");
        assert_eq!(pos.truncate(), feet + Vec2::new(0.0, offset_y), "{kind:?}");
        assert!(sprite.flip_x);
        // The blocks hide the dust below their top edge.
        assert!(pos.z < crate::terrain::Z_TERRAIN && pos.z > crate::terrain::Z_BACKWALL);
        let steps = (life * 60.0) as usize;
        for _ in 0..steps - 2 {
            app.update();
        }
        assert!(dust_sprite(&mut app).is_some(), "{kind:?} ended early");
        for _ in 0..4 {
            app.update();
        }
        assert!(dust_sprite(&mut app).is_none(), "{kind:?} stays");
    }
}

#[test]
fn the_air_dash_poof_turns_with_its_drift() {
    // `CreateAirDashPoofEffect`: (velocity, flip, quarter turns).
    for (vel, flip, turns) in [
        (Vec2::new(100.0, 0.0), false, 0.0),
        (Vec2::new(-100.0, 0.0), true, 0.0),
        (Vec2::new(0.0, -100.0), false, 1.0),
    ] {
        let mut app = dust_app(VfxEvent::AirDashPoof {
            pos: Vec2::ZERO,
            vel,
        });
        let mut q = app
            .world_mut()
            .query_filtered::<&Transform, With<AnimatedVfx>>();
        let angle = q
            .single(app.world())
            .unwrap()
            .rotation
            .to_euler(EulerRot::ZYX);
        assert!((angle.0 - turns * FRAC_PI_2).abs() < 0.001);
        let (sprite, _) = dust_sprite(&mut app).unwrap();
        assert_eq!(sprite.flip_x, flip);
        assert_eq!(sprite.custom_size, Some(Vec2::splat(32.0)));
        // 9 frames of 0.0334 s with the drag of a `Puff`.
        let mut last = Vec3::ZERO;
        let mut frames = 1;
        while let Some((_, at)) = dust_sprite(&mut app) {
            last = at;
            frames += 1;
            app.update();
        }
        assert!((18..=20).contains(&frames), "{frames} frames");
        let drift = last.truncate().dot(vel.normalize());
        assert!((5.5..7.5).contains(&drift), "{drift} px");
    }
}

#[test]
fn dust_has_the_prefab_tint_and_turns_red_for_skinless_mooks() {
    for (bloody, rest) in [(false, 1.732), (true, 0.0)] {
        let mut app = dust_app(foot_dust(Vec2::ZERO, Vec2::ZERO, bloody));
        let c = dust_sprite(&mut app).unwrap().0.color.to_srgba();
        // The shader doubles `_TintColor` = (0.866, 0.866, 0.866, 0.3176).
        assert!((c.red - 1.732).abs() < 0.001, "{c:?}");
        assert!((c.green - rest).abs() < 0.001 && (c.blue - rest).abs() < 0.001);
        assert!((c.alpha - 0.635).abs() < 0.001, "{c:?}");
    }
}

#[test]
fn sweat_flies_up_and_falls_with_the_drip_gravity() {
    let feet = Vec2::new(100.0, 8.0);
    for _ in 0..8 {
        let mut app = dust_app(VfxEvent::Sweat {
            pos: feet + Vec2::new(0.0, 10.0),
            vel: Vec2::new(100.0, 0.0),
        });
        let mut q = app
            .world_mut()
            .query::<(&DebrisParticle, &Transform, &Sprite)>();
        let (drop, tf, sprite) = q.single(app.world()).unwrap();
        let size = sprite.custom_size.unwrap();
        assert!((1.0..=1.2).contains(&size.x) && size.x == size.y);
        assert_eq!(sprite.color, Color::WHITE);
        assert!((1.0..=2.0).contains(&drop.max_life), "{}", drop.max_life);
        // `CreateSweatParticle`: 70 % of the bro's speed, +60 up, and a
        // random part of 60 and 30 px/s; 400 px/s2 pull it down.
        assert!((10.0..=130.0).contains(&drop.vel.x), "{}", drop.vel);
        let fall = 400.0 / 60.0;
        assert!((30.0 - fall..=90.0 - fall).contains(&drop.vel.y));
        let off = tf.translation.truncate() - feet;
        assert!(off.x.abs() <= 6.0 + 3.0 && (off.y - 10.0).abs() <= 4.0 + 2.0);
    }
}

#[test]
fn stride_dust_is_blown_back_and_soon_stops() {
    let mut app = dust_app(run_dust(Vec2::ZERO, 1.0, false));
    for _ in 0..13 {
        app.update();
    }
    // `Puff.velocity` decays with 15/s: 60.5 px/s carries it about 4 px.
    let x = dust_sprite(&mut app).unwrap().1.x;
    assert!((-4.8..-3.5).contains(&x), "x={x}");
}

#[test]
fn barrel_sparks_flame_and_ceiling_debris_spawn_and_decay() {
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(test_sprites());
    app.insert_resource(CameraShake::default());
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            spawn_vfx,
            update_vfx,
        )
            .chain(),
    );
    {
        let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        msgs.write(VfxEvent::Explosion {
            pos: Vec2::new(60.0, 60.0),
            radius: 56.0,
        });
        msgs.write(VfxEvent::FlamePuff {
            pos: Vec2::new(20.0, 20.0),
        });
        msgs.write(VfxEvent::BarrelSparks {
            pos: Vec2::new(40.0, 20.0),
        });
        msgs.write(VfxEvent::CeilingDebris {
            pos: Vec2::new(80.0, 90.0),
            stone: true,
        });
    }
    app.update();
    assert!(
        app.world_mut()
            .query::<&AnimatedVfx>()
            .iter(app.world())
            .count()
            >= 8
    );
    assert!(
        app.world_mut()
            .query::<&DebrisParticle>()
            .iter(app.world())
            .count()
            >= 10
    );
}

#[test]
fn explosion_blood_and_alert_vfx_spawn_and_expire_cleanly() {
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(test_sprites());
    app.insert_resource(CameraShake::default());
    app.add_systems(
        Update,
        (
            |mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            },
            spawn_vfx,
            update_vfx,
        )
            .chain(),
    );
    {
        let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        msgs.write(VfxEvent::Explosion {
            pos: Vec2::new(100.0, 100.0),
            radius: 48.0,
        });
        msgs.write(VfxEvent::BloodBurst {
            pos: Vec2::new(120.0, 100.0),
            count: 6,
            big: false,
        });
        msgs.write(VfxEvent::AlertBubble {
            pos: Vec2::new(140.0, 128.0),
        });
        msgs.write(VfxEvent::MuzzleFlash {
            pos: Vec2::new(80.0, 100.0),
            facing: 1.0,
        });
    }
    app.update();
    let anim_count = app
        .world_mut()
        .query::<&AnimatedVfx>()
        .iter(app.world())
        .count();
    let debris_count = app
        .world_mut()
        .query::<&DebrisParticle>()
        .iter(app.world())
        .count();
    assert!(
        anim_count >= 10,
        "spawned fireballs, smoke, blood, alert, flash ({anim_count})"
    );
    assert!(
        debris_count >= 15,
        "spawned shrapnel, blood drops, gibs ({debris_count})"
    );
    assert!(app.world().resource::<CameraShake>().trauma > 0.5);

    // Advance 2.5 s so every animated VFX and particle finishes and despawns.
    for _ in 0..160 {
        app.update();
    }
    assert_eq!(
        app.world_mut()
            .query::<&AnimatedVfx>()
            .iter(app.world())
            .count(),
        0
    );
    assert_eq!(
        app.world_mut()
            .query::<&DebrisParticle>()
            .iter(app.world())
            .count(),
        0
    );
}

#[test]
fn gib_splat_and_blood_drop_spawn_flesh_and_blood_particles() {
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(test_sprites());
    app.insert_resource(CameraShake::default());
    app.add_systems(Update, spawn_vfx);
    {
        let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        msgs.write(VfxEvent::GibSplat {
            pos: Vec2::new(64.0, 32.0),
            vel: Vec2::new(40.0, -380.0),
        });
        msgs.write(VfxEvent::BloodDrop {
            pos: Vec2::new(64.0, 56.0),
            vel: Vec2::new(10.0, -100.0),
        });
        msgs.write(VfxEvent::BloodBurst {
            pos: Vec2::new(64.0, 32.0),
            count: 0,
            big: false,
        });
    }
    app.update();
    let mut sheets = app
        .world_mut()
        .query_filtered::<&Sprite, With<AnimatedVfx>>();
    let tints: Vec<_> = sheets.iter(app.world()).map(|s| s.color).collect();
    assert_eq!(tints, [RED, RED], "the gray blood sheet is tinted");
    assert_eq!(
        app.world_mut()
            .query::<&DebrisParticle>()
            .iter(app.world())
            .count(),
        31,
        "GibSplat (8 flesh gibs + 18 blood drops) + 1 BloodDrop + 4 gibs of BloodBurst"
    );
}

#[test]
fn noisy_cricket_vfx_spawns_cyan_beam_plasma_ball_and_blue_sparks() {
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(test_sprites());
    app.insert_resource(CameraShake::default());
    app.insert_resource(DistortionWaves::default());
    app.add_systems(Update, spawn_vfx);
    {
        let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        msgs.write(VfxEvent::NoisyMuzzleKick {
            pos: Vec2::new(60.0, 40.0),
            facing: 1.0,
        });
        msgs.write(VfxEvent::NoisyBeamSegment {
            pos: Vec2::new(76.0, 40.0),
            frame_time: 0.025,
        });
        msgs.write(VfxEvent::NoisyExplosion {
            pos: Vec2::new(140.0, 40.0),
            radius: 28.0,
        });
    }
    app.update();
    let anims = app
        .world_mut()
        .query::<&AnimatedVfx>()
        .iter(app.world())
        .count();
    let sparks = app
        .world_mut()
        .query::<&DebrisParticle>()
        .iter(app.world())
        .count();
    assert!(
        anims >= 13,
        "muzzle pop + beam segment + ball + wobble + 6 blue flames + 3 smoke ({anims})"
    );
    assert_eq!(
        sparks, 21,
        "5 muzzle sparks + 2 beam sparks + 14 explosion blue sparks = 21"
    );
    assert!(app.world().resource::<CameraShake>().trauma > 1.0);
    let dw = &app.world().resource::<DistortionWaves>().waves;
    assert_eq!(dw.len(), 1, "NoisyExplosion spawns Quick Distortion Wobble");
    assert!((dw[0].size - 52.0).abs() < 0.01);
    assert!((dw[0].grow_rate - 680.0).abs() < 0.01);
}

#[test]
fn distortion_wave_expands_projects_to_uv_and_fades_out() {
    use std::time::Duration;
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    let mut waves = DistortionWaves::default();
    waves.spawn_noisy_wobble(Vec2::new(100.0, 50.0));
    app.insert_resource(waves);
    app.add_systems(Update, update_distortion_waves);
    let cam = app
        .world_mut()
        .spawn((
            Camera::default(),
            ParallaxCamera,
            Transform::from_xyz(100.0, 50.0, 0.0),
            DistortionUniform::default(),
        ))
        .id();

    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(0.05));
    app.update();
    let u = app.world().get::<DistortionUniform>(cam).unwrap();
    assert!((u.waves[0].x - 0.5).abs() < 0.01, "centered u");
    assert!((u.waves[0].y - 0.5).abs() < 0.01, "centered v");
    assert!(u.waves[0].z > 0.12, "radius expanded ({})", u.waves[0].z);
    assert!(
        u.waves[0].w > 0.06,
        "lingering full-strength warp active ({})",
        u.waves[0].w
    );

    // Still clearly visible past 0.35s (authentic half-speed lingering feel!).
    for _ in 0..6 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(0.05));
        app.update();
    }
    assert!(
        app.world().get::<DistortionUniform>(cam).unwrap().waves[0].w > 0.025,
        "Quick Distortion Wobble remains clearly visible past 0.35s"
    );

    // A cutscene covers the level: its picture must not be warped, and the
    // wave goes on afterwards.
    let strength = |app: &App| app.world().get::<DistortionUniform>(cam).unwrap().waves[0].w;
    app.insert_resource(CutsceneState {
        active: true,
        ..default()
    });
    app.update();
    assert_eq!(strength(&app), 0.0);
    app.world_mut().resource_mut::<CutsceneState>().active = false;
    app.update();
    assert!(strength(&app) > 0.0);

    // After ~0.95s total the wave finishes and clears the uniform slot cleanly.
    for _ in 0..14 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(0.05));
        app.update();
    }
    let u_end = app.world().get::<DistortionUniform>(cam).unwrap();
    assert_eq!(u_end.waves[0].w, 0.0);
    assert!(app.world().resource::<DistortionWaves>().waves.is_empty());
}

#[test]
fn blast_shakes_jungle_foliage_around_trunk_root() {
    use std::time::Duration;
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.add_systems(Update, update_swaying_foliage);
    let tree = app
        .world_mut()
        .spawn((
            Transform::from_xyz(120.0, 64.0, -50.0),
            SwayingFoliage::new(Vec2::new(120.0, 64.0), Vec2::new(120.0, 16.0), -50.0),
        ))
        .id();
    app.world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .write(VfxEvent::Explosion {
            pos: Vec2::new(96.0, 24.0),
            radius: 48.0,
        });
    for _ in 0..6 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }
    let sway = app.world().get::<SwayingFoliage>(tree).unwrap();
    let tf = app.world().get::<Transform>(tree).unwrap();
    assert!(
        sway.angle < -0.05,
        "blast to the left bends tree crown to the right (angle={})",
        sway.angle
    );
    assert!(
        tf.translation.x > 120.5,
        "rotating around trunk root shifts crown x right (x={})",
        tf.translation.x
    );
}

#[test]
fn bullets_and_blasts_shed_leaves_from_tree_canopy_up_to_leaf_budget() {
    use std::time::Duration;
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(test_sprites());
    app.add_systems(Update, update_swaying_foliage);

    let tree = app
        .world_mut()
        .spawn((
            Transform::from_xyz(120.0, 64.0, -50.0),
            SwayingFoliage::with_canopy(
                Vec2::new(120.0, 64.0),
                Vec2::new(120.0, 16.0),
                -50.0,
                Vec2::new(120.0, 74.0),
                30,
                BiomeTheme::Jungle,
            ),
        ))
        .id();
    // Hell trees have 0 leaves and never shed leaves.
    let hell_tree = app
        .world_mut()
        .spawn((
            Transform::from_xyz(120.0, 64.0, -50.0),
            SwayingFoliage::with_canopy(
                Vec2::new(120.0, 64.0),
                Vec2::new(120.0, 16.0),
                -50.0,
                Vec2::new(120.0, 74.0),
                0,
                BiomeTheme::Hell,
            ),
        ))
        .id();

    // Fire a bullet through the canopy across several cooldown windows.
    let bullet = app
        .world_mut()
        .spawn((
            Transform::from_xyz(120.0, 74.0, 0.0),
            Bullet {
                vel: Vec2::new(400.0, 0.0),
                life: 1.0,
                anim_time: 0.0,
                def: crate::assets::bro_defs::BROS[0].projectile,
                pierce_left: 0,
                hit_cooldown: 0.0,
            },
        ))
        .id();
    for _ in 0..12 {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(0.7));
        app.update();
    }
    app.world_mut().despawn(bullet);

    let leaves_from_bullets = app.world_mut().query::<&Leaf>().iter(app.world()).count();
    assert!(
        leaves_from_bullets > 0,
        "bullets passing through tree canopy must shake it and shed leaves"
    );
    let sway = app.world().get::<SwayingFoliage>(tree).unwrap();
    assert!(
        sway.total_leaves < 30,
        "shedding leaves consumes tree total_leaves budget (left={})",
        sway.total_leaves
    );
    assert_eq!(
        app.world()
            .get::<SwayingFoliage>(hell_tree)
            .unwrap()
            .total_leaves,
        0
    );

    // Nearby explosion also sheds leaves from remaining budget.
    let before = leaves_from_bullets;
    app.world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .write(VfxEvent::Explosion {
            pos: Vec2::new(108.0, 20.0),
            radius: 48.0,
        });
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(1.0 / 60.0));
    app.update();
    let after = app.world_mut().query::<&Leaf>().iter(app.world()).count();
    assert!(
        after > before,
        "explosion near tree must shed additional leaves ({before} -> {after})"
    );
}

#[test]
fn explosion_and_block_collapse_emit_original_particle_density_and_plumes() {
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(Time::<()>::default());
    app.insert_resource(test_sprites());
    app.insert_resource(CameraShake::default());
    app.add_systems(Update, (spawn_vfx, update_vfx).chain());

    {
        let mut msgs = app.world_mut().resource_mut::<Messages<VfxEvent>>();
        msgs.write(VfxEvent::Explosion {
            pos: Vec2::new(100.0, 100.0),
            radius: 48.0,
        });
        msgs.write(VfxEvent::BlockDestroyed {
            pos: Vec2::new(116.0, 100.0),
            kind: BlockDebrisKind::Dirt,
            blast_origin: Vec2::new(100.0, 100.0),
        });
        msgs.write(VfxEvent::BlockDestroyed {
            pos: Vec2::new(132.0, 100.0),
            kind: BlockDebrisKind::Wood,
            blast_origin: Vec2::new(100.0, 100.0),
        });
        msgs.write(VfxEvent::CeilingDebris {
            pos: Vec2::new(116.0, 116.0),
            stone: false,
        });
    }
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(1.0 / 60.0));
    app.update();

    // 55 sparks + 3 plumes + 14 chunks + 25 dirt + 24 wood + 20 ceiling = 141 debris!
    let debris_count = app
        .world_mut()
        .query::<&DebrisParticle>()
        .iter(app.world())
        .count();
    assert!(
        debris_count >= 135,
        "explosion + per-tile destruction + ceiling crumble should emit >= 135 particles, got {debris_count}"
    );
    let plume_count = app
        .world_mut()
        .query::<&PlumeTrail>()
        .iter(app.world())
        .count();
    assert_eq!(
        plume_count, 3,
        "large explosion launches 3 smoke-plume trails"
    );

    // Advance two frames -> PlumeTrail emits 4x4 GridSheet PlumePuffAnim puffs!
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(0.03));
    app.update();
    let grid_puffs = app
        .world_mut()
        .query::<&GridSheet>()
        .iter(app.world())
        .count();
    assert!(
        grid_puffs >= 3,
        "arcing plumes should trail 4x4 PlumePuffAnim clouds, got {grid_puffs}"
    );
}

#[test]
fn the_flame_of_a_soul_burns_behind_it_and_rises_slowly() {
    let mut app = App::new();
    app.add_message::<VfxEvent>();
    app.insert_resource(test_sprites());
    app.add_systems(Update, spawn_vfx);
    let pos = Vec2::new(40.0, 50.0);
    app.world_mut()
        .resource_mut::<Messages<VfxEvent>>()
        .write(VfxEvent::BackFlame { pos });
    app.update();

    let mut flames = app.world_mut().query::<(&Transform, &AnimatedVfx)>();
    let (tf, flame) = flames.single(app.world()).expect("one flame");
    assert_eq!(tf.translation.truncate(), pos);
    assert!(tf.translation.z < crate::doodads::Z_ENEMY - 0.3);
    assert!(tf.translation.z > crate::doodads::Z_DOODAD + 1.0);
    let life = flame.frame_time * flame.frames as f32;
    assert!((0.5..=0.7).contains(&life), "life {life}");
    // An acceleration of 35 px/s² from rest.
    let rise = flame.vel.y * life;
    assert!((4.0..=9.0).contains(&rise), "rise {rise}");
}

/// `level_megasatan` has blocks of the aliens, too.
#[test]
fn spores_drift_only_among_aliens() {
    use crate::level::{LevelData, LevelMeta};
    for (theme, cell, drifts) in [(0, 26, true), (4, 26, false), (4, 1, false), (2, 1, false)] {
        let mut app = App::new();
        let level = LevelData {
            width: 1,
            height: 1,
            spawn_tile: (0, 0),
            meta: LevelMeta { theme, ..default() },
            fg_lines: vec![],
            bg_lines: vec![],
            raw_terrain: vec![vec![cell]],
            raw_back: vec![vec![0]],
            doodads: vec![],
            triggers: vec![],
            ..default()
        };
        app.init_resource::<Time>()
            .insert_resource(level)
            .insert_resource(VfxSprites::default())
            .add_systems(Update, update_biome_ambience);
        app.world_mut()
            .spawn((ParallaxCamera, Transform::default()));
        app.update();
        let mut motes = app.world_mut().query::<&AnimatedVfx>();
        let count = motes.iter(app.world()).count();
        assert_eq!(count > 0, drifts, "theme {theme}, cell {cell}");
    }
}
