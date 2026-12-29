//! `Map.DamageDoodads(3, ..., 6f)` of melees, sword swings, and blade dashes:
//! every strike damages doodads around its original point even when an enemy
//! absorbs the unit hitbox, without double-hitting via `StrikeBox` or invisible
//! melee bullets.

use super::beefy_satan::place_hero;
use super::hanging::set_trap;
use super::*;
use crate::blows::DoodadBlow;
use crate::decor::{Decor, crumble, drop_pieces, slide_impaled, spawn_decor, strike_decor};
use crate::doodads::{DoodadSprites, Mook, MookExtra};
use crate::doors::{Door, run_doors};
use crate::level::Doodad;

const INDOOR: u16 = 12;
const BUSH: u16 = 13;
const POT: i32 = 2;
const FLOOR: f32 = 8.0;

fn yard(bro_id: usize, doodads: Vec<Doodad>) -> App {
    let mut app = bro_app(bro_id);
    let world = app.world_mut();
    let grid = world.resource::<TerrainGrid>().clone();
    world.insert_resource(TerrainHealth::from_grid(&grid));
    let sprites = DoodadSprites::default();
    spawn_decor(&mut world.commands(), &sprites, &grid, &doodads);
    world.flush();
    app.add_systems(
        Update,
        (strike_decor, crumble, drop_pieces, slide_impaled)
            .chain()
            .after(crate::doodads::resolve_doodad_hits)
            .before(update_bullets),
    );
    app
}

fn decor_sheets(app: &mut App) -> Vec<&'static str> {
    let world = app.world_mut();
    world
        .query::<&Decor>()
        .iter(world)
        .map(Decor::sheet)
        .collect()
}

fn pot(col: i32) -> Doodad {
    Doodad {
        x: col,
        y: 1,
        dtype: INDOOR,
        variation: POT,
    }
}

fn bush(col: i32) -> Doodad {
    Doodad {
        x: col,
        y: 1,
        dtype: BUSH,
        variation: 0,
    }
}

fn stunned_mook(app: &mut App, x: f32, hp: i32) -> Entity {
    let mook = spawn_mook(app, Vec2::new(x, FLOOR), hp);
    app.world_mut().get_mut::<Mook>(mook).unwrap().stun = 60.0;
    mook
}

fn mook_hp(app: &App, mook: Entity) -> i32 {
    app.world().get::<MookExtra>(mook).unwrap().hp
}

fn press_melee(app: &mut App, steps: usize) -> Vec<(Vec2, f32, Vec2)> {
    let mut blows = Vec::new();
    for frame in 0..steps {
        let input = if frame == 0 {
            PlayerInput {
                melee_just_pressed: true,
                melee_held: true,
                ..default()
            }
        } else {
            PlayerInput::default()
        };
        step_app(app, input);
        let (p, feet) = player_full(app);
        let current = app.world().resource::<Messages<DoodadBlow>>();
        for DoodadBlow(at) in current.iter_current_update_messages().copied() {
            blows.push((feet, p.facing, at));
        }
    }
    blows
}

fn press_fire(app: &mut App, move_x: f32, steps: usize) -> Vec<(Vec2, f32, Vec2)> {
    let mut blows = Vec::new();
    for frame in 0..steps {
        let input = PlayerInput {
            move_x,
            fire_just_pressed: frame == 0,
            fire_held: frame < 10,
            ..default()
        };
        step_app(app, input);
        let (p, feet) = player_full(app);
        let current = app.world().resource::<Messages<DoodadBlow>>();
        for DoodadBlow(at) in current.iter_current_update_messages().copied() {
            blows.push((feet, p.facing, at));
        }
    }
    blows
}

fn press_special(app: &mut App, steps: usize, pre_move: bool) -> Vec<(Vec2, f32, Vec2)> {
    let mut blows = Vec::new();
    for frame in 0..steps {
        let prev_feet = player_state(app).0;
        let input = if frame == 0 {
            PlayerInput {
                special_just_pressed: true,
                special_held: true,
                ..default()
            }
        } else {
            PlayerInput::default()
        };
        step_app(app, input);
        let (p, post_feet) = player_full(app);
        let feet = if pre_move { prev_feet } else { post_feet };
        let current = app.world().resource::<Messages<DoodadBlow>>();
        for DoodadBlow(at) in current.iter_current_update_messages().copied() {
            blows.push((feet, p.facing, at));
        }
    }
    blows
}

