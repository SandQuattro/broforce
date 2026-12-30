use std::time::Duration;

use bevy::prelude::*;

use crate::assets::local_assets_dir;
use crate::audio::{MusicState, MusicTrack, update_music};
use crate::boomer::{Vomit, fly_vomit};
use crate::boss_cutscene::{self, BossCard, start_boss_cutscene, update_boss_cutscene};
use crate::bosses::{
    AlienGiantBossSandworm, AlienGiantSandWorm, GIANT_BOSS_MAX_HP, InteractiveSprites,
    spawn_interactive_and_bosses, strike_giant_boss_worms, update_giant_boss_worms,
    update_giant_sandworms,
};
use crate::cutscene::{CutsceneQueue, CutsceneState};
use crate::doodads::DoodadSprites;
use crate::enemies::{EnemyRocket, update_rockets};
use crate::extraction::{ExtractionPhase, ExtractionState, update_extraction};
use crate::flow::MissionFail;
use crate::health_bar::{HealthBar, update_health_bar};
use crate::input::PlayerInput;
use crate::level::{
    CAMPAIGN_MISSIONS, LevelData, TriggerActionDef, TriggerKind, load_mission_level,
};
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Action, EnemyExplosion, Explosion, Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y,
};
use crate::terrain::{TerrainDirty, TerrainGrid, TerrainHealth};
use crate::triggers::{LevelCue, TriggerRuntime, update_triggers};

fn mission_index(id: &str) -> usize {
    CAMPAIGN_MISSIONS
        .iter()
        .position(|m| m.id == id)
        .unwrap_or_else(|| panic!("missing campaign mission {id}"))
}

fn spawn_hero_at(world: &mut World, feet: Vec2) -> Entity {
    world
        .spawn((
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, 0.0),
            Visibility::Inherited,
            PlayerIntro { pending: false },
            PlayerLife::default(),
            Player {
                spawn: feet,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: 0.0667,
                coyote: 0.0,
                jump_buffer: 0.0,
                jump_hold: 0.0,
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 6,
                using_special: false,
                special_thrown: false,
            },
        ))
        .id()
}

fn setup_level_app(level: LevelData) -> App {
    let grid = TerrainGrid::from_level(&level);
    let terrain_hp = TerrainHealth::from_grid(&grid);
    let mut app = App::new();
    app.insert_resource(Time::<()>::default());
    app.init_resource::<CutsceneState>();
    app.init_resource::<CutsceneQueue>();
    app.init_resource::<MissionFail>();
    app.init_resource::<ExtractionState>();
    app.init_resource::<TriggerRuntime>();
    app.init_resource::<TerrainDirty>();
    app.init_resource::<InteractiveSprites>();
    app.init_resource::<DoodadSprites>();
    app.add_message::<Explosion>();
    app.add_message::<EnemyExplosion>();
    app.add_message::<LevelCue>();
    app.insert_resource(level);
    app.insert_resource(grid);
    app.insert_resource(terrain_hp);

    // Spawn all level bosses via the real `spawn_interactive_and_bosses`.
    let level_clone = app.world().resource::<LevelData>().clone();
    let grid_clone = app.world().resource::<TerrainGrid>().clone();
    let inter_clone = app.world().resource::<InteractiveSprites>().clone();
    {
        let mut commands = app.world_mut().commands();
        spawn_interactive_and_bosses(&mut commands, &inter_clone, &grid_clone, &level_clone);
    }
    app.world_mut().flush();
    app
}

fn step_dt(app: &mut App, dt: f32) {
    app.world_mut()
        .resource_mut::<Time>()
        .advance_by(Duration::from_secs_f32(dt));
    app.update();
}

