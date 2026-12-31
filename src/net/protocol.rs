//! Broforce binary wire protocol built on `platformer_core::net::wire`.

use crate::coop::MAX_LOCAL_PLAYERS;
use bevy::prelude::*;
use platformer_core::net::{
    NetLerp, NetLobbyState, WireReader, WireWriter, rle_decode, rle_encode,
};

use crate::input::PlayerInput;

pub use super::events::{
    NetSfxEvent, NetVfxEvent, PROJ_KIND_BULLET, PROJ_KIND_ENEMY_BULLET, PROJ_KIND_GRENADE,
    PROJ_KIND_ROCKET, ProjectileSnapshot,
};

/// Compact replicated state of one player bro (`SyncController` / `NetworkedUnit`).
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSnapshot {
    pub slot: u8,
    pub pos: Vec2,
    pub vel: Vec2,
    pub facing: i8,
    pub dead: bool,
    pub grounded: bool,
    pub special_ammo: u8,
    pub lives: u8,
    pub bro_id: u8,
    pub body_col: u8,
    pub body_row: u8,
    pub gun_col: u8,
    pub gun_row: u8,
    pub gun_hidden: bool,
    pub gun_offset_x: i8,
    pub gun_offset_y: i8,
    /// Last `ClientInput.seq` applied by Host for this player (Server Reconciliation).
    pub last_input_seq: u32,
}

impl NetLerp for PlayerSnapshot {
    fn net_lerp(&self, other: &Self, t: f32) -> Self {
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
            special_ammo: other.special_ammo,
            lives: other.lives,
            bro_id: other.bro_id,
            body_col: if pick_other {
                other.body_col
            } else {
                self.body_col
            },
            body_row: if pick_other {
                other.body_row
            } else {
                self.body_row
            },
            gun_col: if pick_other {
                other.gun_col
            } else {
                self.gun_col
            },
            gun_row: if pick_other {
                other.gun_row
            } else {
                self.gun_row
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
            last_input_seq: other.last_input_seq,
        }
    }
}

/// Compact replicated state of a living enemy unit (`Mook` / boss position).
#[derive(Debug, Clone, PartialEq)]
pub struct EnemySnapshot {
    pub index: u16,
    pub pos: Vec2,
    pub facing: i8,
    pub alive: bool,
}

/// Authoritative 60 Hz world state broadcast by Host (`SyncController`).
#[derive(Debug, Clone, PartialEq)]
pub struct WorldSnapshot {
    pub timestamp: f64,
    pub cam_pos: Vec2,
    pub players: Vec<PlayerSnapshot>,
    pub enemies: Vec<EnemySnapshot>,
    pub projectiles: Vec<ProjectileSnapshot>,
    pub versus_round_over: bool,
    pub versus_winner: i8,
    pub versus_is_draw: bool,
    pub versus_kills: [u16; MAX_LOCAL_PLAYERS],
    pub versus_wins: [u16; MAX_LOCAL_PLAYERS],
}

/// Compact replicated state of an interactive world actor (cage, captive,
/// Satan/General, door, elevator, vehicle, boss, or extraction helicopter).
#[derive(Debug, Clone, PartialEq)]
pub struct ActorSnapshot {
    pub family: u8,
    pub index: u16,
    pub pos: Vec2,
    pub rot_mrad: i16,
    pub flip_x: bool,
    pub visible: bool,
}

pub const ACTOR_RESCUE: u8 = 0;
pub const ACTOR_CAGE: u8 = 1;
pub const ACTOR_PURE_EVIL: u8 = 2;
pub const ACTOR_DOOR: u8 = 3;
pub const ACTOR_ELEVATOR: u8 = 4;
pub const ACTOR_VEHICLE: u8 = 5;
pub const ACTOR_BOSS: u8 = 6;
pub const ACTOR_HELI: u8 = 7;

