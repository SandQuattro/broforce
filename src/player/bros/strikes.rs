use std::collections::HashSet;

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::blows::DoodadBlow;
use crate::coop::PlayerSlot;
use crate::doodads::GAS_GRENADE;
use crate::input::PlayerInput;
use crate::parallax::TILE;
use crate::player::{
    Bullet, Player, PlayerFeedback, PlayerLife, Z_BULLET, specials::ClusterWaves,
    specials::MolotovFire,
};
use crate::terrain::{
    CellDamageResult, TerrainGrid, cells_in_circle, damage_terrain_cell, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::{
    bro_max, brodator, broddock, broffy, broney_ross, bronnar_jensen, burt_brommer, demolition_bro,
    double_bro_seven, dredd, rambro, seth_brondle, tank_bro, tank_bro_tank, toll_broad, xebro,
};

/// Stationary single-frame hitbox attached to an invisible `Bullet` by [`spawn_strike`].
#[derive(Component, Debug, Clone, Copy)]
pub struct StrikeBox {
    pub half: Vec2,
    pub force: Vec2,
    pub tag: &'static str,
    /// Whose turn of `update_player` hears of the hits.
    pub hero: PlayerSlot,
}

impl StrikeBox {
    /// The melees and the like, which do not call `Map.DisturbWildLife`.
    pub fn is_quiet(&self) -> bool {
        matches!(
            self.tag,
            "knife"
                | "tazer"
                | GAS_GRENADE
                | "broffy_knife"
                | "desperabro_knife"
                | "punch"
                | "pickaxe"
                | "brofessional_stab"
                | "van_damme_kick"
                | "cherry_kick"
                | "broden_uppercut"
                | "brolander_shock_punch"
        )
    }

    /// Melees and blade swings whose doodad hits come from [`DoodadBlow`] (or
    /// which do not call `Map.DamageDoodads`), plus a falling gas grenade.
    pub fn spares_doodads(&self) -> bool {
        matches!(
            self.tag,
            rambro::KNIFE
                | dredd::TAZER
                | GAS_GRENADE
                | "punch"
                | "brolander_shock_punch"
                | "broffy_knife"
                | "desperabro_knife"
                | "brofessional_stab"
                | "cherry_kick"
                | "van_damme_kick"
                | "broden_uppercut"
                | "bronan_uppercut"
                | "bronan_air_smash"
                | "bronan_ground_swing"
                | "brolander_sword"
                | "broheart_sword"
                | "broheart_fist"
                | "xebro_sword"
                | "broc_neutral"
                | "broc_forward"
                | "broc_up"
                | "broc_down"
                | "pickaxe"
        )
    }

    /// Attacks that do not call `KickDoors` or `ConstrainToFragileBarriers`.
    pub fn spares_doors(&self) -> bool {
        matches!(self.tag, dredd::TAZER | GAS_GRENADE)
    }

    /// The report on a target that has survived.
    pub fn hit(&self, target: Entity, pos: Vec2, max_hp: i32) -> StrikeHit {
        StrikeHit {
            tag: self.tag,
            hero: self.hero,
            target,
            pos,
            killed: false,
            max_hp,
        }
    }
}

/// Whether a shot or strike skips direct doodad hits because [`DoodadBlow`]
/// handles `Map.DamageDoodads` (or the original never calls it).
pub fn spares_doodads(def: &bro_defs::ProjectileDef, strike: Option<&StrikeBox>) -> bool {
    if let Some(strike) = strike {
        return strike.spares_doodads();
    }
    def.sprite.is_none()
        && matches!(
            def.class,
            "BroracusPunch"
                | "BrobocopPunch"
                | "ChuckRoundhouseKick"
                | "PistolWhip"
                | "SnakeBaseballBat"
                | "BrominatorUppercut"
                | "BrominatorSmash"
                | "BrocheteDisembowel"
                | "AshChainsaw"
                | "BradeSword"
        )
}

/// `Map.DamageDoodads(3, ..., at, 0, 0, 6f)` of a melee or blade strike.
pub(crate) fn blow_doodads(fb: &mut PlayerFeedback, at: Vec2) {
    blow_doodads_at(&mut fb.doodad_blows, at);
}

/// Split-borrow variant of [`blow_doodads`] when `fb.buffs` is already borrowed.
pub(crate) fn blow_doodads_at(blows: &mut Option<ResMut<Messages<DoodadBlow>>>, at: Vec2) {
    if let Some(blows) = blows.as_deref_mut() {
        blows.write(DoodadBlow(at));
    }
}

/// Recorded unit hit produced by a [`StrikeBox`] during `resolve_doodad_hits`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrikeHit {
    pub tag: &'static str,
    pub hero: PlayerSlot,
    pub target: Entity,
    pub pos: Vec2,
    pub killed: bool,
    pub max_hp: i32,
}

