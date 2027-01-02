//! Sounds of feet on every kind of floor, and the voice of the bro who moves them
//! (`SoundHolderFootstep`, `BroBase.PlayJumpSound`).

use super::acrobatics::{jump, land, run};
use super::barrels::{push_until, shelf};
use super::beefy_satan::place_hero;
use super::villagers::{VILLAGER, WAY, recruit, settle};
use super::*;
use crate::assets::bro_audio::*;
use crate::audio::{ClipSfx, play_clips, tests::silent_bank};
use crate::doodads::MookKind;
use crate::footsteps::{Floor, Move, Scrape, Tread, Walker, floor_of, scrape_walls, sound_treads};
use crate::player::bros::tank_bro_tank::TankBroTank;
use crate::terrain::OneWayPlatform;
use crate::vfx::DustKind;

const FLOOR: f32 = 8.0;
/// `GroundType` of the map file.
const BRICK: u8 = 2;
const STEEL: u8 = 13;
const LADDER: u8 = 6;
const BRIDGE: u8 = 4;
const FLESH: u8 = 36;

/// What has sounded, and in which frame.
#[derive(Resource, Default)]
struct Heard {
    frame: usize,
    clips: Vec<(usize, ClipSfx)>,
    sfx: Vec<Sfx>,
    puffs: usize,
}

fn hear(
    mut heard: ResMut<Heard>,
    mut clips: MessageReader<ClipSfx>,
    mut sfx: MessageReader<Sfx>,
    mut vfx: MessageReader<VfxEvent>,
) {
    heard.frame += 1;
    let frame = heard.frame;
    heard.clips.extend(clips.read().map(|&clip| (frame, clip)));
    heard.sfx.extend(sfx.read());
    let is_puff = |event: &&VfxEvent| matches!(event, VfxEvent::Dust { kind: DustKind::Foot, vel, .. } if vel.x != 0.0);
    heard.puffs += vfx.read().filter(is_puff).count();
}

fn listen(app: &mut App) {
    app.add_message::<ClipSfx>();
    app.add_message::<Tread>();
    app.add_message::<Sfx>();
    app.add_message::<VfxEvent>();
    app.init_resource::<Heard>();
    app.add_systems(Update, (sound_treads, hear).chain().after(update_player));
}

fn heard(app: &mut App) -> Heard {
    std::mem::take(&mut app.world_mut().resource_mut::<Heard>())
}

/// The clips since the last call.
fn clips(app: &mut App) -> Vec<ClipSfx> {
    let clips = heard(app).clips.into_iter();
    clips.map(|(_, clip)| clip).collect()
}

/// Bro `id` who stands on a floor of blocks of this kind.
fn on_floor(id: usize, raw: u8) -> App {
    let mut app = bro_app(id);
    app.world_mut().resource_mut::<TerrainGrid>().cells[0].fill(raw);
    listen(&mut app);
    run_for(&mut app, 0.3, PlayerInput::default());
    heard(&mut app);
    app
}

fn voice(id: usize) -> f32 {
    BRO_AUDIO[id].voice
}

fn assert_close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-4, "{a} is not {b}");
}

fn wall(app: &mut App, raw: u8, rows: std::ops::Range<usize>, cols: std::ops::Range<usize>) {
    let world = app.world_mut();
    let mut grid = world.resource_mut::<TerrainGrid>();
    for row in rows.clone() {
        grid.cells[row][cols.clone()].fill(raw);
    }
    let mut health = world.resource_mut::<TerrainHealth>();
    for row in rows {
        health.hp[row][cols.clone()].fill(100);
    }
}

