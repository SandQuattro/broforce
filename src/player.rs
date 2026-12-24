//! Rambro (BroType 0) — playable hero reconstructed from the original `Rambo`
//! prefab and `TestVanDammeAnim` / `BroBase` / `Rambro` movement rules.
//!
//! Frame sheets are the original `RAMBO_anim` (32×32 grid) and
//! `RAMBRO_gun_anim` textures; row/column rules follow
//! `AnimateActualIdleFrames`, `AnimateActualNewRunningFrames`,
//! `AnimateActualJumpingFrames`, `AnimateActualIdleDuckingFrames`,
//! `AnimateActualDuckingRunning`, `AnimateClimbingLadder`,
//! `AnimateWallDrag`/`AnimateWallClimb` (knife-climbing frames), and
//! `SetGunSprite` / `RunGun`.

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::assets::bro_defs::{self, BroDef};
use crate::assets::{HudSprites, PlayerSprites, local_assets_dir};
use crate::audio::{Sfx, emit_sfx, weapon_sfx};
use crate::cutscene::CutsceneState;
use crate::extraction::ExtractionState;
use crate::hud::{HudAvatar, HudGrenadePip};
use crate::input::PlayerInput;
use crate::level::LevelData;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::terrain::{
    CellDamageResult, TerrainGrid, TerrainHealth, collides_solid_centered, damage_terrain_cell,
    move_and_collide, standing_on_solid, sweep_hit_solid_cell, sweep_solid_centered,
};
use crate::vfx::{CameraShake, VfxEvent, emit_vfx};

// Original `Rambo` prefab + `TestVanDammeAnim` constants.
const BODY_SIZE: f32 = 32.0;
pub(crate) const SPRITE_OFFSET_Y: f32 = 15.0;
#[cfg(test)]
const COLLIDER_HALF: Vec2 = Vec2::new(5.0, 9.5); // Unity BoxCollider (combat hitbox)
/// Terrain movement box: 10×14 px (< 16 px tile) matching `TestVanDammeAnim`'s
/// feet/waist terrain raycasts so the hero can walk and crawl through any
/// 1-tile-high tunnel chewed with bullets or melee.
const TERRAIN_HALF: Vec2 = Vec2::new(5.0, 7.0);
#[cfg(test)]
const RUN_SPEED: f32 = 110.0;
const RUN_ACCEL: f32 = 220.0; // speed * 2
const RUN_REVERSE_ACCEL: f32 = 286.0; // speed * 2.6
const GROUND_FRICTION: f32 = 25.0;
const GRAVITY: f32 = 1100.0;
const WALL_DRAG_MAX_FALL: f32 = -40.0; // ClampWallDragYI
#[cfg(test)]
const KNIFE_CLIMB_STAB_HEIGHT: f32 = 18.0; // knifeClimbStabHeight
const WALL_CLIMB_BOOST: f32 = 190.0; // AnimateWallClimb: yI = 190 on frame 8
const KNIFE_RESET_CLIMB: f32 = 12.0; // AnimateWallClimb hand switch threshold
const WALL_JUMP_X: f32 = 125.0;
const WALL_JUMP_Y: f32 = 255.0;
const GUN_ANIM_STEP: f32 = 0.0334; // TestVanDammeAnim.RunGun
const BULLET_SPEED: f32 = 400.0;
const BULLET_SPREAD: f32 = 20.0; // UseFire Random.Range(-20, 20)
const BULLET_ANIM_RATE: f32 = 0.04;
const BULLET_HALF: Vec2 = Vec2::new(3.0, 2.5);
const IDLE_FRAME_RATE: f32 = 0.0667;
const RUN_FRAME_RATE: f32 = 0.025; // runningFrameRate
const LADDER_UP_FRAME_RATE: f32 = 0.02; // AnimateClimbingLadder (old frames)
const LADDER_DOWN_FRAME_RATE: f32 = 0.033;
const WALL_CLIMB_FRAME_RATE: f32 = 0.033;
const WALL_CLIMB_BOOST_RATE: f32 = 0.02;
const WALL_CLIMB_HOLD_RATE: f32 = 0.0222;
const MAX_DT: f32 = 0.0334; // TestVanDammeAnim.SetDeltaTime
const SPECIAL_FRAME_RATE: f32 = 0.0334; // AnimateSpecial (new throwing frames)
const MELEE_DURATION: f32 = 0.20; // 6 frames of row 10 @ 0.0333s
const MELEE_COOLDOWN: f32 = 0.26;
const MELEE_STRIKE_AT: f32 = 0.14;
const GRENADE_HALF: Vec2 = Vec2::new(4.0, 4.0);
const GRENADE_LIFE: f32 = 1.8;

pub const Z_PLAYER: f32 = -90.0;
pub const Z_BULLET: f32 = -85.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Idle,
    Run,
    Air,
    DuckIdle,
    DuckRun,
    Ladder,
    WallDrag,
    WallClimb,
}

/// `Player1Bubble` ReactionBubble timing from the original: flies in from
/// yStart-5 to yStart during the first tween, holds, then rises by 5 and
/// disappears after `life` (1.5 s) of clamped 0.033 s ticks.
/// Active slow-motion effect (`TimeBro` / `Anderbro` special): slows Mooks
/// and enemy bullets to 25% speed while `timer > 0.0`.
#[derive(Resource, Default)]
pub struct TimeSlow {
    pub timer: f32,
}

/// Distinct per-bro special behaviors: overrides the leftover `BroBase`
/// `specialGrenade` field for bros whose original C# `UseSpecial()` performs a
/// custom ability (rockets, dash, Noisy Cricket, time-slow, jetpack, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BroSpecialKind {
    Grenade,
    RocketBarrage,
    TurkeyBomb,
    SwordDash,
    GuidedMissile,
    NoisyCricket,
    MetalMode,
    LockOnVolley,
    WhipCrack,
    ChainsawCharge,
    TimeSlow,
    TwinVolley,
    MacheteFan,
    ShockwaveSlash,
    FlameCone,
    JetpackBoost,
    Chakram,
}

pub fn special_kind(def: &BroDef) -> BroSpecialKind {
    match def.id {
        1 => BroSpecialKind::RocketBarrage, // Brommando: 4-rocket barrage
        5 => BroSpecialKind::TurkeyBomb,    // MacBrover: explosive lure decoy
        6 | 24 => BroSpecialKind::SwordDash, // Brode & TheBrode: katana dash
        7 => BroSpecialKind::GuidedMissile, // BroDredd: homing super-missile
        8 => BroSpecialKind::NoisyCricket,  // BroInBlack: huge blast + recoil
        10 => BroSpecialKind::MetalMode,    // Brominator: T-800 invuln + burst
        11 => BroSpecialKind::LockOnVolley, // Brobocop: 5 homing rounds
        12 => BroSpecialKind::WhipCrack,    // Indiana: long piercing stun whip
        13 => BroSpecialKind::ChainsawCharge, // Ash: chainsaw forward charge
        14 | 19 => BroSpecialKind::TimeSlow, // Anderbro & TimeBro: bullet time
        15 => BroSpecialKind::TwinVolley,   // Boondock: 6-shot twin fan
        16 => BroSpecialKind::MacheteFan,   // Brochete: 5-machete fan
        17 | 31 => BroSpecialKind::ShockwaveSlash, // Bronan & Brolander
        18 => BroSpecialKind::FlameCone,    // Ripbro: 8-jet flamethrower cone
        27 => BroSpecialKind::JetpackBoost, // Brocketeer: upward rocket boost
        35 => BroSpecialKind::Chakram,      // Xebro: boomerang chakram
        _ => BroSpecialKind::Grenade,
    }
}

/// Selected playable hero definition (chosen at startup / bro switch).
#[derive(Resource, Clone, Copy)]
pub struct ActiveBroDef(pub BroDef);

/// Number of player lives shown in HUD (`LIVES N`); cage rescues add +1.
#[derive(Resource)]
pub struct PlayerLives(pub u32);

/// Requested bro swap handled by `apply_bro_switch`.
/// `.0` is the target bro; `.1` is true for respawns that return to the
/// checkpoint (`RespawnBro` after death), false for in-place swaps (rescues
/// and debug cycling keep the current transform).
#[derive(Resource, Default)]
pub struct PendingBroSwitch(pub Option<BroDef>, pub bool);

/// Health/invulnerability state for the hero (original heroes die in one hit).
#[derive(Component, Default)]
pub struct PlayerLife {
    pub dead: bool,
    pub timer: f32,
    pub invuln: f32,
    /// Set once the death has deducted a life, shown the skull avatar and
    /// switched the body to the death frame.
    pub hit_applied: bool,
}

/// Marker on the player entity while the HeroTransport intro has not released
/// the bro yet (hidden, frozen, camera stays at start position).
#[derive(Component)]
pub struct PlayerIntro {
    pub pending: bool,
}

/// Knife melee slash state (`V`/`F`/`U`/RMB): plays row 10 cols 0..5 and
/// spawns a wide high-damage slash hitbox + chips adjacent destructible tiles.
#[derive(Component, Default)]
pub struct PlayerMelee {
    pub timer: f32,
    pub cooldown: f32,
    pub struck: bool,
}

#[derive(Component)]
pub struct PlayerBubble {
    pub counter: f32,
}

#[derive(Component, Clone)]
pub struct Player {
    pub spawn: Vec2,
    pub vel: Vec2,
    pub facing: f32,
    pub grounded: bool,
    pub ducking: bool,
    pub on_ladder: bool,
    /// `-1` clinging to left wall, `+1` clinging to right wall, `0` none.
    pub wall_dir: i32,
    pub action: Action,
    pub frame: i32,
    pub frame_counter: f32,
    pub frame_rate: f32,
    pub coyote: f32,
    pub jump_buffer: f32,
    pub fire_counter: f32,
    pub was_fire: bool,
    pub gun_frame: i32,
    pub gun_counter: f32,
    /// Alternating wall-climb hand (`TestVanDammeAnim.knifeHand`).
    pub knife_hand: i32,
    /// Last knife stab height (`TestVanDammeAnim.lastKnifeClimbStabY`).
    pub last_knife_stab_y: f32,
    pub special_ammo: u8,
    pub using_special: bool,
    pub special_thrown: bool,
}

#[derive(Component)]
pub struct GunVisual;

#[derive(Component)]
pub struct Bullet {
    pub vel: Vec2,
    pub life: f32,
    pub anim_time: f32,
    pub def: bro_defs::ProjectileDef,
    pub pierce_left: i32,
    pub hit_cooldown: f32,
}

/// Deterministic PRNG for the original's `Random.Range(-20, 20)` spread.
fn spread_next(state: &mut u32) -> f32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let unit = ((*state >> 8) as f32) / ((1u32 << 24) as f32);
    (unit * 2.0 - 1.0) * BULLET_SPREAD
}

/// `TollBroad.FireWeapon`: 6 flameProjectiles scattered in a cone plus the
/// main projectile (damage 5). Returns `(velocity, damage)` for the pellets.
fn toll_broad_pellets(facing: f32) -> Vec<(Vec2, i32)> {
    const ANGLES: [f32; 6] = [-0.5, -0.3, -0.12, 0.12, 0.3, 0.5];
    const SPEEDS: [f32; 6] = [260.0, 260.0, 260.0, 260.0, 140.0, 260.0];
    const DAMAGE: [i32; 6] = [3, 5, 5, 5, 5, 5];
    (0..6)
        .map(|i| {
            let v = Vec2::from_angle(ANGLES[i]).rotate(Vec2::new(facing * SPEEDS[i], 0.0));
            (v, DAMAGE[i])
        })
        .collect()
}

fn chakram_def(sdef: bro_defs::SpecialDef) -> bro_defs::ProjectileDef {
    bro_defs::ProjectileDef {
        class: "Chakram",
        sprite: sdef.sprite,
        frame_w: sdef.frame_w,
        frame_h: sdef.frame_h,
        frames: sdef.frames,
        draw_w: sdef.draw_w,
        draw_h: sdef.draw_h,
        damage: sdef.damage,
        life: 1.2,
        size: 5.0,
        affect_scenery: false,
        wide: true,
        horizontal: false,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 6,
    }
}

fn frame_rect(col: usize, row: usize) -> Rect {
    Rect::new(
        col as f32 * BODY_SIZE,
        row as f32 * BODY_SIZE,
        (col + 1) as f32 * BODY_SIZE,
        (row + 1) as f32 * BODY_SIZE,
    )
}

/// `TestVanDammeAnim.AnimateWallDrag` knifing frames (row 2): hand even uses
/// cols 12..16, odd uses 22..26; while rising fast (`yI > 100`) the frame is
/// clamped to 0..1 (`set_frame(1)`).
fn wall_drag_frame(frame: i32, knife_hand: i32, vel_y: f32) -> (usize, usize) {
    let f = frame.max(0);
    let base = if knife_hand.rem_euclid(2) == 0 {
        12
    } else {
        22
    };
    if vel_y > 100.0 {
        (base + f.min(1) as usize, 2)
    } else {
        (base + f.min(4) as usize, 2)
    }
}

/// `TestVanDammeAnim.AnimateWallClimb` knifing frames (row 2):
/// frames 0..8 -> cols 12..16 / 22..26; frames >= 8 stretch the arm upward
/// through cols 16..21 / 26..31 as the unit rises from the last stab.
fn wall_climb_frame(frame: i32, knife_hand: i32, climbed_since_stab: f32) -> (usize, usize) {
    let even = knife_hand.rem_euclid(2) == 0;
    if frame < 8 {
        let base = if even { 12 } else { 22 };
        (base + frame.clamp(0, 4) as usize, 2)
    } else {
        let reach = (climbed_since_stab * 0.5).clamp(0.0, 5.0) as usize;
        let base = if even { 16 } else { 26 };
        (base + reach, 2)
    }
}

/// Body frame `(column, row)` in `RAMBO_anim` for the current action/velocity.
///
/// Row 0 col 0 is the single standing idle frame (`AnimateActualIdleFrames` uses
/// `frame % 1`, whereas col 1 is a jump/stride pose); row 0 col 6 is the single
/// crouching idle frame (`AnimateActualIdleDuckingFrames` uses `6 + frame % 1`).
#[cfg(test)]
fn body_frame(action: Action, frame: i32, vel: Vec2) -> (usize, usize) {
    body_frame_with_flags(action, frame, vel, true)
}

fn body_frame_with_flags(
    action: Action,
    frame: i32,
    vel: Vec2,
    use_new_ducking_frames: bool,
) -> (usize, usize) {
    let f = frame.max(0);
    match action {
        Action::Idle => (0, 0),
        Action::Run => ((f % 8) as usize, 1),
        Action::DuckIdle => (6, 0),
        Action::DuckRun => {
            if use_new_ducking_frames {
                (8 + (f % 8) as usize, 1)
            } else {
                (6 + (f % 4) as usize, 0)
            }
        }
        Action::Ladder => {
            if vel.y < 0.0 {
                (8 + (f % 3) as usize, 5)
            } else {
                ((f % 8) as usize, 5)
            }
        }
        Action::WallDrag => wall_drag_frame(f, 0, 0.0),
        Action::WallClimb => wall_climb_frame(f, 0, 0.0),
        Action::Air => {
            // Rambo has `useNewFrames = 1`: rising uses frames 0..2 (moving)
            // or 6..8 (static); falling/near-peak uses 3..5 or 9..11.
            if vel.y > 20.0 {
                if vel.x.abs() > 50.0 {
                    ((f % 3) as usize, 2)
                } else {
                    (6 + (f % 3) as usize, 2)
                }
            } else if vel.x.abs() > 50.0 {
                (3 + (f % 3) as usize, 2)
            } else {
                (9 + (f % 3) as usize, 2)
            }
        }
    }
}

