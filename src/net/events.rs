//! Compact wire encoding for replicated combat projectiles, [`VfxEvent`]s,
//! and [`Sfx`] / [`SfxAt`] sound effects broadcast from Host to Clients.

use bevy::prelude::*;
use platformer_core::net::{WireReader, WireWriter};

use crate::audio::Sfx;
use crate::doodads::MookKind;
use crate::vfx::{BlockDebrisKind, DustKind, VfxEvent};

/// Visual category of a replicated projectile on remote Clients.
pub const PROJ_KIND_BULLET: u8 = 0;
pub const PROJ_KIND_ROCKET: u8 = 1;
pub const PROJ_KIND_GRENADE: u8 = 2;
pub const PROJ_KIND_ENEMY_BULLET: u8 = 3;

/// Exact texture source for a replicated projectile so every single bro (`0..48`)
/// renders its authentic weapon/special sprite sheet and animation frame on Clients.
pub const PROJ_TEX_DOODAD_BULLET: u8 = 0;
pub const PROJ_TEX_PLAYER_PROJ: u8 = 1;
pub const PROJ_TEX_PLAYER_SPECIAL: u8 = 2;
pub const PROJ_TEX_PLAYER_ALT_SPECIAL: u8 = 3;
pub const PROJ_TEX_PLAYER_GRENADE: u8 = 4;
pub const PROJ_TEX_ENEMY_ROCKET: u8 = 5;
pub const PROJ_TEX_EVIL_GRENADE: u8 = 6;

/// Compact replicated projectile state (`Bullet`, `Grenade`, `EnemyBullet`, `EnemyRocket`, `EnemyBomb`).
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectileSnapshot {
    pub kind: u8,
    /// Player slot (`0..=3`) owning the texture sheet, or `-1` for enemy/shared doodad textures.
    pub owner_slot: i8,
    /// Texture selector (`PROJ_TEX_*`).
    pub tex_kind: u8,
    pub pos: Vec2,
    /// Rotation angle in milliradians (`angle * 1000`).
    pub rot_mrad: i16,
    pub flip_x: bool,
    pub size_x: u8,
    pub size_y: u8,
    /// Exact sprite-sheet cell `(col, row, w, h)` (`0x0` means full texture).
    pub frame_col: u8,
    pub frame_row: u8,
    pub frame_w: u8,
    pub frame_h: u8,
    pub color_rgb: [u8; 3],
}

impl ProjectileSnapshot {
    pub fn encode(&self, w: &mut WireWriter) {
        let kind_flags = (self.kind & 0x7F) | (u8::from(self.flip_x) << 7);
        w.write_u8(kind_flags);
        w.write_i8(self.owner_slot);
        w.write_u8(self.tex_kind);
        w.write_vec2(self.pos);
        w.write_i16(self.rot_mrad);
        w.write_u8(self.size_x);
        w.write_u8(self.size_y);
        w.write_u8(self.frame_col);
        w.write_u8(self.frame_row);
        w.write_u8(self.frame_w);
        w.write_u8(self.frame_h);
        w.write_u8(self.color_rgb[0]);
        w.write_u8(self.color_rgb[1]);
        w.write_u8(self.color_rgb[2]);
    }

    pub fn decode(r: &mut WireReader<'_>) -> Option<Self> {
        let kind_flags = r.read_u8()?;
        let owner_slot = r.read_i8()?;
        let tex_kind = r.read_u8()?;
        let pos = r.read_vec2()?;
        let rot_mrad = r.read_i16()?;
        let size_x = r.read_u8()?;
        let size_y = r.read_u8()?;
        let frame_col = r.read_u8()?;
        let frame_row = r.read_u8()?;
        let frame_w = r.read_u8()?;
        let frame_h = r.read_u8()?;
        let cr = r.read_u8()?;
        let cg = r.read_u8()?;
        let cb = r.read_u8()?;
        Some(Self {
            kind: kind_flags & 0x7F,
            owner_slot,
            tex_kind,
            pos,
            rot_mrad,
            flip_x: (kind_flags & 0x80) != 0,
            size_x,
            size_y,
            frame_col,
            frame_row,
            frame_w,
            frame_h,
            color_rgb: [cr, cg, cb],
        })
    }
}

/// Compact replicated sound event (`Sfx` or spatial `SfxAt`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NetSfxEvent {
    pub sfx_id: u16,
    pub pos: Option<Vec2>,
}

impl NetSfxEvent {
    pub fn from_sfx(sfx: Sfx, pos: Option<Vec2>) -> Self {
        Self {
            sfx_id: sfx as u16,
            pos,
        }
    }

    pub fn to_sfx(self) -> Option<(Sfx, Option<Vec2>)> {
        Some((Sfx::from_u16(self.sfx_id)?, self.pos))
    }

    pub fn encode(&self, w: &mut WireWriter) {
        w.write_u16(self.sfx_id);
        match self.pos {
            Some(p) => {
                w.write_u8(1);
                w.write_vec2(p);
            }
            None => w.write_u8(0),
        }
    }

