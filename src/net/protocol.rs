//! Broforce binary wire protocol built on `platformer_core::net::wire`.

use crate::coop::MAX_LOCAL_PLAYERS;
use bevy::prelude::*;
use platformer_core::net::{NetLobbyState, WireReader, WireWriter};

use super::ground::Ground;
use super::mirror::store::Receipt;
use crate::input::PlayerInput;
use crate::terrain::OneWayPlatform;
use crate::world_map::online::MapView;

/// What a client must know of his hero to move him before the host answers
/// (`SyncController` / `NetworkedUnit`).
#[derive(Debug, Clone, PartialEq)]
pub struct HeroSnapshot {
    /// Of the feet.
    pub pos: Vec2,
    pub vel: Vec2,
    pub faces_left: bool,
    pub grounded: bool,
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
    pub ground: Ground,
    /// Those near him, at most [`MAX_PLATFORMS`].
    pub platforms: Vec<OneWayPlatform>,
}

pub const MAX_PLATFORMS: usize = 16;

impl HeroSnapshot {
    /// The speed of a run, the force of a jump, and how long a jump can be held.
    pub fn kinematics(&self) -> (f32, f32, f32) {
        let jump_time = f32::from(self.jump_time_ms) / 1000.0;
        (self.run_speed.into(), self.jump_force.into(), jump_time)
    }

    fn write(&self, w: &mut WireWriter) {
        w.write_vec2(self.pos);
        w.write_vec2(self.vel);
        w.write_u8(u8::from(self.grounded) | u8::from(self.faces_left) << 1);
        w.write_u8(self.jump_hold_ms);
        w.write_u16(self.run_speed);
        w.write_u16(self.jump_force);
        w.write_u8(self.jump_time_ms);
        w.write_u32(self.last_input_seq);
        self.ground.write(w);
        w.write_u8(self.platforms.len().min(MAX_PLATFORMS) as u8);
        for p in self.platforms.iter().take(MAX_PLATFORMS) {
            w.write_f32(p.min_x);
            w.write_f32(p.max_x);
            w.write_f32(p.top);
            w.write_bool(p.is_floor);
        }
    }

    fn read(r: &mut WireReader) -> Option<Self> {
        /// Nobody is so fast, and the steps of the way must have an end.
        const LIMIT: f32 = 1e5;
        let (pos, vel, flags) = (r.read_vec2()?, r.read_vec2()?, r.read_u8()?);
        let is_sane = pos.is_finite() && vel.length() < LIMIT;
        if !is_sane {
            return None;
        }
        let mut hero = Self {
            pos,
            vel,
            grounded: flags & 1 != 0,
            faces_left: flags & 2 != 0,
            jump_hold_ms: r.read_u8()?,
            run_speed: r.read_u16()?,
            jump_force: r.read_u16()?,
            jump_time_ms: r.read_u8()?,
            last_input_seq: r.read_u32()?,
            ground: Ground::read(r)?,
            platforms: vec![],
        };
        for _ in 0..r.read_u8()? {
            hero.platforms.push(OneWayPlatform {
                min_x: r.read_f32()?,
                max_x: r.read_f32()?,
                top: r.read_f32()?,
                is_floor: r.read_bool()?,
            });
        }
        Some(hero)
    }
}

/// What one client needs to predict his own hero, 60 times a second. What he shows comes
/// with [`NetMsg::Mirror`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WorldSnapshot {
    pub scene_gen: u32,
    pub snap_seq: u32,
    pub timestamp: f64,
    pub time_scale: f32,
    pub host_paused: bool,
    /// `None` unless the hero is in normal free ground/air motion where Client-Side
    /// Prediction matches Host physics (not during intro, ladder, wall-climb, zipline,
    /// parachute, vehicle, special, melee, stun, cutscene, boarding helicopter, slow-mo,
    /// or Host pause).
    pub hero: Option<HeroSnapshot>,
}

/// Scene / level transition broadcast by Host (`GameModeController.LoadNextScene`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneStartMsg {
    pub session_id: u8,
    pub scene_gen: u32,
    pub screen_code: u8,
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
    ChatMsg {
        slot: Option<u8>,
        sender: String,
        text: String,
    },
    /// What has changed in the picture of the host ([`super::mirror`]).
    Mirror(Vec<u8>),
    /// The [`Self::Mirror`]s that the client has got.
    MirrorReceipt(Receipt),
    /// The world map at this time of the host.
    Map(f64, Box<MapView>),
}

const TAG_CLIENT_INPUT: u8 = 1;
const TAG_LOBBY_SYNC: u8 = 2;
const TAG_SCENE_START: u8 = 3;
const TAG_WORLD_SNAPSHOT: u8 = 4;
const TAG_CHAT: u8 = 5;
const TAG_MIRROR: u8 = 6;
const TAG_MIRROR_RECEIPT: u8 = 7;
const TAG_MAP: u8 = 8;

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
            }
            Self::WorldSnapshot(ws) => {
                w.write_u8(TAG_WORLD_SNAPSHOT);
                w.write_u32(ws.scene_gen);
                w.write_u32(ws.snap_seq);
                w.write_f64(ws.timestamp);
                w.write_f32(ws.time_scale);
                w.write_bool(ws.host_paused);
                w.write_bool(ws.hero.is_some());
                if let Some(hero) = &ws.hero {
                    hero.write(&mut w);
                }
            }
            Self::ChatMsg { slot, sender, text } => {
                w.write_u8(TAG_CHAT);
                w.write_u8(slot.unwrap_or(255));
                w.write_str(sender);
                w.write_str(text);
            }
            Self::Mirror(packet) => {
                w.write_u8(TAG_MIRROR);
                w.write_raw(packet);
            }
            Self::MirrorReceipt(receipt) => {
                w.write_u8(TAG_MIRROR_RECEIPT);
                w.write_u32(receipt.last);
                for word in receipt.mask {
                    w.write_u64(word);
                }
            }
            Self::Map(time, view) => {
                w.write_u8(TAG_MAP);
                w.write_f64(*time);
                view.write(&mut w);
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
            TAG_SCENE_START => Some(Self::SceneStart(SceneStartMsg {
                session_id: r.read_u8()?,
                scene_gen: r.read_u32()?,
                screen_code: r.read_u8()?,
            })),
            TAG_WORLD_SNAPSHOT => Some(Self::WorldSnapshot(WorldSnapshot {
                scene_gen: r.read_u32()?,
                snap_seq: r.read_u32()?,
                timestamp: r.read_f64()?,
                time_scale: r.read_f32()?,
                host_paused: r.read_bool()?,
                hero: match r.read_bool()? {
                    true => Some(HeroSnapshot::read(&mut r)?),
                    false => None,
                },
            })),
            TAG_CHAT => {
                let raw_slot = r.read_u8()?;
                let slot = (raw_slot < MAX_LOCAL_PLAYERS as u8).then_some(raw_slot);
                let sender = r.read_str()?;
                let text = r.read_str()?;
                Some(Self::ChatMsg { slot, sender, text })
            }
            TAG_MIRROR => Some(Self::Mirror(r.read_rest().to_vec())),
            TAG_MIRROR_RECEIPT => {
                let mut receipt = Receipt {
                    last: r.read_u32()?,
                    ..default()
                };
                for word in &mut receipt.mask {
                    *word = r.read_u64()?;
                }
                Some(Self::MirrorReceipt(receipt))
            }
            TAG_MAP => Some(Self::Map(r.read_f64()?, Box::new(MapView::read(&mut r)?))),
            _ => None,
        }
    }
}