/// Every melee with `Map.DamageDoodads` breaks a pot right next to its strike
/// point even when a living enemy absorbs the unit hitbox in front of the hero.
#[test]
fn melee_breaks_a_pot_even_when_an_enemy_stands_in_front() {
    // (bro_id, label, expected blow offset from feet when facing right)
    let cases: &[(usize, &str, Vec2)] = &[
        (0, "Rambro knife", Vec2::new(4.0, 0.0)),
        (2, "Broracus punch", Vec2::new(7.0, 12.0)),
        (3, "Brodell roundhouse", Vec2::new(4.0, 0.0)),
        (4, "BroHard pistol whip", Vec2::new(11.0, 8.0)),
        (5, "MacBrover punch", Vec2::new(13.0, 8.0)),
        (9, "Snake baseball bat", Vec2::new(15.0, 10.0)),
        (10, "Brominator uppercut", Vec2::new(4.0, 0.0)),
        (11, "Brobocop punch", Vec2::new(13.0, 8.0)),
        (13, "Ash ground chainsaw", Vec2::new(6.0, 0.0)),
        (17, "Bronan uppercut", Vec2::new(4.0, 0.0)),
        (19, "TimeBro kick", Vec2::new(4.0, 0.0)),
        (22, "Cherry knife kick", Vec2::new(4.0, 0.0)),
        (25, "DoubleBroSeven punch", Vec2::new(13.0, 8.0)),
        (30, "Broden uppercut", Vec2::new(4.0, 0.0)),
        (31, "Brolander punch", Vec2::new(8.0, 0.0)),
        (33, "TankBro uppercut", Vec2::new(4.0, 0.0)),
        (39, "Broffy knife", Vec2::new(4.0, 0.0)),
        (40, "Desperabro knife", Vec2::new(4.0, 0.0)),
    ];

    let pot_col = 8;
    let pot_x = pot_col as f32 * TILE; // 128.0, half 8 -> left edge 120.0
    for &(bro_id, label, offset) in cases {
        let mut app = yard(bro_id, vec![pot(pot_col)]);
        // Stand so `feet.x + offset.x` lands at `pot_x - 10.0` (2 px from pot edge).
        let hero_x = pot_x - 10.0 - offset.x;
        place_hero(&mut app, Vec2::new(hero_x, FLOOR));
        step_app(&mut app, PlayerInput::default());
        // Enemy stands right at the pot so it absorbs the melee hitbox even for lunging bros.
        let enemy = stunned_mook(&mut app, pot_x - 2.0, 50);
        // Step one frame so `StrikeHits.enemies` is populated (for lunging/targeting melees).
        step_app(&mut app, PlayerInput::default());
        assert_eq!(decor_sheets(&mut app).len(), 1, "{label}: pot before");

        let blows = press_melee(&mut app, 35);
        assert!(
            !blows.is_empty(),
            "{label}: expected at least one DoodadBlow"
        );
        assert!(
            mook_hp(&app, enemy) < 50,
            "{label}: enemy in front must have absorbed the melee hit"
        );
        assert!(
            decor_sheets(&mut app).is_empty(),
            "{label}: pot must break despite enemy absorbing the melee hitbox"
        );
    }
}