    pub fn decode(r: &mut WireReader<'_>) -> Option<Self> {
        let sfx_id = r.read_u16()?;
        let has_pos = r.read_u8()?;
        let pos = if has_pos != 0 {
            Some(r.read_vec2()?)
        } else {
            None
        };
        Some(Self { sfx_id, pos })
    }
}

fn encode_mook_kind(k: MookKind) -> u8 {
    match k {
        MookKind::Regular => 0,
        MookKind::Suicide => 1,
        MookKind::SuicideBig => 2,
        MookKind::RiotShield => 3,
        MookKind::BigGuy => 4,
        MookKind::Scout => 5,
        MookKind::Dog => 6,
        MookKind::MegaDog => 7,
        MookKind::Grenadier => 8,
        MookKind::Bazooka => 9,
        MookKind::Jetpack => 10,
        MookKind::JetpackBazooka => 11,
        MookKind::Snake => 12,
        MookKind::Agent => 13,
        MookKind::Skinless => 14,
        MookKind::Undead => 15,
        MookKind::HellDog => 16,
        MookKind::UndeadBomber => 17,
        MookKind::Warlock => 18,
        MookKind::HellBoomer => 19,
        MookKind::SoulCatcher => 20,
        MookKind::HellBigGuy => 21,
        MookKind::LostSoul => 22,
        MookKind::AlienFaceHugger => 23,
        MookKind::AlienXenomorph => 24,
        MookKind::AlienBrute => 25,
        MookKind::AlienMelter => 26,
        MookKind::AlienMosquito => 27,
        MookKind::Pig => 28,
        MookKind::Villager(_) => 29,
    }
}

fn decode_mook_kind(v: u8) -> MookKind {
    match v {
        1 => MookKind::Suicide,
        2 => MookKind::SuicideBig,
        3 => MookKind::RiotShield,
        4 => MookKind::BigGuy,
        5 => MookKind::Scout,
        6 => MookKind::Dog,
        7 => MookKind::MegaDog,
        8 => MookKind::Grenadier,
        9 => MookKind::Bazooka,
        10 => MookKind::Jetpack,
        11 => MookKind::JetpackBazooka,
        12 => MookKind::Snake,
        13 => MookKind::Agent,
        14 => MookKind::Skinless,
        15 => MookKind::Undead,
        16 => MookKind::HellDog,
        17 => MookKind::UndeadBomber,
        18 => MookKind::Warlock,
        19 => MookKind::HellBoomer,
        20 => MookKind::SoulCatcher,
        21 => MookKind::HellBigGuy,
        22 => MookKind::LostSoul,
        23 => MookKind::AlienFaceHugger,
        24 => MookKind::AlienXenomorph,
        25 => MookKind::AlienBrute,
        26 => MookKind::AlienMelter,
        27 => MookKind::AlienMosquito,
        28 => MookKind::Pig,
        _ => MookKind::Regular,
    }
}

fn encode_debris_kind(k: BlockDebrisKind) -> u8 {
    match k {
        BlockDebrisKind::Dirt => 0,
        BlockDebrisKind::Stone => 1,
        BlockDebrisKind::Wood => 2,
    }
}

fn decode_debris_kind(v: u8) -> BlockDebrisKind {
    match v {
        1 => BlockDebrisKind::Stone,
        2 => BlockDebrisKind::Wood,
        _ => BlockDebrisKind::Dirt,
    }
}

fn encode_dust_kind(k: DustKind) -> u8 {
    match k {
        DustKind::Foot => 0,
        DustKind::Jump => 1,
        DustKind::Land => 2,
        DustKind::Dash => 3,
    }
}

fn decode_dust_kind(v: u8) -> DustKind {
    match v {
        1 => DustKind::Jump,
        2 => DustKind::Land,
        3 => DustKind::Dash,
        _ => DustKind::Foot,
    }
}

