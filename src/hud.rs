use bevy::prelude::*;

use crate::{
    assets::{portraits::draw_bro_portrait, sprites::Canvas},
    entities::{
        boss::{ArmoredBoss, BossPhase},
        bro::{BroType, Player},
    },
    game_state::{GameProgress, GameState, TimeSlow},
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
const BLACK: Ink = [14, 14, 22, 245];
const SHADOW: Ink = [12, 12, 18, 255];
const IVORY: Ink = [255, 246, 214, 255];
const GOLD: Ink = [255, 206, 52, 255];
const MINT: Ink = [96, 244, 188, 255];
const CRIMSON: Ink = [238, 44, 46, 255];
const PANEL_BG: Ink = [16, 17, 24, 232];
const SLATE: Ink = [62, 66, 82, 255];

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
        b'\'' => [0, 0, 7, 0, 0],
        b'.' => [0, 0, 96, 0, 0],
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

/// Renders Broforce-style chunky pixel text with a solid black outline around every pixel.
fn label_outlined(canvas: &mut Canvas, x: usize, y: usize, text: &str, scale: usize, ink: Ink) {
    let pad = if scale >= 3 { 2i32 } else { 1i32 };
    for dy in -pad..=pad {
        for dx in -pad..=pad {
            if dx == 0 && dy == 0 {
                continue;
            }
            let px = (x as i32 + dx).max(0) as usize;
            let py = (y as i32 + dy).max(0) as usize;
            label(canvas, px, py, text, scale, SHADOW);
        }
    }
    label(canvas, x, y, text, scale, ink);
}

fn centered_outlined(canvas: &mut Canvas, y: usize, text: &str, scale: usize, ink: Ink) {
    let w = text.len() * 6 * scale;
    let x = 213usize.saturating_sub(w / 2);
    label_outlined(canvas, x, y, text, scale, ink);
}

/// Draws a chunky Broforce grenade/special charge pip (7x8).
fn draw_special_pip(c: &mut Canvas, x: usize, y: usize, filled: bool) {
    let body = if filled { CRIMSON } else { SLATE };
    let hi = if filled { GOLD } else { [82, 86, 102, 255] };
    c.rect(x + 2, y, 3, 2, hi);
    c.rect(x + 1, y + 2, 5, 6, SHADOW);
    c.rect(x + 2, y + 2, 3, 5, body);
    c.set(x + 2, y + 3, hi);
}

/// Draws a pixel heart icon (7x6) for lives.
fn draw_heart(c: &mut Canvas, x: usize, y: usize) {
    c.rect(x + 1, y, 2, 2, CRIMSON);
    c.rect(x + 4, y, 2, 2, CRIMSON);
    c.rect(x, y + 1, 7, 2, CRIMSON);
    c.rect(x + 1, y + 3, 5, 1, CRIMSON);
    c.rect(x + 2, y + 4, 3, 1, CRIMSON);
    c.set(x + 3, y + 5, CRIMSON);
    c.set(x + 1, y + 1, GOLD);
}

#[derive(PartialEq)]
struct Display {
    state: GameState,
    stage: usize,
    bro: BroType,
    lives: i32,
    charges: i32,
    distance: usize,
    banner: Option<(String, Color)>,
    buff_tag: &'static str,
    boss_bar: Option<(BossPhase, usize)>,
    gamepad: bool,
}

#[allow(clippy::too_many_arguments)]
fn redraw(
    time: Res<Time>,
    mut progress: ResMut<GameProgress>,
    state: Res<State<GameState>>,
    level: Res<LevelWorld>,
    slow_field: Option<Res<TimeSlow>>,
    player_q: Single<(&Player, &Transform)>,
    boss_q: Query<&ArmoredBoss>,
    pads: Query<&Gamepad>,
    mut sprite: Single<&mut Sprite, With<Hud>>,
    mut images: ResMut<Assets<Image>>,
    mut previous: Local<Option<Display>>,
) {
    if progress.banner_timer > 0.0 {
        progress.banner_timer -= time.delta_secs();
    }
    let (player, player_tf) = player_q.into_inner();
    let buff_tag = if player.shield_timer > 0.0 {
        "SHIELD"
    } else if player.adrenaline_timer > 0.0 {
        "RUSH"
    } else if slow_field.as_deref().is_some_and(|s| s.timer > 0.0) {
        "SLOW-MO"
    } else {
        ""
    };

    let view = Display {
        state: *state.get(),
        stage: progress.current_level,
        bro: progress.current_bro,
        lives: progress.lives,
        charges: progress.special_charges,
        distance: ((player_tf.translation.x / level.helicopter_pos.x).clamp(0.0, 1.0) * 96.0)
            as usize,
        banner: (progress.banner_timer > 0.0)
            .then(|| (progress.banner_text.clone(), progress.banner_color)),
        buff_tag,
        boss_bar: boss_q
            .iter()
            .find(|b| !b.is_dead())
            .map(|b| (b.phase, (b.hp_fraction() * 140.0).round() as usize)),
        gamepad: !pads.is_empty(),
    };
    if previous.as_ref() == Some(&view) {
        return;
    }
    let mut c = Canvas::new(426, 240);

    // -----------------------------------------------------------------------
    // 1. Iconic Broforce Bottom-Left Portrait HUD (modeled on ref_1/2/3.jpg!)
    // -----------------------------------------------------------------------
    // Angled black nameplate behind portrait + stats
    let plate_x = 34usize;
    let plate_y = 205usize;
    let plate_h = 28usize;
    let plate_w = 136usize;
    for row in 0..plate_h {
        let slant = (plate_h - row) / 3;
        c.rect(plate_x, plate_y + row, plate_w - slant, 1, PANEL_BG);
    }
    c.rect(plate_x, plate_y, plate_w - plate_h / 3, 2, GOLD);
    c.rect(plate_x, plate_y + plate_h - 1, plate_w, 1, BLACK);

    // Chunky gold/black framed 26x26 character portrait in bottom-left corner
    c.rect(5, 202, 30, 32, BLACK);
    c.rect(6, 203, 28, 30, GOLD);
    draw_bro_portrait(&mut c, view.bro, 7, 205);

    // Top row on nameplate: Bro name + Special grenade pips
    let short_name: String = view.bro.name().chars().take(18).collect();
    label(&mut c, 39, 209, &short_name, 1, IVORY);

    // Bottom row on nameplate: Lives heart + count + Special pips + active buff tag
    draw_heart(&mut c, 39, 222);
    label(&mut c, 48, 221, &format!("X{}", view.lives), 1, IVORY);

    let max_sp = view.bro.max_specials().max(1) as usize;
    for i in 0..max_sp {
        draw_special_pip(&mut c, 72 + i * 9, 220, i < view.charges.max(0) as usize);
    }
    if !view.buff_tag.is_empty() {
        label(&mut c, 108, 221, view.buff_tag, 1, MINT);
    }

    // -----------------------------------------------------------------------
    // 2. Compact Top-Right Extraction Route Strip (keeps bright sky open!)
    // -----------------------------------------------------------------------
    c.rect(300, 6, 120, 21, PANEL_BG);
    c.rect(300, 6, 120, 1, GOLD);
    label(
        &mut c,
        305,
        9,
        &format!("0{} {}", view.stage + 1, level.level_name),
        1,
        IVORY,
    );
    c.rect(306, 20, 96, 2, SLATE);
    c.rect(306, 20, view.distance, 2, MINT);
    c.rect(305 + view.distance, 18, 3, 6, IVORY);
    label(&mut c, 408, 17, ">", 1, GOLD);

    // -----------------------------------------------------------------------
    // 2b. Boss Health Bar (top-center while Iron Rhino APC is active)
    // -----------------------------------------------------------------------
    if let Some((phase, fill_w)) = view.boss_bar {
        let (tag, bar_col) = match phase {
            BossPhase::Armor => ("IRON RHINO  ARMOR", GOLD),
            BossPhase::Pursuit => ("IRON RHINO  ENGINE", CRIMSON),
        };
        let bx = 136usize;
        c.rect(bx, 6, 154, 21, PANEL_BG);
        c.rect(bx, 6, 154, 1, bar_col);
        label(&mut c, bx + 7, 9, tag, 1, IVORY);
        c.rect(bx + 7, 19, 140, 5, SHADOW);
        c.rect(bx + 7, 19, fill_w.min(140), 5, bar_col);
    }

    // -----------------------------------------------------------------------
    // 3. Overlays (Victory / Game Over) OR Cinema Outlined Banners & Controls
    // -----------------------------------------------------------------------
    if matches!(view.state, GameState::GameOver | GameState::Victory) {
        let won = view.state == GameState::Victory;
        let next = won && view.stage + 1 < progress.total_levels;
        let title = if next {
            "AREA LIBERATED!"
        } else if won {
            "MISSION COMPLETE!"
        } else {
            "BRO DOWN!"
        };
        let accent = if won { GOLD } else { CRIMSON };
        c.rect(0, 0, 426, 240, [10, 8, 16, 150]);
        c.rect(0, 74, 426, 94, PANEL_BG);
        c.rect(0, 74, 426, 2, accent);
        c.rect(0, 166, 426, 2, accent);
        let scale = if title.len() > 14 { 2 } else { 3 };
        centered_outlined(&mut c, 86, title, scale, accent);
        centered_outlined(
            &mut c,
            120,
            &format!(
                "RESCUED {}   KILLS {}   SCORE {}",
                progress.bros_rescued, progress.kills, progress.score
            ),
            1,
            IVORY,
        );
        let action = if next { "NEXT STAGE" } else { "PLAY AGAIN" };
        let key = if view.gamepad { "START" } else { "ENTER" };
        centered_outlined(
            &mut c,
            144,
            &format!("PRESS {}  /  {}", key, action),
            1,
            GOLD,
        );
    } else {
        if let Some((_, accent)) = view.banner {
            // Iconic full-width Broforce cinema banner (modeled on LET'S GO! in ref_1.jpg!)
            let color = accent.to_srgba().to_u8_array();
            c.rect(0, 46, 426, 44, [12, 14, 22, 118]);
            c.rect(0, 46, 426, 1, color);
            c.rect(0, 89, 426, 1, color);
            let title_scale = if progress.banner_text.len() <= 13 {
                3
            } else {
                2
            };
            let title_y = if title_scale == 3 { 51 } else { 54 };
            centered_outlined(&mut c, title_y, &progress.banner_text, title_scale, color);
            centered_outlined(&mut c, 77, &progress.banner_subtext, 1, IVORY);
        }

        // Compact bottom-right keybind strip (leaves bottom-left portrait completely clear!)
        let hints: &[(&str, &str)] = if view.gamepad {
            &[("A", "JMP"), ("X", "FIR"), ("Y", "SPC"), ("B", "KNF")]
        } else {
            &[
                ("WASD", "MOV"),
                ("SPC", "JMP"),
                ("J", "FIR"),
                ("L", "SPC"),
                ("E", "KNF"),
                ("R", "RST"),
            ]
        };
        let width: usize = hints
            .iter()
            .map(|(key, action)| (key.len() + action.len()) * 6 + 9)
            .sum::<usize>()
            + 6;
        let mut x = 420usize.saturating_sub(width);
        c.rect(x, 221, width, 13, PANEL_BG);
        for (key, action) in hints {
            label(&mut c, x + 4, 224, key, 1, GOLD);
            x += key.len() * 6 + 5;
            label(&mut c, x + 2, 224, action, 1, IVORY);
            x += action.len() * 6 + 4;
        }
    }
    sprite.image = images.add(c.into_image());
    *previous = Some(view);
}