/// `AnimateActualNewRunningFrames`: with the dust, on every fourth frame of 0.025 s.
#[test]
fn every_fourth_frame_of_a_run_is_a_step() {
    for (raw, steps, volume) in [
        (BRICK, FEET_STEP_CONCRETE, 0.4),
        (STEEL, FEET_STEP_METAL, 0.4),
        (BRIDGE, FEET_STEP_BRIDGE, 0.4),
        (1, FEET_STEP_GRASS, 0.4),
        (FLESH, FEET_STEP_GUNK, 0.28),
    ] {
        let mut app = on_floor(0, raw);
        run_for(&mut app, 1.0, run(1.0));
        let heard = heard(&mut app);
        assert!((9..=11).contains(&heard.clips.len()), "{:?}", heard.clips);
        assert_eq!(heard.clips.len(), heard.puffs);
        for (_, clip) in heard.clips {
            assert_eq!((clip.clips, clip.pitch), (steps, 1.0));
            assert_close(clip.volume, volume);
        }
    }
}

#[test]
fn one_who_stands_makes_no_steps() {
    let mut app = on_floor(0, BRICK);
    run_for(&mut app, 0.5, PlayerInput::default());
    assert_eq!(clips(&mut app), []);
}

/// `BroBase.PlayJumpSound`: the voice is lower when he has just jumped.
#[test]
fn a_jump_has_a_voice_and_the_sound_of_the_floor() {
    let mut app = on_floor(0, STEEL);
    let mut voices = vec![];
    for wait in [0.6, 3.0, 0.6] {
        let mut keys = jump(0.0);
        step_app(&mut app, keys);
        keys = PlayerInput::default();
        let now = clips(&mut app);
        let [grunt, floor] = now[..] else {
            panic!("{now:?}");
        };
        assert_eq!(grunt.clips, BRO_AUDIO[0].jump);
        voices.push(grunt.volume);
        assert_eq!((floor.clips, floor.pitch), (FEET_JUMP_METAL, 1.0));
        assert_close(floor.volume, 0.65);
        run_for(&mut app, wait, keys);
        clips(&mut app);
    }
    for (is, share) in voices.into_iter().zip([1.0, 0.66, 1.0]) {
        assert_close(is, 0.2 * voice(0) * share);
    }
    assert!(!heard(&mut app).sfx.contains(&Sfx::Jump));
}

/// `TestVanDammeAnim.Land`: only one who falls faster than 100 px/s is heard.
#[test]
fn a_landing_sounds_as_the_floor() {
    for (speed, raw, sounds) in [
        (300.0, BRICK, Some(FEET_LAND_CONCRETE)),
        (300.0, 1, Some(FEET_LAND_GRASS)),
        (80.0, BRICK, None),
    ] {
        let mut app = on_floor(0, raw);
        app.add_systems(
            Update,
            crate::grass::hide_in_grass
                .after(update_player)
                .before(sound_treads),
        );
        land(&mut app, speed, PlayerInput::default());
        run_for(&mut app, 0.1, PlayerInput::default());
        let actual: Vec<_> = clips(&mut app)
            .into_iter()
            .map(|c| (c.clips, c.volume, c.pitch))
            .collect();
        let expected: Vec<_> = sounds.into_iter().map(|clips| (clips, 0.6, 1.0)).collect();
        assert_eq!(actual, expected, "{speed} {raw}");
    }
}

/// `Jump(wallJump: true)`: the sound of the wall, not of the floor.
#[test]
fn a_jump_off_a_wall_sounds_as_the_wall() {
    let mut app = on_floor(0, BRICK);
    wall(&mut app, STEEL, 1..9, 6..8);
    place_hero(&mut app, Vec2::new(6.0 * TILE - 8.0 - 5.0, 80.0));
    run_for(&mut app, 0.3, run(1.0));
    clips(&mut app);
    step_app(&mut app, jump(1.0));
    let now = clips(&mut app);
    let [grunt, wall] = now[..] else {
        panic!("{now:?}");
    };
    assert_eq!(grunt.clips, BRO_AUDIO[0].climb);
    let volume = grunt.volume / voice(0);
    assert!((0.23..=0.28).contains(&volume), "{volume}");
    assert_eq!(wall.clips, FEET_JUMP_METAL);
    assert_close(wall.volume, 0.65);
}

