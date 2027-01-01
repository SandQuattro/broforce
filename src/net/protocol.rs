//! Broforce binary wire protocol built on `platformer_core::net::wire`.

use crate::coop::MAX_LOCAL_PLAYERS;
use bevy::prelude::*;
use platformer_core::net::{
    NetLerp, NetLobbyState, WireReader, WireWriter, rle_decode, rle_encode,
};

use crate::input::PlayerInput;

pub use super::events::{
    NetSfxEvent, NetVfxEvent, PROJ_KIND_BULLET, PROJ_KIND_ENEMY_BULLET, PROJ_KIND_GRENADE,
    PROJ_KIND_ROCKET, PROJ_TEX_DOODAD_BULLET, PROJ_TEX_ENEMY_ROCKET, PROJ_TEX_EVIL_GRENADE,
    PROJ_TEX_PLAYER_ALT_SPECIAL, PROJ_TEX_PLAYER_GRENADE, PROJ_TEX_PLAYER_PROJ,
    PROJ_TEX_PLAYER_SPECIAL, ProjectileSnapshot,
};

/// Compact sprite-sheet frame descriptor (`col * w`, `row * h`, size `w × h`).
/// Supports all non-32×32 Broforce sheets (`32×32`, `36×32`, `36×36`, `48×48`, `64×64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpriteFrame {
    pub col: u8,
    pub row: u8,
    pub w: u8,
    pub h: u8,
}

impl SpriteFrame {
    pub fn from_sprite(sp: &Sprite, default_w: f32, default_h: f32) -> Self {
        if let Some(rect) = sp.rect {
            let w = rect.width().round().clamp(1.0, 255.0);
            let h = rect.height().round().clamp(1.0, 255.0);
            let col = (rect.min.x / w).round().clamp(0.0, 255.0) as u8;
            let row = (rect.min.y / h).round().clamp(0.0, 255.0) as u8;
            Self {
                col,
                row,
                w: w as u8,
                h: h as u8,
            }
        } else {
            Self {
                col: 0,
                row: 0,
                w: default_w.round().clamp(1.0, 255.0) as u8,
                h: default_h.round().clamp(1.0, 255.0) as u8,
            }
        }
    }

    pub fn to_rect(self) -> Rect {
        let w = self.w.max(1) as f32;
        let h = self.h.max(1) as f32;
        Rect::new(
            self.col as f32 * w,
            self.row as f32 * h,
            (self.col as f32 + 1.0) * w,
            (self.row as f32 + 1.0) * h,
        )
    }

    pub fn size(self) -> Vec2 {
        Vec2::new(self.w.max(1) as f32, self.h.max(1) as f32)
    }

    fn encode(self, w: &mut WireWriter) {
        w.write_u8(self.col);
        w.write_u8(self.row);
        w.write_u8(self.w);
        w.write_u8(self.h);
    }

    fn decode(r: &mut WireReader) -> Option<Self> {
        Some(Self {
            col: r.read_u8()?,
            row: r.read_u8()?,
            w: r.read_u8()?,
            h: r.read_u8()?,
        })
    }
}

/// Compact replicated state of one player bro (`SyncController` / `NetworkedUnit`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSnapshot {
    pub slot: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: i8,
    pub dead: bool,
    pub grounded: bool,
    pub visible: bool,
    pub intro_pending: bool,
    /// `true` only when the hero is in normal free ground/air motion where
    /// Client-Side Prediction matches Host physics (false during intro, ladder,
    /// wall-climb, zipline, parachute, vehicle, special, melee, stun, cutscene,
    /// boarding helicopter, slow-mo, or Host pause).
    pub predictable: bool,
    /// `true` while hanging on an extraction helicopter's rope ladder (lifts Z to `Z_RIDER`).
    pub boarded_heli: bool,
    pub special_ammo: u8,
    pub lives: u8,
    pub bro_id: u8,
    /// Sheet index for body (`0` = default `body`, `1` = `alt_body`, `2 + i` = `extra[i]`).
    pub body_sheet: u8,
    /// Sheet index for gun (`0` = default `gun`, `1` = `alt_gun`, `2 + i` = `extra[i]`).
    pub gun_sheet: u8,
    /// Gun tint RGB (`[255, 255, 255]` default; reflects Brobocop charge glow, Boondock rage, etc.).
    pub gun_color_rgb: [u8; 3],
    pub body_frame: SpriteFrame,
    pub gun_frame_rect: SpriteFrame,
    pub gun_hidden: bool,
    pub gun_offset_x: i8,
    pub gun_offset_y: i8,
    pub gun_rot_mrad: i16,
    /// Host `player.gun_frame` for reactive HUD portrait mimicry.
    pub gun_anim_frame: u8,
    /// Remaining jump-hold window in milliseconds (`0..=255`) at `last_input_seq`.
    pub jump_hold_ms: u8,
    /// Effective Host run speed (`px/s`, reflects Metal/Rampage/Steroids/etc.).
    pub run_speed: u16,
    /// Effective Host jump force (`px/s`).
    pub jump_force: u16,
    /// Effective Host jump-hold duration in milliseconds (`0..=255`).
    pub jump_time_ms: u8,
    /// Last `ClientInput.seq` consumed by Host for this player (Server Reconciliation).
    pub last_input_seq: u32,
}

const SNAP_TELEPORT_SQ: f32 = 64.0 * 64.0;