#[test]
fn hawaii_missions_4_and_5_load_with_expected_meta_doodads_and_triggers() {
    let root = local_assets_dir();
    if !root.join("levels/level_hi_worm_diving.full").exists()
        || !root.join("levels/level_hi_worm_boss.full").exists()
    {
        return;
    }

    let diving = load_mission_level(&root, mission_index("level_hi_worm_diving"));
    assert_eq!((diving.width, diving.height), (241, 32));
    assert_eq!(diving.meta.theme, 0);
    assert_eq!(diving.meta.weather, 7);
    assert_eq!(diving.meta.music, 9);
    assert_eq!(diving.meta.spawn_mode, 1);
    assert!(
        diving
            .doodads
            .iter()
            .any(|d| d.dtype == 44 && d.variation == 3),
        "Worm Diving must place AlienGiantSandWorm var 3"
    );
    let call_actions: Vec<_> = diving
        .triggers
        .iter()
        .flat_map(|t| &t.actions)
        .filter(|a| matches!(a, TriggerActionDef::CallSandworm { .. }))
        .collect();
    assert!(
        call_actions.len() >= 10,
        "Worm Diving must emit CallSandworm triggers from QuickTriggerAliens vars 3 & 4, got {}",
        call_actions.len()
    );
    assert!(
        diving.triggers.iter().any(|t| t.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 17,
                    cutscene: 8,
                    ..
                }
            )
        })),
        "Worm Diving must contain LevelEvent(17, 8) for BossPulseType.Alien"
    );

    let boss = load_mission_level(&root, mission_index("level_hi_worm_boss"));
    assert_eq!((boss.width, boss.height), (200, 32));
    assert_eq!(boss.meta.theme, 3);
    assert_eq!(boss.meta.weather, 7);
    assert_eq!(boss.meta.music, 6);
    assert_eq!(boss.meta.spawn_mode, 1);
    assert!(
        boss.doodads
            .iter()
            .any(|d| d.dtype == 44 && d.variation == 4),
        "Worm Boss Big must place AlienGiantSandWorm var 4"
    );
    assert!(
        boss.doodads
            .iter()
            .any(|d| d.dtype == 44 && d.variation == 5 && (d.x, d.y) == (184, 20)),
        "Worm Boss Big must place AlienGiantBossSandworm var 5 at (184, 20)"
    );
    assert!(
        boss.triggers.iter().any(|t| {
            matches!(&t.kind, TriggerKind::Entity(cells) if cells.contains(&(184, 20)))
                && t.actions.iter().any(|a| {
                    matches!(
                        a,
                        TriggerActionDef::LevelEvent {
                            action_type: 0,
                            delay,
                            ..
                        } if (*delay - 3.0).abs() < 0.01
                    )
                })
        }),
        "Worm Boss Big must have Entity trigger on (184, 20) firing LevelEndSuccess after 3.0s"
    );
    assert!(
        boss.triggers.iter().any(|t| t.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 10,
                    delay,
                    ..
                } if (*delay - 7.0).abs() < 0.01
            )
        })),
        "Worm Boss Big must fire ShowHealthBar (10) at delay 7.0s"
    );
    assert!(
        boss.triggers.iter().any(|t| t.actions.iter().any(|a| {
            matches!(
                a,
                TriggerActionDef::LevelEvent {
                    action_type: 2,
                    cutscene: 100,
                    ..
                }
            )
        })),
        "Worm Boss Big must trigger Cutscene 100 (CutsceneAlienWurm)"
    );
}

#[test]
fn call_sandworm_trigger_repositions_giant_worm_along_arc_and_carves_terrain() {
    let root = local_assets_dir();
    if !root.join("levels/level_hi_worm_diving.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_hi_worm_diving"));
    let mut app = setup_level_app(level);
    app.add_systems(Update, (update_triggers, update_giant_sandworms).chain());

    // Place hero and camera on CallSandwormTriggerObjectRight at (70, 11) (dir = 5 -> arc_direction = +1).
    let trigger_pos = Vec2::new(70.0 * TILE, 11.0 * TILE);
    spawn_hero_at(app.world_mut(), trigger_pos);
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(trigger_pos.x, trigger_pos.y, 0.0),
    ));

    let solid_before: usize = app
        .world()
        .resource::<TerrainGrid>()
        .cells
        .iter()
        .flatten()
        .filter(|&&c| c != 0)
        .count();

    // First couple of frames trigger CallSandworm and reposition the worm to (70, 11) with dir = +1.
    for _ in 0..5 {
        step_dt(&mut app, 1.0 / 60.0);
    }
    {
        let mut q = app.world_mut().query::<&AlienGiantSandWorm>();
        let worm = q.single(app.world()).expect("giant sandworm spawned");
        assert!(worm.activated, "CallSandworm must activate the giant worm");
        assert_eq!(
            worm.arc_direction, 1,
            "CallSandworm dir=5 (Right) must flip sandwormArcDirection to +1"
        );
    }

    // Run ~3 seconds so the worm tunnels up, arcs over, and carves terrain.
    for _ in 0..180 {
        step_dt(&mut app, 1.0 / 30.0);
    }

    let solid_after: usize = app
        .world()
        .resource::<TerrainGrid>()
        .cells
        .iter()
        .flatten()
        .filter(|&&c| c != 0)
        .count();
    assert!(
        solid_after < solid_before,
        "AlienGiantSandWorm must carve solid terrain along its tunnel/arc ({solid_after} vs {solid_before})"
    );
    let mut q = app.world_mut().query::<&AlienGiantSandWorm>();
    let worm = q.single(app.world()).unwrap();
    assert!(
        worm.worm_follow_counter > worm.arc_point_start as f32,
        "giant worm must advance into/past its arc (counter={}, arc_start={})",
        worm.worm_follow_counter,
        worm.arc_point_start
    );
}