/// `AnimateWallClimb`: the stab in the second frame, the pull in the eighth. High over
/// the floor only the voice is left of the pull.
#[test]
fn a_climb_on_the_knife_is_heard() {
    let mut app = on_floor(0, BRICK);
    wall(&mut app, STEEL, 1..9, 6..8);
    place_hero(&mut app, Vec2::new(6.0 * TILE - 8.0 - 5.0, 40.0));
    run_for(&mut app, 0.2, run(1.0));
    clips(&mut app);
    let up = PlayerInput {
        move_y: 1.0,
        ..run(1.0)
    };
    let mut climb = vec![];
    let mut floors = vec![];
    for _ in 0..90 {
        step_app(&mut app, up);
        let y = player_state(&mut app).0.y;
        for clip in clips(&mut app) {
            if clip.clips == FEET_JUMP_CONCRETE {
                floors.push(y);
            } else {
                climb.push(clip);
            }
        }
    }
    let knife = BRO_AUDIO[0].knife;
    let stabs = climb.iter().filter(|clip| clip.clips.len() == 1);
    let stabs: Vec<_> = stabs.map(|clip| (clip.clips[0], clip.volume)).collect();
    assert!(stabs.len() >= 2, "{stabs:?}");
    let first = knife.iter().position(|&clip| clip == stabs[0].0).unwrap();
    for (i, stab) in stabs.iter().enumerate() {
        assert_eq!(*stab, (knife[(first + i) % knife.len()], 0.2));
    }
    let pulls = climb.iter().filter(|clip| clip.clips == BRO_AUDIO[0].climb);
    let pulls = pulls.count();
    assert!(pulls.abs_diff(stabs.len()) <= 1, "{pulls} {stabs:?}");
    assert!(
        !floors.is_empty() && floors.len() < pulls,
        "{floors:?} {pulls}"
    );
    assert!(floors.iter().all(|&y| y <= FLOOR + 62.0), "{floors:?}");
}

/// One frame of the knife is one stab: the original draws no new frame when somebody
/// touches a wall in the air or stops climbing it.
#[test]
fn a_leap_at_a_wall_stabs_it_once_a_frame() {
    let mut app = on_floor(0, BRICK);
    wall(&mut app, STEEL, 1..9, 6..8);
    // From here the knife is in its second frame when he lets go of the button.
    place_hero(&mut app, Vec2::new(63.0, FLOOR));
    step_app(&mut app, jump(1.0));
    let up = PlayerInput {
        jump_held: true,
        ..run(1.0)
    };
    run_for(&mut app, 23.0 / 60.0, up);
    run_for(&mut app, 0.1, run(1.0));
    let knife = BRO_AUDIO[0].knife;
    let clips = clips(&mut app).into_iter();
    let stabs = clips.filter(|clip| knife.contains(&clip.clips[0]));
    assert_eq!(stabs.count(), 1);
}

/// `AnimateClimbingLadder` and `IsOverLadder`.
#[test]
fn rungs_sound_under_the_feet_of_one_who_climbs() {
    let mut app = on_floor(0, BRICK);
    wall(&mut app, LADDER, 1..5, 3..4);
    let up = hold(true, false, false, false);
    step_app(&mut app, up);
    run_for(&mut app, 0.3, PlayerInput::default());
    clips(&mut app);
    run_for(&mut app, 0.3, PlayerInput::default());
    assert_eq!(clips(&mut app), [], "he hangs still");
    let mut rungs = 0;
    for _ in 0..90 {
        step_app(&mut app, up);
        for clip in clips(&mut app) {
            if clip.clips != FEET_LADDER {
                // He is off: the sound of the ladder's top, and no voice.
                assert!(rungs > 1);
                assert_eq!(clip.clips, FEET_JUMP_BRIDGE);
                assert_close(clip.volume, 0.65);
                assert!(!player_state(&mut app).2);
                return;
            }
            rungs += 1;
            assert_close(clip.volume, 0.075);
            assert!((0.9..=1.1).contains(&clip.pitch), "{}", clip.pitch);
        }
    }
    panic!("he is still on the ladder after {rungs} rungs");
}

