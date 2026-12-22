use bevy::prelude::*;

use crate::{
    assets::{
        PortraitBank,
        portraits::{HUD_PORTRAIT_SIZE, draw_bro_portrait_state},
        sprites::Canvas,
    },
    entities::{
        boss::{ArmoredBoss, BossKind, BossPhase},
        bro::{BroType, Player},
        props::BroCage,
    },
    game_state::{GameProgress, GameState, MenuScreen, MenuState, TimeSlow},
    profile::UserProfile,
    world::levels::MISSIONS,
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
const BLACK: Ink = [6, 6, 10, 255];
const SHADOW: Ink = [12, 12, 18, 255];
const IVORY: Ink = [255, 246, 214, 255];
const WHITE: Ink = [255, 255, 255, 255];
const GOLD: Ink = [255, 206, 52, 255];
const MINT: Ink = [96, 244, 188, 255];
const CRIMSON: Ink = [238, 44, 46, 255];
const BRO_BLUE: Ink = [46, 126, 255, 255];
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
        b':' => [0, 0, 54, 0, 0],
        b'%' => [35, 19, 8, 100, 98],
        b'[' => [0, 127, 65, 65, 0],
        b']' => [0, 65, 65, 127, 0],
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

/// Draws a Bro-matched original Broforce special ammo icon (olive grenade for grenade bros,
/// horizontal red-nose mini-rocket for rocket/heavy bros!).
fn draw_special_pip(c: &mut Canvas, x: usize, y: usize, filled: bool, is_rocket: bool) {
    if is_rocket {
        let body = if filled { [186, 194, 206, 255] } else { SLATE };
        let nose = if filled { CRIMSON } else { [82, 86, 102, 255] };
        let fin = if filled {
            [112, 118, 132, 255]
        } else {
            [42, 46, 58, 255]
        };
        c.rect(x, y, 2, 1, fin);
        c.rect(x, y + 5, 2, 1, fin);
        c.rect(x + 1, y + 1, 5, 4, body);
        if filled {
            c.rect(x + 2, y + 1, 3, 1, WHITE);
        }
        c.rect(x + 6, y + 1, 2, 4, nose);
        c.rect(x + 8, y + 2, 1, 2, nose);
    } else {
        // Olive-green Broforce pineapple grenade (matches Rambro HUD in live original!)
        let olive = if filled { [92, 122, 54, 255] } else { SLATE };
        let hi = if filled {
            [146, 184, 86, 255]
        } else {
            [82, 86, 102, 255]
        };
        let pin = if filled {
            [182, 186, 194, 255]
        } else {
            [62, 66, 82, 255]
        };
        c.rect(x + 2, y, 3, 1, pin);
        c.rect(x + 4, y + 1, 2, 1, pin);
        c.rect(x + 1, y + 2, 5, 5, olive);
        c.rect(x + 2, y + 1, 3, 7, olive);
        if filled {
            c.rect(x + 2, y + 2, 2, 2, hi);
        }
    }
}

/// Draws the iconic circular white `+1` off-screen Bro cage rescue badge on screen edge!
fn draw_plus_one_badge(c: &mut Canvas, cx: i32, cy: i32) {
    let r2 = 81; // radius ~9px
    for dy in -10i32..=10 {
        for dx in -10i32..=10 {
            let d = dx * dx + dy * dy;
            if (56..=r2).contains(&d) {
                let px = cx + dx;
                let py = cy + dy;
                if (0..426).contains(&px) && (0..240).contains(&py) {
                    c.set(px as usize, py as usize, WHITE);
                }
            } else if d < 56 {
                let px = cx + dx;
                let py = cy + dy;
                if (0..426).contains(&px) && (0..240).contains(&py) {
                    c.set(px as usize, py as usize, [48, 128, 210, 175]);
                }
            }
        }
    }
    let tx = (cx - 5).max(0) as usize;
    let ty = (cy - 3).max(0) as usize;
    label(c, tx, ty, "+1", 1, WHITE);
}

#[derive(PartialEq)]
struct Display {
    state: GameState,
    stage: usize,
    bro: BroType,
    firing_face: bool,
    lives: i32,
    charges: i32,
    cage_indicator: Option<(bool, usize)>,
    banner: Option<(String, Color)>,
    buff_tag: &'static str,
    boss_bar: Option<(BossKind, BossPhase, usize)>,
    menu_screen: MenuScreen,
    menu_cursor: usize,
    music_pct: u32,
    sfx_pct: u32,
    shake_on: bool,
    completed_count: usize,
    best_score: u32,
    gamepad: bool,
}

#[allow(clippy::too_many_arguments)]
fn redraw(
    time: Res<Time>,
    mut progress: ResMut<GameProgress>,
    state: Res<State<GameState>>,
    profile: Res<UserProfile>,
    menu: Res<MenuState>,
    portraits: Res<PortraitBank>,
    slow_field: Option<Res<TimeSlow>>,
    player_q: Single<(&Player, &Transform)>,
    cam_q: Query<&Transform, (With<Camera2d>, Without<Player>)>,
    cage_q: Query<(&BroCage, &Transform)>,
    boss_q: Query<&ArmoredBoss>,
    pads: Query<&Gamepad>,
    mut sprite: Single<&mut Sprite, With<Hud>>,
    mut images: ResMut<Assets<Image>>,
    mut previous: Local<Option<Display>>,
) {
    if progress.banner_timer > 0.0 && *state.get() == GameState::Playing {
        progress.banner_timer -= time.delta_secs();
    }
    let (player, player_tf) = player_q.into_inner();
    let cam_pos = cam_q
        .single()
        .map(|t| t.translation.truncate())
        .unwrap_or(player_tf.translation.truncate());
    let buff_tag = if player.shield_timer > 0.0 {
        "SHIELD"
    } else if player.adrenaline_timer > 0.0 {
        "RUSH"
    } else if slow_field.as_deref().is_some_and(|s| s.timer > 0.0) {
        "SLOW-MO"
    } else {
        ""
    };

    // Nearest off-screen unfreed Bro cage indicator (`+1` white badge on left/right screen edge!)
    let cage_indicator = cage_q
        .iter()
        .filter(|(c, _)| !c.freed)
        .map(|(_, tf)| tf.translation.truncate())
        .filter(|p| (p.x - cam_pos.x).abs() > 195.0)
        .min_by(|a, b| {
            a.distance_squared(cam_pos)
                .total_cmp(&b.distance_squared(cam_pos))
        })
        .map(|p| {
            let on_right = p.x > cam_pos.x;
            let sy = (120.0 - (p.y - cam_pos.y)).clamp(38.0, 196.0) as usize;
            (on_right, sy)
        });

    let view = Display {
        state: *state.get(),
        stage: progress.current_level,
        bro: progress.current_bro,
        firing_face: player.fire_kick > 0.0,
        lives: progress.lives,
        charges: progress.special_charges,
        cage_indicator,
        banner: (progress.banner_timer > 0.0)
            .then(|| (progress.banner_text.clone(), progress.banner_color)),
        buff_tag,
        boss_bar: boss_q
            .iter()
            .find(|b| !b.is_dead())
            .map(|b| (b.kind, b.phase, (b.hp_fraction() * 140.0).round() as usize)),
        menu_screen: menu.screen,
        menu_cursor: menu.cursor,
        music_pct: (profile.music_volume * 100.0).round() as u32,
        sfx_pct: (profile.sfx_volume * 100.0).round() as u32,
        shake_on: profile.screen_shake,
        completed_count: profile.completed_missions.len(),
        best_score: profile.best_score,
        gamepad: !pads.is_empty(),
    };
    if previous.as_ref() == Some(&view) {
        return;
    }
    let mut c = Canvas::new(426, 240);

    // -----------------------------------------------------------------------
    // 0. Main Menu / Pause Overlay
    // -----------------------------------------------------------------------
    if matches!(view.state, GameState::MainMenu | GameState::Paused) {
        let is_main = view.state == GameState::MainMenu;
        c.rect(
            0,
            0,
            426,
            240,
            [10, 12, 22, if is_main { 188 } else { 168 }],
        );

        if is_main {
            let sub = format!("RESCUE WING  |  48 BROS  |  {} MISSIONS", MISSIONS.len());
            if view.menu_screen == MenuScreen::MissionSelect {
                centered_outlined(&mut c, 10, "BROFORCE", 3, CRIMSON);
                centered_outlined(&mut c, 34, &sub, 1, GOLD);
            } else {
                centered_outlined(&mut c, 18, "BROFORCE", 4, CRIMSON);
                centered_outlined(&mut c, 50, &sub, 1, GOLD);
            }
        } else {
            let py = if view.menu_screen == MenuScreen::MissionSelect {
                10
            } else {
                20
            };
            centered_outlined(&mut c, py, "PAUSED", 3, GOLD);
            let objective = match view.boss_bar.map(|(k, _, _)| k) {
                Some(BossKind::IronRhino) => "OBJECTIVE: DESTROY IRON RHINO & EXTRACT",
                Some(BossKind::SkyFortress) => "OBJECTIVE: DESTROY SKY FORTRESS & EXTRACT",
                None => "OBJECTIVE: REACH THE HELICOPTER LZ",
            };
            centered_outlined(&mut c, py + 24, objective, 1, IVORY);
        }

        // Centered menu panel (taller for 10-mission Mission Select)
        let (panel_y, panel_h) = if view.menu_screen == MenuScreen::MissionSelect {
            (46usize, 156usize)
        } else {
            (62usize, 134usize)
        };
        c.rect(68, panel_y, 290, panel_h, PANEL_BG);
        c.rect(68, panel_y, 290, 2, GOLD);
        c.rect(68, panel_y + panel_h - 2, 290, 2, GOLD);

        match view.menu_screen {
            MenuScreen::Top => {
                let continue_label = match profile.last_mission_id.as_deref() {
                    Some(id) => {
                        format!("CONTINUE  [{}]", id.replace('_', " ").to_ascii_uppercase())
                    }
                    None => "START CAMPAIGN".to_string(),
                };
                let items: Vec<String> = if is_main {
                    vec![
                        continue_label,
                        "NEW CAMPAIGN".to_string(),
                        format!(
                            "MISSION SELECT  [{}/{}]",
                            view.completed_count,
                            MISSIONS.len()
                        ),
                        "SETTINGS".to_string(),
                    ]
                } else {
                    vec![
                        "RESUME".to_string(),
                        "RESTART STAGE".to_string(),
                        "MISSION SELECT".to_string(),
                        "SETTINGS".to_string(),
                        "MAIN MENU".to_string(),
                    ]
                };

                for (i, text) in items.iter().enumerate() {
                    let y = 76 + i * 20;
                    let selected = i == view.menu_cursor;
                    if selected {
                        c.rect(86, y - 3, 254, 15, [42, 46, 66, 255]);
                        label(&mut c, 94, y + 1, ">", 1, GOLD);
                    }
                    label(
                        &mut c,
                        106,
                        y + 1,
                        text,
                        1,
                        if selected { GOLD } else { IVORY },
                    );
                }
            }
            MenuScreen::MissionSelect => {
                label(&mut c, 82, 52, "SELECT MISSION", 1, GOLD);
                for (i, spec) in MISSIONS.iter().enumerate() {
                    let y = 65 + i * 12;
                    let selected = i == view.menu_cursor;
                    if selected {
                        c.rect(78, y - 2, 270, 11, [42, 46, 66, 255]);
                        label(&mut c, 83, y, ">", 1, GOLD);
                    }
                    let cleared = if profile.is_mission_completed(spec.id) {
                        " [CLEAR]"
                    } else {
                        ""
                    };
                    let row = format!("{}{}", spec.name, cleared);
                    label(
                        &mut c,
                        92,
                        y,
                        &row,
                        1,
                        if selected {
                            GOLD
                        } else if !cleared.is_empty() {
                            MINT
                        } else {
                            IVORY
                        },
                    );
                }
                let back_y = 65 + MISSIONS.len() * 12 + 2;
                let back_sel = view.menu_cursor == MISSIONS.len();
                if back_sel {
                    c.rect(78, back_y - 2, 270, 11, [42, 46, 66, 255]);
                    label(&mut c, 83, back_y, ">", 1, GOLD);
                }
                label(
                    &mut c,
                    92,
                    back_y,
                    "BACK",
                    1,
                    if back_sel { GOLD } else { IVORY },
                );
            }
            MenuScreen::Settings => {
                label(&mut c, 92, 72, "AUDIO & DISPLAY SETTINGS", 1, GOLD);
                let rows = [
                    format!("MUSIC VOLUME:  {}%", view.music_pct),
                    format!("SFX VOLUME:    {}%", view.sfx_pct),
                    format!(
                        "SCREEN SHAKE:  {}",
                        if view.shake_on { "ON" } else { "OFF" }
                    ),
                    "BACK".to_string(),
                ];
                for (i, row) in rows.iter().enumerate() {
                    let y = 92 + i * 22;
                    let selected = i == view.menu_cursor;
                    if selected {
                        c.rect(86, y - 3, 254, 15, [42, 46, 66, 255]);
                        label(&mut c, 94, y + 1, ">", 1, GOLD);
                    }
                    label(
                        &mut c,
                        106,
                        y + 1,
                        row,
                        1,
                        if selected { GOLD } else { IVORY },
                    );
                }
                centered_outlined(&mut c, 180, "LEFT/RIGHT TO ADJUST", 1, MINT);
            }
        }

        // Footer stats + navigation hint
        let footer = format!(
            "BEST SCORE {}   CLEARED {}/{}   UP/DOWN  ENTER  ESC",
            view.best_score,
            view.completed_count,
            MISSIONS.len()
        );
        centered_outlined(&mut c, 206, &footer, 1, IVORY);
        if let Some(ref warn) = profile.load_warning {
            centered_outlined(&mut c, 222, &warn.to_ascii_uppercase(), 1, CRIMSON);
        }

        sprite.image = images.add(c.into_image());
        *previous = Some(view);
        return;
    }

    // -----------------------------------------------------------------------
    // 1. Bottom-left player panel and reactive portrait
    // -----------------------------------------------------------------------
    let lives = format!("LIVES {}", view.lives);
    let short_name: String = view.bro.name().chars().take(11).collect();
    let name_x = HUD_PORTRAIT_SIZE + lives.len() * 6 + 5;
    let plate_x = 18usize;
    let plate_h = 24usize;
    let plate_y = 240 - plate_h;
    // Leave room for longer callsigns and two-digit life counts.
    let plate_w = 114.max(name_x + short_name.len() * 6 + 2) - plate_x;
    c.rect(plate_x, plate_y, plate_w, plate_h, BLACK);
    c.rect(plate_x, plate_y, plate_w, 1, BRO_BLUE);
    c.rect(plate_x + plate_w - 1, plate_y, 1, plate_h, BRO_BLUE);

    draw_bro_portrait_state(
        &mut c,
        &portraits,
        view.bro,
        view.firing_face,
        view.lives <= 0,
        0,
        240 - HUD_PORTRAIT_SIZE,
    );

    let max_sp = view.bro.max_specials().max(1) as usize;
    let is_rocket_special = matches!(
        view.bro,
        BroType::Brommando
            | BroType::TankBro
            | BroType::Broracus
            | BroType::Brocketeer
            | BroType::Cherry
    );
    for i in 0..max_sp {
        draw_special_pip(
            &mut c,
            HUD_PORTRAIT_SIZE + i * 11,
            plate_y + 4,
            i < view.charges.max(0) as usize,
            is_rocket_special,
        );
    }
    if !view.buff_tag.is_empty() {
        label(&mut c, 70, plate_y + 5, view.buff_tag, 1, MINT);
    }

    label(&mut c, HUD_PORTRAIT_SIZE, plate_y + 14, &lives, 1, WHITE);
    label(&mut c, name_x, plate_y + 14, &short_name, 1, GOLD);

    // Off-screen `+1` prisoner cage indicator on right/left edge (exact match to original Broforce!)
    if let Some((on_right, cy)) = view.cage_indicator {
        let cx = if on_right { 414 } else { 12 };
        draw_plus_one_badge(&mut c, cx, cy as i32);
    }

    // -----------------------------------------------------------------------
    // 2. Boss Health Bar (top-center while Iron Rhino or Sky Fortress is active; sky stays clean!)
    // -----------------------------------------------------------------------
    if let Some((kind, phase, fill_w)) = view.boss_bar {
        let (tag, bar_col) = match (kind, phase) {
            (BossKind::IronRhino, BossPhase::Armor) => ("IRON RHINO  ARMOR", GOLD),
            (BossKind::IronRhino, BossPhase::Pursuit) => ("IRON RHINO  ENGINE", CRIMSON),
            (BossKind::SkyFortress, BossPhase::Armor) => ("SKY FORTRESS  ARMOR", GOLD),
            (BossKind::SkyFortress, BossPhase::Pursuit) => ("SKY FORTRESS  CORE", CRIMSON),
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

        // Minimal unobtrusive corner pause hint (keeps bottom screen clean like Broforce!)
        let (k_txt, a_txt) = if view.gamepad {
            ("START", "MENU")
        } else {
            ("ESC", "MENU")
        };
        let pill_w = (k_txt.len() + a_txt.len()) * 6 + 15;
        let px = 420usize.saturating_sub(pill_w);
        c.rect(px, 223, pill_w, 12, [16, 17, 24, 175]);
        label(&mut c, px + 4, 226, k_txt, 1, GOLD);
        label(&mut c, px + 4 + k_txt.len() * 6 + 5, 226, a_txt, 1, IVORY);
    }
    sprite.image = images.add(c.into_image());
    *previous = Some(view);
}