/// Authoritative level-progression state broadcast reliably on change:
/// checkpoints, broken cages, extraction helicopter / victory banner, and fail overlay.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LevelFlowState {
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
    pub screen_code: u8,
    pub campaign_kind: u8,
    pub versus_kind: u8,
    pub level_index: u16,
    pub restart_gen: u16,
    pub player_count: u8,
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
        cells: Vec<(u16, u16, u8)>,
    },
    TerrainFullRle {
        width: u16,
        height: u16,
        rle: Vec<u8>,
    },
    ChatMsg {
        slot: Option<u8>,
        sender: String,
        text: String,
    },
    VfxBatch(Vec<NetVfxEvent>),
    SfxBatch(Vec<NetSfxEvent>),
    WorldActors(Vec<ActorSnapshot>),
    LevelFlow(LevelFlowState),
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
                w.write_u8(s.screen_code);
                w.write_u8(s.campaign_kind);
                w.write_u8(s.versus_kind);
                w.write_u16(s.level_index);
                w.write_u16(s.restart_gen);
                w.write_u8(s.player_count);
                for &b in &s.selected_bros {
                    w.write_u8(b);
                }
            }
            Self::WorldSnapshot(ws) => {
                w.write_u8(TAG_WORLD_SNAPSHOT);
                w.write_f64(ws.timestamp);
                w.write_vec2(ws.cam_pos);
                w.write_u8(ws.players.len().min(MAX_LOCAL_PLAYERS) as u8);
                for p in ws.players.iter().take(MAX_LOCAL_PLAYERS) {
                    w.write_u8(p.slot);
                    w.write_vec2(p.pos);
                    w.write_vec2(p.vel);
                    w.write_i8(p.facing);
                    let flags = u8::from(p.dead)
                        | (u8::from(p.grounded) << 1)
                        | (u8::from(p.gun_hidden) << 2);
                    w.write_u8(flags);
                    w.write_u8(p.special_ammo);
                    w.write_u8(p.lives);
                    w.write_u8(p.bro_id);
                    w.write_u8(p.body_col);
                    w.write_u8(p.body_row);
                    w.write_u8(p.gun_col);
                    w.write_u8(p.gun_row);
                    w.write_i8(p.gun_offset_x);
                    w.write_i8(p.gun_offset_y);
                    w.write_u32(p.last_input_seq);
                }
                let enemy_cap = ws.enemies.len().min(32);
                w.write_u8(enemy_cap as u8);
                for e in ws.enemies.iter().take(enemy_cap) {
                    w.write_u16(e.index);
                    w.write_vec2(e.pos);
                    w.write_i8(e.facing);
                    w.write_bool(e.alive);
                }
                let proj_cap = ws.projectiles.len().min(32);
                w.write_u8(proj_cap as u8);
                for pr in ws.projectiles.iter().take(proj_cap) {
                    pr.encode(&mut w);
                }
                let vflags = u8::from(ws.versus_round_over) | (u8::from(ws.versus_is_draw) << 1);
                w.write_u8(vflags);
                w.write_i8(ws.versus_winner);
                for &k in &ws.versus_kills {
                    w.write_u16(k);
                }
                for &win in &ws.versus_wins {
                    w.write_u16(win);
                }
            }
            Self::TerrainDelta { cells } => {
                w.write_u8(TAG_TERRAIN_DELTA);
                w.write_u16(cells.len().min(u16::MAX as usize) as u16);
                for &(c, r, raw) in cells.iter().take(u16::MAX as usize) {
                    w.write_u16(c);
                    w.write_u16(r);
                    w.write_u8(raw);
                }
            }
            Self::TerrainFullRle { width, height, rle } => {
                w.write_u8(TAG_TERRAIN_FULL_RLE);
                w.write_u16(*width);
                w.write_u16(*height);
                w.write_bytes(rle);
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
            Self::WorldActors(actors) => {
                w.write_u8(TAG_WORLD_ACTORS);
                let cap = actors.len().min(48);
                w.write_u8(cap as u8);
                for a in actors.iter().take(cap) {
                    let fam_flags =
                        (a.family & 0x3F) | (u8::from(a.flip_x) << 6) | (u8::from(a.visible) << 7);
                    w.write_u8(fam_flags);
                    w.write_u16(a.index);
                    w.write_vec2(a.pos);
                    w.write_i16(a.rot_mrad);
                }
            }
            Self::LevelFlow(f) => {
                w.write_u8(TAG_LEVEL_FLOW);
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
                let screen_code = r.read_u8()?;
                let campaign_kind = r.read_u8()?;
                let versus_kind = r.read_u8()?;
                let level_index = r.read_u16()?;
                let restart_gen = r.read_u16()?;
                let player_count = r.read_u8()?;
                let mut selected_bros = [0u8; MAX_LOCAL_PLAYERS];
                for b in &mut selected_bros {
                    *b = r.read_u8()?;
                }
                Some(Self::SceneStart(SceneStartMsg {
                    session_id,
                    screen_code,
                    campaign_kind,
                    versus_kind,
                    level_index,
                    restart_gen,
                    player_count,
                    selected_bros,
                }))
            }
            TAG_WORLD_SNAPSHOT => {
                let timestamp = r.read_f64()?;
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
                    let body_col = r.read_u8()?;
                    let body_row = r.read_u8()?;
                    let gun_col = r.read_u8()?;
                    let gun_row = r.read_u8()?;
                    let gun_offset_x = r.read_i8()?;
                    let gun_offset_y = r.read_i8()?;
                    let last_input_seq = r.read_u32()?;
                    players.push(PlayerSnapshot {
                        slot,
                        pos,
                        vel,
                        facing,
                        dead: (flags & 1) != 0,
                        grounded: (flags & 2) != 0,
                        special_ammo,
                        lives,
                        bro_id,
                        body_col,
                        body_row,
                        gun_col,
                        gun_row,
                        gun_hidden: (flags & 4) != 0,
                        gun_offset_x,
                        gun_offset_y,
                        last_input_seq,
                    });
                }
                let n_enemies = r.read_u8()? as usize;
                let mut enemies = Vec::with_capacity(n_enemies);
                for _ in 0..n_enemies {
                    enemies.push(EnemySnapshot {
                        index: r.read_u16()?,
                        pos: r.read_vec2()?,
                        facing: r.read_i8()?,
                        alive: r.read_bool()?,
                    });
                }
                let n_proj = r.read_u8()? as usize;
                let mut projectiles = Vec::with_capacity(n_proj);
                for _ in 0..n_proj {
                    projectiles.push(ProjectileSnapshot::decode(&mut r)?);
                }
                let vflags = r.read_u8()?;
                let versus_winner = r.read_i8()?;
                let mut versus_kills = [0u16; MAX_LOCAL_PLAYERS];
                for k in &mut versus_kills {
                    *k = r.read_u16()?;
                }
                let mut versus_wins = [0u16; MAX_LOCAL_PLAYERS];
                for win in &mut versus_wins {
                    *win = r.read_u16()?;
                }
                Some(Self::WorldSnapshot(WorldSnapshot {
                    timestamp,
                    cam_pos,
                    players,
                    enemies,
                    projectiles,
                    versus_round_over: (vflags & 1) != 0,
                    versus_winner,
                    versus_is_draw: (vflags & 2) != 0,
                    versus_kills,
                    versus_wins,
                }))
            }
            TAG_TERRAIN_DELTA => {
                let n = r.read_u16()? as usize;
                let mut cells = Vec::with_capacity(n);
                for _ in 0..n {
                    cells.push((r.read_u16()?, r.read_u16()?, r.read_u8()?));
                }
                Some(Self::TerrainDelta { cells })
            }
            TAG_TERRAIN_FULL_RLE => {
                let width = r.read_u16()?;
                let height = r.read_u16()?;
                let rle = r.read_bytes()?;
                Some(Self::TerrainFullRle { width, height, rle })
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
                let n = r.read_u8()? as usize;
                let mut actors = Vec::with_capacity(n);
                for _ in 0..n {
                    let fam_flags = r.read_u8()?;
                    actors.push(ActorSnapshot {
                        family: fam_flags & 0x3F,
                        index: r.read_u16()?,
                        pos: r.read_vec2()?,
                        rot_mrad: r.read_i16()?,
                        flip_x: (fam_flags & 0x40) != 0,
                        visible: (fam_flags & 0x80) != 0,
                    });
                }
                Some(Self::WorldActors(actors))
            }
            TAG_LEVEL_FLOW => {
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