/// Shared hit-feedback resource filled by `resolve_doodad_hits` and consumed by
/// bro hooks on the next `update_player`.
#[derive(Resource, Default, Debug, Clone)]
pub struct StrikeHits {
    pub hits: Vec<StrikeHit>,
    pub enemies: Vec<(Entity, Vec2)>,
    /// The living enemies but the aliens (`playerNum` -1) with their feet and `unit_size`.
    pub soldiers: Vec<(Entity, Vec2, Vec2)>,
    /// Missiles that an attack can damage, filled by `hit_missiles`.
    pub missiles: Vec<Vec2>,
}

impl StrikeHits {
    /// True with the feet of an enemy inside the box around `center`.
    pub(crate) fn has_enemy_within(&self, center: Vec2, half: Vec2) -> bool {
        self.enemies.iter().any(|&(_, feet)| {
            (feet.x - center.x).abs() <= half.x && (feet.y - center.y).abs() <= half.y
        })
    }
}

/// Per-shot state for `BulletShockWave`: fades sprite alpha in over lifetime
/// and drops damage by 1 on each penetration.
#[derive(Component, Debug, Clone, Copy)]
pub struct ShockWaveState {
    pub full_life: f32,
    pub last_pierce: i32,
}

/// Outcome returned by bro-specific projectile steppers in `update_bullets`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShotOutcome {
    Keep,
    Despawn,
    Caught,
}

/// Nested query element appended to `update_bullets` for bro-specific shot states.
pub type BroShotQuery = (
    Option<&'static StrikeBox>,
    Option<&'static mut ShockWaveState>,
    Option<&'static mut xebro::ChakramState>,
    Option<&'static mut toll_broad::DragonPellet>,
    Option<&'static mut bro_max::BoomerangState>,
    Option<&'static broddock::CookedGrenade>,
    Option<&'static demolition_bro::DemolitionBomb>,
    Option<&'static mut bronnar_jensen::StickyPrimaryGrenade>,
    Option<&'static mut brodator::PredabroSpearState>,
    Option<&'static seth_brondle::SlimeShot>,
    Option<&'static mut burt_brommer::GuidedShot>,
    Option<&'static mut burt_brommer::WallPierce>,
    Option<&'static tank_bro_tank::TankShell>,
);

/// Nested query element appended to `update_grenades` for bro-specific grenade states.
pub type BroGrenadeQuery = (
    Option<&'static mut ClusterWaves>,
    Option<&'static mut MolotovFire>,
    Option<&'static demolition_bro::FreezeBomb>,
    Option<&'static broney_ross::SwarmSticky>,
    Option<&'static mut broney_ross::StickyUnit>,
    Option<&'static broffy::HolyWaterVial>,
    Option<&'static double_bro_seven::MartiniShard>,
    Option<&'static tank_bro::TankBeacon>,
);

/// Spawns an invisible, stationary single-frame [`Bullet`] with [`StrikeBox`].
/// Resolved in `resolve_doodad_hits` and immediately despawned in `update_bullets`.
pub fn spawn_strike(
    commands: &mut Commands,
    tag: &'static str,
    center: Vec2,
    half: Vec2,
    damage: i32,
    pierce: i32,
    force: Vec2,
) -> Entity {
    let pierce_clamped = pierce.max(1);
    let def = bro_defs::ProjectileDef {
        class: "StrikeBox",
        sprite: None,
        frame_w: 1.0,
        frame_h: 1.0,
        frames: 1,
        draw_w: 1.0,
        draw_h: 1.0,
        damage,
        life: 0.05,
        size: 8.0,
        affect_scenery: false,
        wide: false,
        horizontal: true,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: pierce_clamped as u32,
    };
    commands
        .spawn((
            Bullet {
                vel: Vec2::ZERO,
                life: def.life,
                anim_time: 0.0,
                def,
                pierce_left: pierce_clamped,
                hit_cooldown: 0.0,
            },
            StrikeBox {
                half,
                force,
                tag,
                hero: PlayerSlot::P1,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(center.x, center.y, Z_BULLET),
        ))
        .id()
}

/// Makes it the strike of this hero.
pub(crate) fn strike_for(commands: &mut Commands, hero: PlayerSlot, strike: Entity) {
    let mut strike = commands.entity(strike);
    (strike.entry::<StrikeBox>()).and_modify(move |mut strike| strike.hero = hero);
}

/// Applies melee/ground-wave damage to a single terrain cell `(tx, ty)`,
/// igniting barrels and scheduling bridge/collapse cascades just like
/// `rambro::try_knife_terrain`.
pub(crate) fn damage_single_cell(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    tx: usize,
    ty: usize,
    hit_pos: Vec2,
    damage: i32,
) -> bool {
    if tx >= grid.width || ty >= grid.height {
        return false;
    }
    if let Some(hp) = fb.terrain_hp.as_deref_mut() {
        let hit = damage_terrain_cell(grid, hp, tx, ty, damage);
        grid.shove((tx, ty), hit_pos.x);
        match hit {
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
                return true;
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
                return true;
            }
            CellDamageResult::IgnitedBarrel => return true,
            CellDamageResult::None => {}
        }
    }
    false
}