/// State updates from `TestVanDammeAnim.AnimateWallClimb` (new knife frames):
/// frame 8 launches a 190 px/s upward stab and records the stab height;
/// frame 1 holds the wind-up while rising fast; once the unit has climbed
/// 12 px past the last stab, the animation resets and the other hand takes over.
fn animate_knife_wall_climb(player: &mut Player, y: f32, stab_height: f32) {
    if player.frame == 8 {
        player.vel.y = WALL_CLIMB_BOOST;
        player.frame_rate = WALL_CLIMB_BOOST_RATE;
        player.last_knife_stab_y = y + stab_height;
    }
    if player.frame < 8 {
        if player.frame == 1 {
            player.frame_rate = WALL_CLIMB_HOLD_RATE;
            if player.vel.y > 16.0 {
                player.frame -= 1;
            } else {
                player.frame_rate = WALL_CLIMB_FRAME_RATE;
            }
        }
    } else {
        let climbed = y + stab_height - player.last_knife_stab_y;
        if climbed > KNIFE_RESET_CLIMB {
            player.frame = -1;
            player.knife_hand += 1;
        }
    }
}

fn apply_ground_friction(vel_x: f32, t: f32) -> f32 {
    vel_x * (1.0 - GROUND_FRICTION * t).max(0.0)
}

fn accel_right(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x < 25.0 {
        x = 25.0;
    }
    x += RUN_ACCEL * t;
    if x > max_speed {
        x = max_speed;
    } else if x < 50.0 {
        x += RUN_REVERSE_ACCEL * t;
        x = x.min(max_speed);
    }
    x
}

fn accel_left(vel_x: f32, max_speed: f32, t: f32) -> f32 {
    let mut x = vel_x;
    if x > -25.0 {
        x = -25.0;
    }
    x -= RUN_ACCEL * t;
    if x < -max_speed {
        x = -max_speed;
    } else if x > -50.0 {
        x -= RUN_REVERSE_ACCEL * t;
        x = x.max(-max_speed);
    }
    x
}

/// `SetGunPosition(x, y)` offsets applied by the original animation states:
/// ducking uses (2, -1); jumping uses (0, 0) rising, (0, 2) fast fall and
/// (0, 1) neutral air; idle/run/wall/ladder use (0, 0).
fn gun_offset(action: Action, vel_y: f32) -> Vec2 {
    match action {
        Action::DuckIdle | Action::DuckRun => Vec2::new(2.0, -1.0),
        Action::Air => {
            if vel_y > 20.0 {
                Vec2::ZERO
            } else if vel_y < -55.0 {
                Vec2::new(0.0, 2.0)
            } else {
                Vec2::new(0.0, 1.0)
            }
        }
        _ => Vec2::ZERO,
    }
}

pub(crate) fn reset_state(player: &mut Player) {
    player.vel = Vec2::ZERO;
    player.facing = 1.0;
    player.grounded = false;
    player.ducking = false;
    player.on_ladder = false;
    player.wall_dir = 0;
    player.action = Action::Idle;
    player.frame = 0;
    player.frame_counter = 0.0;
    player.frame_rate = IDLE_FRAME_RATE;
    player.coyote = 0.0;
    player.jump_buffer = 0.0;
    player.fire_counter = 0.0;
    player.was_fire = false;
    player.gun_frame = 0;
    player.gun_counter = 0.0;
    player.knife_hand = 0;
    player.last_knife_stab_y = 0.0;
    player.using_special = false;
    player.special_thrown = false;
}

pub(crate) fn reset_to_spawn(player: &mut Player, transform: &mut Transform) {
    reset_state(player);
    transform.translation.x = player.spawn.x;
    transform.translation.y = player.spawn.y + SPRITE_OFFSET_Y;
}

pub fn spawn_player(
    commands: &mut Commands,
    sprites: &PlayerSprites,
    level: &LevelData,
    bro: &BroDef,
) -> Entity {
    let spawn = Vec2::new(
        level.spawn_tile.0 as f32 * TILE,
        level.spawn_tile.1 as f32 * TILE,
    );
    let body = commands
        .spawn((
            Sprite {
                image: sprites.body.clone(),
                rect: Some(frame_rect(0, 0)),
                custom_size: Some(Vec2::splat(BODY_SIZE)),
                ..default()
            },
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Visibility::Hidden,
            PlayerIntro { pending: true },
            PlayerLife::default(),
            PlayerMelee::default(),
            Player {
                spawn,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
                fire_counter: 0.07,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: bro.special_ammo,
                using_special: false,
                special_thrown: false,
            },
        ))
        .id();
    commands.spawn((
        GunVisual,
        Sprite {
            image: sprites.gun.clone(),
            rect: Some(frame_rect(0, 0)),
            custom_size: Some(Vec2::splat(BODY_SIZE)),
            ..default()
        },
        Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER + 0.1),
        Visibility::Hidden,
    ));
    // `Player1Bubble` is a child of the hero at local (1, 15) in original
    // feet-space; our transform is already feet + SPRITE_OFFSET_Y (15).
    commands.entity(body).with_children(|parent| {
        parent.spawn((
            Sprite {
                image: sprites.indicator.clone(),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            // SpriteSM vertices span local y 0..32 (origin at bottom).
            Transform::from_xyz(1.0, 16.0, 1.0),
            PlayerBubble { counter: 0.0 },
        ));
    });
    body
}