/// `HitCeiling`.
#[test]
fn a_head_that_meets_a_ceiling_makes_a_sound() {
    let mut app = on_floor(0, BRICK);
    wall(&mut app, STEEL, 3..4, 0..20);
    let mut bumps = vec![];
    for i in 0..30 {
        let keys = if i == 0 {
            jump(0.0)
        } else {
            hold(true, false, false, false)
        };
        step_app(&mut app, keys);
        let now = clips(&mut app).into_iter();
        bumps.extend(now.filter(|clip| clip.clips == FEET_STEP_METAL));
    }
    let actual: Vec<_> = bumps
        .into_iter()
        .map(|c| (c.clips, c.volume, c.pitch))
        .collect();
    assert_eq!(actual, [(FEET_STEP_METAL, 0.2, 0.6)]);
}

/// `AnimateRolling`, `PlayRollLandSound`: he keeps silent when he has rolled within 2 s.
#[test]
fn a_roll_has_a_voice() {
    let mut app = on_floor(0, BRICK);
    let mut volumes = vec![];
    for wait in [0.5, 2.5, 0.1] {
        place_hero(&mut app, Vec2::new(48.0, 8.0));
        land(&mut app, 390.0, run(1.0));
        run_for(&mut app, 0.4, run(1.0));
        let voices = clips(&mut app).into_iter();
        let voices = voices.filter(|clip| clip.clips == BRO_AUDIO[0].fall);
        volumes.push(Vec::from_iter(voices.map(|clip| clip.volume)));
        run_for(&mut app, wait, PlayerInput::default());
        clips(&mut app);
    }
    let [first, second, third] = &volumes[..] else {
        unreachable!()
    };
    for heard in [first, third] {
        assert_eq!(heard.len(), 1);
        assert!((0.1..=0.12).contains(&(heard[0] / voice(0))), "{heard:?}");
    }
    assert!(second.is_empty(), "{second:?}");
}

/// `PlayChimneyFlipSound`.
#[test]
fn a_flip_has_a_voice() {
    let mut app = on_floor(0, BRICK);
    wall(&mut app, BRICK, 3..4, 0..6);
    place_hero(&mut app, Vec2::new(85.0, FLOOR));
    step_app(&mut app, jump(0.0));
    let up = PlayerInput {
        jump_held: true,
        ..default()
    };
    run_for(&mut app, 0.5, up);
    let clips = clips(&mut app).into_iter();
    let flips = clips.filter(|clip| clip.clips == BRO_AUDIO[0].backflip);
    let flips = Vec::from_iter(flips.map(|clip| clip.volume));
    assert_eq!(flips.len(), 1);
    assert_close(flips[0], 0.12 * voice(0));
}

/// `PlayPushBlockSound`.
#[test]
fn a_push_that_rolls_a_barrel_has_a_voice() {
    let mut app = shelf(16, 30, 0, |_| {});
    listen(&mut app);
    push_until(&mut app, "the barrel rolls", |app| {
        super::barrels::count::<crate::terrain::RollingBarrel>(app) == 1
    });
    run_for(&mut app, 0.05, PlayerInput::default());
    let clips = clips(&mut app).into_iter();
    let grunts = clips.filter(|clip| clip.clips == BRO_AUDIO[0].push);
    let grunts = Vec::from_iter(grunts.map(|clip| clip.volume / BRO_AUDIO[0].grunt));
    assert_eq!(grunts.len(), 1);
    assert!((0.14..=0.16).contains(&grunts[0]), "{grunts:?}");
}

/// The clips of a move on a floor of steel.
fn sound_of(who: Walker, what: Move, feet: Vec2) -> Vec<ClipSfx> {
    let mut app = on_floor(0, STEEL);
    app.world_mut().write_message(Tread { who, what, feet });
    step_app(&mut app, PlayerInput::default());
    clips(&mut app)
}