impl NetLerp for PlayerSnapshot {
    fn net_lerp(&self, other: &Self, t: f32) -> Self {
        let snap_jump = self.dead != other.dead
            || self.intro_pending != other.intro_pending
            || self.visible != other.visible
            || self.bro_id != other.bro_id
            || self.pos.distance_squared(other.pos) > SNAP_TELEPORT_SQ;
        if snap_jump {
            return other.clone();
        }
        let pick_other = t >= 0.5;
        Self {
            slot: other.slot,
            pos: self.pos.lerp(other.pos, t),
            vel: self.vel.lerp(other.vel, t),
            facing: if pick_other {
                other.facing
            } else {
                self.facing
            },
            dead: other.dead,
            grounded: other.grounded,
            visible: other.visible,
            intro_pending: other.intro_pending,
            predictable: other.predictable,
            boarded_heli: other.boarded_heli,
            special_ammo: other.special_ammo,
            lives: other.lives,
            bro_id: other.bro_id,
            body_sheet: if pick_other {
                other.body_sheet
            } else {
                self.body_sheet
            },
            gun_sheet: if pick_other {
                other.gun_sheet
            } else {
                self.gun_sheet
            },
            gun_color_rgb: if pick_other {
                other.gun_color_rgb
            } else {
                self.gun_color_rgb
            },
            body_frame: if pick_other {
                other.body_frame
            } else {
                self.body_frame
            },
            gun_frame_rect: if pick_other {
                other.gun_frame_rect
            } else {
                self.gun_frame_rect
            },
            gun_hidden: other.gun_hidden,
            gun_offset_x: if pick_other {
                other.gun_offset_x
            } else {
                self.gun_offset_x
            },
            gun_offset_y: if pick_other {
                other.gun_offset_y
            } else {
                self.gun_offset_y
            },
            gun_rot_mrad: if pick_other {
                other.gun_rot_mrad
            } else {
                self.gun_rot_mrad
            },
            gun_anim_frame: other.gun_anim_frame,
            jump_hold_ms: other.jump_hold_ms,
            run_speed: other.run_speed,
            jump_force: other.jump_force,
            jump_time_ms: other.jump_time_ms,
            last_input_seq: other.last_input_seq,
        }
    }
}

/// Complete replicated visual state of one living Mook keyed by stable `NetId(u32)`.
#[derive(Debug, Clone, PartialEq)]
pub struct EnemySnapshot {
    pub net_id: u32,
    pub kind: u8,
    pub pos: Vec2,
    pub flip_x: bool,
    pub body_frame: SpriteFrame,
    pub has_gun: bool,
    pub gun_dx: i8,
    pub gun_dy: i8,
    pub gun_flip_x: bool,
    pub gun_visible: bool,
    pub gun_frame: SpriteFrame,
    pub has_parachute: bool,
    pub para_dx: i8,
    pub para_dy: i8,
    pub para_visible: bool,
}

/// Authoritative 60 Hz player/camera/projectile world snapshot broadcast by Host.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldSnapshot {
    pub scene_gen: u32,
    pub snap_seq: u32,
    pub timestamp: f64,
    pub time_scale: f32,
    pub host_paused: bool,
    pub cam_pos: Vec2,
    pub players: Vec<PlayerSnapshot>,
    pub projectiles: Vec<ProjectileSnapshot>,
    pub versus_round_over: bool,
    pub versus_winner: i8,
    pub versus_is_draw: bool,
    pub versus_round_timer: f32,
    pub versus_brodown_tied: u8,
    pub versus_kills: [u16; MAX_LOCAL_PLAYERS],
    pub versus_suicides: [u16; MAX_LOCAL_PLAYERS],
    pub versus_wins: [u16; MAX_LOCAL_PLAYERS],
}

/// Batched 30–60 Hz enemy snapshot packet (split into <=24 entries per UDP datagram
/// so every packet stays well below `MAX_CHUNK_PAYLOAD`).
#[derive(Debug, Clone, PartialEq)]
pub struct EnemyBatchMsg {
    pub scene_gen: u32,
    pub seq: u32,
    pub batch_idx: u8,
    pub batch_total: u8,
    pub enemies: Vec<EnemySnapshot>,
}

/// Compact replicated state of an interactive world actor keyed by stable `NetId(u32)`.
#[derive(Debug, Clone, PartialEq)]
pub struct ActorSnapshot {
    pub family: u8,
    pub net_id: u32,
    pub pos: Vec2,
    pub rot_mrad: i16,
    pub flip_x: bool,
    pub visible: bool,
    /// Optional sprite cell frame (0x0 means leave untouched).
    pub frame: SpriteFrame,
    /// Family-specific auxiliary flags (e.g. `Helicopter::net_pack_flags`).
    pub extra: u8,
    /// Signed pixel auxiliary offset (e.g. `Helicopter.ladder` in `-16..=+16`).
    pub ladder_px: i8,
}

pub const ACTOR_RESCUE: u8 = 0;
pub const ACTOR_CAGE: u8 = 1;
pub const ACTOR_PURE_EVIL: u8 = 2;
pub const ACTOR_DOOR: u8 = 3;
pub const ACTOR_ELEVATOR: u8 = 4;
pub const ACTOR_VEHICLE: u8 = 5;
pub const ACTOR_BOSS: u8 = 6;
pub const ACTOR_HELI: u8 = 7;
pub const ACTOR_HERO_TRUCK: u8 = 8;
pub const ACTOR_INTRO_HELI: u8 = 9;
pub const ACTOR_ENTER_PORTAL: u8 = 10;
pub const ACTOR_AMMO_BOX: u8 = 11;
pub const ACTOR_FALLING_BLOCK: u8 = 12;
pub const ACTOR_ROLLING_BARREL: u8 = 13;
pub const ACTOR_EXIT_PORTAL: u8 = 14;
pub const ACTOR_TANK: u8 = 15;
pub const ACTOR_BROOD_WORM: u8 = 16;
pub const ACTOR_KOPTER: u8 = 17;
pub const ACTOR_PROPANE_ROCKET: u8 = 18;