#[derive(SystemParam)]
pub struct PlayerFeedback<'w> {
    pub cutscene: Option<Res<'w, CutsceneState>>,
    pub fail: Option<Res<'w, crate::flow::MissionFail>>,
    pub extraction: Option<Res<'w, ExtractionState>>,
    pub time_slow: Option<ResMut<'w, TimeSlow>>,
    pub sfx: Option<ResMut<'w, Messages<Sfx>>>,
    pub vfx: Option<ResMut<'w, Messages<VfxEvent>>>,
    pub booms: Option<ResMut<'w, Messages<Explosion>>>,
    pub stuns: Option<ResMut<'w, Messages<FlashStun>>>,
    pub terrain_hp: Option<ResMut<'w, TerrainHealth>>,
    pub dirty: Option<ResMut<'w, crate::terrain::TerrainDirty>>,
    pub level: Option<Res<'w, LevelData>>,
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    sprites: Res<PlayerSprites>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut fb: PlayerFeedback,
    mut grid: ResMut<TerrainGrid>,
    mut rng: Local<u32>,
    mut player_q: Query<(
        &mut Player,
        &mut Transform,
        &mut Sprite,
        Option<&PlayerIntro>,
        Option<&mut PlayerLife>,
        Option<&mut PlayerMelee>,
    )>,
    mut gun_q: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (With<GunVisual>, Without<Player>),
    >,
) {
    let Ok((mut player, mut transform, mut body_sprite, intro, mut life, mut melee)) =
        player_q.single_mut()
    else {
        return;
    };
    if intro.is_some_and(|i| i.pending) {
        return;
    }
    if life.as_deref().is_some_and(|l| l.dead) {
        return;
    }
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
        || fb.extraction.as_deref().is_some_and(|e| e.is_boarded())
    {
        return;
    }
    let def = active_bro.map(|a| a.0).unwrap_or(bro_defs::BROS[0]);
    let run_speed = def.speed;
    let jump_force = def.jump_force;
    let max_fall_speed = def.max_fall_speed;
    let jump_time = def.jump_time;
    // Some melee bros (e.g. Broheart) leave `fireRate = 0` in their prefab;
    // guard against an infinite `while fire_counter >= fire_rate` loop.
    let fire_rate = if def.fire_rate > 0.0 {
        def.fire_rate.max(0.033)
    } else {
        0.25
    };
    let knife_stab_height = def.knife_climb_stab_height;
    let t = time.delta_secs().clamp(0.0, MAX_DT);
    if let Some(ts) = fb.time_slow.as_deref_mut()
        && ts.timer > 0.0
    {
        ts.timer = (ts.timer - t).max(0.0);
    }

    // Quick respawn on `R`; falling into a bottomless chasm kills the hero.
    let mut pos = transform.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    if input.respawn_just_pressed {
        reset_to_spawn(&mut player, &mut transform);
        if let Some(m) = melee.as_deref_mut() {
            *m = PlayerMelee::default();
        }
        pos = player.spawn;
    } else if pos.y < -TILE * 3.0 {
        if let Some(l) = life.as_deref_mut() {
            l.dead = true;
            l.timer = 1.8;
            l.hit_applied = false;
            if let Some(m) = melee.as_deref_mut() {
                *m = PlayerMelee::default();
            }
            return;
        }
        reset_to_spawn(&mut player, &mut transform);
        pos = player.spawn;
    }

    // --- Knife melee slash timer & trigger (`V`/`F`/`U`/RMB). ---
    if let Some(m) = melee.as_deref_mut() {
        if m.cooldown > 0.0 {
            m.cooldown = (m.cooldown - t).max(0.0);
        }
        if m.timer > 0.0 {
            m.timer = (m.timer - t).max(0.0);
        }
        if input.melee_just_pressed
            && m.cooldown <= 0.0
            && !player.using_special
            && !player.on_ladder
            && player.wall_dir == 0
        {
            m.timer = MELEE_DURATION;
            m.cooldown = MELEE_COOLDOWN;
            m.struck = false;
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        }
    }
    let melee_active = melee.as_deref().is_some_and(|m| m.timer > 0.0);

    // --- Frame counter (TestVanDammeAnim.Update). ---
    player.frame_counter += t;
    while player.frame_counter > player.frame_rate {
        player.frame_counter -= player.frame_rate;
        player.frame += 1;
    }

    // --- Facing. ---
    if input.move_x < 0.0 {
        player.facing = -1.0;
    } else if input.move_x > 0.0 {
        player.facing = 1.0;
    }

    // --- Special attack (PressSpecial / AnimateSpecial). ---
    let skind = special_kind(&def);
    let can_use_special = skind != BroSpecialKind::Grenade || def.special.class != "None";
    if input.special_just_pressed
        && !player.using_special
        && !melee_active
        && player.special_ammo > 0
        && can_use_special
        && !player.on_ladder
        && player.wall_dir == 0
    {
        player.using_special = true;
        player.special_thrown = false;
        player.frame = 0;
        player.frame_counter = 0.0;
        player.frame_rate = SPECIAL_FRAME_RATE;
    }

    // --- Ladder engagement (climb up/down onto ladders, jump off cleanly). ---
    let mut ladder_col = grid.ladder_at_feet(pos);
    if ladder_col.is_none() && input.move_y < 0.0 {
        ladder_col = grid.ladder_below_feet(pos);
    }
    if !player.on_ladder {
        if let Some(col) = ladder_col
            && input.move_y != 0.0
        {
            player.on_ladder = true;
            player.grounded = false;
            player.ducking = false;
            player.wall_dir = 0;
            player.vel = Vec2::ZERO;
            pos.x = col as f32 * TILE;
        }
    } else if ladder_col.is_none() {
        player.on_ladder = false;
    }

    let mut new_pos = pos;
    let mut wall_climbing = false;
    if player.on_ladder {
        // Original RunClimbingLadder: horizontal input moves the bro sideways
        // (so he can dismount off the ladder) while a 5/s decay keeps the
        // sideways drift gentle; only holding Down snaps to the ladder centre.
        if input.move_x < 0.0 {
            player.vel.x = accel_left(player.vel.x, run_speed, t);
        } else if input.move_x > 0.0 {
            player.vel.x = accel_right(player.vel.x, run_speed, t);
        } else {
            player.vel.x = 0.0;
        }
        player.vel.x *= (1.0 - 5.0 * t).max(0.0);

        if input.move_y < 0.0
            && let Some(col) = ladder_col
        {
            let target_x = col as f32 * TILE;
            new_pos.x += (target_x - new_pos.x) * (20.0 * t).min(1.0);
        }

        // Vertical speed constants from RunClimbingLadder (speed = 110):
        // up accelerates 300/s to 159.9 then eases at 200/s, capped 249.9;
        // down accelerates 600/s, capped at 550, minimum 139.9.
        let speed = run_speed;
        if input.move_y > 0.0 {
            if player.vel.y < speed * 0.45 {
                player.vel.y = speed * 0.45;
            }
            if player.vel.y < speed * 1.454 {
                player.vel.y += 300.0 * t;
            } else {
                player.vel.y -= 200.0 * t;
            }
            player.vel.y = player.vel.y.min(speed * 2.272);
        } else if input.move_y < 0.0 {
            if player.vel.y > -speed * 1.272 {
                player.vel.y = -speed * 1.272;
            }
            player.vel.y -= 600.0 * t;
            player.vel.y = player.vel.y.max(-speed * 5.0);
        } else {
            player.vel.y = 0.0;
        }

        // Side-jump or explicit Space/C/K jumps cleanly off the ladder even
        // while Up/W is held.
        if input.jump_button_just_pressed || (input.jump_just_pressed && input.move_y <= 0.0) {
            player.on_ladder = false;
            player.vel.y = jump_force * 0.92;
            player.vel.x = input.move_x * run_speed;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
        } else {
            let (moved, hit_x, hit_y) =
                move_and_collide(&grid, new_pos, TERRAIN_HALF, player.vel * t);
            new_pos = moved;
            if hit_x {
                player.vel.x = 0.0;
            }
            if hit_y && player.vel.y < 0.0 {
                player.on_ladder = false;
                player.grounded = true;
                player.vel.y = 0.0;
            } else if hit_y && player.vel.y > 0.0 {
                player.vel.y = 0.0;
            } else if grid.ladder_at_feet(new_pos).is_none() {
                // Stepped off the top/side of the ladder: keep the current
                // vertical velocity (the original sets actionState = Jumping
                // without zeroing yI) so upward momentum carries onto ledges.
                player.on_ladder = false;
            }
        }
    } else {
        // --- Ducking when grounded and holding Down. ---
        player.ducking = def.can_duck && player.grounded && input.move_y < 0.0;

        // --- Horizontal velocity (CalculateMovement: same AddSpeed in air,
        // RunGroundFriction only on the ground, RunAirFriction is a no-op). ---
        if input.move_x < 0.0 {
            player.vel.x = accel_left(player.vel.x, run_speed, t);
        } else if input.move_x > 0.0 {
            player.vel.x = accel_right(player.vel.x, run_speed, t);
        } else if player.grounded {
            player.vel.x = apply_ground_friction(player.vel.x, t);
        }

        // --- Wall-slide / wall-climb probe (essential Broforce mechanic). ---
        player.wall_dir = 0;
        if def.can_wall_climb && !player.grounded {
            let push_dir = if input.move_x > 0.0 {
                1
            } else if input.move_x < 0.0 {
                -1
            } else {
                0
            };
            if push_dir != 0 && grid.wall_touching(new_pos, TERRAIN_HALF, push_dir) {
                player.wall_dir = push_dir;
            }
            wall_climbing = player.wall_dir != 0 && (input.move_y > 0.0 || input.jump_held);
        }

        // --- Coyote time & jump buffering (0.123 s). ---
        if player.grounded {
            player.coyote = jump_time;
        } else {
            player.coyote = (player.coyote - t).max(0.0);
        }
        if input.jump_just_pressed {
            player.jump_buffer = jump_time;
        } else {
            player.jump_buffer = (player.jump_buffer - t).max(0.0);
        }

        // --- Jump execution (ground/coyote jump OR wall-jump). ---
        let explicit_wall_jump =
            input.jump_button_just_pressed || (player.jump_buffer > 0.0 && input.move_y <= 0.0);
        if player.jump_buffer > 0.0 && (player.grounded || player.coyote > 0.0) {
            player.vel.y = jump_force;
            player.grounded = false;
            player.ducking = false;
            player.coyote = 0.0;
            player.jump_buffer = 0.0;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
        } else if player.jump_buffer > 0.0 && player.wall_dir != 0 && explicit_wall_jump {
            // Broforce wall-kick: launch up & away from the cliff face.
            let away = -(player.wall_dir as f32);
            player.vel.x = away * WALL_JUMP_X;
            player.vel.y = WALL_JUMP_Y;
            player.facing = away;
            player.wall_dir = 0;
            player.jump_buffer = 0.0;
            emit_sfx(&mut fb.sfx, Sfx::Jump);
        }

        // --- Gravity / knife wall-climb (ApplyWallClimbingGravity). ---
        if !player.grounded {
            if player.wall_dir != 0 && wall_climbing {
                if player.action != Action::WallClimb {
                    player.frame = 0;
                    player.frame_counter = 0.0;
                    player.frame_rate = WALL_CLIMB_FRAME_RATE;
                    player.last_knife_stab_y = pos.y + knife_stab_height;
                }
                animate_knife_wall_climb(&mut player, pos.y, knife_stab_height);
                // Frames 0..1 fall, 2..7 decelerate to >= 0, 8+ are the slow
                // boosted climb with a 30 px/s minimum upward speed.
                if player.frame <= 1 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(max_fall_speed);
                } else if player.frame <= 7 {
                    player.vel.y = (player.vel.y - GRAVITY * t).max(0.0);
                } else {
                    player.vel.y = (player.vel.y - GRAVITY * 0.66 * t).max(30.0);
                }
            } else if player.wall_dir != 0 {
                if player.action != Action::WallDrag {
                    player.frame = 0;
                    player.frame_counter = 0.0;
                }
                // Knife wall-drag: hold to the wall while sliding down.
                if player.vel.y > 100.0 && player.frame > 1 {
                    player.frame = 1;
                }
                player.vel.y = (player.vel.y - GRAVITY * t).max(WALL_DRAG_MAX_FALL);
            } else {
                // ApplyNormalGravity (via ApplyFallingGravity): constant 1100*t.
                player.vel.y = (player.vel.y - GRAVITY * t).max(max_fall_speed);
            }
        }

        // --- Swept AABB move & collide against terrain grid. ---
        // Terrain collision uses 10x14 (< 16px tile) so 1-tile-high tunnels
        // carved by bullets are always walkable/crawlable like original Broforce.
        let (moved, hit_x, hit_y) = move_and_collide(&grid, new_pos, TERRAIN_HALF, player.vel * t);
        new_pos = moved;
        if hit_x {
            player.vel.x = 0.0;
        }
        if hit_y && player.vel.y > 0.0 {
            // Head bonk on ceiling stops upward velocity immediately.
            player.vel.y = 0.0;
        }

        let grounded = standing_on_solid(&grid, new_pos, TERRAIN_HALF.x) && player.vel.y <= 0.0;
        if grounded {
            player.vel.y = 0.0;
        }
        player.grounded = grounded;
        if grounded {
            player.wall_dir = 0;
        }
    }

    // Clamp horizontally within level bounds so the player can never leave the map.
    let world_w = grid.world_size().x;
    new_pos.x = new_pos.x.clamp(TERRAIN_HALF.x, world_w - TERRAIN_HALF.x);

    // --- Action state & animation cadence. ---
    let new_action = if player.on_ladder {
        Action::Ladder
    } else if player.wall_dir != 0 {
        if wall_climbing {
            Action::WallClimb
        } else {
            Action::WallDrag
        }
    } else if !player.grounded {
        Action::Air
    } else if player.ducking {
        if player.vel.x.abs() > 5.0 {
            Action::DuckRun
        } else {
            Action::DuckIdle
        }
    } else if player.vel.x.abs() > 5.0 {
        Action::Run
    } else {
        Action::Idle
    };
    let action_changed = new_action != player.action;
    if action_changed {
        player.action = new_action;
        // The original keeps `frame`/`counter` running across state changes;
        // only the states that own a cadence write `frameRate`.
    }
    if player.using_special {
        player.frame_rate = SPECIAL_FRAME_RATE;
    } else {
        match player.action {
            Action::Idle | Action::DuckIdle => player.frame_rate = IDLE_FRAME_RATE,
            Action::Run => player.frame_rate = RUN_FRAME_RATE,
            Action::DuckRun => {
                player.frame_rate = if def.use_new_ducking_frames {
                    RUN_FRAME_RATE
                } else {
                    0.033
                };
            }
            Action::Ladder => {
                player.frame_rate = if player.vel.y < 0.0 {
                    LADDER_DOWN_FRAME_RATE
                } else {
                    LADDER_UP_FRAME_RATE
                };
            }
            // Jumping and wall-drag keep whatever frameRate the previous state set.
            Action::Air | Action::WallDrag | Action::WallClimb => {}
        }
    }

    // --- Firing (BroBase.Update order: RunGun, then RunFiring). ---
    player.gun_counter += t;
    while player.gun_counter > GUN_ANIM_STEP {
        player.gun_counter -= GUN_ANIM_STEP;
        if player.gun_frame > 0 {
            player.gun_frame -= 1;
        }
    }
    let can_fire =
        !player.on_ladder && player.wall_dir == 0 && !player.using_special && !melee_active;
    let fire = can_fire && input.fire_held;
    if fire && (!player.was_fire || input.fire_just_pressed) {
        player.fire_counter = fire_rate - GUN_ANIM_STEP;
    }
    if fire {
        player.fire_counter += t;
        while player.fire_counter >= fire_rate {
            player.fire_counter -= fire_rate;
            player.gun_frame = 3; // FireWeapon: gunFrame = 3, SetGunSprite(3, 0)
            player.gun_counter = 0.0;
            let muzzle_y = if player.ducking { 6.0 } else { 8.0 };
            let origin = new_pos + Vec2::new(player.facing * 10.0, muzzle_y);
            let mut pdef = def.projectile;
            if def.id == 46 {
                // `TollBroad.FireWeapon` sets main projectile damage to 5.
                pdef.damage = 5;
            }
            let image = sprites.projectile.clone();
            let bullet_vel = Vec2::new(player.facing * BULLET_SPEED, spread_next(&mut rng));
            let pierce = match pdef.class {
                "BulletSnakeBroskin" | "BulletShockWave" | "None" => {
                    pdef.max_penetrations.max(1) as i32
                }
                "FlameShotgunProjectile" => 6,
                _ => 1,
            };
            // Xebro has no projectile sprite: spawn a transparent melee hitbox
            // at the sword offset (`Xebro.SwingSwordEnemies`, +8 x / +6 y).
            let (spawn_pos, vel, color) = if pdef.sprite.is_some() {
                (origin, bullet_vel, Color::WHITE)
            } else {
                (
                    new_pos + Vec2::new(player.facing * 8.0, 6.0),
                    Vec2::ZERO,
                    Color::NONE,
                )
            };
            let spawn_bullet = |commands: &mut Commands,
                                pos: Vec2,
                                vel: Vec2,
                                def: bro_defs::ProjectileDef,
                                pierce: i32,
                                image: Option<Handle<Image>>,
                                color: Color| {
                commands.spawn((
                    Bullet {
                        vel,
                        life: def.life,
                        anim_time: 0.0,
                        def,
                        pierce_left: pierce,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        image: image.unwrap_or_default(),
                        rect: Some(Rect::new(0.0, 0.0, def.frame_w, def.frame_h)),
                        custom_size: Some(Vec2::new(def.draw_w, def.draw_h)),
                        color,
                        flip_x: player.facing < 0.0,
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                ));
            };
            spawn_bullet(
                &mut commands,
                spawn_pos,
                vel,
                pdef,
                pierce,
                image.clone(),
                color,
            );
            emit_sfx(&mut fb.sfx, weapon_sfx(pdef.class, def.id));
            if pdef.sprite.is_some() {
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::MuzzleFlash {
                        pos: origin,
                        facing: player.facing,
                    },
                );
            }
            if def.id == 46 {
                for (pel_vel, pel_damage) in toll_broad_pellets(player.facing) {
                    let mut pd = pdef;
                    pd.damage = pel_damage;
                    spawn_bullet(
                        &mut commands,
                        origin,
                        pel_vel,
                        pd,
                        6,
                        image.clone(),
                        Color::WHITE,
                    );
                }
            }
        }
    }
    player.was_fire = fire;

    // --- Special attack: frame 4 releases the bro's unique special, frame 7 ends. ---
    if player.using_special {
        if player.frame >= 4 && !player.special_thrown {
            player.special_thrown = true;
            player.special_ammo = player.special_ammo.saturating_sub(1);
            let sign = player.facing.signum();
            let origin = new_pos + Vec2::new(sign * 10.0, 8.0);
            let sdef = def.special;
            let simage = sprites
                .special
                .clone()
                .unwrap_or_else(|| sprites.grenade.clone());
            let pimage = sprites.projectile.clone().unwrap_or_else(|| simage.clone());
            let mut spawn_special_proj = |pos: Vec2,
                                          vel: Vec2,
                                          pdef: bro_defs::ProjectileDef,
                                          pierce: i32,
                                          img: Handle<Image>,
                                          visible: bool| {
                commands.spawn((
                    Bullet {
                        vel,
                        life: pdef.life,
                        anim_time: 0.0,
                        def: pdef,
                        pierce_left: pierce,
                        hit_cooldown: 0.0,
                    },
                    Sprite {
                        image: img,
                        rect: Some(Rect::new(0.0, 0.0, pdef.frame_w, pdef.frame_h)),
                        custom_size: Some(Vec2::new(pdef.draw_w, pdef.draw_h)),
                        color: if visible { Color::WHITE } else { Color::NONE },
                        flip_x: vel.x < 0.0 || (vel.x == 0.0 && sign < 0.0),
                        ..default()
                    },
                    Transform::from_xyz(pos.x, pos.y, Z_BULLET),
                ));
            };

            match skind {
                BroSpecialKind::RocketBarrage => {
                    // Brommando: 4-rocket salvo in a vertical fan.
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    let mut rdef = def.projectile;
                    rdef.explode_range = rdef.explode_range.max(32.0);
                    rdef.damage = rdef.damage.max(10);
                    for (i, vy) in [-48.0_f32, -16.0, 16.0, 48.0].into_iter().enumerate() {
                        spawn_special_proj(
                            origin + Vec2::new(sign * (i as f32 * 4.0), 0.0),
                            Vec2::new(sign * 340.0, vy),
                            rdef,
                            1,
                            pimage.clone(),
                            true,
                        );
                    }
                }
                BroSpecialKind::TurkeyBomb => {
                    // MacBrover: explosive turkey decoy lures Mooks then detonates.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let drop = new_pos + Vec2::new(sign * 14.0, 8.0);
                    commands.spawn((
                        Sprite {
                            image: simage,
                            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                            ..default()
                        },
                        Transform::from_xyz(drop.x, drop.y + 7.0, Z_BULLET - 0.1),
                        HologramDecoy { timer: 1.55 },
                    ));
                    commands.spawn((
                        DelayExplosion {
                            timer: 1.5,
                            radius: 56.0,
                            damage: 30,
                        },
                        Transform::from_xyz(drop.x, drop.y, Z_BULLET - 0.2),
                    ));
                }
                BroSpecialKind::SwordDash | BroSpecialKind::ChainsawCharge => {
                    // Brode / TheBrode / Ash: invulnerable forward dash slash.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    player.vel.x = sign
                        * if skind == BroSpecialKind::SwordDash {
                            420.0
                        } else {
                            340.0
                        };
                    player.vel.y = player.vel.y.max(45.0);
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(0.45);
                    }
                    let dash_def = bro_defs::ProjectileDef {
                        class: "None",
                        sprite: None,
                        frame_w: 16.0,
                        frame_h: 16.0,
                        frames: 1,
                        draw_w: 24.0,
                        draw_h: 20.0,
                        damage: 12,
                        life: 0.22,
                        size: 14.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 10,
                    };
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * 360.0, 0.0),
                        dash_def,
                        10,
                        Handle::default(),
                        false,
                    );
                }
                BroSpecialKind::GuidedMissile => {
                    // BroDredd: homing explosive super-missile.
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    let mut mdef = def.projectile;
                    mdef.class = "BulletSeeking";
                    mdef.explode_range = 48.0;
                    mdef.damage = 25;
                    mdef.life = 1.4;
                    spawn_special_proj(
                        origin,
                        Vec2::new(sign * 260.0, 20.0),
                        mdef,
                        1,
                        pimage,
                        true,
                    );
                }
                BroSpecialKind::NoisyCricket => {
                    // BroInBlack: colossal blast + violent recoil knockback!
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    player.vel.x = -sign * 260.0;
                    player.vel.y = 140.0;
                    player.grounded = false;
                    let mut cdef = def.projectile;
                    cdef.damage = 30;
                    cdef.explode_range = 56.0;
                    cdef.size = 12.0;
                    cdef.wide = true;
                    cdef.life = 0.7;
                    spawn_special_proj(origin, Vec2::new(sign * 440.0, 0.0), cdef, 1, pimage, true);
                }
                BroSpecialKind::MetalMode => {
                    // Brominator: T-800 invulnerability + rapid minigun burst.
                    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    if let Some(l) = life.as_deref_mut() {
                        l.invuln = l.invuln.max(4.0);
                    }
                    for vy in [-55.0_f32, -33.0, -11.0, 11.0, 33.0, 55.0] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(sign * 420.0, vy),
                            def.projectile,
                            2,
                            pimage.clone(),
                            true,
                        );
                    }
                }
                BroSpecialKind::LockOnVolley => {
                    // Brobocop: 5 seeking lock-on rounds.
                    emit_sfx(&mut fb.sfx, Sfx::Rifle);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    let mut ldef = def.projectile;
                    ldef.class = "BulletSeeking";
                    ldef.damage = ldef.damage.max(4);
                    ldef.life = 0.85;
                    for vy in [-90.0_f32, -45.0, 0.0, 45.0, 90.0] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(sign * 340.0, vy),
                            ldef,
                            1,
                            pimage.clone(),
                            true,
                        );
                    }
                }
                BroSpecialKind::WhipCrack => {
                    // Indiana Brones: wide piercing whip crack + enemy stun.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let wdef = bro_defs::ProjectileDef {
                        class: "None",
                        sprite: None,
                        frame_w: 16.0,
                        frame_h: 16.0,
                        frames: 1,
                        draw_w: 32.0,
                        draw_h: 16.0,
                        damage: 8,
                        life: 0.14,
                        size: 16.0,
                        affect_scenery: false,
                        wide: true,
                        horizontal: true,
                        explode_range: 0.0,
                        gravity: 0.0,
                        bounce_x: 0.0,
                        bounce_y: 0.0,
                        friction: 0.0,
                        max_penetrations: 8,
                    };
                    spawn_special_proj(
                        origin + Vec2::new(sign * 14.0, 0.0),
                        Vec2::new(sign * 260.0, 0.0),
                        wdef,
                        8,
                        Handle::default(),
                        false,
                    );
                    if let Some(stuns) = fb.stuns.as_deref_mut() {
                        stuns.write(FlashStun {
                            pos: origin + Vec2::new(sign * 32.0, 0.0),
                            radius: 64.0,
                        });
                    }
                }
                BroSpecialKind::TimeSlow => {
                    // TimeBro / Anderbro: bullet-time slow-motion for 3.5 s.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    if let Some(ts) = fb.time_slow.as_deref_mut() {
                        ts.timer = 3.5;
                    }
                    if def.id == 14
                        && let Some(stuns) = fb.stuns.as_deref_mut()
                    {
                        stuns.write(FlashStun {
                            pos: new_pos,
                            radius: 96.0,
                        });
                    }
                }
                BroSpecialKind::TwinVolley => {
                    // Boondock Bros: 6-shot rapid twin fan.
                    emit_sfx(&mut fb.sfx, Sfx::Shotgun);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    for vy in [-75.0_f32, -45.0, -15.0, 15.0, 45.0, 75.0] {
                        spawn_special_proj(
                            origin,
                            Vec2::new(sign * 420.0, vy),
                            def.projectile,
                            2,
                            pimage.clone(),
                            true,
                        );
                    }
                }
                BroSpecialKind::MacheteFan => {
                    // Brochete: 5 piercing machetes in a fan.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let mut mdef = def.projectile;
                    mdef.damage = mdef.damage.max(6);
                    mdef.life = 0.55;
                    for ang in [-0.42_f32, -0.21, 0.0, 0.21, 0.42] {
                        let v = Vec2::from_angle(ang).rotate(Vec2::new(sign * 340.0, 0.0));
                        spawn_special_proj(origin, v, mdef, 4, pimage.clone(), true);
                    }
                }
                BroSpecialKind::ShockwaveSlash => {
                    // Bronan / Brolander: explosive ground shockwave.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let mut sw = def.projectile;
                    sw.damage = 20;
                    sw.explode_range = 44.0;
                    sw.life = 0.22;
                    sw.wide = true;
                    spawn_special_proj(origin, Vec2::new(sign * 320.0, 0.0), sw, 6, pimage, true);
                }
                BroSpecialKind::FlameCone => {
                    // Ellen Ripbro: 8 piercing flame jets in a wide cone.
                    emit_sfx(&mut fb.sfx, Sfx::Flame);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin,
                            facing: sign,
                        },
                    );
                    let mut fdef = def.projectile;
                    fdef.damage = fdef.damage.max(3);
                    fdef.life = 0.35;
                    fdef.wide = true;
                    for i in 0..8 {
                        let ang = -0.45 + (i as f32 / 7.0) * 0.9;
                        let v = Vec2::from_angle(ang).rotate(Vec2::new(sign * 290.0, 0.0));
                        spawn_special_proj(origin, v, fdef, 4, pimage.clone(), true);
                    }
                }
                BroSpecialKind::JetpackBoost => {
                    // Brocketeer: rocket jump + downward blast under boots.
                    emit_sfx(&mut fb.sfx, Sfx::Rocket);
                    player.vel.y = 390.0;
                    player.grounded = false;
                    if let Some(booms) = fb.booms.as_deref_mut() {
                        booms.write(Explosion {
                            pos: new_pos - Vec2::new(0.0, 6.0),
                            radius: 36.0,
                            damage: 15,
                        });
                    }
                }
                BroSpecialKind::Chakram => {
                    // `Xebro.ThrowChakram`: boomerang disc that returns and is caught.
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let pdef = chakram_def(sdef);
                    spawn_special_proj(
                        new_pos + Vec2::new(sign * 6.5, 6.5),
                        Vec2::new(sign * 140.0, 0.0),
                        pdef,
                        6,
                        simage,
                        true,
                    );
                }
                BroSpecialKind::Grenade => {
                    emit_sfx(&mut fb.sfx, Sfx::Melee);
                    let (gx, gy, vx, vy) = if player.ducking {
                        (new_pos.x + sign * 6.0, new_pos.y + 3.0, sign * 30.0, 70.0)
                    } else {
                        (new_pos.x + sign * 8.0, new_pos.y + 8.0, sign * 200.0, 150.0)
                    };
                    commands.spawn((
                        Grenade {
                            vel: Vec2::new(vx, vy),
                            life: GRENADE_LIFE,
                            spin: sign * 12.0,
                            def: sdef,
                            stuck: false,
                        },
                        Sprite {
                            image: simage,
                            rect: Some(Rect::new(0.0, 0.0, sdef.frame_w, sdef.frame_h)),
                            custom_size: Some(Vec2::new(sdef.draw_w, sdef.draw_h)),
                            ..default()
                        },
                        Transform::from_xyz(gx, gy, Z_BULLET - 0.2),
                    ));
                }
            }
        }
        if player.frame >= 7 {
            player.using_special = false;
            player.special_thrown = false;
            player.frame = 0;
            player.frame_counter = 0.0;
        }
    }

    // --- Knife melee strike at peak of slash arc. ---
    if let Some(m) = melee.as_deref_mut()
        && m.timer > 0.0
        && m.timer <= MELEE_STRIKE_AT
        && !m.struck
    {
        m.struck = true;
        let slash_pos = new_pos + Vec2::new(player.facing * 12.0, 9.0);
        let slash_def = bro_defs::ProjectileDef {
            class: "MeleeKnife",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 20.0,
            draw_h: 20.0,
            damage: 5,
            life: 0.06,
            size: 10.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 8,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: slash_def.life,
                anim_time: 0.0,
                def: slash_def,
                pierce_left: 8,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(slash_pos.x, slash_pos.y, Z_BULLET),
        ));
        // Knife also carves adjacent soft blocks / ignites barrels right in front.
        if let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(
            &grid,
            new_pos + Vec2::new(0.0, 9.0),
            slash_pos + Vec2::new(player.facing * 4.0, 0.0),
            Vec2::splat(3.5),
        ) {
            if grid.raw(tx as i32, ty as i32) == 16 {
                let variant = crate::terrain::barrel_variant_at(&grid, fb.level.as_deref(), tx, ty);
                grid.cells[ty][tx] = 0;
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                let (radius, fire) = match variant {
                    2 => (64.0, false),
                    1 => (48.0, true),
                    _ => (48.0, false),
                };
                commands.spawn((
                    BarrelExplosion {
                        timer: 0.15,
                        radius,
                        damage: 25,
                        fire,
                    },
                    Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                ));
            } else if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                match damage_terrain_cell(&mut grid, hp, tx, ty, 3) {
                    CellDamageResult::Destroyed(raw) => {
                        if let Some(d) = fb.dirty.as_deref_mut() {
                            d.0 = true;
                        }
                        let wood = matches!(raw, 4 | 18);
                        emit_sfx(
                            &mut fb.sfx,
                            if wood {
                                Sfx::TileBreakWood
                            } else if matches!(raw, 2 | 8 | 21) {
                                Sfx::TileBreakStone
                            } else {
                                Sfx::TileBreakDirt
                            },
                        );
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: hit_pos,
                                wood,
                                count: 5,
                            },
                        );
                    }
                    CellDamageResult::Chipped(raw) => {
                        emit_vfx(
                            &mut fb.vfx,
                            VfxEvent::TileChip {
                                pos: hit_pos,
                                wood: matches!(raw, 4 | 18),
                                count: 2,
                            },
                        );
                    }
                    CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                }
            }
        }
    }

    // --- Apply transforms and sprite frames. ---
    transform.translation.x = new_pos.x;
    transform.translation.y = new_pos.y + SPRITE_OFFSET_Y;
    body_sprite.flip_x = player.facing < 0.0;
    let (body_col, body_row) = if let Some(m) = melee.as_deref()
        && m.timer > 0.0
    {
        // Universal knife melee slash: row 10 cols 0..5.
        let elapsed = (MELEE_DURATION - m.timer).max(0.0);
        let col = ((elapsed / MELEE_DURATION) * 6.0).floor().clamp(0.0, 5.0) as usize;
        (col, 10)
    } else if player.using_special {
        // AnimateSpecial (useNewThrowingFrames = 1): cols 17..24 row 4.
        (17 + player.frame.clamp(0, 7) as usize, 4)
    } else {
        match player.action {
            Action::WallDrag => wall_drag_frame(player.frame, player.knife_hand, player.vel.y),
            Action::WallClimb => {
                let climbed = new_pos.y + knife_stab_height - player.last_knife_stab_y;
                wall_climb_frame(player.frame, player.knife_hand, climbed)
            }
            _ => body_frame_with_flags(
                player.action,
                player.frame,
                player.vel,
                def.use_new_ducking_frames,
            ),
        }
    };
    body_sprite.rect = Some(frame_rect(body_col, body_row));

    if let Ok((mut gun_tf, mut gun_sprite, mut gun_vis)) = gun_q.single_mut() {
        if !can_fire {
            *gun_vis = Visibility::Hidden;
        } else {
            *gun_vis = Visibility::Inherited;
            let off = gun_offset(player.action, player.vel.y);
            gun_tf.translation.x = new_pos.x + off.x * player.facing;
            gun_tf.translation.y = new_pos.y + SPRITE_OFFSET_Y + off.y;
            gun_sprite.flip_x = player.facing < 0.0;
            let (gun_col, gun_row) = if player.gun_frame > 0 {
                (player.gun_frame as usize, 0)
            } else if matches!(player.action, Action::DuckRun) {
                // AnimateActualDuckingRunning: SetGunSprite(8 + frame % 8, 1).
                (8 + (player.frame.max(0) % 8) as usize, 1)
            } else if player.action == Action::Run {
                ((player.frame.max(0) % 8) as usize, 1)
            } else {
                (0, 0)
            };
            gun_sprite.rect = Some(frame_rect(gun_col, gun_row));
        }
    }
}