/// Every distinct `Map.DamageDoodads` center offset across melees, air smashes,
/// sword swings, and blade dashes matches the original decompiled coordinates.
#[test]
fn doodad_blow_offsets_match_original_coordinates() {
    let check_offset = |label: &str, blows: &[(Vec2, f32, Vec2)], expected: Vec2| {
        assert!(!blows.is_empty(), "{label}: no DoodadBlow emitted");
        for &(feet, facing, at) in blows {
            let delta = at - feet;
            let want = Vec2::new(expected.x * facing.signum(), expected.y);
            assert!(
                (delta - want).length() < 0.05,
                "{label}: expected offset {want:?}, got {delta:?} (feet={feet:?}, facing={facing}, at={at:?})"
            );
        }
    };

    // Ground melees.
    for &(bro_id, label, expected) in &[
        (0, "Rambro", Vec2::new(4.0, 0.0)),
        (2, "Broracus", Vec2::new(7.0, 12.0)),
        (3, "Brodell", Vec2::new(4.0, 0.0)),
        (4, "BroHard", Vec2::new(11.0, 8.0)),
        (5, "MacBrover", Vec2::new(13.0, 8.0)),
        (9, "Snake", Vec2::new(15.0, 10.0)),
        (10, "Brominator", Vec2::new(4.0, 0.0)),
        (11, "Brobocop", Vec2::new(13.0, 8.0)),
        (13, "Ash ground", Vec2::new(6.0, 0.0)),
        (17, "Bronan uppercut", Vec2::new(4.0, 0.0)),
        (19, "TimeBro", Vec2::new(4.0, 0.0)),
        (22, "Cherry", Vec2::new(4.0, 0.0)),
        (30, "Broden uppercut", Vec2::new(4.0, 0.0)),
        (31, "Brolander punch", Vec2::new(8.0, 0.0)),
        (33, "TankBro uppercut", Vec2::new(4.0, 0.0)),
        (39, "Broffy", Vec2::new(4.0, 0.0)),
        (40, "Desperabro", Vec2::new(4.0, 0.0)),
    ] {
        let mut app = bro_app(bro_id);
        step_app(&mut app, PlayerInput::default());
        let blows = press_melee(&mut app, 45);
        check_offset(label, &blows, expected);
    }

    // Brofessional teleports behind a target enemy before stabbing (facing left).
    {
        let mut app = bro_app(29);
        place_hero(&mut app, Vec2::new(80.0, FLOOR));
        step_app(&mut app, PlayerInput::default());
        stunned_mook(&mut app, 112.0, 50);
        step_app(&mut app, PlayerInput::default());
        let blows = press_melee(&mut app, 60);
        check_offset("Brofessional stab", &blows, Vec2::new(4.0, 0.0));
    }

    // Airborne smashes & Ash jumping chainsaw.
    for &(bro_id, label, expected) in &[
        (10, "Brominator air smash", Vec2::new(8.0, 8.0)),
        (13, "Ash jumping chainsaw", Vec2::new(12.0, -4.0)),
        (17, "Bronan air smash", Vec2::new(8.0, 8.0)),
        (33, "TankBro air smash", Vec2::new(8.0, 8.0)),
    ] {
        let mut app = bro_app(bro_id);
        place_hero(&mut app, Vec2::new(80.0, 120.0));
        step_app(&mut app, PlayerInput::default());
        let blows = press_melee(&mut app, 30);
        check_offset(label, &blows, expected);
    }

    // Sword primary attacks.
    for &(bro_id, label, move_x, expected) in &[
        (6, "Brade katana", 0.0, Vec2::new(14.0, 6.5)),
        (17, "Bronan sword", 0.0, Vec2::new(19.0, 6.5)),
        (28, "Broheart claymore", 0.0, Vec2::new(4.0, 0.0)),
        (31, "Brolander sword", 0.0, Vec2::new(19.0, 6.5)),
        (35, "Xebro sword", 0.0, Vec2::new(4.0, 0.0)),
        (45, "BrocSnipes neutral", 0.0, Vec2::new(14.0, 6.5)),
        (34, "BroLee combo", 1.0, Vec2::new(4.0, 0.0)),
        (45, "BrocSnipes combo", 1.0, Vec2::new(4.0, 0.0)),
    ] {
        let mut app = bro_app(bro_id);
        step_app(&mut app, PlayerInput::default());
        let blows = press_fire(&mut app, move_x, 20);
        check_offset(label, &blows, expected);
    }

    // Blade/chainsaw/thunder special dashes (`X + Direction * 4, Y`).
    for &(bro_id, label, pre_move) in &[
        (6, "Brade dash", true),
        (13, "Ash rampage", false),
        (30, "Broden dash", false),
        (45, "BrocSnipes dash", false),
    ] {
        let mut app = bro_app(bro_id);
        step_app(&mut app, PlayerInput::default());
        let blows = press_special(&mut app, 25, pre_move);
        check_offset(label, &blows, Vec2::new(4.0, 0.0));
    }
}