/// Maximum actors encoded per unreliable `WorldActors` datagram
/// (`36 * 21 + 10 = 766 B <= MAX_CHUNK_PAYLOAD`). Shared between broadcaster
/// and wire encoder so priority tail actors are never silently truncated.
pub const MAX_WORLD_ACTORS: usize = 36;

/// One-shot reliable Mook corpse launch event so Clients run authentic
/// falling/bouncing/sliding/fading corpse physics (`update_mook_corpses`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CorpseSpawnEvent {
    pub kind: u8,
    pub headless: bool,
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: i8,
}

/// Compact replicated rolled-barrel/propane entry (`TerrainGrid.rolled`).
pub type RolledEntry = (u16, u16, u8, i8);

/// Authoritative level-progression state broadcast reliably on change:
/// checkpoints, broken cages, extraction helicopter / victory banner, and fail overlay.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LevelFlowState {
    pub scene_gen: u32,
    pub extraction_phase: u8,
    pub extraction_timer: f32,
    pub extraction_flights: u16,
    pub extraction_order: Option<Vec2>,
    pub extraction_order_fake: bool,
    pub mission_fail_active: bool,
    pub stats_elapsed: f32,
    pub stats_kills: u32,
    pub stats_rescues: u32,
    pub stats_satan_killed: bool,
    pub ready_players: [bool; MAX_LOCAL_PLAYERS],
    pub activated_checkpoints: u32,
    pub broken_cages: u32,
}

/// Scene / level transition broadcast by Host (`GameModeController.LoadNextScene`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneStartMsg {
    pub session_id: u8,
    pub scene_gen: u32,
    pub screen_code: u8,
    pub campaign_kind: u8,
    pub versus_kind: u8,
    pub level_index: u16,
    pub restart_gen: u16,
    /// Bitmask of occupied slots (`bit i == 1` => slot `i` joined).
    pub joined_mask: u8,
    pub level_seed: u32,
    pub restart_point: Option<(u16, u16)>,
    pub selected_bros: [u8; MAX_LOCAL_PLAYERS],
}

/// Application-level multiplayer messages exchanged over `platformer_core::net`.
#[derive(Debug, Clone, PartialEq)]
pub enum NetMsg {
    ClientInput {
        slot: u8,
        seq: u32,
        input: PlayerInput,
    },
    LobbySync(NetLobbyState),
    SceneStart(SceneStartMsg),
    WorldSnapshot(WorldSnapshot),
    TerrainDelta {
        scene_gen: u32,
        cells: Vec<(u16, u16, u8)>,
        rolled: Vec<RolledEntry>,
    },
    TerrainFullRle {
        scene_gen: u32,
        width: u16,
        height: u16,
        rle: Vec<u8>,
        rolled: Vec<RolledEntry>,
    },
    ChatMsg {
        slot: Option<u8>,
        sender: String,
        text: String,
    },
    VfxBatch(Vec<NetVfxEvent>),
    SfxBatch(Vec<NetSfxEvent>),
    WorldActors {
        scene_gen: u32,
        seq: u32,
        actors: Vec<ActorSnapshot>,
    },
    LevelFlow(LevelFlowState),
    WorldEnemies(EnemyBatchMsg),
    EntityDespawn {
        scene_gen: u32,
        ids: Vec<u32>,
    },
    /// Reliable on-change Versus Hero Select sync (`HeroSelectController`) so
    /// Clients display Host's exact 6-bro pool, live cursors, and lock state.
    HeroSelectSync {
        pool: [u8; 6],
        cursor: [u8; MAX_LOCAL_PLAYERS],
        locked_mask: u8,
    },
    /// Reliable batch of newly spawned Mook corpses (`MookCorpse`).
    CorpseSpawn(Vec<CorpseSpawnEvent>),
    /// Reliable on-change boss HP bar state (covers both `BossHpBarRoot` and `HealthBar`).
    BossBarSync {
        visible: bool,
        /// Quantized HP ratio `0..=200` (`ratio * 200.0`).
        ratio_x200: u8,
        label: String,
    },
    /// Reliable on-change cutscene trigger/dismissal (`BroIntroRoot` `0..48` & `BossCutscene`).
    CutsceneSync {
        active: bool,
        is_boss: bool,
        id: u16,
    },
}

const TAG_CLIENT_INPUT: u8 = 1;
const TAG_LOBBY_SYNC: u8 = 2;
const TAG_SCENE_START: u8 = 3;
const TAG_WORLD_SNAPSHOT: u8 = 4;
const TAG_TERRAIN_DELTA: u8 = 5;
const TAG_TERRAIN_FULL_RLE: u8 = 6;
const TAG_CHAT: u8 = 7;
const TAG_VFX_BATCH: u8 = 8;
const TAG_SFX_BATCH: u8 = 9;
const TAG_WORLD_ACTORS: u8 = 10;
const TAG_LEVEL_FLOW: u8 = 11;
const TAG_WORLD_ENEMIES: u8 = 12;
const TAG_ENTITY_DESPAWN: u8 = 13;
const TAG_HERO_SELECT_SYNC: u8 = 14;
const TAG_CORPSE_SPAWN: u8 = 15;
const TAG_BOSS_BAR_SYNC: u8 = 16;
const TAG_CUTSCENE_SYNC: u8 = 17;