/// Handles the death delay, lives--, HUD update, checkpoint respawn and first-
/// appearance cutscene/roster switch for the respawned bro.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_player_life(
    time: Res<Time>,
    grid: Option<Res<TerrainGrid>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut lives: ResMut<PlayerLives>,
    hud: Res<HudSprites>,
    mut pending: ResMut<PendingBroSwitch>,
    active: Option<Res<ActiveBroDef>>,
    mut cutscene_queue: ResMut<crate::cutscene::CutsceneQueue>,
    mut seen_intros: ResMut<crate::cutscene::SeenIntros>,
    mut fail: ResMut<crate::flow::MissionFail>,
    mut set: ParamSet<(
        Query<&mut Sprite, With<crate::hud::HudLivesText>>,
        Query<&mut Sprite, With<crate::hud::HudAvatar>>,
        Query<
            (
                &mut PlayerLife,
                &mut Player,
                &mut Transform,
                &mut Sprite,
                &mut Visibility,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Visibility), With<GunVisual>>,
    )>,
) {
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let (dead, hit_applied, grounded) = {
        let mut pq = set.p2();
        let Ok((mut life, player, _, _, _)) = pq.single_mut() else {
            return;
        };
        if life.invuln > 0.0 {
            life.invuln = (life.invuln - dt).max(0.0);
        }
        (life.dead, life.hit_applied, player.grounded)
    };
    if !dead {
        return;
    }
    if !hit_applied {
        // `PlayerHasDiedRPC` -> `Player.RemoveLife`: the life is spent at the
        // moment of death, HUD shows LIVES N and the skull avatar, and the
        // body switches to the original death frame (col 4 falling / col 5
        // grounded; `AnimateDeath`).
        lives.0 = lives.0.saturating_sub(1);
        emit_sfx(&mut sfx, Sfx::Hurt);
        let digit = (lives.0 as usize).min(9);
        if let Some(handle) = hud.lives.get(digit) {
            for mut text in &mut set.p0() {
                text.image = handle.clone();
            }
        }
        for mut avatar in &mut set.p1() {
            avatar.image = hud.dead_avatar.clone();
        }
        {
            let mut pq = set.p2();
            if let Ok((mut life, _player, tf, mut body, _vis)) = pq.single_mut() {
                life.hit_applied = true;
                body.rect = Some(frame_rect(if grounded { 5 } else { 4 }, 0));
                emit_vfx(
                    &mut vfx,
                    VfxEvent::BloodBurst {
                        pos: tf.translation.truncate(),
                        count: 10,
                        big: true,
                    },
                );
            }
        }
        for (_, mut gv) in &mut set.p3() {
            *gv = Visibility::Hidden;
        }
    }
    let timer = {
        let mut pq = set.p2();
        let Ok((mut life, mut player, mut tf, mut body, _)) = pq.single_mut() else {
            return;
        };
        // Let an airborne corpse fall to the ground instead of freezing in mid-air.
        if let Some(grid) = grid.as_deref()
            && !player.grounded
        {
            let pos = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            player.vel.x = apply_ground_friction(player.vel.x, dt);
            player.vel.y = (player.vel.y - GRAVITY * dt).max(-400.0);
            let (moved, _, hit_y) = move_and_collide(grid, pos, TERRAIN_HALF, player.vel * dt);
            tf.translation.x = moved.x;
            tf.translation.y = moved.y + SPRITE_OFFSET_Y;
            if (hit_y && player.vel.y < 0.0) || standing_on_solid(grid, moved, TERRAIN_HALF.x) {
                player.grounded = true;
                player.vel = Vec2::ZERO;
                body.rect = Some(frame_rect(5, 0));
            }
        }
        life.timer -= dt;
        life.timer
    };
    if timer > 0.0 {
        return;
    }
    if lives.0 == 0 {
        if !fail.active {
            fail.active = true;
            fail.timer = 0.0;
            fail.overlay_spawned = false;
            fail.restart = false;
        }
        return;
    }
    let mut respawn_pos = Vec2::ZERO;
    {
        let mut pq = set.p2();
        if let Ok((mut life, mut player, mut tf, mut body, mut vis)) = pq.single_mut() {
            life.dead = false;
            life.timer = 0.0;
            life.invuln = 1.0;
            life.hit_applied = false;
            reset_to_spawn(&mut player, &mut tf);
            body.rect = Some(frame_rect(0, 0));
            respawn_pos = tf.translation.truncate();
            *vis = Visibility::Inherited;
        }
    }
    for (mut gtf, mut gv) in &mut set.p3() {
        gtf.translation.x = respawn_pos.x;
        gtf.translation.y = respawn_pos.y;
        *gv = Visibility::Inherited;
    }
    for mut avatar in &mut set.p1() {
        avatar.image = hud.avatar.clone();
    }
    let current = active.map(|a| a.0).unwrap_or(bro_defs::BROS[0]);
    let next = next_bro_def(current);
    pending.0 = Some(next);
    pending.1 = true;
    if let Some(slot) = seen_intros.0.get_mut(next.id)
        && !*slot
        && crate::assets::bro_intros::by_id(next.id).is_some()
    {
        *slot = true;
        cutscene_queue.0 = Some(next.id);
    }
}

#[derive(Component)]
pub struct Grenade {
    pub vel: Vec2,
    pub life: f32,
    pub spin: f32,
    pub def: bro_defs::SpecialDef,
    pub stuck: bool,
}

/// Decoy spawned by `GrenadeHologram`; fades out after 2 s.
#[derive(Component)]
pub struct HologramDecoy {
    pub timer: f32,
}

/// Barrel chain-reaction explosion (short warning fuse after blast hits it).
#[derive(Component)]
pub struct BarrelExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
    pub fire: bool,
}

/// Delayed secondary explosion (airstrike/lingering fire/fire pools).
#[derive(Component)]
pub struct DelayExplosion {
    pub timer: f32,
    pub radius: f32,
    pub damage: i32,
}

/// Explosion event emitted when a grenade fuse ends (`Grenade.Death`).
/// FlashBang stun pulse (does not damage, blinds Mooks in radius).
#[derive(Message)]
pub struct FlashStun {
    pub pos: Vec2,
    pub radius: f32,
}

#[derive(Message)]
pub struct Explosion {
    pub pos: Vec2,
    pub radius: f32,
    pub damage: i32,
}