/// `PlayFootStepSound(clips, v, p)`: the enemies are half as loud, and only those that
/// have a `SoundHolderFootstep` make a sound.
#[test]
fn most_enemies_are_heard_only_when_they_land() {
    let feet = Vec2::new(100.0, FLOOR);
    let volumes = |kind: MookKind| {
        [Move::Step, Move::Land].map(|what| {
            let clips = sound_of(Walker::Unit(kind), what, feet).into_iter();
            Vec::from_iter(clips.map(|clip| clip.volume))
        })
    };
    let silent = Vec::<f32>::new;
    assert_eq!(volumes(MookKind::Regular), [silent(), vec![0.3]]);
    assert_eq!(volumes(MookKind::AlienBrute)[1], [0.3]);
    assert_eq!(volumes(MookKind::BigGuy), [vec![0.2], vec![0.3]]);
    for kind in [MookKind::Skinless, MookKind::Pig, MookKind::AlienXenomorph] {
        assert_eq!(volumes(kind), [silent(), silent()], "{kind:?}");
    }
}

/// He is on the side of the hero, and so as loud.
#[test]
fn a_villager_is_heard_as_a_bro_without_a_voice() {
    #[derive(Resource, Default)]
    struct Moves(Vec<(u32, Tread)>);

    let mut app = settle(&WAY, 'v', VILLAGER, 2);
    app.add_message::<Tread>();
    app.init_resource::<Moves>();
    let note = |mut moves: ResMut<Moves>,
                mut treads: MessageReader<Tread>,
                mut events: MessageReader<VfxEvent>,
                mut now: Local<u32>| {
        *now += 1;
        let treads = treads
            .read()
            .filter(|tread| tread.who != Walker::Hero(PlayerSlot::P1));
        moves.0.extend(treads.map(|&tread| (*now, tread)));
        let landings = events.read().filter_map(|event| match *event {
            VfxEvent::HardLanding { feet, who } if who != Walker::Hero(PlayerSlot::P1) => {
                Some(Tread {
                    who,
                    what: Move::Land,
                    feet,
                })
            }
            _ => None,
        });
        moves.0.extend(landings.map(|tread| (*now, tread)));
    };
    app.add_systems(PostUpdate, note);
    recruit(&mut app);
    run_for(&mut app, 12.0, PlayerInput::default());
    let moves = std::mem::take(&mut app.world_mut().resource_mut::<Moves>().0);
    let steps = moves.iter().filter(|(_, tread)| tread.what == Move::Step);
    let steps: Vec<_> = steps.map(|(at, _)| at).collect();
    let is_even = steps.windows(2).all(|two| two[1] - two[0] > 1);
    assert!(is_even, "one step of a foot is one sound: {steps:?}");
    let moves: Vec<_> = moves.into_iter().map(|(_, tread)| tread).collect();
    for what in [
        Move::Step,
        Move::Rung,
        Move::LeaveLadder,
        Move::Jump,
        Move::Stab,
        Move::Climb,
        Move::Land,
    ] {
        let is_heard = moves.iter().any(|tread| tread.what == what);
        assert!(is_heard, "{what:?} {moves:?}");
    }
    let who = moves[0].who;
    assert!(matches!(who, Walker::Unit(MookKind::Villager(_))));
    for (what, volume) in [(Move::Step, 0.4), (Move::Jump, 0.65), (Move::Land, 0.6)] {
        let clips = sound_of(who, what, Vec2::new(100.0, FLOOR));
        assert_eq!(clips.len(), 1, "{what:?}");
        assert_close(clips[0].volume, volume);
    }
}

/// `SetResolutionCamera.IsItVisible`.
#[test]
fn nobody_hears_an_enemy_out_of_the_picture() {
    for (x, count) in [(200.0, 1), (300.0, 0)] {
        let mut app = on_floor(0, STEEL);
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(0.0, 0.0, 0.0)));
        app.world_mut().write_message(Tread {
            who: Walker::Unit(MookKind::Regular),
            what: Move::Land,
            feet: Vec2::new(x, FLOOR),
        });
        step_app(&mut app, PlayerInput::default());
        assert_eq!(clips(&mut app).len(), count, "{x}");
    }
}