/// Compact network representation of combat [`VfxEvent`]s streamed from Host to Clients.
#[derive(Debug, Clone, PartialEq)]
pub enum NetVfxEvent {
    Explosion {
        pos: Vec2,
        radius: f32,
    },
    NoisyExplosion {
        pos: Vec2,
        radius: f32,
    },
    HotFlash {
        pos: Vec2,
        strength: f32,
    },
    DistortionRing {
        pos: Vec2,
    },
    MuzzleFlash {
        pos: Vec2,
        facing: i8,
    },
    ProjectilePop {
        pos: Vec2,
        large: bool,
    },
    WhitePop {
        pos: Vec2,
    },
    WhiteFlash {
        pos: Vec2,
    },
    BlockDestroyed {
        pos: Vec2,
        kind: u8,
        blast_origin: Vec2,
    },
    TileChip {
        pos: Vec2,
        wood: bool,
        count: u8,
    },
    WoodDebris {
        pos: Vec2,
    },
    CageDebris {
        pos: Vec2,
    },
    Scrap {
        pos: Vec2,
    },
    BloodBurst {
        pos: Vec2,
        count: u8,
        big: bool,
    },
    Blood {
        kind: u8,
        pos: Vec2,
        count: u8,
        force: f32,
        vel: Vec2,
    },
    BloodGush {
        kind: u8,
        pos: Vec2,
        vel: Vec2,
        is_wound: bool,
    },
    Gibs {
        kind: u8,
        headless: bool,
        feet: Vec2,
        vel: Vec2,
        crushed: bool,
    },
    Head {
        kind: u8,
        feet: Vec2,
        vel: Vec2,
    },
    GibSplat {
        pos: Vec2,
        vel: Vec2,
    },
    ShellCasing {
        pos: Vec2,
        facing: i8,
        rambro: bool,
    },
    RocketSmoke {
        pos: Vec2,
    },
    PlasmaTrail {
        pos: Vec2,
    },
    FlamePuff {
        pos: Vec2,
    },
    BodyFlame {
        pos: Vec2,
    },
    BarrelSparks {
        pos: Vec2,
    },
    ElectricSparks {
        pos: Vec2,
    },
    ElectricShock {
        pos: Vec2,
    },
    RedWarningPulse {
        pos: Vec2,
    },
    FlashBangPuff {
        pos: Vec2,
    },
    PuffRing {
        pos: Vec2,
    },
    PuffDisappear {
        pos: Vec2,
    },
    AlertBubble {
        pos: Vec2,
    },
    SlimePop {
        pos: Vec2,
    },
    SlimeBlast {
        pos: Vec2,
    },
    GroundWavePoof {
        pos: Vec2,
        height_loss: f32,
        giant: bool,
    },
    FlameWallPuff {
        pos: Vec2,
        dir: i8,
        delay: f32,
        hellish: bool,
    },
    AirDashPoof {
        pos: Vec2,
        vel: Vec2,
    },
    Dust {
        kind: u8,
        pos: Vec2,
        vel: Vec2,
        flip: bool,
        bloody: bool,
    },
    EvilSpunk {
        pos: Vec2,
        count: u8,
    },
    LaserBeam {
        start: Vec2,
        end: Vec2,
        width: f32,
        color_rgb: [u8; 3],
    },
    NoisyBeamSegment {
        pos: Vec2,
        frame_time: f32,
    },
    NoisyMuzzleKick {
        pos: Vec2,
        facing: i8,
    },
    ExplosionRangePop {
        pos: Vec2,
        radius: f32,
    },
    FreezeSpreadPuff {
        pos: Vec2,
    },
    TearGas {
        pos: Vec2,
        in_front: bool,
    },
    TazerSpark {
        pos: Vec2,
    },
    PinkPlumes {
        pos: Vec2,
    },
    Plumes {
        pos: Vec2,
        count: u8,
        speed: f32,
    },
    SlimeTrail {
        pos: Vec2,
    },
}