#[test]
fn giant_boss_sandworm_rises_shows_health_bar_attacks_dies_and_wins_level() {
    let root = local_assets_dir();
    if !root.join("levels/level_hi_worm_boss.full").exists() {
        return;
    }
    let level = load_mission_level(&root, mission_index("level_hi_worm_boss"));
    let mut app = setup_level_app(level);
    app.add_systems(
        Update,
        (
            strike_giant_boss_worms,
            update_giant_boss_worms,
            fly_vomit,
            update_rockets,
            update_triggers,
            update_health_bar,
            update_extraction,
        )
            .chain(),
    );

    // Place hero in `Camera Boss` trigger `[160, 0]..[162, 31]` (to fire ShowHealthBar at 7.0s)
    // and camera viewing the boss at `(184, 20)`.
    let hero = spawn_hero_at(app.world_mut(), Vec2::new(161.0 * TILE, 14.0 * TILE));
    app.world_mut().spawn((
        ParallaxCamera,
        Transform::from_xyz(174.0 * TILE, 20.0 * TILE, 0.0),
    ));

    // Tick ~3.8 seconds: boss activates (0.2s delay) and rises from -64 to highest_point (464) at 170 px/s (~3.3s).
    for _ in 0..115 {
        step_dt(&mut app, 1.0 / 30.0);
    }
    {
        let mut q = app.world_mut().query::<&AlienGiantBossSandworm>();
        let boss = q.single(app.world()).expect("boss sandworm spawned");
        assert!(boss.activated, "WormBoss must activate when visible");
        assert_eq!(boss.max_hp, GIANT_BOSS_MAX_HP);
        assert!(
            boss.y >= boss.highest_point - 1.0,
            "WormBoss must rise to highest_point (y={}, highest={})",
            boss.y,
            boss.highest_point
        );
    }

    // Advance past t = 7.0s (keeping cutscene inactive so triggers keep ticking) so ShowHealthBar fires.
    let mut saw_projectile = false;
    for _ in 0..240 {
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        step_dt(&mut app, 1.0 / 30.0);
        let rockets = app
            .world_mut()
            .query::<&EnemyRocket>()
            .iter(app.world())
            .count();
        let vomits = app.world_mut().query::<&Vomit>().iter(app.world()).count();
        if rockets > 0 || vomits > 0 {
            saw_projectile = true;
        }
    }
    assert!(
        app.world_mut()
            .query::<&HealthBar>()
            .iter(app.world())
            .count()
            == 1,
        "LevelEvent(10) ShowHealthBar must spawn boss HealthBar for WormBoss"
    );
    assert!(
        saw_projectile,
        "WormBoss must fire seeking rockets or acid vomit at the player"
    );

    // Move hero underneath the boss to verify acid vomit attack triggers too.
    let boss_x = {
        let mut q = app.world_mut().query::<&AlienGiantBossSandworm>();
        q.single(app.world()).unwrap().x
    };
    app.world_mut()
        .entity_mut(hero)
        .get_mut::<Transform>()
        .unwrap()
        .translation = Vec3::new(boss_x - 48.0, 12.0 * TILE + SPRITE_OFFSET_Y, 0.0);

    // Damage boss below 55% HP -> enraged, then kill boss -> Entity trigger wins level after 3.0s.
    let head_pos = {
        let mut q = app.world_mut().query::<&AlienGiantBossSandworm>();
        q.single(app.world()).unwrap().pose().0.0
    };
    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .write(Explosion {
            pos: head_pos,
            radius: 60.0,
            damage: 320,
            ..default()
        });
    for _ in 0..40 {
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        step_dt(&mut app, 1.0 / 30.0);
    }
    {
        let mut q = app.world_mut().query::<&AlienGiantBossSandworm>();
        let boss = q.single(app.world()).unwrap();
        assert!(boss.hp < boss.max_hp, "Explosion must damage WormBoss");
    }

    // Finish off WormBoss.
    let head_pos = {
        let mut q = app.world_mut().query::<&AlienGiantBossSandworm>();
        q.single(app.world()).unwrap().pose().0.0
    };
    app.world_mut()
        .resource_mut::<Messages<Explosion>>()
        .write(Explosion {
            pos: head_pos,
            radius: 60.0,
            damage: 400,
            ..default()
        });
    // Tick 3.5 seconds: death rupture plays and Entity trigger fires LevelEndSuccess after 3.0s.
    for _ in 0..120 {
        app.world_mut().resource_mut::<CutsceneState>().active = false;
        step_dt(&mut app, 1.0 / 30.0);
    }
    {
        let mut q = app.world_mut().query::<&AlienGiantBossSandworm>();
        let boss = q.single(app.world()).unwrap();
        assert!(!boss.is_alive(), "WormBoss must be dead");
    }
    let ext = app.world().resource::<ExtractionState>();
    assert_ne!(
        ext.phase,
        ExtractionPhase::Inactive,
        "Killing WormBoss must fire Entity trigger LevelEndSuccess after 3.0s"
    );
}