#[allow(clippy::too_many_arguments)]
pub fn update_grenades(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut stuns: MessageWriter<FlashStun>,
    mut flash: Option<ResMut<crate::flow::ScreenFlash>>,
    sprites: Option<Res<PlayerSprites>>,
    mut q: Query<(Entity, &mut Grenade, &mut Transform, &Sprite)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world = grid.world_size();
    for (entity, mut g, mut tf, sprite) in &mut q {
        let def = g.def;
        let prev = tf.translation.truncate();
        let mut next = prev;
        let mut detonate = false;
        if !g.stuck {
            g.vel.y -= GRAVITY * dt;
            next = prev + g.vel * dt;
            let hit_x = collides_solid_centered(&grid, Vec2::new(next.x, prev.y), GRENADE_HALF);
            match def.class {
                "GrenadeSticky" => {
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                    if hit_x || hit_y {
                        g.stuck = true;
                        g.vel = Vec2::ZERO;
                        next = prev;
                    }
                }
                "GrenadeMolotov" => {
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(prev.x, next.y), GRENADE_HALF);
                    if hit_x || hit_y {
                        detonate = true;
                    }
                }
                _ => {
                    if hit_x {
                        g.vel.x = -g.vel.x * 0.4;
                        next.x = prev.x;
                    }
                    let hit_y =
                        collides_solid_centered(&grid, Vec2::new(next.x, next.y), GRENADE_HALF);
                    if hit_y {
                        g.vel.y = -g.vel.y * 0.4;
                        next.y = prev.y;
                    }
                }
            }
        }
        g.life -= dt;
        let out =
            next.x < -32.0 || next.y < -64.0 || next.x > world.x + 32.0 || next.y > world.y + 64.0;
        if g.life <= 0.0 || out || detonate {
            if g.life <= 0.0 || detonate {
                if def.class == "FlashBang" {
                    if let Some(flash) = flash.as_mut() {
                        flash.timer = 0.25;
                    }
                    stuns.write(FlashStun {
                        pos: next,
                        radius: def.range,
                    });
                } else {
                    booms.write(Explosion {
                        pos: next,
                        radius: def.range,
                        damage: def.damage,
                    });
                }
                match def.class {
                    "GrenadeCluster" => {
                        // GrenadeCluster splits into three short-fuse bomblets.
                        let child = bro_defs::SpecialDef {
                            class: "Grenade",
                            ..def
                        };
                        for ang in [0.6_f32, 1.57, 2.55] {
                            let vel = Vec2::new(ang.cos(), ang.sin()) * 180.0;
                            commands.spawn((
                                Grenade {
                                    vel,
                                    life: 0.5,
                                    spin: 10.0,
                                    def: child,
                                    stuck: false,
                                },
                                sprite.clone(),
                                Transform::from_xyz(next.x, next.y, Z_BULLET - 0.2),
                            ));
                        }
                    }
                    "GrenadeMolotov" | "GrenadeTearGas" => {
                        for step in 1..=3 {
                            commands.spawn((
                                DelayExplosion {
                                    timer: 0.2 * step as f32,
                                    radius: 24.0,
                                    damage: 10,
                                },
                                Transform::from_xyz(next.x, next.y, Z_BULLET - 0.2),
                            ));
                        }
                    }
                    "GrenadeHologram" => {
                        let image = sprites.as_ref().map(|s| s.body.clone()).unwrap_or_default();
                        commands.spawn((
                            Sprite {
                                image,
                                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                                custom_size: Some(Vec2::splat(32.0)),
                                color: Color::srgba(0.6, 0.9, 1.0, 0.65),
                                ..default()
                            },
                            Transform::from_xyz(next.x, next.y + 15.0, Z_BULLET - 0.1),
                            HologramDecoy { timer: 2.0 },
                        ));
                    }
                    "GrenadeAirstrike" => {
                        // Three falling rockets from above the camera.
                        let world = grid.world_size();
                        let top = (next.y + 160.0).min(world.y - 16.0);
                        let airstrike_def = bro_defs::ProjectileDef {
                            class: "Rocket",
                            sprite: def.sprite,
                            frame_w: def.frame_w,
                            frame_h: def.frame_h,
                            frames: def.frames,
                            draw_w: def.draw_w,
                            draw_h: def.draw_h,
                            damage: 25,
                            life: 2.0,
                            size: 8.0,
                            affect_scenery: true,
                            wide: false,
                            horizontal: false,
                            explode_range: 48.0,
                            gravity: 0.0,
                            bounce_x: 0.0,
                            bounce_y: 0.0,
                            friction: 0.0,
                            max_penetrations: 0,
                        };
                        let image = sprites
                            .as_ref()
                            .and_then(|s| s.special.clone())
                            .unwrap_or_default();
                        for dx in [-40.0_f32, 0.0, 40.0] {
                            let x = (next.x + dx).clamp(8.0, world.x - 8.0);
                            commands.spawn((
                                Bullet {
                                    vel: Vec2::new(0.0, -420.0),
                                    life: airstrike_def.life,
                                    anim_time: 0.0,
                                    def: airstrike_def,
                                    pierce_left: 1,
                                    hit_cooldown: 0.0,
                                },
                                Sprite {
                                    image: image.clone(),
                                    rect: Some(Rect::new(0.0, 0.0, def.frame_w, def.frame_h)),
                                    custom_size: Some(Vec2::new(def.draw_w, def.draw_h)),
                                    ..default()
                                },
                                Transform::from_xyz(x, top, Z_BULLET).with_rotation(
                                    Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
                                ),
                            ));
                        }
                    }
                    _ => {}
                }
            }
            commands.entity(entity).try_despawn();
            continue;
        }
        tf.translation.x = next.x;
        tf.translation.y = next.y;
        if !g.stuck {
            tf.rotate_z(g.spin * dt);
        }
    }
}

pub fn update_hologram_decoys(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut q: Query<(Entity, &mut HologramDecoy)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut decoy) in &mut q {
        decoy.timer -= dt;
        if decoy.timer <= 0.0 {
            commands.entity(entity).try_despawn();
        }
    }
}

pub fn update_barrel_explosions(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut q: Query<(Entity, &mut BarrelExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut b, tf) in &mut q {
        b.timer -= dt;
        if b.timer <= 0.0 {
            let pos = tf.translation.truncate();
            booms.write(Explosion {
                pos,
                radius: b.radius,
                damage: b.damage,
            });
            if b.fire {
                for step in 1..=3 {
                    commands.spawn((
                        DelayExplosion {
                            timer: 0.2 * step as f32,
                            radius: 24.0,
                            damage: 10,
                        },
                        Transform::from_xyz(pos.x, pos.y, 0.0),
                    ));
                }
            }
            commands.entity(entity).try_despawn();
        }
    }
}