impl NetVfxEvent {
    pub fn from_vfx(ev: &VfxEvent) -> Option<Self> {
        Some(match *ev {
            VfxEvent::Explosion { pos, radius } => Self::Explosion { pos, radius },
            VfxEvent::NoisyExplosion { pos, radius } => Self::NoisyExplosion { pos, radius },
            VfxEvent::HotFlash { pos, strength } => Self::HotFlash { pos, strength },
            VfxEvent::DistortionRing { pos } => Self::DistortionRing { pos },
            VfxEvent::MuzzleFlash { pos, facing } => Self::MuzzleFlash {
                pos,
                facing: if facing < 0.0 { -1 } else { 1 },
            },
            VfxEvent::ProjectilePop { pos, large } => Self::ProjectilePop { pos, large },
            VfxEvent::WhitePop { pos } => Self::WhitePop { pos },
            VfxEvent::WhiteFlash { pos } => Self::WhiteFlash { pos },
            VfxEvent::BlockDestroyed {
                pos,
                kind,
                blast_origin,
            } => Self::BlockDestroyed {
                pos,
                kind: encode_debris_kind(kind),
                blast_origin,
            },
            VfxEvent::TileChip { pos, wood, count } => Self::TileChip { pos, wood, count },
            VfxEvent::WoodDebris { pos } => Self::WoodDebris { pos },
            VfxEvent::CageDebris { pos } => Self::CageDebris { pos },
            VfxEvent::Scrap { pos } => Self::Scrap { pos },
            VfxEvent::BloodBurst { pos, count, big } => Self::BloodBurst { pos, count, big },
            VfxEvent::Blood {
                kind,
                pos,
                count,
                force,
                vel,
            } => Self::Blood {
                kind: encode_mook_kind(kind),
                pos,
                count,
                force,
                vel,
            },
            VfxEvent::BloodGush {
                kind,
                pos,
                vel,
                is_wound,
            } => Self::BloodGush {
                kind: encode_mook_kind(kind),
                pos,
                vel,
                is_wound,
            },
            VfxEvent::Gibs {
                kind,
                headless,
                feet,
                vel,
                crushed,
            } => Self::Gibs {
                kind: encode_mook_kind(kind),
                headless,
                feet,
                vel,
                crushed,
            },
            VfxEvent::Head { kind, feet, vel } => Self::Head {
                kind: encode_mook_kind(kind),
                feet,
                vel,
            },
            VfxEvent::GibSplat { pos, vel } => Self::GibSplat { pos, vel },
            VfxEvent::ShellCasing { pos, facing } => Self::ShellCasing {
                pos,
                facing: if facing < 0.0 { -1 } else { 1 },
                rambro: false,
            },
            VfxEvent::RambroShellCasing { pos, facing } => Self::ShellCasing {
                pos,
                facing: if facing < 0.0 { -1 } else { 1 },
                rambro: true,
            },
            VfxEvent::RocketSmoke { pos } => Self::RocketSmoke { pos },
            VfxEvent::PlasmaTrail { pos } => Self::PlasmaTrail { pos },
            VfxEvent::FlamePuff { pos } => Self::FlamePuff { pos },
            VfxEvent::BodyFlame { pos } => Self::BodyFlame { pos },
            VfxEvent::BarrelSparks { pos } => Self::BarrelSparks { pos },
            VfxEvent::ElectricSparks { pos } => Self::ElectricSparks { pos },
            VfxEvent::ElectricShock { pos } => Self::ElectricShock { pos },
            VfxEvent::RedWarningPulse { pos } => Self::RedWarningPulse { pos },
            VfxEvent::FlashBangPuff { pos } => Self::FlashBangPuff { pos },
            VfxEvent::PuffRing { pos } => Self::PuffRing { pos },
            VfxEvent::PuffDisappear { pos } => Self::PuffDisappear { pos },
            VfxEvent::AlertBubble { pos } => Self::AlertBubble { pos },
            VfxEvent::SlimePop { pos } => Self::SlimePop { pos },
            VfxEvent::SlimeBlast { pos } => Self::SlimeBlast { pos },
            VfxEvent::GroundWavePoof {
                pos,
                height_loss,
                giant,
            } => Self::GroundWavePoof {
                pos,
                height_loss,
                giant,
            },
            VfxEvent::FlameWallPuff {
                pos,
                dir,
                delay,
                hellish,
            } => Self::FlameWallPuff {
                pos,
                dir: dir.clamp(-1, 1) as i8,
                delay,
                hellish,
            },
            VfxEvent::AirDashPoof { pos, vel } => Self::AirDashPoof { pos, vel },
            VfxEvent::Dust {
                kind,
                pos,
                vel,
                flip,
                bloody,
            } => Self::Dust {
                kind: encode_dust_kind(kind),
                pos,
                vel,
                flip,
                bloody,
            },
            VfxEvent::EvilSpunk { pos, count } => Self::EvilSpunk { pos, count },
            VfxEvent::LaserBeam {
                start,
                end,
                width,
                color,
            } => {
                let s = color.to_srgba();
                Self::LaserBeam {
                    start,
                    end,
                    width,
                    color_rgb: [
                        (s.red.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (s.green.clamp(0.0, 1.0) * 255.0).round() as u8,
                        (s.blue.clamp(0.0, 1.0) * 255.0).round() as u8,
                    ],
                }
            }
            VfxEvent::NoisyBeamSegment { pos, frame_time } => {
                Self::NoisyBeamSegment { pos, frame_time }
            }
            VfxEvent::NoisyMuzzleKick { pos, facing } => Self::NoisyMuzzleKick {
                pos,
                facing: if facing < 0.0 { -1 } else { 1 },
            },
            VfxEvent::ExplosionRangePop { pos, radius } => Self::ExplosionRangePop { pos, radius },
            VfxEvent::FreezeSpreadPuff { pos } => Self::FreezeSpreadPuff { pos },
            VfxEvent::TearGas { pos, in_front } => Self::TearGas { pos, in_front },
            VfxEvent::TazerSpark { pos } => Self::TazerSpark { pos },
            VfxEvent::PinkPlumes { pos } => Self::PinkPlumes { pos },
            VfxEvent::Plumes { pos, count, speed } => Self::Plumes { pos, count, speed },
            VfxEvent::SlimeTrail { pos } => Self::SlimeTrail { pos },
            _ => return None,
        })
    }

    pub fn into_vfx(self) -> VfxEvent {
        match self {
            Self::Explosion { pos, radius } => VfxEvent::Explosion { pos, radius },
            Self::NoisyExplosion { pos, radius } => VfxEvent::NoisyExplosion { pos, radius },
            Self::HotFlash { pos, strength } => VfxEvent::HotFlash { pos, strength },
            Self::DistortionRing { pos } => VfxEvent::DistortionRing { pos },
            Self::MuzzleFlash { pos, facing } => VfxEvent::MuzzleFlash {
                pos,
                facing: if facing < 0 { -1.0 } else { 1.0 },
            },
            Self::ProjectilePop { pos, large } => VfxEvent::ProjectilePop { pos, large },
            Self::WhitePop { pos } => VfxEvent::WhitePop { pos },
            Self::WhiteFlash { pos } => VfxEvent::WhiteFlash { pos },
            Self::BlockDestroyed {
                pos,
                kind,
                blast_origin,
            } => VfxEvent::BlockDestroyed {
                pos,
                kind: decode_debris_kind(kind),
                blast_origin,
            },
            Self::TileChip { pos, wood, count } => VfxEvent::TileChip { pos, wood, count },
            Self::WoodDebris { pos } => VfxEvent::WoodDebris { pos },
            Self::CageDebris { pos } => VfxEvent::CageDebris { pos },
            Self::Scrap { pos } => VfxEvent::Scrap { pos },
            Self::BloodBurst { pos, count, big } => VfxEvent::BloodBurst { pos, count, big },
            Self::Blood {
                kind,
                pos,
                count,
                force,
                vel,
            } => VfxEvent::Blood {
                kind: decode_mook_kind(kind),
                pos,
                count,
                force,
                vel,
            },
            Self::BloodGush {
                kind,
                pos,
                vel,
                is_wound,
            } => VfxEvent::BloodGush {
                kind: decode_mook_kind(kind),
                pos,
                vel,
                is_wound,
            },
            Self::Gibs {
                kind,
                headless,
                feet,
                vel,
                crushed,
            } => VfxEvent::Gibs {
                kind: decode_mook_kind(kind),
                headless,
                feet,
                vel,
                crushed,
            },
            Self::Head { kind, feet, vel } => VfxEvent::Head {
                kind: decode_mook_kind(kind),
                feet,
                vel,
            },
            Self::GibSplat { pos, vel } => VfxEvent::GibSplat { pos, vel },
            Self::ShellCasing {
                pos,
                facing,
                rambro,
            } => {
                let f = if facing < 0 { -1.0 } else { 1.0 };
                if rambro {
                    VfxEvent::RambroShellCasing { pos, facing: f }
                } else {
                    VfxEvent::ShellCasing { pos, facing: f }
                }
            }
            Self::RocketSmoke { pos } => VfxEvent::RocketSmoke { pos },
            Self::PlasmaTrail { pos } => VfxEvent::PlasmaTrail { pos },
            Self::FlamePuff { pos } => VfxEvent::FlamePuff { pos },
            Self::BodyFlame { pos } => VfxEvent::BodyFlame { pos },
            Self::BarrelSparks { pos } => VfxEvent::BarrelSparks { pos },
            Self::ElectricSparks { pos } => VfxEvent::ElectricSparks { pos },
            Self::ElectricShock { pos } => VfxEvent::ElectricShock { pos },
            Self::RedWarningPulse { pos } => VfxEvent::RedWarningPulse { pos },
            Self::FlashBangPuff { pos } => VfxEvent::FlashBangPuff { pos },
            Self::PuffRing { pos } => VfxEvent::PuffRing { pos },
            Self::PuffDisappear { pos } => VfxEvent::PuffDisappear { pos },
            Self::AlertBubble { pos } => VfxEvent::AlertBubble { pos },
            Self::SlimePop { pos } => VfxEvent::SlimePop { pos },
            Self::SlimeBlast { pos } => VfxEvent::SlimeBlast { pos },
            Self::GroundWavePoof {
                pos,
                height_loss,
                giant,
            } => VfxEvent::GroundWavePoof {
                pos,
                height_loss,
                giant,
            },
            Self::FlameWallPuff {
                pos,
                dir,
                delay,
                hellish,
            } => VfxEvent::FlameWallPuff {
                pos,
                dir: dir as i32,
                delay,
                hellish,
            },
            Self::AirDashPoof { pos, vel } => VfxEvent::AirDashPoof { pos, vel },
            Self::Dust {
                kind,
                pos,
                vel,
                flip,
                bloody,
            } => VfxEvent::Dust {
                kind: decode_dust_kind(kind),
                pos,
                vel,
                flip,
                bloody,
            },
            Self::EvilSpunk { pos, count } => VfxEvent::EvilSpunk { pos, count },
            Self::LaserBeam {
                start,
                end,
                width,
                color_rgb,
            } => VfxEvent::LaserBeam {
                start,
                end,
                width,
                color: Color::srgb(
                    color_rgb[0] as f32 / 255.0,
                    color_rgb[1] as f32 / 255.0,
                    color_rgb[2] as f32 / 255.0,
                ),
            },
            Self::NoisyBeamSegment { pos, frame_time } => {
                VfxEvent::NoisyBeamSegment { pos, frame_time }
            }
            Self::NoisyMuzzleKick { pos, facing } => VfxEvent::NoisyMuzzleKick {
                pos,
                facing: if facing < 0 { -1.0 } else { 1.0 },
            },
            Self::ExplosionRangePop { pos, radius } => VfxEvent::ExplosionRangePop { pos, radius },
            Self::FreezeSpreadPuff { pos } => VfxEvent::FreezeSpreadPuff { pos },
            Self::TearGas { pos, in_front } => VfxEvent::TearGas { pos, in_front },
            Self::TazerSpark { pos } => VfxEvent::TazerSpark { pos },
            Self::PinkPlumes { pos } => VfxEvent::PinkPlumes { pos },
            Self::Plumes { pos, count, speed } => VfxEvent::Plumes { pos, count, speed },
            Self::SlimeTrail { pos } => VfxEvent::SlimeTrail { pos },
        }
    }

    pub fn encode(&self, w: &mut WireWriter) {
        match *self {
            Self::Explosion { pos, radius } => {
                w.write_u8(1);
                w.write_vec2(pos);
                w.write_f32(radius);
            }
            Self::NoisyExplosion { pos, radius } => {
                w.write_u8(2);
                w.write_vec2(pos);
                w.write_f32(radius);
            }
            Self::HotFlash { pos, strength } => {
                w.write_u8(3);
                w.write_vec2(pos);
                w.write_f32(strength);
            }
            Self::DistortionRing { pos } => {
                w.write_u8(4);
                w.write_vec2(pos);
            }
            Self::MuzzleFlash { pos, facing } => {
                w.write_u8(5);
                w.write_vec2(pos);
                w.write_i8(facing);
            }
            Self::ProjectilePop { pos, large } => {
                w.write_u8(6);
                w.write_vec2(pos);
                w.write_bool(large);
            }
            Self::WhitePop { pos } => {
                w.write_u8(7);
                w.write_vec2(pos);
            }
            Self::WhiteFlash { pos } => {
                w.write_u8(8);
                w.write_vec2(pos);
            }
            Self::BlockDestroyed {
                pos,
                kind,
                blast_origin,
            } => {
                w.write_u8(9);
                w.write_vec2(pos);
                w.write_u8(kind);
                w.write_vec2(blast_origin);
            }
            Self::TileChip { pos, wood, count } => {
                w.write_u8(10);
                w.write_vec2(pos);
                w.write_bool(wood);
                w.write_u8(count);
            }
            Self::WoodDebris { pos } => {
                w.write_u8(11);
                w.write_vec2(pos);
            }
            Self::CageDebris { pos } => {
                w.write_u8(12);
                w.write_vec2(pos);
            }
            Self::Scrap { pos } => {
                w.write_u8(13);
                w.write_vec2(pos);
            }
            Self::BloodBurst { pos, count, big } => {
                w.write_u8(14);
                w.write_vec2(pos);
                w.write_u8(count);
                w.write_bool(big);
            }
            Self::Blood {
                kind,
                pos,
                count,
                force,
                vel,
            } => {
                w.write_u8(15);
                w.write_u8(kind);
                w.write_vec2(pos);
                w.write_u8(count);
                w.write_f32(force);
                w.write_vec2(vel);
            }
            Self::BloodGush {
                kind,
                pos,
                vel,
                is_wound,
            } => {
                w.write_u8(16);
                w.write_u8(kind);
                w.write_vec2(pos);
                w.write_vec2(vel);
                w.write_bool(is_wound);
            }
            Self::Gibs {
                kind,
                headless,
                feet,
                vel,
                crushed,
            } => {
                w.write_u8(17);
                w.write_u8(kind);
                w.write_u8(u8::from(headless) | (u8::from(crushed) << 1));
                w.write_vec2(feet);
                w.write_vec2(vel);
            }
            Self::Head { kind, feet, vel } => {
                w.write_u8(18);
                w.write_u8(kind);
                w.write_vec2(feet);
                w.write_vec2(vel);
            }
            Self::GibSplat { pos, vel } => {
                w.write_u8(19);
                w.write_vec2(pos);
                w.write_vec2(vel);
            }
            Self::ShellCasing {
                pos,
                facing,
                rambro,
            } => {
                w.write_u8(20);
                w.write_vec2(pos);
                w.write_i8(facing);
                w.write_bool(rambro);
            }
            Self::RocketSmoke { pos } => {
                w.write_u8(21);
                w.write_vec2(pos);
            }
            Self::PlasmaTrail { pos } => {
                w.write_u8(22);
                w.write_vec2(pos);
            }
            Self::FlamePuff { pos } => {
                w.write_u8(23);
                w.write_vec2(pos);
            }
            Self::BodyFlame { pos } => {
                w.write_u8(24);
                w.write_vec2(pos);
            }
            Self::BarrelSparks { pos } => {
                w.write_u8(25);
                w.write_vec2(pos);
            }
            Self::ElectricSparks { pos } => {
                w.write_u8(26);
                w.write_vec2(pos);
            }
            Self::ElectricShock { pos } => {
                w.write_u8(27);
                w.write_vec2(pos);
            }
            Self::RedWarningPulse { pos } => {
                w.write_u8(28);
                w.write_vec2(pos);
            }
            Self::FlashBangPuff { pos } => {
                w.write_u8(29);
                w.write_vec2(pos);
            }
            Self::PuffRing { pos } => {
                w.write_u8(30);
                w.write_vec2(pos);
            }
            Self::PuffDisappear { pos } => {
                w.write_u8(31);
                w.write_vec2(pos);
            }
            Self::AlertBubble { pos } => {
                w.write_u8(32);
                w.write_vec2(pos);
            }
            Self::SlimePop { pos } => {
                w.write_u8(33);
                w.write_vec2(pos);
            }
            Self::SlimeBlast { pos } => {
                w.write_u8(34);
                w.write_vec2(pos);
            }
            Self::GroundWavePoof {
                pos,
                height_loss,
                giant,
            } => {
                w.write_u8(35);
                w.write_vec2(pos);
                w.write_f32(height_loss);
                w.write_bool(giant);
            }
            Self::FlameWallPuff {
                pos,
                dir,
                delay,
                hellish,
            } => {
                w.write_u8(36);
                w.write_vec2(pos);
                w.write_i8(dir);
                w.write_f32(delay);
                w.write_bool(hellish);
            }
            Self::AirDashPoof { pos, vel } => {
                w.write_u8(37);
                w.write_vec2(pos);
                w.write_vec2(vel);
            }
            Self::Dust {
                kind,
                pos,
                vel,
                flip,
                bloody,
            } => {
                w.write_u8(38);
                w.write_u8(kind);
                w.write_u8(u8::from(flip) | (u8::from(bloody) << 1));
                w.write_vec2(pos);
                w.write_vec2(vel);
            }
            Self::EvilSpunk { pos, count } => {
                w.write_u8(39);
                w.write_vec2(pos);
                w.write_u8(count);
            }
            Self::LaserBeam {
                start,
                end,
                width,
                color_rgb,
            } => {
                w.write_u8(40);
                w.write_vec2(start);
                w.write_vec2(end);
                w.write_f32(width);
                w.write_u8(color_rgb[0]);
                w.write_u8(color_rgb[1]);
                w.write_u8(color_rgb[2]);
            }
            Self::NoisyBeamSegment { pos, frame_time } => {
                w.write_u8(41);
                w.write_vec2(pos);
                w.write_f32(frame_time);
            }
            Self::NoisyMuzzleKick { pos, facing } => {
                w.write_u8(42);
                w.write_vec2(pos);
                w.write_i8(facing);
            }
            Self::ExplosionRangePop { pos, radius } => {
                w.write_u8(43);
                w.write_vec2(pos);
                w.write_f32(radius);
            }
            Self::FreezeSpreadPuff { pos } => {
                w.write_u8(44);
                w.write_vec2(pos);
            }
            Self::TearGas { pos, in_front } => {
                w.write_u8(45);
                w.write_vec2(pos);
                w.write_bool(in_front);
            }
            Self::TazerSpark { pos } => {
                w.write_u8(46);
                w.write_vec2(pos);
            }
            Self::PinkPlumes { pos } => {
                w.write_u8(47);
                w.write_vec2(pos);
            }
            Self::Plumes { pos, count, speed } => {
                w.write_u8(48);
                w.write_vec2(pos);
                w.write_u8(count);
                w.write_f32(speed);
            }
            Self::SlimeTrail { pos } => {
                w.write_u8(49);
                w.write_vec2(pos);
            }
        }
    }

    pub fn decode(r: &mut WireReader<'_>) -> Option<Self> {
        let tag = r.read_u8()?;
        Some(match tag {
            1 => Self::Explosion {
                pos: r.read_vec2()?,
                radius: r.read_f32()?,
            },
            2 => Self::NoisyExplosion {
                pos: r.read_vec2()?,
                radius: r.read_f32()?,
            },
            3 => Self::HotFlash {
                pos: r.read_vec2()?,
                strength: r.read_f32()?,
            },
            4 => Self::DistortionRing {
                pos: r.read_vec2()?,
            },
            5 => Self::MuzzleFlash {
                pos: r.read_vec2()?,
                facing: r.read_i8()?,
            },
            6 => Self::ProjectilePop {
                pos: r.read_vec2()?,
                large: r.read_bool()?,
            },
            7 => Self::WhitePop {
                pos: r.read_vec2()?,
            },
            8 => Self::WhiteFlash {
                pos: r.read_vec2()?,
            },
            9 => Self::BlockDestroyed {
                pos: r.read_vec2()?,
                kind: r.read_u8()?,
                blast_origin: r.read_vec2()?,
            },
            10 => Self::TileChip {
                pos: r.read_vec2()?,
                wood: r.read_bool()?,
                count: r.read_u8()?,
            },
            11 => Self::WoodDebris {
                pos: r.read_vec2()?,
            },
            12 => Self::CageDebris {
                pos: r.read_vec2()?,
            },
            13 => Self::Scrap {
                pos: r.read_vec2()?,
            },
            14 => Self::BloodBurst {
                pos: r.read_vec2()?,
                count: r.read_u8()?,
                big: r.read_bool()?,
            },
            15 => Self::Blood {
                kind: r.read_u8()?,
                pos: r.read_vec2()?,
                count: r.read_u8()?,
                force: r.read_f32()?,
                vel: r.read_vec2()?,
            },
            16 => Self::BloodGush {
                kind: r.read_u8()?,
                pos: r.read_vec2()?,
                vel: r.read_vec2()?,
                is_wound: r.read_bool()?,
            },
            17 => {
                let kind = r.read_u8()?;
                let flags = r.read_u8()?;
                Self::Gibs {
                    kind,
                    headless: (flags & 1) != 0,
                    crushed: (flags & 2) != 0,
                    feet: r.read_vec2()?,
                    vel: r.read_vec2()?,
                }
            }
            18 => Self::Head {
                kind: r.read_u8()?,
                feet: r.read_vec2()?,
                vel: r.read_vec2()?,
            },
            19 => Self::GibSplat {
                pos: r.read_vec2()?,
                vel: r.read_vec2()?,
            },
            20 => Self::ShellCasing {
                pos: r.read_vec2()?,
                facing: r.read_i8()?,
                rambro: r.read_bool()?,
            },
            21 => Self::RocketSmoke {
                pos: r.read_vec2()?,
            },
            22 => Self::PlasmaTrail {
                pos: r.read_vec2()?,
            },
            23 => Self::FlamePuff {
                pos: r.read_vec2()?,
            },
            24 => Self::BodyFlame {
                pos: r.read_vec2()?,
            },
            25 => Self::BarrelSparks {
                pos: r.read_vec2()?,
            },
            26 => Self::ElectricSparks {
                pos: r.read_vec2()?,
            },
            27 => Self::ElectricShock {
                pos: r.read_vec2()?,
            },
            28 => Self::RedWarningPulse {
                pos: r.read_vec2()?,
            },
            29 => Self::FlashBangPuff {
                pos: r.read_vec2()?,
            },
            30 => Self::PuffRing {
                pos: r.read_vec2()?,
            },
            31 => Self::PuffDisappear {
                pos: r.read_vec2()?,
            },
            32 => Self::AlertBubble {
                pos: r.read_vec2()?,
            },
            33 => Self::SlimePop {
                pos: r.read_vec2()?,
            },
            34 => Self::SlimeBlast {
                pos: r.read_vec2()?,
            },
            35 => Self::GroundWavePoof {
                pos: r.read_vec2()?,
                height_loss: r.read_f32()?,
                giant: r.read_bool()?,
            },
            36 => Self::FlameWallPuff {
                pos: r.read_vec2()?,
                dir: r.read_i8()?,
                delay: r.read_f32()?,
                hellish: r.read_bool()?,
            },
            37 => Self::AirDashPoof {
                pos: r.read_vec2()?,
                vel: r.read_vec2()?,
            },
            38 => {
                let kind = r.read_u8()?;
                let flags = r.read_u8()?;
                Self::Dust {
                    kind,
                    pos: r.read_vec2()?,
                    vel: r.read_vec2()?,
                    flip: (flags & 1) != 0,
                    bloody: (flags & 2) != 0,
                }
            }
            39 => Self::EvilSpunk {
                pos: r.read_vec2()?,
                count: r.read_u8()?,
            },
            40 => Self::LaserBeam {
                start: r.read_vec2()?,
                end: r.read_vec2()?,
                width: r.read_f32()?,
                color_rgb: [r.read_u8()?, r.read_u8()?, r.read_u8()?],
            },
            41 => Self::NoisyBeamSegment {
                pos: r.read_vec2()?,
                frame_time: r.read_f32()?,
            },
            42 => Self::NoisyMuzzleKick {
                pos: r.read_vec2()?,
                facing: r.read_i8()?,
            },
            43 => Self::ExplosionRangePop {
                pos: r.read_vec2()?,
                radius: r.read_f32()?,
            },
            44 => Self::FreezeSpreadPuff {
                pos: r.read_vec2()?,
            },
            45 => Self::TearGas {
                pos: r.read_vec2()?,
                in_front: r.read_bool()?,
            },
            46 => Self::TazerSpark {
                pos: r.read_vec2()?,
            },
            47 => Self::PinkPlumes {
                pos: r.read_vec2()?,
            },
            48 => Self::Plumes {
                pos: r.read_vec2()?,
                count: r.read_u8()?,
                speed: r.read_f32()?,
            },
            49 => Self::SlimeTrail {
                pos: r.read_vec2()?,
            },
            _ => return None,
        })
    }
}