#[test]
fn cutscene_100_alien_wurm_and_alien_pulse_music_work() {
    // 1) Cutscene 100 (`CutsceneAlienWurm`).
    let card = boss_cutscene::by_id(100).expect("Cutscene 100 (CutsceneAlienWurm) must exist");
    assert_eq!(card.nodes.len(), 12);
    assert_eq!(card.sounds.len(), 2);

    let mut cut_app = App::new();
    cut_app
        .init_resource::<Time>()
        .init_resource::<Assets<Image>>()
        .init_resource::<CutsceneState>()
        .init_resource::<BossCard>()
        .init_resource::<PlayerInput>()
        .insert_resource(CutsceneQueue(Some(100)))
        .add_systems(Update, (start_boss_cutscene, update_boss_cutscene).chain());
    cut_app.world_mut().spawn((
        ParallaxCamera,
        Projection::Orthographic(OrthographicProjection::default_2d()),
    ));
    for _ in 0..10 {
        step_dt(&mut cut_app, 1.0 / 60.0);
    }
    assert!(
        cut_app.world().resource::<CutsceneState>().active,
        "Cutscene 100 must activate and render cleanly"
    );
    assert_eq!(cut_app.world().resource::<BossCard>().id(), Some(100));

    // 2) Music `BossPulseType.Alien = 8` (`LevelEvent(17, 8)` -> `MusicTrack::AlienPulse`),
    //    `music = 9` (`Silence`), `music = 6` (`Alien`), `FadeOutMusic (12)`, `BossMusic (3, 0)`.
    let mut app = App::new();
    let mut time = Time::<()>::default();
    time.advance_by(Duration::from_secs_f32(0.1));
    app.insert_resource(time);
    app.init_resource::<MusicState>();
    app.init_resource::<MissionFail>();
    app.init_resource::<ExtractionState>();
    app.insert_resource(crate::audio::tests::silent_bank());
    app.insert_resource(LevelData {
        meta: crate::level::LevelMeta {
            music: 9,
            ..default()
        },
        ..default()
    });
    app.add_message::<LevelCue>();
    app.add_systems(Update, update_music);

    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::Silent,
        "music=9 (Worm Diving) starts silent"
    );

    app.world_mut().write_message(LevelCue { kind: 17, arg: 8 });
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::AlienPulse,
        "LevelEvent(17, 8) must switch to MusicTrack::AlienPulse"
    );

    // Switch to music=6 (Worm Boss Big): FadeOutMusic (12) fades, then Boss music (3, 0) -> AlienBoss.
    app.world_mut().resource_mut::<LevelData>().meta.music = 6;
    app.world_mut().write_message(LevelCue { kind: 12, arg: 0 });
    app.update();
    assert!(
        app.world().resource::<MusicState>().is_fading(),
        "LevelEvent(12) must fade out music on Alien level"
    );
    app.world_mut().write_message(LevelCue { kind: 3, arg: 0 });
    app.update();
    assert_eq!(
        app.world().resource::<MusicState>().current,
        MusicTrack::AlienBoss,
        "LevelEvent(3, 0) on Alien level must play AlienBoss"
    );
}