#[test]
fn the_roof_of_a_truck_is_of_metal_and_an_abyss_is_silent() {
    let mut app = on_floor(0, 0);
    let land = |app: &mut App, y: f32| {
        app.world_mut().write_message(Tread {
            who: Walker::Hero(PlayerSlot::P1),
            what: Move::Land,
            feet: Vec2::new(100.0, y),
        });
        step_app(app, PlayerInput::default());
        clips(app).first().map(|clip| clip.clips)
    };
    assert_eq!(land(&mut app, 40.0), None);
    let roof = OneWayPlatform {
        min_x: 90.0,
        max_x: 110.0,
        top: 40.0,
        is_floor: false,
    };
    let mut platforms = app
        .world_mut()
        .resource_mut::<crate::terrain::OneWayPlatforms>();
    platforms.0.push(roof);
    assert_eq!(land(&mut app, 40.0), Some(FEET_LAND_METAL));
    assert_eq!(land(&mut app, 20.0), None, "it is above him");
}

/// `Collider.tag` of the prefabs of the blocks.
#[test]
fn every_block_has_its_kind_of_floor() {
    use crate::level::BiomeTheme;
    use Floor::*;

    let floors = [
        (Grass, vec![1, 57]),
        (Dirt, vec![7, 21, 43, 44, 45, 46, 47, 48, 52, 78]),
        (Stone, vec![2, 3, 8, 12, 34, 50, 59, 90]),
        (Metal, vec![9, 13, 16, 17, 28, 61]),
        (Wood, vec![4, 5, 6, 18, 19, 20, 30, 31, 32, 53, 83]),
        (Slime, vec![14, 15, 26, 36, 37, 40, 42]),
    ];
    let mut grid = TerrainGrid {
        width: 3,
        height: 3,
        cells: vec![vec![0; 3]; 3],
        back: vec![vec![0; 3]; 3],
        ..default()
    };
    for (floor, raws) in floors {
        for raw in raws {
            grid.cells[1][1] = raw;
            assert_eq!(floor_of(&grid, (1, 1)), floor, "block {raw}");
        }
    }
    grid.cells[1][1] = 1;
    grid.cells[2][1] = 1;
    assert_eq!(floor_of(&grid, (1, 1)), Dirt, "earth below earth");
    for (raw, theme) in [(4, BiomeTheme::City), (5, BiomeTheme::Forest)] {
        grid.cells[1][1] = raw;
        grid.theme = theme;
        assert_eq!(floor_of(&grid, (1, 1)), Metal, "{theme:?}");
    }
}

/// `RunWallDraggingAudio`.
#[test]
fn a_knife_scrapes_along_the_wall() {
    let mut app = on_floor(0, BRICK);
    app.insert_resource(silent_bank());
    app.add_systems(Update, scrape_walls.after(update_player));
    wall(&mut app, STEEL, 1..9, 6..8);
    let scrape = |app: &mut App| {
        let world = app.world_mut();
        let mut loops = world.query::<&Scrape>();
        loops.iter(world).copied().collect::<Vec<_>>()
    };
    run_for(&mut app, 0.1, PlayerInput::default());
    assert_eq!(scrape(&mut app), []);
    place_hero(&mut app, Vec2::new(6.0 * TILE - 8.0 - 5.0, 100.0));
    // He holds on for 0.2 s at first (`wallDragTime`).
    run_for(&mut app, 0.1, run(1.0));
    let quiet = Scrape {
        hero: PlayerSlot::P1,
        volume: 0.0,
        pitch: 0.7,
    };
    assert_eq!(scrape(&mut app), [quiet]);
    run_for(&mut app, 0.4, run(1.0));
    let [loud] = scrape(&mut app)[..] else {
        panic!("one loop");
    };
    assert!((0.03..0.08).contains(&loud.volume), "{loud:?}");
    assert!((0.8..1.0).contains(&loud.pitch), "{loud:?}");
    run_for(&mut app, 0.1, run(-1.0));
    assert_eq!(scrape(&mut app), []);
}