pub fn update_delay_explosions(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut booms: MessageWriter<Explosion>,
    mut q: Query<(Entity, &mut DelayExplosion, &Transform)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    for (entity, mut d, tf) in &mut q {
        d.timer -= dt;
        if d.timer <= 0.0 {
            booms.write(Explosion {
                pos: tf.translation.truncate(),
                radius: d.radius,
                damage: d.damage,
            });
            commands.entity(entity).try_despawn();
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_bullets(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut grid: ResMut<TerrainGrid>,
    mut terrain_hp: Option<ResMut<TerrainHealth>>,
    mut dirty: Option<ResMut<crate::terrain::TerrainDirty>>,
    level: Option<Res<LevelData>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut booms: MessageWriter<Explosion>,
    mut set: ParamSet<(
        Query<(Entity, &mut Bullet, &mut Transform, &mut Sprite)>,
        Query<&Transform, Or<(With<crate::doodads::Mook>, With<crate::doodads::PureEvil>)>>,
        Query<(&Transform, Option<&PlayerLife>), With<Player>>,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let world_size = grid.world_size();
    let targets: Vec<Vec2> = set
        .p1()
        .iter()
        .map(|tf| tf.translation.truncate() - Vec2::new(0.0, 5.5))
        .collect();
    let player_pos: Option<Vec2> = set
        .p2()
        .iter()
        .find(|(_, life)| life.is_none_or(|l| !l.dead))
        .map(|(tf, _)| tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y - 6.5));
    for (entity, mut bullet, mut transform, mut sprite) in &mut set.p0() {
        bullet.life -= dt;
        bullet.anim_time += dt;
        if bullet.hit_cooldown > 0.0 {
            bullet.hit_cooldown = (bullet.hit_cooldown - dt).max(0.0);
        }
        let def = bullet.def;
        if def.gravity > 0.0 {
            bullet.vel.y -= def.gravity * dt;
        }
        let prev = transform.translation.truncate();
        if def.class == "Chakram" {
            if bullet.anim_time < 0.45 {
                let speed = (bullet.vel.length() + 400.0 * dt).min(200.0);
                let dir = bullet.vel.normalize_or_zero();
                bullet.vel = dir * speed;
            } else if let Some(target) = player_pos {
                let delta = target - prev;
                // Caught by Xebro on return.
                if delta.length() <= 14.0 {
                    commands.entity(entity).try_despawn();
                    continue;
                }
                bullet.vel = delta.normalize_or_zero() * 200.0;
            }
        }
        if def.class == "BulletSeeking" {
            let seek_range = if def.explode_range > 0.0 {
                220.0
            } else {
                140.0
            };
            let nearest = targets
                .iter()
                .copied()
                .filter(|t| t.distance(prev) <= seek_range)
                .min_by(|a, b| {
                    a.distance_squared(prev)
                        .partial_cmp(&b.distance_squared(prev))
                        .unwrap_or(std::cmp::Ordering::Equal)
                });
            if let Some(target) = nearest {
                let speed = bullet.vel.length();
                let dir = (target - prev).normalize_or_zero();
                let desired = dir * speed;
                let k = (dt * 10.0).clamp(0.0, 1.0);
                bullet.vel = bullet.vel.lerp(desired, k);
            }
        }
        let mut next = prev + bullet.vel * dt;
        let frames = def.frames.max(1);
        let frame_idx = ((bullet.anim_time / BULLET_ANIM_RATE) as usize) % frames as usize;
        sprite.rect = Some(Rect::new(
            frame_idx as f32 * def.frame_w,
            0.0,
            (frame_idx + 1) as f32 * def.frame_w,
            def.frame_h,
        ));
        if bullet.vel.x.abs() > 1.0 {
            sprite.flip_x = bullet.vel.x < 0.0;
        }
        let half = Vec2::new(
            BULLET_HALF.x * (def.size / 8.0) * if def.wide { 1.6 } else { 1.0 },
            BULLET_HALF.y * (def.size / 8.0),
        );
        let bouncy = def.gravity > 0.0 && (def.bounce_x > 0.0 || def.bounce_y > 0.0);
        let mut hit_wall = false;
        if def.affect_scenery {
            if bouncy {
                let mut nx = next.x;
                let mut ny = next.y;
                if collides_solid_centered(&grid, Vec2::new(nx, prev.y), half) {
                    bullet.vel.x = -bullet.vel.x * def.bounce_x;
                    nx = prev.x;
                }
                if collides_solid_centered(&grid, Vec2::new(nx, ny), half) {
                    bullet.vel.y = -bullet.vel.y * def.bounce_y;
                    if bullet.vel.y.abs() < 25.0 {
                        bullet.vel.y = 0.0;
                    }
                    bullet.vel.x *= def.friction;
                    ny = prev.y;
                }
                next = Vec2::new(nx, ny);
            } else {
                hit_wall = sweep_solid_centered(&grid, prev, next, half);
                if hit_wall
                    && let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(&grid, prev, next, half)
                {
                    if grid.raw(tx as i32, ty as i32) == 16 {
                        let variant =
                            crate::terrain::barrel_variant_at(&grid, level.as_deref(), tx, ty);
                        grid.cells[ty][tx] = 0;
                        if let Some(hp) = terrain_hp.as_deref_mut()
                            && ty < hp.height
                            && tx < hp.width
                        {
                            hp.hp[ty][tx] = 0;
                        }
                        if let Some(dirty) = dirty.as_deref_mut() {
                            dirty.0 = true;
                        }
                        let (radius, fire) = match variant {
                            2 => (64.0, false),
                            1 => (48.0, true),
                            _ => (48.0, false),
                        };
                        commands.spawn((
                            BarrelExplosion {
                                timer: 0.15,
                                radius,
                                damage: 25,
                                fire,
                            },
                            Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                        ));
                    } else if let Some(hp) = terrain_hp.as_deref_mut() {
                        match damage_terrain_cell(&mut grid, hp, tx, ty, def.damage) {
                            CellDamageResult::Destroyed(raw) => {
                                if let Some(dirty) = dirty.as_deref_mut() {
                                    dirty.0 = true;
                                }
                                let wood = matches!(raw, 4 | 18);
                                emit_sfx(
                                    &mut sfx,
                                    if wood {
                                        Sfx::TileBreakWood
                                    } else if matches!(raw, 2 | 8 | 21) {
                                        Sfx::TileBreakStone
                                    } else {
                                        Sfx::TileBreakDirt
                                    },
                                );
                                emit_vfx(
                                    &mut vfx,
                                    VfxEvent::TileChip {
                                        pos: hit_pos,
                                        wood,
                                        count: 5,
                                    },
                                );
                            }
                            CellDamageResult::Chipped(raw) => {
                                emit_vfx(
                                    &mut vfx,
                                    VfxEvent::TileChip {
                                        pos: hit_pos,
                                        wood: matches!(raw, 4 | 18),
                                        count: 2,
                                    },
                                );
                            }
                            CellDamageResult::None | CellDamageResult::IgnitedBarrel => {}
                        }
                    }
                }
            }
        }
        transform.translation.x = next.x;
        transform.translation.y = next.y;
        let out_of_bounds =
            next.x < 0.0 || next.y < 0.0 || next.x > world_size.x || next.y > world_size.y;
        if bullet.life <= 0.0 || out_of_bounds || hit_wall {
            if def.explode_range > 0.0 && !out_of_bounds {
                booms.write(Explosion {
                    pos: next,
                    radius: def.explode_range,
                    damage: def.damage.max(1),
                });
            }
            commands.entity(entity).try_despawn();
        }
    }
}

/// Next `BroDef` in the 48-slot roster (cycles back to 0).
pub fn next_bro_def(def: BroDef) -> BroDef {
    let pos = bro_defs::BROS
        .iter()
        .position(|b| b.id == def.id)
        .unwrap_or(0);
    bro_defs::BROS[(pos + 1) % bro_defs::BROS.len()]
}

/// `Tab` debug switch: queues the next playable BroDef in the roster.
pub fn cycle_bro(
    input: Res<PlayerInput>,
    active: Res<ActiveBroDef>,
    mut pending: ResMut<PendingBroSwitch>,
) {
    if input.cycle_bro_just_pressed {
        let cur = pending.0.unwrap_or(active.0);
        pending.0 = Some(next_bro_def(cur));
        pending.1 = true;
    }
}

/// Applies a queued bro swap: sheets, HUD portrait/icons/pips, respawn.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn apply_bro_switch(
    mut pending: ResMut<PendingBroSwitch>,
    mut images: ResMut<Assets<Image>>,
    mut sprites: ResMut<PlayerSprites>,
    mut active: ResMut<ActiveBroDef>,
    mut hud: ResMut<HudSprites>,
    mut set: ParamSet<(
        Query<
            (
                &mut Player,
                &mut Transform,
                &mut Sprite,
                Option<&PlayerIntro>,
            ),
            Without<GunVisual>,
        >,
        Query<(&mut Transform, &mut Sprite), With<GunVisual>>,
        Query<&mut Sprite, With<HudAvatar>>,
        Query<(&HudGrenadePip, &mut Sprite, &mut Visibility)>,
    )>,
) {
    if pending.0.is_none() {
        return;
    }
    if set
        .p0()
        .iter()
        .any(|(_, _, _, intro)| intro.is_some_and(|i| i.pending))
    {
        return;
    }
    let Some(def) = pending.0.take() else {
        return;
    };
    let at_spawn = std::mem::take(&mut pending.1);
    active.0 = def;
    let root = local_assets_dir();
    *sprites = PlayerSprites::load(&root, &mut images, &def);
    hud.refresh(&root, &mut images, &def);
    let mut synced_pos = None;
    {
        let mut player_q = set.p0();
        if let Ok((mut player, mut tf, mut body, _)) = player_q.single_mut() {
            if at_spawn {
                reset_to_spawn(&mut player, &mut tf);
            } else {
                reset_state(&mut player);
            }
            player.special_ammo = def.special_ammo;
            body.image = sprites.body.clone();
            body.rect = Some(frame_rect(0, 0));
            synced_pos = Some(tf.translation.truncate());
        }
    }
    {
        let mut gun_q = set.p1();
        if let Ok((mut gtf, mut gun)) = gun_q.single_mut() {
            gun.image = sprites.gun.clone();
            gun.rect = Some(frame_rect(0, 0));
            if let Some(p) = synced_pos {
                gtf.translation.x = p.x;
                gtf.translation.y = p.y;
            }
        }
    }
    {
        let mut avatar_q = set.p2();
        if let Ok(mut avatar) = avatar_q.single_mut() {
            avatar.image = hud.avatar.clone();
        }
    }
    for (pip, mut sprite, mut vis) in set.p3().iter_mut() {
        sprite.image = hud.grenade.clone();
        *vis = if pip.0 < def.special_ammo as usize {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
    }
}

/// `ReactionBubble.Update` for the P1 indicator: tween yStart-5 -> yStart,
/// hold, then yStart -> yStart+5 and deactivate after `life = 1.5` seconds.
pub fn update_player_bubble(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut bubbles: Query<(&mut PlayerBubble, &mut Transform, &mut Visibility)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    const LIFE: f32 = 1.5;
    const TWEEN: f32 = 0.18;
    const Y_START: f32 = 20.0;
    // Bubble is a child of our player transform (feet + SPRITE_OFFSET_Y), so
    // the SpriteSM centre (bottom-origin +16) sits at original y + 1.
    let t = time.delta_secs().clamp(0.0, 0.033);
    for (mut bubble, mut tf, mut vis) in &mut bubbles {
        bubble.counter += t;
        if bubble.counter >= LIFE {
            *vis = Visibility::Hidden;
            continue;
        }
        let c = bubble.counter;
        let y = if c < TWEEN {
            (Y_START - 5.0) + (5.0 * c / TWEEN)
        } else if c < LIFE - TWEEN {
            Y_START
        } else {
            (Y_START + 5.0) - (5.0 * ((LIFE - c) / TWEEN))
        };
        tf.translation.y = y + 1.0;
    }
}

/// Camera follow matching the original view bounds (`SortOfFollow` subset):
/// horizontal lead/clamp at the fixed 454-unit width and vertical clamp within
/// the level height so the camera never shows empty void beyond map edges.
#[allow(clippy::type_complexity)]
pub fn follow_camera(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut shake: Option<ResMut<CameraShake>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    player_q: Query<(&Transform, Option<&PlayerIntro>), (With<Player>, Without<ParallaxCamera>)>,
    mut cam_q: Query<&mut Transform, With<ParallaxCamera>>,
) {
    let Ok(mut cam) = cam_q.single_mut() else {
        return;
    };
    // Optional static camera override for visual parity captures: BF_CAM="x,y".
    if let Ok(spec) = std::env::var("BF_CAM")
        && let Some((x, y)) = spec.split_once(',')
        && let (Ok(x), Ok(y)) = (x.trim().parse::<f32>(), y.trim().parse::<f32>())
    {
        cam.translation.x = x;
        cam.translation.y = y;
        return;
    }
    let Ok((player_tf, intro)) = player_q.single() else {
        return;
    };
    if intro.is_some_and(|i| i.pending) {
        return;
    }
    let aspect = windows
        .single()
        .map(|w| w.width() / w.height().max(1.0))
        .unwrap_or(16.0 / 9.0);
    let half_height = VIEW_HALF_WIDTH / aspect.max(0.1);
    let world = grid.world_size();
    // Original HeroController.GetGetFollowPosition + SortOfFollow.LateUpdate:
    // followPos is the hero's transform position (feet) with no lead offset;
    // SortOfFollow then lerps followPosLerp by clamp(dt, 0, 0.0334) * 10.
    let feet = player_tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
    let max_x = (world.x - VIEW_HALF_WIDTH).max(VIEW_HALF_WIDTH);
    let max_y = (world.y - half_height).max(half_height);
    let target = Vec2::new(
        feet.x.clamp(VIEW_HALF_WIDTH, max_x),
        feet.y.clamp(half_height, max_y),
    );
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let prev_shake = shake
        .as_deref()
        .map(|s| s.last_offset)
        .unwrap_or(Vec2::ZERO);
    let base_cam = cam.translation.truncate() - prev_shake;
    let alpha = (dt * 10.0).min(1.0);
    let next_base = base_cam.lerp(target, alpha);
    let next_shake = shake
        .as_deref_mut()
        .map(|s| s.step(dt))
        .unwrap_or(Vec2::ZERO);
    cam.translation.x = next_base.x + next_shake.x;
    cam.translation.y = next_base.y + next_shake.y;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_uses_row_one_and_eight_frames() {
        assert_eq!(body_frame(Action::Run, 0, Vec2::ZERO), (0, 1));
        assert_eq!(body_frame(Action::Run, 7, Vec2::ZERO), (7, 1));
        assert_eq!(body_frame(Action::Run, 8, Vec2::ZERO), (0, 1));
    }

    #[test]
    fn idle_and_duck_idle_stay_planted_on_single_frame() {
        for f in 0..8 {
            assert_eq!(body_frame(Action::Idle, f, Vec2::ZERO), (0, 0));
            assert_eq!(body_frame(Action::DuckIdle, f, Vec2::ZERO), (6, 0));
        }
    }

    #[test]
    fn duck_and_climb_use_original_sheet_rows() {
        assert_eq!(body_frame(Action::DuckIdle, 0, Vec2::ZERO), (6, 0));
        assert_eq!(body_frame(Action::DuckRun, 0, Vec2::ZERO), (8, 1));
        assert_eq!(body_frame(Action::Ladder, 0, Vec2::ZERO), (0, 5));
        assert_eq!(body_frame(Action::Ladder, 3, Vec2::new(0.0, 90.0)), (3, 5));
        assert_eq!(body_frame(Action::Ladder, 4, Vec2::new(0.0, -90.0)), (9, 5));
        assert_eq!(body_frame(Action::WallDrag, 0, Vec2::ZERO), (12, 2));
        assert_eq!(body_frame(Action::WallClimb, 2, Vec2::ZERO), (14, 2));
    }

    #[test]
    fn jump_frames_follow_original_velocity_branches() {
        // Rising fast, moving horizontally.
        assert_eq!(body_frame(Action::Air, 1, Vec2::new(80.0, 40.0)), (1, 2));
        // useNewFrames=1: fast fall while moving x uses 3..5 row 2;
        // static fall uses 9..11 row 2.
        assert_eq!(body_frame(Action::Air, 5, Vec2::new(80.0, -100.0)), (5, 2));
        assert_eq!(body_frame(Action::Air, 5, Vec2::new(0.0, -100.0)), (11, 2));
    }

    #[test]
    fn horizontal_acceleration_reaches_run_speed() {
        let mut x = 0.0;
        for _ in 0..120 {
            x = accel_right(x, RUN_SPEED, 1.0 / 60.0);
            assert!(x <= RUN_SPEED);
        }
        assert!((x - RUN_SPEED).abs() < 0.01);
        let mut left = 0.0;
        for _ in 0..120 {
            left = accel_left(left, RUN_SPEED, 1.0 / 60.0);
        }
        assert!((left + RUN_SPEED).abs() < 0.01);
    }

    #[test]
    fn chakram_returns_to_xebro_and_is_caught() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 9,
            height: 9,
            cells: vec![vec![0; 9]; 9],
            back: vec![vec![0; 9]; 9],
        };
        grid.cells[0][1] = 2;
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(crate::flow::ScreenFlash::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_bullets,
            )
                .chain(),
        );
        let player_pos = Vec2::new(72.0, 24.0);
        app.world_mut().spawn((
            Player {
                spawn: player_pos,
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
                fire_counter: 0.0,
                was_fire: false,
                gun_frame: 0,
                gun_counter: 0.0,
                knife_hand: 0,
                last_knife_stab_y: 0.0,
                special_ammo: 3,
                using_special: false,
                special_thrown: false,
            },
            Transform::from_xyz(player_pos.x, player_pos.y + SPRITE_OFFSET_Y, 0.0),
        ));
        let sdef = bro_defs::BROS[35].special;
        assert_eq!(sdef.class, "Chakram");
        let cdef = chakram_def(sdef);
        let chakram = app
            .world_mut()
            .spawn((
                Bullet {
                    vel: Vec2::new(140.0, 0.0),
                    life: cdef.life,
                    anim_time: 0.5,
                    def: cdef,
                    pierce_left: 6,
                    hit_cooldown: 0.0,
                },
                Transform::from_xyz(player_pos.x + 60.0, player_pos.y + 6.0, 0.0),
                Sprite::default(),
            ))
            .id();
        app.update();
        let bullet = app.world().get::<Bullet>(chakram).expect("chakram alive");
        assert!(
            bullet.vel.x < 0.0,
            "returns left toward Xebro: {:?}",
            bullet.vel
        );
        for _ in 0..40 {
            app.update();
        }
        assert!(app.world().get_entity(chakram).is_err(), "caught on return");
    }

    #[test]
    fn grenade_specials_split_and_linger() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 9,
            height: 9,
            cells: vec![vec![0; 9]; 9],
            back: vec![vec![0; 9]; 9],
        };
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(crate::flow::ScreenFlash::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_grenades,
                update_delay_explosions,
            )
                .chain(),
        );
        // Cluster grenade splits into 3 short-fuse bomblets.
        let cluster = bro_defs::BROS[2].special;
        assert_eq!(cluster.class, "GrenadeCluster");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: cluster,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        let mut q = app.world_mut().query::<(&Grenade, &Transform)>();
        let (children, delays) = q
            .iter(app.world())
            .fold((0, 0), |(g, d), (_gren, _tf)| (g + 1, d));
        assert_eq!(children, 3, "cluster spawns 3 bomblets");
        assert_eq!(delays, 0);

        // Molotov detonates on bounce and leaves lingering fire ticks.
        let molotov = bro_defs::BROS[24].special;
        assert_eq!(molotov.class, "GrenadeMolotov");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::new(0.0, -200.0),
                life: 1.8,
                spin: 0.0,
                def: molotov,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 12.0, 0.0),
        ));
        app.update();
        let mut dq = app.world_mut().query::<&DelayExplosion>();
        let delays = dq.iter(app.world()).count();
        assert!(delays >= 3, "molotov leaves delayed fire explosions");

        // FlashBang triggers the white screen flash overlay.
        let flashbang = bro_defs::BROS[4].special;
        assert_eq!(flashbang.class, "FlashBang");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: flashbang,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        assert!(app.world().resource::<crate::flow::ScreenFlash>().timer > 0.0);
        let stuns: Vec<_> = app
            .world_mut()
            .resource_mut::<Messages<FlashStun>>()
            .drain()
            .collect();
        assert_eq!(stuns.len(), 1, "FlashBang emits a stun pulse");
        assert_eq!(stuns[0].radius, 48.0);

        // Hologram grenade spawns a temporary decoy of the active bro.
        let hologram = bro_defs::BROS[9].special;
        assert_eq!(hologram.class, "GrenadeHologram");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: hologram,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        let mut dq = app.world_mut().query::<&HologramDecoy>();
        assert!(dq.iter(app.world()).count() >= 1, "hologram decoy spawned");

        // Airstrike spawns three falling rockets above the blast.
        let airstrike = bro_defs::BROS[3].special;
        assert_eq!(airstrike.class, "GrenadeAirstrike");
        app.world_mut().spawn((
            Grenade {
                vel: Vec2::ZERO,
                life: 0.01,
                spin: 0.0,
                def: airstrike,
                stuck: false,
            },
            Sprite::default(),
            Transform::from_xyz(72.0, 60.0, 0.0),
        ));
        app.update();
        let mut bq = app.world_mut().query::<&Bullet>();
        let rockets: Vec<_> = bq.iter(app.world()).collect();
        assert_eq!(rockets.len(), 3, "airstrike spawns 3 falling rockets");
        assert!(
            rockets
                .iter()
                .all(|b| b.vel.y < 0.0 && b.def.explode_range == 48.0)
        );
    }

    #[test]
    fn toll_broad_fires_six_scattered_pellets() {
        let right = toll_broad_pellets(1.0);
        assert_eq!(right.len(), 6);
        assert!(right.iter().any(|(v, _)| v.y > 0.0));
        assert!(right.iter().any(|(v, _)| v.y < 0.0));
        assert_eq!(right[0].1, 3);
        assert_eq!(right[1].1, 5);
        assert!(right.iter().all(|(v, d)| v.x > 0.0 && *d >= 3));
        let left = toll_broad_pellets(-1.0);
        assert!(left.iter().all(|(v, _)| v.x < 0.0));
        assert!(left.iter().any(|(v, _)| v.y > 0.0));
    }

    #[test]
    fn in_place_bro_swap_keeps_transform() {
        use crate::assets::HudSprites;
        let root = local_assets_dir();
        if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
            return;
        }
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let def0 = bro_defs::BROS[0];
        let def1 = bro_defs::BROS[1];
        let sprites = PlayerSprites::load(&root, &mut images, &def0);
        let hud = HudSprites::load(&root, &mut images, &def0);
        app.insert_resource(images);
        app.insert_resource(sprites);
        app.insert_resource(hud);
        app.insert_resource(ActiveBroDef(def0));
        app.insert_resource(PendingBroSwitch(Some(def1), false));
        app.add_systems(Update, apply_bro_switch);
        let p = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(123.0, 45.0, 0.0),
                Player {
                    spawn: Vec2::new(48.0, 8.0),
                    vel: Vec2::new(30.0, -10.0),
                    facing: -1.0,
                    grounded: true,
                    ducking: true,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::DuckRun,
                    frame: 4,
                    frame_counter: 0.0,
                    frame_rate: IDLE_FRAME_RATE,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 0,
                    using_special: false,
                    special_thrown: false,
                },
            ))
            .id();
        app.update();
        assert_eq!(app.world().resource::<ActiveBroDef>().0.id, def1.id);
        let tf = app.world().entity(p).get::<Transform>().unwrap();
        assert!((tf.translation.x - 123.0).abs() < 0.01);
        assert!((tf.translation.y - 45.0).abs() < 0.01);
        let player = app.world().entity(p).get::<Player>().unwrap();
        assert_eq!(player.vel, Vec2::ZERO);
        assert_eq!(player.action, Action::Idle);
        assert_eq!(player.special_ammo, def1.special_ammo);
    }

    #[test]
    fn cycle_bro_system_swaps_sheets_and_hud_pips() {
        use crate::assets::HudSprites;
        let root = local_assets_dir();
        if !root.join("bros/1_body.rgba").exists() || !root.join("props/avatar_1.rgba").exists() {
            return; // assets/local is a gitignored local cache
        }
        let mut app = App::new();
        let mut images = Assets::<Image>::default();
        let def0 = bro_defs::BROS[0];
        let sprites = PlayerSprites::load(&root, &mut images, &def0);
        let hud = HudSprites::load(&root, &mut images, &def0);
        app.insert_resource(images);
        app.insert_resource(sprites);
        app.insert_resource(hud);
        app.insert_resource(ActiveBroDef(def0));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(PlayerInput {
            cycle_bro_just_pressed: true,
            ..Default::default()
        });
        app.add_systems(Update, (cycle_bro, apply_bro_switch).chain());
        let spawn = Vec2::new(48.0, 8.0);
        let p = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(100.0, 100.0, 0.0),
                Player {
                    spawn,
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::Idle,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: IDLE_FRAME_RATE,
                    coyote: 0.0,
                    jump_buffer: 0.0,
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
            .id();
        let gun = app.world_mut().spawn((Sprite::default(), GunVisual)).id();
        let avatar = app.world_mut().spawn((Sprite::default(), HudAvatar)).id();
        let mut pips = vec![];
        for i in 0..6 {
            pips.push(
                app.world_mut()
                    .spawn((Sprite::default(), HudGrenadePip(i), Visibility::Inherited))
                    .id(),
            );
        }
        app.update();
        let def1 = bro_defs::BROS[1];
        assert_eq!(app.world().resource::<ActiveBroDef>().0.id, def1.id);
        let tf = app.world().entity(p).get::<Transform>().unwrap();
        assert!((tf.translation.x - spawn.x).abs() < 0.01);
        assert!(app.world().entity(gun).get::<Sprite>().unwrap().image != Handle::default());
        assert!(app.world().entity(avatar).get::<Sprite>().unwrap().image != Handle::default());
        let visible = pips
            .iter()
            .filter(|e| {
                *app.world().entity(**e).get::<Visibility>().unwrap() == Visibility::Inherited
            })
            .count();
        assert_eq!(visible, def1.special_ammo.min(6) as usize);
    }

    #[test]
    fn bro_roster_cycles_through_all_48_and_wraps() {
        let mut def = bro_defs::BROS[0];
        for _ in 0..bro_defs::BROS.len() {
            def = next_bro_def(def);
        }
        assert_eq!(def.id, bro_defs::BROS[0].id);
        assert_eq!(next_bro_def(bro_defs::BROS[0]).id, bro_defs::BROS[1].id);
        assert_eq!(
            next_bro_def(*bro_defs::BROS.last().unwrap()).id,
            bro_defs::BROS[0].id
        );
    }

    #[test]
    fn gun_offsets_match_set_gun_position_calls() {
        assert_eq!(gun_offset(Action::Idle, 0.0), Vec2::ZERO);
        assert_eq!(gun_offset(Action::Run, 0.0), Vec2::ZERO);
        assert_eq!(gun_offset(Action::DuckIdle, 0.0), Vec2::new(2.0, -1.0));
        assert_eq!(gun_offset(Action::DuckRun, 0.0), Vec2::new(2.0, -1.0));
        assert_eq!(gun_offset(Action::Air, 40.0), Vec2::ZERO);
        assert_eq!(gun_offset(Action::Air, 0.0), Vec2::new(0.0, 1.0));
        assert_eq!(gun_offset(Action::Air, -80.0), Vec2::new(0.0, 2.0));
    }

    #[test]
    fn horizontal_accel_matches_add_speed_formulas() {
        // First frame from rest: clamp to 25, +2*speed*t, and when under 50
        // the reverse/turn bonus +2.6*speed*t is also applied.
        let first = accel_right(0.0, RUN_SPEED, 1.0 / 60.0);
        let expected = 25.0 + (RUN_ACCEL + RUN_REVERSE_ACCEL) / 60.0;
        assert!((first - expected).abs() < 1e-3, "first={first}");
        // Above 50 only the +2*speed*t term applies.
        let before = 80.0;
        let after = accel_right(before, RUN_SPEED, 1.0 / 60.0);
        assert!((after - (before + RUN_ACCEL / 60.0)).abs() < 1e-3);
        // Mirrored left formula enforces -25 start and -2.6*speed turn bonus.
        let left = accel_left(0.0, RUN_SPEED, 1.0 / 60.0);
        assert!((left + expected).abs() < 1e-3, "left={left}");
    }

    #[test]
    fn solid_half_extents_match_original_box_collider() {
        assert_eq!(COLLIDER_HALF.x, 5.0);
        assert_eq!(COLLIDER_HALF.y, 9.5);
    }
    #[test]
    fn knife_wall_drag_and_climb_frames_match_original_sheet() {
        // AnimateWallDrag: even hand cols 12..16, odd hand 22..26 on row 2.
        assert_eq!(wall_drag_frame(0, 0, 0.0), (12, 2));
        assert_eq!(wall_drag_frame(4, 0, 0.0), (16, 2));
        assert_eq!(wall_drag_frame(3, 1, 0.0), (25, 2));
        // Fast rise clamps to cols 12/13 or 22/23.
        assert_eq!(wall_drag_frame(4, 0, 120.0), (13, 2));
        assert_eq!(wall_drag_frame(4, 1, 120.0), (23, 2));

        // AnimateWallClimb: frames 0..7 use 12..16 / 22..26; frames >= 8
        // stretch the arm upward with 16..21 / 26..31 as climbed grows.
        assert_eq!(wall_climb_frame(0, 0, 0.0), (12, 2));
        assert_eq!(wall_climb_frame(2, 0, 0.0), (14, 2));
        assert_eq!(wall_climb_frame(2, 1, 0.0), (24, 2));
        assert_eq!(wall_climb_frame(8, 0, 0.0), (16, 2));
        assert_eq!(wall_climb_frame(8, 0, 10.0), (21, 2));
        assert_eq!(wall_climb_frame(9, 1, 4.0), (28, 2));
    }

    #[test]
    fn knife_wall_climb_boost_hold_and_hand_switch() {
        let mut player = Player {
            spawn: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: 1.0,
            grounded: false,
            ducking: false,
            on_ladder: false,
            wall_dir: 1,
            action: Action::WallClimb,
            frame: 8,
            frame_counter: 0.0,
            frame_rate: WALL_CLIMB_FRAME_RATE,
            coyote: 0.0,
            jump_buffer: 0.0,
            fire_counter: 0.0,
            was_fire: false,
            gun_frame: 0,
            gun_counter: 0.0,
            knife_hand: 0,
            last_knife_stab_y: 0.0,
            special_ammo: 6,
            using_special: false,
            special_thrown: false,
        };
        animate_knife_wall_climb(&mut player, 100.0, KNIFE_CLIMB_STAB_HEIGHT);
        assert_eq!(player.vel.y, WALL_CLIMB_BOOST);
        assert_eq!(player.frame_rate, WALL_CLIMB_BOOST_RATE);
        assert_eq!(player.last_knife_stab_y, 100.0 + KNIFE_CLIMB_STAB_HEIGHT);

        // Frame 1 holds while rising fast.
        player.frame = 1;
        player.vel.y = 50.0;
        animate_knife_wall_climb(&mut player, 101.0, KNIFE_CLIMB_STAB_HEIGHT);
        assert_eq!(player.frame, 0);
        assert_eq!(player.frame_rate, WALL_CLIMB_HOLD_RATE);

        // Climbing 12+ px past the stab resets the cycle and swaps hands.
        player.frame = 9;
        player.vel.y = 40.0;
        animate_knife_wall_climb(
            &mut player,
            100.0 + KNIFE_CLIMB_STAB_HEIGHT + 12.5,
            KNIFE_CLIMB_STAB_HEIGHT,
        );
        assert_eq!(player.frame, -1);
        assert_eq!(player.knife_hand, 1);
    }
    // --- Headless end-to-end simulation of the real `update_player` system ---

    fn ladder_test_app() -> App {
        let mut grid = TerrainGrid {
            width: 7,
            height: 9,
            cells: vec![vec![0; 7]; 9],
            back: vec![vec![0; 7]; 9],
        };
        // Ground floor (top edge y = 8).
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        // Ladder column x=3 (world x=48), rows 1..=4 (vertical span 8..72).
        for row in &mut grid.cells[1..=4] {
            row[3] = 6;
        }
        // Platform at the ladder top (row 4 top edge y = 72) around the shaft.
        for x in [1, 2, 4, 5] {
            grid.cells[4][x] = 2;
        }

        let spawn = Vec2::new(48.0, 8.0);
        app_with_grid(grid, spawn)
    }

    fn app_with_grid(grid: TerrainGrid, spawn: Vec2) -> App {
        use std::time::Duration;

        let mut app = App::new();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.insert_resource(PlayerInput::default());
        app.insert_resource(PlayerSprites {
            body: Handle::default(),
            gun: Handle::default(),
            projectile: None,
            special: None,
            indicator: Handle::default(),
            grenade: Handle::default(),
        });
        app.add_systems(Update, update_player);
        app.world_mut().spawn((
            Sprite::default(),
            Transform::from_xyz(spawn.x, spawn.y + SPRITE_OFFSET_Y, Z_PLAYER),
            Player {
                spawn,
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: false,
                ducking: false,
                on_ladder: false,
                wall_dir: 0,
                action: Action::Idle,
                frame: 0,
                frame_counter: 0.0,
                frame_rate: IDLE_FRAME_RATE,
                coyote: 0.0,
                jump_buffer: 0.0,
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
        ));
        app.add_systems(
            Update,
            (|mut time: ResMut<Time>| {
                time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
            })
            .before(update_player),
        );
        app
    }

    fn step_app(app: &mut App, input: PlayerInput) {
        app.insert_resource(input);
        app.update();
    }

    fn player_state(app: &mut App) -> (Vec2, bool, bool) {
        let mut q = app
            .world_mut()
            .query_filtered::<(&Transform, &Player), Without<GunVisual>>();
        let (tf, p) = q.single(app.world()).unwrap();
        (
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            p.grounded,
            p.on_ladder,
        )
    }

    fn hold(up: bool, down: bool, left: bool, right: bool) -> PlayerInput {
        PlayerInput {
            move_x: if left {
                -1.0
            } else if right {
                1.0
            } else {
                0.0
            },
            move_y: if up {
                1.0
            } else if down {
                -1.0
            } else {
                0.0
            },
            ..Default::default()
        }
    }

    #[test]
    fn e2e_ladder_climb_with_side_input_keeps_climbing() {
        let mut app = ladder_test_app();
        let start = player_state(&mut app).0;
        // Early frames: still gripping the ladder while moving up and right.
        for _ in 0..8 {
            step_app(&mut app, hold(true, false, false, true));
        }
        let (pos, _, on_ladder) = player_state(&mut app);
        assert!(
            on_ladder,
            "still gripping the ladder early in the sideways drift"
        );
        assert!(
            pos.y > start.y + 2.0,
            "holding up + right must still climb (start {start:?}, now {pos:?})"
        );
        assert!(
            pos.x > start.x,
            "holding right moves the bro right on the ladder"
        );

        // Continuing right dismounts sideways while keeping climb progress.
        for _ in 0..40 {
            step_app(&mut app, hold(true, false, false, true));
        }
        let (pos, grounded, on_ladder) = player_state(&mut app);
        assert!(
            !on_ladder,
            "holding right must let the bro leave the ladder sideways"
        );
        assert!(pos.x > start.x + 4.0, "sideways exit moved right ({pos:?})");
        assert!(
            grounded && (pos.y - start.y).abs() < 0.5,
            "after dismounting sideways the bro lands on the floor ({pos:?})"
        );
    }

    #[test]
    fn e2e_ladder_top_launches_above_the_ledge() {
        let mut app = ladder_test_app();
        let mut max_y: f32 = 0.0;
        for _ in 0..150 {
            step_app(&mut app, hold(true, false, false, false));
            let (pos, _, _) = player_state(&mut app);
            max_y = max_y.max(pos.y);
        }
        assert!(
            max_y > 72.5,
            "climbing to the top must retain upward momentum over the ledge top (max_y={max_y})"
        );
    }

    #[test]
    fn e2e_ladder_top_step_onto_platform_sideways() {
        let mut app = ladder_test_app();
        for _ in 0..40 {
            step_app(&mut app, hold(true, false, false, false));
        }
        let (near_top, _, _) = player_state(&mut app);
        assert!(
            near_top.y > 55.0,
            "reached near ladder top first ({near_top:?})"
        );
        let mut landed = false;
        for _ in 0..140 {
            step_app(&mut app, hold(true, false, true, false));
            let (pos, grounded, on_ladder) = player_state(&mut app);
            if grounded && !on_ladder && pos.y > 70.0 && pos.x < 48.0 {
                landed = true;
                assert!(
                    (pos.y - 72.0).abs() < 0.5,
                    "landed on platform top ({pos:?})"
                );
                break;
            }
        }
        assert!(
            landed,
            "holding up + left at ladder top must step onto the platform"
        );
    }
    #[test]
    fn player_bubble_tweens_rises_and_hides_after_life() {
        use std::time::Duration;
        let mut app = App::new();
        app.insert_resource(Time::<()>::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_player_bubble,
            )
                .chain(),
        );
        let bubble = app
            .world_mut()
            .spawn((
                Sprite::default(),
                Transform::from_xyz(1.0, 16.0, 1.0),
                Visibility::Visible,
                PlayerBubble { counter: 0.0 },
            ))
            .id();
        // First 0.18s: rises from yStart-5 (centre 16) to yStart (centre 21).
        for _ in 0..12 {
            app.update();
        }
        let tf = app.world().entity(bubble).get::<Transform>().unwrap();
        let vis = app.world().entity(bubble).get::<Visibility>().unwrap();
        assert!(
            tf.translation.y > 20.5 && tf.translation.y < 21.2,
            "y={}",
            tf.translation.y
        );
        assert_eq!(*vis, Visibility::Visible);
        // Hold at yStart.
        for _ in 0..60 {
            app.update();
        }
        let tf = app.world().entity(bubble).get::<Transform>().unwrap();
        assert!(
            (tf.translation.y - 21.0).abs() < 0.01,
            "y={}",
            tf.translation.y
        );
        // Last 0.18s rises to centre 26, then hides after 1.5s.
        for _ in 0..16 {
            app.update();
        }
        let tf = app.world().entity(bubble).get::<Transform>().unwrap();
        assert!(
            tf.translation.y > 24.4 && tf.translation.y <= 26.01,
            "y={}",
            tf.translation.y
        );
        for _ in 0..4 {
            app.update();
        }
        let vis = app.world().entity(bubble).get::<Visibility>().unwrap();
        assert_eq!(*vis, Visibility::Hidden);
    }

    fn flat_test_app() -> App {
        let mut grid = TerrainGrid {
            width: 20,
            height: 9,
            cells: vec![vec![0; 20]; 9],
            back: vec![vec![0; 20]; 9],
        };
        for cell in &mut grid.cells[0][..] {
            *cell = 2;
        }
        app_with_grid(grid, Vec2::new(48.0, 8.0))
    }

    fn player_full(app: &mut App) -> (Player, Vec2) {
        let mut q = app
            .world_mut()
            .query_filtered::<(&Transform, &Player), Without<GunVisual>>();
        let (tf, p) = q.single(app.world()).unwrap();
        (
            p.clone(),
            tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
        )
    }

    #[test]
    fn e2e_duck_run_uses_new_ducking_frames_and_rate() {
        let mut app = flat_test_app();
        for _ in 0..20 {
            step_app(&mut app, hold(false, false, false, false));
        }
        for _ in 0..20 {
            step_app(&mut app, hold(false, true, false, true));
        }
        let (p, _) = player_full(&mut app);
        assert!(p.ducking);
        assert_eq!(p.action, Action::DuckRun);
        assert!((p.frame_rate - 0.025).abs() < 1e-6, "rate={}", p.frame_rate);
        // max speed is the ordinary bro speed (GetSpeed), not halved.
        assert!(
            p.vel.x > 100.0 && p.vel.x <= RUN_SPEED + 0.01,
            "vx={}",
            p.vel.x
        );
    }

    #[test]
    fn e2e_air_keeps_horizontal_momentum_and_frame_rate() {
        let mut app = flat_test_app();
        for _ in 0..20 {
            step_app(&mut app, hold(false, false, false, false));
        }
        for _ in 0..40 {
            step_app(&mut app, hold(false, false, false, true));
        }
        let (running, _) = player_full(&mut app);
        assert_eq!(running.action, Action::Run);
        let rate_before = running.frame_rate;
        let vx_before = running.vel.x;
        let mut jump = PlayerInput {
            move_x: 1.0,
            jump_just_pressed: true,
            jump_held: true,
            ..Default::default()
        };
        step_app(&mut app, jump);
        jump.jump_just_pressed = false;
        jump.move_x = 0.0;
        jump.jump_held = true;
        for _ in 0..12 {
            step_app(&mut app, jump);
        }
        let (air, _) = player_full(&mut app);
        assert_eq!(air.action, Action::Air);
        // RunAirFriction is empty in the original: horizontal speed persists.
        assert!(
            (air.vel.x - vx_before).abs() < 0.01,
            "vx={} before={vx_before}",
            air.vel.x
        );
        // AnimateActualJumpingFrames does not set frameRate: keep running rate.
        assert!((air.frame_rate - rate_before).abs() < 1e-6);
    }

    #[test]
    fn e2e_special_throw_spends_ammo_and_spawns_grenade() {
        let mut app = flat_test_app();
        for _ in 0..20 {
            step_app(&mut app, hold(false, false, false, false));
        }
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        let (p, _) = player_full(&mut app);
        assert!(p.using_special);
        for _ in 0..30 {
            step_app(&mut app, hold(false, false, false, false));
        }
        let (p, _) = player_full(&mut app);
        assert!(!p.using_special);
        assert_eq!(p.special_ammo, 5);
        let mut q = app.world_mut().query::<&Grenade>();
        assert_eq!(q.iter(app.world()).count(), 1, "one grenade thrown");
    }

    #[test]
    fn e2e_jump_peak_matches_original_ballistics() {
        // Original: yI = jumpForce (260), gravity 1100*t, no release cut.
        // Peak height = 260^2 / (2 * 1100) ~= 30.73 px.
        let peak_for = |hold_jump: bool| -> f32 {
            let mut grid = TerrainGrid {
                width: 9,
                height: 9,
                cells: vec![vec![0; 9]; 9],
                back: vec![vec![0; 9]; 9],
            };
            for cell in &mut grid.cells[0][..] {
                *cell = 2;
            }
            let spawn = Vec2::new(72.0, 8.0);
            let mut app = app_with_grid(grid, spawn);
            for _ in 0..20 {
                step_app(&mut app, hold(false, false, false, false));
            }
            let (start, _, _) = player_state(&mut app);
            let mut max_y = start.y;
            let mut input = PlayerInput {
                jump_just_pressed: true,
                jump_held: true,
                ..Default::default()
            };
            step_app(&mut app, input);
            input.jump_just_pressed = false;
            input.jump_held = hold_jump;
            for _ in 0..80 {
                step_app(&mut app, input);
                let (pos, _, _) = player_state(&mut app);
                max_y = max_y.max(pos.y);
            }
            max_y - start.y
        };
        let tapped = peak_for(false);
        let held = peak_for(true);
        assert!(
            (tapped - held).abs() < 0.2,
            "jump height must not depend on holding jump (tapped={tapped}, held={held})"
        );
        assert!(
            (tapped - 260.0_f32 * 260.0 / (2.0 * 1100.0)).abs() < 2.5,
            "peak height must match original 260/1100 ballistics (got {tapped})"
        );
    }

    #[test]
    fn e2e_real_level1a_ladder_climb_and_top_step() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return; // assets/local is a gitignored local cache
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        // Ladder at column 53 spans rows 10..=17 (world y 152..280); the
        // platform at row 17 has solid blocks on both sides (x=52 and x=54).
        let spawn = Vec2::new(53.0 * TILE, 152.0);
        let mut app = app_with_grid(grid, spawn);
        for _ in 0..100 {
            step_app(&mut app, hold(true, false, false, false));
        }
        let (near_top, _, _) = player_state(&mut app);
        assert!(
            near_top.y > 250.0,
            "climbed the real Level1a ladder to the top (feet={near_top:?})"
        );
        let mut landed = false;
        for _ in 0..180 {
            step_app(&mut app, hold(true, false, true, false));
            let (pos, grounded, on_ladder) = player_state(&mut app);
            if grounded && !on_ladder && (pos.y - 280.0).abs() < 0.5 && pos.x < 848.0 {
                landed = true;
                break;
            }
        }
        assert!(
            landed,
            "holding up+left at the top of real Level1a ladder steps onto the platform"
        );
    }

    #[test]
    fn accel_left_and_right_are_symmetric_above_50() {
        let dt = 1.0 / 60.0;
        let r = accel_right(80.0, RUN_SPEED, dt);
        let l = accel_left(-80.0, RUN_SPEED, dt);
        assert!(
            (r + l).abs() < 1e-4,
            "left/right acceleration must be symmetric (r={r}, l={l})"
        );
    }

    #[test]
    fn cycle_bro_advances_through_multiple_bros() {
        let mut app = App::new();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[0]));
        app.insert_resource(PendingBroSwitch::default());
        app.insert_resource(PlayerInput {
            cycle_bro_just_pressed: true,
            ..Default::default()
        });
        app.add_systems(Update, cycle_bro);

        app.update();
        let b1 = app
            .world_mut()
            .resource_mut::<PendingBroSwitch>()
            .0
            .take()
            .unwrap();
        assert_eq!(b1.id, bro_defs::BROS[1].id);
        app.world_mut().resource_mut::<ActiveBroDef>().0 = b1;

        app.update();
        let b2 = app
            .world_mut()
            .resource_mut::<PendingBroSwitch>()
            .0
            .take()
            .unwrap();
        assert_eq!(b2.id, bro_defs::BROS[2].id);
        app.world_mut().resource_mut::<ActiveBroDef>().0 = b2;

        app.update();
        let b3 = app
            .world_mut()
            .resource_mut::<PendingBroSwitch>()
            .0
            .take()
            .unwrap();
        assert_eq!(b3.id, bro_defs::BROS[3].id);
    }

    #[test]
    fn broheart_zero_fire_rate_does_not_hang() {
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[28]));
        assert_eq!(bro_defs::BROS[28].name, "Broheart");
        assert_eq!(bro_defs::BROS[28].fire_rate, 0.0);
        for i in 0..4 {
            step_app(
                &mut app,
                PlayerInput {
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let bullets = app.world_mut().query::<&Bullet>().iter(app.world()).count();
        assert_eq!(bullets, 1, "fires one projectile cleanly without hanging");
    }

    #[test]
    fn grenade_wall_bounce_preserves_y_velocity_and_spins_continuously() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 8,
            height: 8,
            cells: vec![vec![0; 8]; 8],
            back: vec![vec![0; 8]; 8],
        };
        for row in &mut grid.cells {
            row[5] = 1; // vertical wall at x = 80 (left edge 72)
        }
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.insert_resource(grid);
        app.insert_resource(Time::<()>::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_grenades,
            )
                .chain(),
        );
        let g = app
            .world_mut()
            .spawn((
                Grenade {
                    vel: Vec2::new(200.0, 150.0),
                    life: 1.8,
                    spin: 12.0,
                    def: bro_defs::BROS[0].special,
                    stuck: false,
                },
                Sprite::default(),
                Transform::from_xyz(66.0, 64.0, 0.0),
            ))
            .id();
        app.update();
        let gren = app.world().get::<Grenade>(g).unwrap();
        assert!(gren.vel.x < 0.0, "bounced horizontally off wall");
        assert!(
            gren.vel.y > 100.0,
            "vertical velocity must not flip on pure wall hit (vy={})",
            gren.vel.y
        );
        // After 10 more frames at spin=12 rad/s (~2.2 rad total), rotation must
        // pass 1.5 rad (broken `Quat::from_rotation_z(spin*dt + q.z)` stalled < 1.1).
        for _ in 0..10 {
            app.update();
        }
        let rot = app.world().get::<Transform>(g).unwrap().rotation;
        let angle = rot.to_euler(EulerRot::ZYX).0.abs();
        assert!(
            angle > 1.5,
            "grenade keeps spinning cleanly (angle={angle})"
        );
    }

    #[test]
    fn chasm_fall_kills_hero_and_special_blocks_fire() {
        let mut app = flat_test_app();
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut().entity_mut(pe).insert(PlayerLife::default());
        // Start special throw while also holding fire: primary gun must not fire.
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                fire_held: true,
                fire_just_pressed: true,
                ..Default::default()
            },
        );
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            0
        );
        // BroInBlack (`NoisyCricket`) fires a massive blast and kicks backward!
        app.world_mut()
            .entity_mut(pe)
            .get_mut::<Player>()
            .unwrap()
            .using_special = false;
        app.insert_resource(ActiveBroDef(bro_defs::BROS[8]));
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        assert!(app.world().get::<Player>(pe).unwrap().using_special);
        for _ in 0..16 {
            step_app(&mut app, PlayerInput::default());
        }
        assert!(
            app.world().get::<Player>(pe).unwrap().vel.x < -50.0,
            "Noisy Cricket kicks BroInBlack backward"
        );
        assert!(
            app.world_mut()
                .query::<&Bullet>()
                .iter(app.world())
                .any(|b| b.def.explode_range >= 50.0),
            "Noisy Cricket spawns a massive explosive blast"
        );
        // Falling into a bottomless chasm kills the hero via PlayerLife.
        app.world_mut()
            .entity_mut(pe)
            .get_mut::<Transform>()
            .unwrap()
            .translation
            .y = -TILE * 4.0 + SPRITE_OFFSET_Y;
        step_app(&mut app, PlayerInput::default());
        assert!(app.world().get::<PlayerLife>(pe).unwrap().dead);
    }

    #[test]
    fn up_key_on_wall_starts_knife_climb_without_wall_kick() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 8,
            cells: vec![vec![0; 8]; 8],
            back: vec![vec![0; 8]; 8],
        };
        grid.cells[0].fill(1);
        for row in &mut grid.cells[1..7] {
            row[4] = 1; // vertical wall at x=64 (left edge 56)
        }
        // Start airborne flush against the wall with a stale high frame (> 8).
        let mut app = app_with_grid(grid, Vec2::new(51.0, 40.0));
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(pe)
            .get_mut::<Player>()
            .unwrap()
            .frame = 12;
        // Simulate pressing W/ArrowUp + Right (jump_just_pressed = true,
        // jump_button_just_pressed = false, move_y = 1.0).
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                move_y: 1.0,
                jump_just_pressed: true,
                jump_button_just_pressed: false,
                jump_held: true,
                ..Default::default()
            },
        );
        let (p, _) = player_full(&mut app);
        assert_eq!(
            p.action,
            Action::WallClimb,
            "pressing Up against a wall climbs instead of wall-kicking"
        );
        assert!(
            p.frame >= 0 && p.frame <= 1,
            "frame reset cleanly on climb entry"
        );
        assert!(
            p.last_knife_stab_y > 50.0,
            "last_knife_stab_y initialized to wall height ({})",
            p.last_knife_stab_y
        );
    }

    #[test]
    fn knife_melee_plays_row_10_spawns_hitbox_and_breaks_adjacent_wood() {
        let mut grid = TerrainGrid {
            width: 8,
            height: 6,
            cells: vec![vec![0; 8]; 6],
            back: vec![vec![0; 8]; 6],
        };
        grid.cells[0].fill(1);
        grid.cells[1][4] = 18; // wooden block at x=64 (left edge 56), HP=3
        let hp = TerrainHealth::from_grid(&grid);
        let mut app = app_with_grid(grid, Vec2::new(48.0, 8.0));
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.add_message::<Sfx>();
        let pe = app
            .world_mut()
            .query_filtered::<Entity, With<Player>>()
            .single(app.world())
            .unwrap();
        app.world_mut()
            .entity_mut(pe)
            .insert(PlayerMelee::default());

        // Trigger melee slash (`V`) and step to peak of swing.
        step_app(
            &mut app,
            PlayerInput {
                melee_just_pressed: true,
                ..Default::default()
            },
        );
        let rect = app.world().get::<Sprite>(pe).unwrap().rect.unwrap();
        assert_eq!(rect.min.y, 10.0 * 32.0, "melee uses row 10 slash frames");
        for _ in 0..5 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            1,
            "melee spawns wide slash hitbox"
        );
        assert_eq!(
            app.world().resource::<TerrainGrid>().raw(4, 1),
            0,
            "knife slash breaks adjacent 3-HP wood block"
        );
        assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
    }

    #[test]
    fn bullets_erode_and_destroy_dirt_and_bridge_blocks() {
        use std::time::Duration;
        let mut grid = TerrainGrid {
            width: 8,
            height: 5,
            cells: vec![vec![0; 8]; 5],
            back: vec![vec![0; 8]; 5],
        };
        grid.cells[1][4] = 1; // dirt (HP = 4)
        grid.cells[2][4] = 4; // bridge (HP = 3)
        let hp = TerrainHealth::from_grid(&grid);
        let mut app = App::new();
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();
        app.insert_resource(Time::<()>::default());
        app.insert_resource(grid);
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.add_systems(
            Update,
            (
                |mut time: ResMut<Time>| {
                    time.advance_by(Duration::from_secs_f64(1.0 / 60.0));
                },
                update_bullets,
            )
                .chain(),
        );
        let shoot = |app: &mut App, y: f32| {
            app.world_mut().spawn((
                Bullet {
                    vel: Vec2::new(400.0, 0.0),
                    life: 0.45,
                    anim_time: 0.0,
                    def: bro_defs::BROS[0].projectile, // damage = 1
                    pierce_left: 1,
                    hit_cooldown: 0.0,
                },
                Sprite::default(),
                Transform::from_xyz(50.0, y, 0.0),
            ));
            for _ in 0..3 {
                app.update();
            }
        };
        // 3 bullets chip dirt (HP 4 -> 1), 4th destroys it.
        for _ in 0..3 {
            shoot(&mut app, 16.0);
        }
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 1);
        shoot(&mut app, 16.0);
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 1), 0);
        // 3 bullets destroy bridge (HP = 3).
        for _ in 0..3 {
            shoot(&mut app, 32.0);
        }
        assert_eq!(app.world().resource::<TerrainGrid>().raw(4, 2), 0);
        assert!(app.world().resource::<crate::terrain::TerrainDirty>().0);
    }

    #[test]
    fn unique_bro_specials_replace_generic_grenade() {
        // Brommando (id=1) fires a 4-rocket barrage, NOT a grenade.
        let mut app = flat_test_app();
        app.insert_resource(ActiveBroDef(bro_defs::BROS[1]));
        app.insert_resource(TimeSlow::default());
        app.add_message::<Explosion>();
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..20 {
            step_app(&mut app, PlayerInput::default());
        }
        assert_eq!(
            app.world_mut()
                .query::<&Grenade>()
                .iter(app.world())
                .count(),
            0,
            "Brommando special does not throw a generic grenade"
        );
        assert_eq!(
            app.world_mut().query::<&Bullet>().iter(app.world()).count(),
            4,
            "Brommando special fires a 4-rocket salvo"
        );

        // TimeBro (id=19) activates bullet-time TimeSlow.
        app.insert_resource(ActiveBroDef(bro_defs::BROS[19]));
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        for _ in 0..20 {
            step_app(&mut app, PlayerInput::default());
        }
        assert!(
            app.world().resource::<TimeSlow>().timer > 2.5,
            "TimeBro activates slow-motion"
        );

        // Brocketeer (id=27) rocket-jumps upward and blasts below boots.
        app.insert_resource(ActiveBroDef(bro_defs::BROS[27]));
        step_app(
            &mut app,
            PlayerInput {
                special_just_pressed: true,
                ..Default::default()
            },
        );
        let mut peak_y = 0.0_f32;
        for _ in 0..25 {
            step_app(&mut app, PlayerInput::default());
            peak_y = peak_y.max(player_state(&mut app).0.y);
        }
        assert!(
            peak_y > 40.0,
            "Brocketeer jetpack launches high (peak_y={peak_y})"
        );
    }

    #[test]
    fn e2e_real_level1a_chew_1tile_tunnel_through_cliff_and_walk_through() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        let hp = TerrainHealth::from_grid(&grid);
        // Start just before the Level1a dirt cliff (col 22, row 10 top y=168).
        let mut app = app_with_grid(grid, Vec2::new(22.0 * TILE, 168.0));
        app.insert_resource(hp);
        app.insert_resource(crate::terrain::TerrainDirty::default());
        app.add_message::<Explosion>();
        app.add_message::<FlashStun>();
        app.add_systems(Update, update_bullets.after(update_player));

        // Hold Right + Fire: Rambro must chew a 1-tile tunnel through cols 23..=38
        // and walk all the way through to the checkpoint clearing at col 40+!
        for i in 0..520 {
            step_app(
                &mut app,
                PlayerInput {
                    move_x: 1.0,
                    fire_held: true,
                    fire_just_pressed: i == 0,
                    ..Default::default()
                },
            );
        }
        let (pos, grounded, _) = player_state(&mut app);
        assert!(
            pos.x > 39.0 * TILE,
            "Rambro must chew through the 16-tile dirt cliff and emerge at col 40+ (got x={:.1}, col={:.1})",
            pos.x,
            pos.x / TILE
        );
        assert!(
            grounded,
            "standing cleanly on the floor after exiting tunnel"
        );
    }

    #[test]
    fn e2e_real_level1a_knife_climb_first_cliff_to_ladder() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        // Stand at col 22 on row 10 (y=168), jump against the 6-tile cliff at col 23 (rows 11..16, top y=264).
        let mut app = app_with_grid(grid, Vec2::new(22.0 * TILE, 168.0));
        // Settle onto ground first.
        for _ in 0..4 {
            step_app(&mut app, PlayerInput::default());
        }
        // Jump into the cliff face while holding Right + Up.
        step_app(
            &mut app,
            PlayerInput {
                move_x: 1.0,
                move_y: 1.0,
                jump_just_pressed: true,
                jump_button_just_pressed: false,
                jump_held: true,
                ..Default::default()
            },
        );
        let mut max_y = 168.0_f32;
        for _ in 0..260 {
            step_app(
                &mut app,
                PlayerInput {
                    move_x: 1.0,
                    move_y: 1.0,
                    jump_held: true,
                    ..Default::default()
                },
            );
            let (pos, _, _) = player_state(&mut app);
            max_y = max_y.max(pos.y);
            if pos.y >= 263.5 && pos.x >= 23.0 * TILE {
                break;
            }
        }
        let (pos, _, _) = player_state(&mut app);
        assert!(
            max_y >= 263.5,
            "knife wall-climb must scale the 6-tile cliff to y=264 (max_y={max_y:.1}, final={pos:?})"
        );
    }

    #[test]
    fn e2e_real_level1a_fortress_ladders_reach_satan_roof() {
        let path = crate::assets::local_assets_dir().join("levels/level1a.full");
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let level = crate::level::parse_level(&text).expect("level1a parses");
        let grid = TerrainGrid::from_level(&level);
        // Verify each fortress ladder climbs cleanly onto its upper platform:
        // c57 (rows 18..20 -> y=328), c46 (rows 21..23 -> y=376), c60 (rows 24..26 -> y=424 Satan roof).
        for (col, start_y, target_y, exit_left) in [
            (57.0, 280.0, 328.0, true),
            (46.0, 328.0, 376.0, false),
            (60.0, 376.0, 424.0, true),
        ] {
            let mut app = app_with_grid(grid.clone(), Vec2::new(col * TILE, start_y));
            for _ in 0..80 {
                step_app(&mut app, hold(true, false, false, false));
            }
            let mut landed = false;
            for _ in 0..140 {
                step_app(&mut app, hold(true, false, exit_left, !exit_left));
                let (pos, grounded, on_ladder) = player_state(&mut app);
                if grounded && !on_ladder && (pos.y - target_y).abs() < 0.5 {
                    landed = true;
                    break;
                }
            }
            assert!(
                landed,
                "ladder col {col} must step cleanly onto floor y={target_y}"
            );
        }
    }
}