/// A single strike deals exactly 3 damage to doodads (from `DoodadBlow`), never
/// the larger enemy damage (6–10) and never double-hitting from its `StrikeBox`
/// or invisible melee `Bullet`.
#[test]
fn melee_deals_three_doodad_damage_and_respects_six_pixel_reach() {
    // A bush (`health = 3`) transitions to `bush1_damaged.rgba` on 1..=6 damage,
    // and strips straight to `bush1_skeleton.rgba` on >= 7 damage.
    let bush_col = 8;
    let bush_x = bush_col as f32 * TILE; // 128.0

    for &(bro_id, label, offset_x, is_fire) in &[
        (2, "Broracus 6-dmg punch", 7.0, false),
        (28, "Broheart 8-dmg sword", 4.0, true),
        (30, "Broden 8-dmg uppercut", 4.0, false),
    ] {
        let mut app = yard(bro_id, vec![bush(bush_col)]);
        // Stand so the DoodadBlow hits the bush once.
        place_hero(&mut app, Vec2::new(bush_x - 10.0 - offset_x, FLOOR));
        step_app(&mut app, PlayerInput::default());
        if is_fire {
            press_fire(&mut app, 0.0, 20);
        } else {
            press_melee(&mut app, 45);
        }
        assert_eq!(
            decor_sheets(&mut app),
            ["decor/bush1_damaged.rgba"],
            "{label}: 3-dmg DoodadBlow must only damage bush, not strip it to skeleton"
        );
    }

    // Brofessional's 8-dmg teleport stab behind an enemy standing at the bush
    // hits the enemy and deals only 3 damage to the bush (not 8 or 3+8).
    {
        let mut app = yard(29, vec![bush(bush_col)]);
        place_hero(&mut app, Vec2::new(bush_x - 40.0, FLOOR));
        step_app(&mut app, PlayerInput::default());
        let enemy = stunned_mook(&mut app, bush_x, 50);
        step_app(&mut app, PlayerInput::default());
        press_melee(&mut app, 60);
        assert!(mook_hp(&app, enemy) < 50, "Brofessional must stab enemy");
        assert_eq!(
            decor_sheets(&mut app),
            ["decor/bush1_damaged.rgba"],
            "Brofessional 8-dmg stab must deal only 3 doodad damage"
        );
    }

    // Outside 6 px of the DoodadBlow point (`pot` center 128, half 8 -> left edge 120;
    // Rambro blow at 112.5 -> 7.5 px from edge), the pot must remain intact even though
    // Rambro's wider enemy StrikeBox (`X + 8`, half `14`) overlaps the pot!
    let mut app = yard(0, vec![pot(8)]);
    place_hero(&mut app, Vec2::new(108.5, FLOOR));
    step_app(&mut app, PlayerInput::default());
    press_melee(&mut app, 30);
    assert_eq!(
        decor_sheets(&mut app).len(),
        1,
        "pot outside 6 px of DoodadBlow must stay intact despite wider enemy StrikeBox"
    );
}

/// Attacks that never call `Map.DamageDoodads` in the original (`IndianaBrones`
/// pickaxe, `Brochete` disembowel, `BroveHeart` disarmed fist) leave doodads
/// untouched.
#[test]
fn attacks_without_damage_doodads_leave_pots_intact() {
    let pot_col = 8;
    let pot_x = pot_col as f32 * TILE;

    for &(bro_id, label) in &[(12, "Indiana pickaxe"), (16, "Brochete disembowel")] {
        let mut app = yard(bro_id, vec![pot(pot_col)]);
        place_hero(&mut app, Vec2::new(pot_x - 12.0, FLOOR));
        step_app(&mut app, PlayerInput::default());
        let blows = press_melee(&mut app, 35);
        assert!(blows.is_empty(), "{label}: must emit no DoodadBlow");
        assert_eq!(
            decor_sheets(&mut app).len(),
            1,
            "{label}: must not break doodads"
        );
    }

    let mut app = yard(28, vec![pot(pot_col)]);
    app.world_mut()
        .resource_mut::<ActiveSpecialBuffs>()
        .broheart
        .disarmed = true;
    place_hero(&mut app, Vec2::new(pot_x - 12.0, FLOOR));
    step_app(&mut app, PlayerInput::default());
    let blows = press_fire(&mut app, 0.0, 20);
    assert!(
        blows.is_empty(),
        "Broheart disarmed fist: must emit no DoodadBlow"
    );
    assert_eq!(
        decor_sheets(&mut app).len(),
        1,
        "Broheart disarmed fist: must not break doodads"
    );
}

/// Separating `spares_doodads` from `spares_doors` preserves `KickDoors` for
/// punch bros just like knife bros.
#[test]
fn punch_still_kicks_doors_open() {
    const DOOR_COL: usize = 8;
    const DOOR_X: f32 = DOOR_COL as f32 * TILE;
    let mut app = bro_app(5); // MacBrover (`DEFAULT_PUNCH`)
    app.add_systems(
        Update,
        run_doors
            .after(update_player)
            .before(crate::doodads::resolve_doodad_hits),
    );
    app.world_mut().resource_mut::<TerrainGrid>().cells[3][DOOR_COL] = 1;
    let door = Doodad {
        x: DOOR_COL as i32,
        y: 1,
        dtype: 26,
        variation: 0,
    };
    set_trap(&mut app, 0, door);

    // Stand far enough back that MacBrover's punch lunge reaches kick range on
    // frame 3 without walking into the door first (`32.0` = kicked & broken).
    place_hero(&mut app, Vec2::new(DOOR_X - 30.0, FLOOR));
    step_app(&mut app, PlayerInput::default());
    press_melee(&mut app, 25);

    let world = app.world_mut();
    let broken = world
        .query_filtered::<&Sprite, With<Door>>()
        .single(world)
        .unwrap()
        .rect
        .unwrap()
        .min
        .x;
    assert_eq!(broken, 32.0, "punch must still kick and break closed door");
}