/// `Sound.PlaySoundEffectAt`: at this pitch and as loud as this.
#[test]
fn a_clip_plays_as_it_is_told() {
    let mut app = App::new();
    app.insert_resource(silent_bank());
    app.add_message::<ClipSfx>();
    app.add_systems(Update, play_clips);
    app.world_mut().write_message(ClipSfx {
        clips: FEET_LAND_DIRT,
        volume: 0.6,
        pitch: 0.9,
        at: None,
    });
    app.world_mut().write_message(ClipSfx {
        clips: &[],
        volume: 0.6,
        pitch: 0.9,
        at: None,
    });
    app.update();
    let world = app.world_mut();
    let mut players = world.query::<&bevy::audio::PlaybackSettings>();
    let players: Vec<_> = players.iter(world).collect();
    let [player] = players[..] else {
        panic!("{players:?}");
    };
    assert_close(player.volume.to_linear(), 0.6);
    assert_close(player.speed, 0.9);
}

/// `Sound.PlayAudioClip`: positioned footstep clips attenuate with distance to `ParallaxCamera`.
#[test]
fn positioned_clips_attenuate_with_camera_distance() {
    let mut app = App::new();
    app.insert_resource(silent_bank());
    app.add_message::<ClipSfx>();
    app.world_mut()
        .spawn((ParallaxCamera, Transform::from_xyz(0.0, 0.0, 0.0)));
    app.add_systems(Update, play_clips);
    app.world_mut().write_message(ClipSfx {
        clips: FEET_LAND_DIRT,
        volume: 0.6,
        pitch: 1.0,
        at: Some(Vec2::ZERO),
    });
    app.world_mut().write_message(ClipSfx {
        clips: FEET_LAND_DIRT,
        volume: 0.6,
        pitch: 1.0,
        at: Some(Vec2::new(500.0, 0.0)),
    });
    app.update();
    let world = app.world_mut();
    let mut vols: Vec<f32> = world
        .query::<&bevy::audio::PlaybackSettings>()
        .iter(world)
        .map(|p| p.volume.to_linear())
        .collect();
    vols.sort_by(|a, b| a.total_cmp(b));
    assert_eq!(vols.len(), 2, "{vols:?}");
    assert_close(vols[0], 0.06);
    assert!(vols[1] > 0.55 && vols[1] < 0.6, "{vols:?}");
}

/// `TankBroTank.Jump`, `ChangeFrame` and `MookArmouredGuy.Land`.
#[test]
fn the_tank_of_a_bro_is_heard_when_it_leaps() {
    let mut app = on_floor(33, BRICK);
    let call = PlayerInput {
        special_just_pressed: true,
        ..default()
    };
    step_app(&mut app, call);
    let mut tank = None;
    for _ in 0..240 {
        step_app(&mut app, PlayerInput::default());
        let world = app.world_mut();
        let mut tanks = world.query::<(&TankBroTank, &Transform)>();
        let landed = tanks.iter(world).find(|(tank, _)| tank.grounded);
        if let Some((_, place)) = landed {
            tank = Some(place.translation.x);
            break;
        }
    }
    let feet = Vec2::new(tank.expect("the tank lands"), FLOOR);
    place_hero(&mut app, feet);
    step_app(&mut app, PlayerInput::default());
    let enter = PlayerInput {
        melee_just_pressed: true,
        ..default()
    };
    step_app(&mut app, enter);
    run_for(&mut app, 1.0, PlayerInput::default());
    let mut sounds = |held: f32| {
        heard(&mut app);
        let up = PlayerInput {
            jump_held: true,
            ..default()
        };
        run_for(&mut app, held, up);
        run_for(&mut app, 2.0, PlayerInput::default());
        let sfx = heard(&mut app).sfx.into_iter();
        let of_tank = |sfx: &Sfx| {
            matches!(
                sfx,
                Sfx::TankWindup | Sfx::TankLiftoff | Sfx::TankLand | Sfx::TankTouch | Sfx::Jump
            )
        };
        sfx.filter(of_tank).collect::<Vec<_>>()
    };
    assert_eq!(sounds(0.05), [Sfx::TankWindup], "he lets go at once");
    let leap = [Sfx::TankWindup, Sfx::TankLiftoff, Sfx::TankLand];
    assert_eq!(sounds(0.3), leap);
    run_for(&mut app, 0.5, run(1.0));
    assert_eq!(clips(&mut app), [], "he drives and does not walk");
}