pub fn pack_input_bits(i: &PlayerInput) -> u16 {
    let mut b = 0u16;
    if i.jump_just_pressed {
        b |= 1 << 0;
    }
    if i.jump_button_just_pressed {
        b |= 1 << 1;
    }
    if i.jump_held {
        b |= 1 << 2;
    }
    if i.fire_held {
        b |= 1 << 3;
    }
    if i.fire_just_pressed {
        b |= 1 << 4;
    }
    if i.respawn_just_pressed {
        b |= 1 << 5;
    }
    if i.cycle_bro_just_pressed {
        b |= 1 << 6;
    }
    if i.special_just_pressed {
        b |= 1 << 7;
    }
    if i.special_held {
        b |= 1 << 8;
    }
    if i.melee_just_pressed {
        b |= 1 << 9;
    }
    if i.melee_held {
        b |= 1 << 10;
    }
    if i.dash_held {
        b |= 1 << 11;
    }
    if i.flex_held {
        b |= 1 << 12;
    }
    if i.flex_just_pressed {
        b |= 1 << 13;
    }
    b
}

pub fn unpack_input_bits(move_x: f32, move_y: f32, b: u16) -> PlayerInput {
    PlayerInput {
        move_x,
        move_y,
        jump_just_pressed: (b & (1 << 0)) != 0,
        jump_button_just_pressed: (b & (1 << 1)) != 0,
        jump_held: (b & (1 << 2)) != 0,
        fire_held: (b & (1 << 3)) != 0,
        fire_just_pressed: (b & (1 << 4)) != 0,
        respawn_just_pressed: (b & (1 << 5)) != 0,
        cycle_bro_just_pressed: (b & (1 << 6)) != 0,
        special_just_pressed: (b & (1 << 7)) != 0,
        special_held: (b & (1 << 8)) != 0,
        melee_just_pressed: (b & (1 << 9)) != 0,
        melee_held: (b & (1 << 10)) != 0,
        dash_held: (b & (1 << 11)) != 0,
        flex_held: (b & (1 << 12)) != 0,
        flex_just_pressed: (b & (1 << 13)) != 0,
    }
}

