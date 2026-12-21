use bevy::prelude::*;

use crate::{
    assets::sprites::Canvas,
    entities::bro::{BroType, Player},
    game_state::{GameProgress, GameState},
    world::LevelWorld,
};

pub struct HudPlugin;
impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostStartup, setup)
            .add_systems(PostUpdate, redraw);
    }
}

#[derive(Component)]
struct Hud;

fn setup(mut commands: Commands, camera: Single<Entity, With<Camera2d>>) {
    commands.spawn((
        Hud,
        ChildOf(*camera),
        Sprite::default(),
        Transform::from_xyz(0.0, 0.0, 100.0),
    ));
}

type Ink = [u8; 4];
const IVORY: Ink = [255, 246, 209, 255];
const GOLD: Ink = [255, 196, 50, 255];
const MINT: Ink = [99, 245, 196, 255];
const CORAL: Ink = [255, 83, 87, 255];
const NAVY: Ink = [17, 18, 38, 244];
const SLATE: Ink = [65, 69, 92, 255];

// Five columns per glyph, low bit at the top.
fn glyph(ch: u8) -> [u8; 5] {
    match ch {
        b'A' => [126, 9, 9, 9, 126],
        b'B' => [127, 73, 73, 73, 54],
        b'C' => [62, 65, 65, 65, 34],
        b'D' => [127, 65, 65, 65, 62],
        b'E' => [127, 73, 73, 73, 65],
        b'F' => [127, 9, 9, 9, 1],
        b'G' => [62, 65, 73, 73, 122],
        b'H' => [127, 8, 8, 8, 127],
        b'I' => [65, 65, 127, 65, 65],
        b'J' => [32, 64, 65, 63, 1],
        b'K' => [127, 8, 20, 34, 65],
        b'L' => [127, 64, 64, 64, 64],
        b'M' => [127, 2, 12, 2, 127],
        b'N' => [127, 4, 8, 16, 127],
        b'O' => [62, 65, 65, 65, 62],
        b'P' => [127, 9, 9, 9, 6],
        b'Q' => [62, 65, 81, 33, 94],
        b'R' => [127, 9, 25, 41, 70],
        b'S' => [38, 73, 73, 73, 50],
        b'T' => [1, 1, 127, 1, 1],
        b'U' => [63, 64, 64, 64, 63],
        b'V' => [31, 32, 64, 32, 31],
        b'W' => [127, 32, 24, 32, 127],
        b'X' => [99, 20, 8, 20, 99],
        b'Y' => [3, 4, 120, 4, 3],
        b'Z' => [97, 81, 73, 69, 67],
        b'0' => [62, 81, 73, 69, 62],
        b'1' => [0, 66, 127, 64, 0],
        b'2' => [98, 81, 73, 73, 70],
        b'3' => [34, 65, 73, 73, 54],
        b'4' => [24, 20, 18, 127, 16],
        b'5' => [39, 69, 69, 69, 57],
        b'6' => [62, 73, 73, 73, 50],
        b'7' => [1, 113, 9, 5, 3],
        b'8' => [54, 73, 73, 73, 54],
        b'9' => [38, 73, 73, 73, 62],
        b'+' => [8, 8, 62, 8, 8],
        b'!' => [0, 0, 95, 0, 0],
        b'-' => [8; 5],
        b'/' => [96, 16, 8, 4, 3],
        b'|' => [0, 0, 127, 0, 0],
        b'>' => [0, 65, 34, 20, 8],
        b'*' => [14, 31, 62, 31, 14],
        _ => [0; 5],
    }
}

fn label(canvas: &mut Canvas, x: usize, y: usize, text: &str, scale: usize, ink: Ink) {
    for (i, ch) in text.bytes().enumerate() {
        for (col, bits) in glyph(ch).into_iter().enumerate() {
            for row in 0..7 {
                if bits & (1 << row) != 0 {
                    canvas.rect(
                        x + (i * 6 + col) * scale,
                        y + row * scale,
                        scale,
                        scale,
                        ink,
                    );
                }
            }
        }
    }
}

fn centered(canvas: &mut Canvas, y: usize, text: &str, scale: usize, ink: Ink) {
    label(canvas, 213 - text.len() * 3 * scale, y, text, scale, ink);
}

#[derive(PartialEq)]
struct Display {
    state: GameState,
    stage: usize,
    bro: BroType,
    lives: i32,
    charges: i32,
    distance: usize,
    banner: Option<Color>,
    gamepad: bool,
}