/// Damages the first solid terrain cell intersected by the ray `from..=to`.
pub fn strike_wall(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    from: Vec2,
    to: Vec2,
    damage: i32,
) -> bool {
    let Some((tx, ty, hit_pos)) = sweep_hit_solid_cell(grid, from, to, Vec2::splat(3.0)) else {
        return false;
    };
    let damage = grid.melee_damage((tx, ty), damage);
    damage_single_cell(grid, fb, tx, ty, hit_pos, damage)
}

/// Damages every solid block that touches the circle `(center, radius)`, once,
/// igniting any barrels hit.
pub fn damage_ground(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    center: Vec2,
    radius: f32,
    damage: i32,
) -> bool {
    let mut struck = HashSet::new();
    let mut hit_any = false;
    for (tx, ty) in cells_in_circle(grid, center, radius) {
        if struck.insert(grid.whole_block((tx, ty))) {
            let hit_pos = Vec2::new(tx as f32, ty as f32) * TILE;
            hit_any |= damage_single_cell(grid, fb, tx, ty, hit_pos, damage);
            grid.shove((tx, ty), center.x);
        }
    }
    hit_any
}

/// Matches Unity `MapController.DamageGround(..., float range, ...)`
/// (`MapController.cs:88`), which queries `Physics.OverlapSphere(..., range * 0.5f)`.
pub(crate) fn damage_ground_range(
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    center: Vec2,
    range: f32,
    damage: i32,
) -> bool {
    damage_ground(grid, fb, center, range * 0.5, damage)
}

/// Shared mutable context passed to per-bro hooks from `update_player`.
pub(crate) struct BroCtx<'a, 'w, 's, 'f> {
    pub commands: &'a mut Commands<'w, 's>,
    pub player: &'a mut Player,
    pub def: &'a BroDef,
    pub sprites: &'a PlayerSprites,
    pub grid: &'a mut TerrainGrid,
    pub fb: &'a mut PlayerFeedback<'f>,
    pub input: &'a PlayerInput,
    pub life: Option<&'a mut PlayerLife>,
    pub rng: &'a mut u32,
    /// Hero feet position in world pixels (writable).
    pub pos: Vec2,
    pub t: f32,
}

impl BroCtx<'_, '_, '_, '_> {
    /// [`spawn_strike`] of the acting hero.
    pub fn strike(
        &mut self,
        tag: &'static str,
        center: Vec2,
        half: Vec2,
        damage: i32,
        pierce: i32,
        force: Vec2,
    ) {
        let strike = spawn_strike(self.commands, tag, center, half, damage, pierce, force);
        strike_for(self.commands, self.fb.slot(), strike);
    }
}

/// Gravity and terminal-velocity multipliers returned by [`super::run_movement`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Motion {
    pub gravity: f32,
    pub max_fall: f32,
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            gravity: 1.0,
            max_fall: 1.0,
        }
    }
}

/// Body sprite override returned by [`super::body_look`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BodyLook {
    /// Optional index into `PlayerSprites.extra`.
    pub sheet: Option<usize>,
    pub cell: (usize, usize),
}

/// Gun sprite override returned by [`super::gun_look`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GunLook {
    /// Optional index into `PlayerSprites.extra`.
    pub sheet: Option<usize>,
    pub cell: (usize, usize),
    pub size: Vec2,
    pub offset: Vec2,
    pub hidden: bool,
}