impl NetMsg {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::with_capacity(64);
        match self {
            Self::ClientInput { slot, seq, input } => {
                w.write_u8(TAG_CLIENT_INPUT);
                w.write_u8(*slot);
                w.write_u32(*seq);
                w.write_i8((input.move_x.clamp(-1.0, 1.0) * 100.0).round() as i8);
                w.write_i8((input.move_y.clamp(-1.0, 1.0) * 100.0).round() as i8);
                w.write_u16(pack_input_bits(input));
            }
            Self::LobbySync(lobby) => {
                w.write_u8(TAG_LOBBY_SYNC);
                w.write_bytes(&lobby.encode());
            }
            Self::SceneStart(s) => {
                w.write_u8(TAG_SCENE_START);
                w.write_u8(s.session_id);
                w.write_u32(s.scene_gen);
                w.write_u8(s.screen_code);
                w.write_u8(s.campaign_kind);
                w.write_u8(s.versus_kind);
                w.write_u16(s.level_index);
                w.write_u16(s.restart_gen);
                w.write_u8(s.joined_mask);
                w.write_u32(s.level_seed);
                w.write_bool(s.restart_point.is_some());
                if let Some((c, r)) = s.restart_point {
                    w.write_u16(c);
                    w.write_u16(r);
                }
                for &b in &s.selected_bros {
                    w.write_u8(b);
                }
            }
            Self::WorldSnapshot(ws) => {
                w.write_u8(TAG_WORLD_SNAPSHOT);
                w.write_u32(ws.scene_gen);
                w.write_u32(ws.snap_seq);
                w.write_f64(ws.timestamp);
                w.write_f32(ws.time_scale);
                w.write_bool(ws.host_paused);
                w.write_vec2(ws.cam_pos);
                w.write_u8(ws.players.len().min(MAX_LOCAL_PLAYERS) as u8);
                for p in ws.players.iter().take(MAX_LOCAL_PLAYERS) {
                    w.write_u8(p.slot);
                    w.write_vec2(p.pos);
                    w.write_vec2(p.vel);
                    w.write_i8(p.facing);
                    let flags = u8::from(p.dead)
                        | (u8::from(p.grounded) << 1)
                        | (u8::from(p.gun_hidden) << 2)
                        | (u8::from(p.visible) << 3)
                        | (u8::from(p.intro_pending) << 4)
                        | (u8::from(p.predictable) << 5)
                        | (u8::from(p.boarded_heli) << 6);
                    w.write_u8(flags);
                    w.write_u8(p.special_ammo);
                    w.write_u8(p.lives);
                    w.write_u8(p.bro_id);
                    w.write_u8(p.body_sheet);
                    w.write_u8(p.gun_sheet);
                    w.write_u8(p.gun_color_rgb[0]);
                    w.write_u8(p.gun_color_rgb[1]);
                    w.write_u8(p.gun_color_rgb[2]);
                    p.body_frame.encode(&mut w);
                    p.gun_frame_rect.encode(&mut w);
                    w.write_i8(p.gun_offset_x);
                    w.write_i8(p.gun_offset_y);
                    w.write_i16(p.gun_rot_mrad);
                    w.write_u8(p.gun_anim_frame);
                    w.write_u8(p.jump_hold_ms);
                    w.write_u16(p.run_speed);
                    w.write_u16(p.jump_force);
                    w.write_u8(p.jump_time_ms);
                    w.write_u32(p.last_input_seq);
                }
                let proj_cap = ws.projectiles.len().min(24);
                w.write_u8(proj_cap as u8);
                for pr in ws.projectiles.iter().take(proj_cap) {
                    pr.encode(&mut w);
                }
                let vflags = u8::from(ws.versus_round_over) | (u8::from(ws.versus_is_draw) << 1);
                w.write_u8(vflags);
                w.write_i8(ws.versus_winner);
                w.write_f32(ws.versus_round_timer);
                w.write_u8(ws.versus_brodown_tied);
                for &k in &ws.versus_kills {
                    w.write_u16(k);
                }
                for &s in &ws.versus_suicides {
                    w.write_u16(s);
                }
                for &win in &ws.versus_wins {
                    w.write_u16(win);
                }
            }
            Self::WorldEnemies(batch) => {
                w.write_u8(TAG_WORLD_ENEMIES);
                w.write_u32(batch.scene_gen);
                w.write_u32(batch.seq);
                w.write_u8(batch.batch_idx);
                w.write_u8(batch.batch_total);
                let cap = batch.enemies.len().min(24);
                w.write_u8(cap as u8);
                for e in batch.enemies.iter().take(cap) {
                    w.write_u32(e.net_id);
                    w.write_u8(e.kind);
                    w.write_vec2(e.pos);
                    let flags = u8::from(e.flip_x)
                        | (u8::from(e.has_gun) << 1)
                        | (u8::from(e.gun_flip_x) << 2)
                        | (u8::from(e.gun_visible) << 3)
                        | (u8::from(e.has_parachute) << 4)
                        | (u8::from(e.para_visible) << 5);
                    w.write_u8(flags);
                    e.body_frame.encode(&mut w);
                    if e.has_gun {
                        w.write_i8(e.gun_dx);
                        w.write_i8(e.gun_dy);
                        e.gun_frame.encode(&mut w);
                    }
                    if e.has_parachute {
                        w.write_i8(e.para_dx);
                        w.write_i8(e.para_dy);
                    }
                }
            }
            Self::EntityDespawn { scene_gen, ids } => {
                w.write_u8(TAG_ENTITY_DESPAWN);
                w.write_u32(*scene_gen);
                let cap = ids.len().min(u16::MAX as usize);
                w.write_u16(cap as u16);
                for &id in ids.iter().take(cap) {
                    w.write_u32(id);
                }
            }
            Self::TerrainDelta {
                scene_gen,
                cells,
                rolled,
            } => {
                w.write_u8(TAG_TERRAIN_DELTA);
                w.write_u32(*scene_gen);
                w.write_u16(cells.len().min(u16::MAX as usize) as u16);
                for &(c, r, raw) in cells.iter().take(u16::MAX as usize) {
                    w.write_u16(c);
                    w.write_u16(r);
                    w.write_u8(raw);
                }
                w.write_u16(rolled.len().min(u16::MAX as usize) as u16);
                for &(c, r, var, turns) in rolled.iter().take(u16::MAX as usize) {
                    w.write_u16(c);
                    w.write_u16(r);
                    w.write_u8(var);
                    w.write_i8(turns);
                }
            }
            Self::TerrainFullRle {
                scene_gen,
                width,
                height,
                rle,
                rolled,
            } => {
                w.write_u8(TAG_TERRAIN_FULL_RLE);
                w.write_u32(*scene_gen);
                w.write_u16(*width);
                w.write_u16(*height);
                w.write_bytes(rle);
                w.write_u16(rolled.len().min(u16::MAX as usize) as u16);
                for &(c, r, var, turns) in rolled.iter().take(u16::MAX as usize) {
                    w.write_u16(c);
                    w.write_u16(r);
                    w.write_u8(var);
                    w.write_i8(turns);
                }
            }
            Self::ChatMsg { slot, sender, text } => {
                w.write_u8(TAG_CHAT);
                w.write_u8(slot.unwrap_or(255));
                w.write_str(sender);
                w.write_str(text);
            }
            Self::VfxBatch(events) => {
                w.write_u8(TAG_VFX_BATCH);
                let cap = events.len().min(24);
                w.write_u8(cap as u8);
                for ev in events.iter().take(cap) {
                    ev.encode(&mut w);
                }
            }
            Self::SfxBatch(events) => {
                w.write_u8(TAG_SFX_BATCH);
                let cap = events.len().min(24);
                w.write_u8(cap as u8);
                for ev in events.iter().take(cap) {
                    ev.encode(&mut w);
                }
            }
            Self::WorldActors {
                scene_gen,
                seq,
                actors,
            } => {
                w.write_u8(TAG_WORLD_ACTORS);
                w.write_u32(*scene_gen);
                w.write_u32(*seq);
                let cap = actors.len().min(MAX_WORLD_ACTORS);
                w.write_u8(cap as u8);
                for a in actors.iter().take(cap) {
                    let fam_flags =
                        (a.family & 0x3F) | (u8::from(a.flip_x) << 6) | (u8::from(a.visible) << 7);
                    w.write_u8(fam_flags);
                    w.write_u32(a.net_id);
                    w.write_vec2(a.pos);
                    w.write_i16(a.rot_mrad);
                    a.frame.encode(&mut w);
                    w.write_u8(a.extra);
                    w.write_i8(a.ladder_px);
                }
            }
            Self::LevelFlow(f) => {
                w.write_u8(TAG_LEVEL_FLOW);
                w.write_u32(f.scene_gen);
                w.write_u8(f.extraction_phase);
                w.write_f32(f.extraction_timer);
                w.write_u16(f.extraction_flights);
                let mut flags = u8::from(f.extraction_order.is_some())
                    | (u8::from(f.extraction_order_fake) << 1)
                    | (u8::from(f.mission_fail_active) << 2)
                    | (u8::from(f.stats_satan_killed) << 3);
                for (i, &r) in f.ready_players.iter().enumerate() {
                    if r {
                        flags |= 1 << (4 + i);
                    }
                }
                w.write_u8(flags);
                if let Some(order) = f.extraction_order {
                    w.write_vec2(order);
                }
                w.write_f32(f.stats_elapsed);
                w.write_u32(f.stats_kills);
                w.write_u32(f.stats_rescues);
                w.write_u32(f.activated_checkpoints);
                w.write_u32(f.broken_cages);
            }
            Self::HeroSelectSync {
                pool,
                cursor,
                locked_mask,
            } => {
                w.write_u8(TAG_HERO_SELECT_SYNC);
                for &b in pool {
                    w.write_u8(b);
                }
                for &c in cursor {
                    w.write_u8(c);
                }
                w.write_u8(*locked_mask);
            }
            Self::CorpseSpawn(corpses) => {
                w.write_u8(TAG_CORPSE_SPAWN);
                let cap = corpses.len().min(24);
                w.write_u8(cap as u8);
                for c in corpses.iter().take(cap) {
                    w.write_u8(c.kind);
                    let flags = u8::from(c.headless) | (u8::from(c.facing < 0) << 1);
                    w.write_u8(flags);
                    w.write_vec2(c.pos);
                    w.write_vec2(c.vel);
                }
            }
            Self::BossBarSync {
                visible,
                ratio_x200,
                label,
            } => {
                w.write_u8(TAG_BOSS_BAR_SYNC);
                w.write_bool(*visible);
                w.write_u8(*ratio_x200);
                w.write_str(label);
            }
            Self::CutsceneSync {
                active,
                is_boss,
                id,
            } => {
                w.write_u8(TAG_CUTSCENE_SYNC);
                let flags = u8::from(*active) | (u8::from(*is_boss) << 1);
                w.write_u8(flags);
                w.write_u16(*id);
            }
        }
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let mut r = WireReader::new(bytes);
        let tag = r.read_u8()?;
        match tag {
            TAG_CLIENT_INPUT => {
                let slot = r.read_u8()?;
                let seq = r.read_u32()?;
                let mx = r.read_i8()? as f32 / 100.0;
                let my = r.read_i8()? as f32 / 100.0;
                let bits = r.read_u16()?;
                Some(Self::ClientInput {
                    slot,
                    seq,
                    input: unpack_input_bits(mx, my, bits),
                })
            }
            TAG_LOBBY_SYNC => {
                let raw = r.read_bytes()?;
                Some(Self::LobbySync(NetLobbyState::decode(&raw)?))
            }
            TAG_SCENE_START => {
                let session_id = r.read_u8()?;
                let scene_gen = r.read_u32()?;
                let screen_code = r.read_u8()?;
                let campaign_kind = r.read_u8()?;
                let versus_kind = r.read_u8()?;
                let level_index = r.read_u16()?;
                let restart_gen = r.read_u16()?;
                let joined_mask = r.read_u8()?;
                let level_seed = r.read_u32()?;
                let has_rp = r.read_bool()?;
                let restart_point = if has_rp {
                    Some((r.read_u16()?, r.read_u16()?))
                } else {
                    None
                };
                let mut selected_bros = [0u8; MAX_LOCAL_PLAYERS];
                for b in &mut selected_bros {
                    *b = r.read_u8()?;
                }
                Some(Self::SceneStart(SceneStartMsg {
                    session_id,
                    scene_gen,
                    screen_code,
                    campaign_kind,
                    versus_kind,
                    level_index,
                    restart_gen,
                    joined_mask,
                    level_seed,
                    restart_point,
                    selected_bros,
                }))
            }
            TAG_WORLD_SNAPSHOT => {
                let scene_gen = r.read_u32()?;
                let snap_seq = r.read_u32()?;
                let timestamp = r.read_f64()?;
                let time_scale = r.read_f32()?;
                let host_paused = r.read_bool()?;
                let cam_pos = r.read_vec2()?;
                let n_players = r.read_u8()? as usize;
                let mut players = Vec::with_capacity(n_players);
                for _ in 0..n_players {
                    let slot = r.read_u8()?;
                    let pos = r.read_vec2()?;
                    let vel = r.read_vec2()?;
                    let facing = r.read_i8()?;
                    let flags = r.read_u8()?;
                    let special_ammo = r.read_u8()?;
                    let lives = r.read_u8()?;
                    let bro_id = r.read_u8()?;
                    let body_sheet = r.read_u8()?;
                    let gun_sheet = r.read_u8()?;
                    let gun_color_rgb = [r.read_u8()?, r.read_u8()?, r.read_u8()?];
                    let body_frame = SpriteFrame::decode(&mut r)?;
                    let gun_frame_rect = SpriteFrame::decode(&mut r)?;
                    let gun_offset_x = r.read_i8()?;
                    let gun_offset_y = r.read_i8()?;
                    let gun_rot_mrad = r.read_i16()?;
                    let gun_anim_frame = r.read_u8()?;
                    let jump_hold_ms = r.read_u8()?;
                    let run_speed = r.read_u16()?;
                    let jump_force = r.read_u16()?;
                    let jump_time_ms = r.read_u8()?;
                    let last_input_seq = r.read_u32()?;
                    players.push(PlayerSnapshot {
                        slot,
                        pos,
                        vel,
                        facing,
                        dead: (flags & 1) != 0,
                        grounded: (flags & 2) != 0,
                        gun_hidden: (flags & 4) != 0,
                        visible: (flags & 8) != 0,
                        intro_pending: (flags & 16) != 0,
                        predictable: (flags & 32) != 0,
                        boarded_heli: (flags & 64) != 0,
                        special_ammo,
                        lives,
                        bro_id,
                        body_sheet,
                        gun_sheet,
                        gun_color_rgb,
                        body_frame,
                        gun_frame_rect,
                        gun_offset_x,
                        gun_offset_y,
                        gun_rot_mrad,
                        gun_anim_frame,
                        jump_hold_ms,
                        run_speed,
                        jump_force,
                        jump_time_ms,
                        last_input_seq,
                    });
                }
                let n_proj = r.read_u8()? as usize;
                let mut projectiles = Vec::with_capacity(n_proj);
                for _ in 0..n_proj {
                    projectiles.push(ProjectileSnapshot::decode(&mut r)?);
                }
                let vflags = r.read_u8()?;
                let versus_winner = r.read_i8()?;
                let versus_round_timer = r.read_f32()?;
                let versus_brodown_tied = r.read_u8()?;
                let mut versus_kills = [0u16; MAX_LOCAL_PLAYERS];
                for k in &mut versus_kills {
                    *k = r.read_u16()?;
                }
                let mut versus_suicides = [0u16; MAX_LOCAL_PLAYERS];
                for s in &mut versus_suicides {
                    *s = r.read_u16()?;
                }
                let mut versus_wins = [0u16; MAX_LOCAL_PLAYERS];
                for win in &mut versus_wins {
                    *win = r.read_u16()?;
                }
                Some(Self::WorldSnapshot(WorldSnapshot {
                    scene_gen,
                    snap_seq,
                    timestamp,
                    time_scale,
                    host_paused,
                    cam_pos,
                    players,
                    projectiles,
                    versus_round_over: (vflags & 1) != 0,
                    versus_winner,
                    versus_is_draw: (vflags & 2) != 0,
                    versus_round_timer,
                    versus_brodown_tied,
                    versus_kills,
                    versus_suicides,
                    versus_wins,
                }))
            }
            TAG_WORLD_ENEMIES => {
                let scene_gen = r.read_u32()?;
                let seq = r.read_u32()?;
                let batch_idx = r.read_u8()?;
                let batch_total = r.read_u8()?;
                let n = r.read_u8()? as usize;
                let mut enemies = Vec::with_capacity(n);
                for _ in 0..n {
                    let net_id = r.read_u32()?;
                    let kind = r.read_u8()?;
                    let pos = r.read_vec2()?;
                    let flags = r.read_u8()?;
                    let body_frame = SpriteFrame::decode(&mut r)?;
                    let has_gun = (flags & 2) != 0;
                    let (gun_dx, gun_dy, gun_frame) = if has_gun {
                        (r.read_i8()?, r.read_i8()?, SpriteFrame::decode(&mut r)?)
                    } else {
                        (0, 0, SpriteFrame::default())
                    };
                    let has_parachute = (flags & 16) != 0;
                    let (para_dx, para_dy) = if has_parachute {
                        (r.read_i8()?, r.read_i8()?)
                    } else {
                        (0, 0)
                    };
                    enemies.push(EnemySnapshot {
                        net_id,
                        kind,
                        pos,
                        flip_x: (flags & 1) != 0,
                        body_frame,
                        has_gun,
                        gun_dx,
                        gun_dy,
                        gun_flip_x: (flags & 4) != 0,
                        gun_visible: (flags & 8) != 0,
                        gun_frame,
                        has_parachute,
                        para_dx,
                        para_dy,
                        para_visible: (flags & 32) != 0,
                    });
                }
                Some(Self::WorldEnemies(EnemyBatchMsg {
                    scene_gen,
                    seq,
                    batch_idx,
                    batch_total,
                    enemies,
                }))
            }
            TAG_ENTITY_DESPAWN => {
                let scene_gen = r.read_u32()?;
                let n = r.read_u16()? as usize;
                let mut ids = Vec::with_capacity(n);
                for _ in 0..n {
                    ids.push(r.read_u32()?);
                }
                Some(Self::EntityDespawn { scene_gen, ids })
            }
            TAG_TERRAIN_DELTA => {
                let scene_gen = r.read_u32()?;
                let n = r.read_u16()? as usize;
                let mut cells = Vec::with_capacity(n);
                for _ in 0..n {
                    cells.push((r.read_u16()?, r.read_u16()?, r.read_u8()?));
                }
                let nr = r.read_u16()? as usize;
                let mut rolled = Vec::with_capacity(nr);
                for _ in 0..nr {
                    rolled.push((r.read_u16()?, r.read_u16()?, r.read_u8()?, r.read_i8()?));
                }
                Some(Self::TerrainDelta {
                    scene_gen,
                    cells,
                    rolled,
                })
            }
            TAG_TERRAIN_FULL_RLE => {
                let scene_gen = r.read_u32()?;
                let width = r.read_u16()?;
                let height = r.read_u16()?;
                let rle = r.read_bytes()?;
                let nr = r.read_u16()? as usize;
                let mut rolled = Vec::with_capacity(nr);
                for _ in 0..nr {
                    rolled.push((r.read_u16()?, r.read_u16()?, r.read_u8()?, r.read_i8()?));
                }
                Some(Self::TerrainFullRle {
                    scene_gen,
                    width,
                    height,
                    rle,
                    rolled,
                })
            }
            TAG_CHAT => {
                let raw_slot = r.read_u8()?;
                let slot = (raw_slot < MAX_LOCAL_PLAYERS as u8).then_some(raw_slot);
                let sender = r.read_str()?;
                let text = r.read_str()?;
                Some(Self::ChatMsg { slot, sender, text })
            }
            TAG_VFX_BATCH => {
                let n = r.read_u8()? as usize;
                let mut events = Vec::with_capacity(n);
                for _ in 0..n {
                    events.push(NetVfxEvent::decode(&mut r)?);
                }
                Some(Self::VfxBatch(events))
            }
            TAG_SFX_BATCH => {
                let n = r.read_u8()? as usize;
                let mut events = Vec::with_capacity(n);
                for _ in 0..n {
                    events.push(NetSfxEvent::decode(&mut r)?);
                }
                Some(Self::SfxBatch(events))
            }
            TAG_WORLD_ACTORS => {
                let scene_gen = r.read_u32()?;
                let seq = r.read_u32()?;
                let n = r.read_u8()? as usize;
                let mut actors = Vec::with_capacity(n);
                for _ in 0..n {
                    let fam_flags = r.read_u8()?;
                    actors.push(ActorSnapshot {
                        family: fam_flags & 0x3F,
                        net_id: r.read_u32()?,
                        pos: r.read_vec2()?,
                        rot_mrad: r.read_i16()?,
                        flip_x: (fam_flags & 0x40) != 0,
                        visible: (fam_flags & 0x80) != 0,
                        frame: SpriteFrame::decode(&mut r)?,
                        extra: r.read_u8()?,
                        ladder_px: r.read_i8()?,
                    });
                }
                Some(Self::WorldActors {
                    scene_gen,
                    seq,
                    actors,
                })
            }
            TAG_LEVEL_FLOW => {
                let scene_gen = r.read_u32()?;
                let extraction_phase = r.read_u8()?;
                let extraction_timer = r.read_f32()?;
                let extraction_flights = r.read_u16()?;
                let flags = r.read_u8()?;
                let extraction_order = if (flags & 1) != 0 {
                    Some(r.read_vec2()?)
                } else {
                    None
                };
                let mut ready_players = [false; MAX_LOCAL_PLAYERS];
                for (i, slot) in ready_players.iter_mut().enumerate() {
                    *slot = (flags & (1 << (4 + i))) != 0;
                }
                Some(Self::LevelFlow(LevelFlowState {
                    scene_gen,
                    extraction_phase,
                    extraction_timer,
                    extraction_flights,
                    extraction_order,
                    extraction_order_fake: (flags & 2) != 0,
                    mission_fail_active: (flags & 4) != 0,
                    stats_elapsed: r.read_f32()?,
                    stats_kills: r.read_u32()?,
                    stats_rescues: r.read_u32()?,
                    stats_satan_killed: (flags & 8) != 0,
                    ready_players,
                    activated_checkpoints: r.read_u32()?,
                    broken_cages: r.read_u32()?,
                }))
            }
            TAG_HERO_SELECT_SYNC => {
                let mut pool = [0u8; 6];
                for p in &mut pool {
                    *p = r.read_u8()?;
                }
                let mut cursor = [0u8; MAX_LOCAL_PLAYERS];
                for c in &mut cursor {
                    *c = r.read_u8()?;
                }
                let locked_mask = r.read_u8()?;
                Some(Self::HeroSelectSync {
                    pool,
                    cursor,
                    locked_mask,
                })
            }
            TAG_CORPSE_SPAWN => {
                let n = r.read_u8()? as usize;
                let mut corpses = Vec::with_capacity(n);
                for _ in 0..n {
                    let kind = r.read_u8()?;
                    let flags = r.read_u8()?;
                    let pos = r.read_vec2()?;
                    let vel = r.read_vec2()?;
                    corpses.push(CorpseSpawnEvent {
                        kind,
                        headless: (flags & 1) != 0,
                        pos,
                        vel,
                        facing: if (flags & 2) != 0 { -1 } else { 1 },
                    });
                }
                Some(Self::CorpseSpawn(corpses))
            }
            TAG_BOSS_BAR_SYNC => {
                let visible = r.read_bool()?;
                let ratio_x200 = r.read_u8()?;
                let label = r.read_str()?;
                Some(Self::BossBarSync {
                    visible,
                    ratio_x200,
                    label,
                })
            }
            TAG_CUTSCENE_SYNC => {
                let flags = r.read_u8()?;
                let id = r.read_u16()?;
                Some(Self::CutsceneSync {
                    active: (flags & 1) != 0,
                    is_boss: (flags & 2) != 0,
                    id,
                })
            }
            _ => None,
        }
    }
}

/// Flattens a 2D [`crate::terrain::TerrainGrid`] into a compact RLE byte stream.
pub fn encode_terrain_grid_rle(cells: &[Vec<u8>]) -> Vec<u8> {
    let mut flat = Vec::new();
    for row in cells {
        flat.extend_from_slice(row);
    }
    rle_encode(&flat)
}

/// Applies an RLE terrain snapshot back into a 2D grid.
pub fn decode_terrain_grid_rle(width: usize, height: usize, rle: &[u8]) -> Option<Vec<Vec<u8>>> {
    let total = width.checked_mul(height)?;
    let flat = rle_decode(rle, total)?;
    if flat.len() != total {
        return None;
    }
    let mut rows = Vec::with_capacity(height);
    for row in 0..height {
        let start = row * width;
        rows.push(flat[start..start + width].to_vec());
    }
    Some(rows)
}