#[allow(clippy::too_many_arguments)]
fn redraw(
    time: Res<Time>,
    mut progress: ResMut<GameProgress>,
    state: Res<State<GameState>>,
    level: Res<LevelWorld>,
    player: Single<&Transform, With<Player>>,
    pads: Query<&Gamepad>,
    mut sprite: Single<&mut Sprite, With<Hud>>,
    mut images: ResMut<Assets<Image>>,
    mut previous: Local<Option<Display>>,
) {
    if progress.banner_timer > 0.0 {
        progress.banner_timer -= time.delta_secs();
    }
    let view = Display {
        state: *state.get(),
        stage: progress.current_level,
        bro: progress.current_bro,
        lives: progress.lives,
        charges: progress.special_charges,
        distance: ((player.translation.x / level.helicopter_pos.x).clamp(0.0, 1.0) * 108.0)
            as usize,
        banner: (progress.banner_timer > 0.0).then_some(progress.banner_color),
        gamepad: !pads.is_empty(),
    };
    if previous.as_ref() == Some(&view) {
        return;
    }
    let mut c = Canvas::new(426, 240);

    // Left instrument cluster and route to the landing zone.
    c.rect(6, 6, 101, 25, NAVY);
    c.rect(6, 6, 2, 25, GOLD);
    label(&mut c, 13, 10, view.bro.name(), 1, IVORY);
    label(&mut c, 72, 10, "*", 1, CORAL);
    label(&mut c, 82, 10, &format!("X{}", view.lives), 1, IVORY);
    label(&mut c, 13, 20, "SPECIAL", 1, GOLD);
    for i in 0..view.bro.max_specials() as usize {
        c.rect(
            61 + i * 14,
            21,
            11,
            5,
            if i < view.charges.max(0) as usize {
                GOLD
            } else {
                SLATE
            },
        );
    }
    c.rect(294, 6, 126, 25, NAVY);
    label(
        &mut c,
        300,
        10,
        &format!("0{} / {}", view.stage + 1, level.level_name),
        1,
        IVORY,
    );
    c.rect(306, 23, 108, 2, SLATE);
    c.rect(306, 23, view.distance, 2, MINT);
    c.rect(305 + view.distance, 21, 3, 6, IVORY);
    label(&mut c, 408, 20, ">", 1, GOLD);

    if matches!(view.state, GameState::GameOver | GameState::Victory) {
        let won = view.state == GameState::Victory;
        let next = won && view.stage + 1 < progress.total_levels;
        let title = if next {
            "ZONE CLEAR"
        } else if won {
            "MISSION COMPLETE"
        } else {
            "SQUAD LOST"
        };
        let accent = if won { MINT } else { CORAL };
        c.rect(0, 0, 426, 240, [10, 7, 28, 145]);
        c.rect(50, 72, 326, 96, NAVY);
        c.rect(50, 72, 326, 2, accent);
        centered(&mut c, 86, title, 3, accent);
        centered(
            &mut c,
            119,
            &format!(
                "RESCUED {}   KILLS {}   SCORE {}",
                progress.bros_rescued, progress.kills, progress.score
            ),
            1,
            IVORY,
        );
        let action = if next { "NEXT ZONE" } else { "PLAY AGAIN" };
        let key = if view.gamepad { "START" } else { "ENTER" };
        centered(&mut c, 145, &format!("{}  /  {}", key, action), 1, GOLD);
    } else {
        if let Some(accent) = view.banner {
            let color = accent.to_srgba().to_u8_array();
            let width =
                (progress.banner_text.len() * 12).max(progress.banner_subtext.len() * 6) + 16;
            c.rect(213 - width / 2, 36, width, 34, NAVY);
            centered(&mut c, 41, &progress.banner_text, 2, color);
            centered(&mut c, 59, &progress.banner_subtext, 1, IVORY);
        }
        let hints = if view.gamepad {
            [
                ("PAD", "MOVE"),
                ("A", "JUMP"),
                ("X", "FIRE"),
                ("Y", "SPECIAL"),
                ("B", "KNIFE"),
                ("BACK", "RESET"),
            ]
        } else {
            [
                ("WASD", "MOVE"),
                ("SPACE", "JUMP"),
                ("J", "FIRE"),
                ("L", "SPECIAL"),
                ("E", "KNIFE"),
                ("R", "RESET"),
            ]
        };
        let width: usize = hints
            .iter()
            .map(|(key, action)| (key.len() + action.len()) * 6 + 15)
            .sum();
        let mut x = (426 - width) / 2;
        c.rect(x, 219, width, 15, NAVY);
        for (key, action) in hints {
            label(&mut c, x + 5, 223, key, 1, GOLD);
            x += key.len() * 6 + 5;
            label(&mut c, x + 5, 223, action, 1, IVORY);
            x += action.len() * 6 + 10;
        }
    }
    sprite.image = images.add(c.into_image());
    *previous = Some(view);
}
