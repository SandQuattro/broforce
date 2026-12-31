//! The flex of a bro (`GestureElement.Gestures.Flex`) and all four Muscle Temple
//! Flex Powers (`BroBase.cs:209-360, 625-640, 1790-2135`, `RemoteTeleportTarget.cs`).

use std::f32::consts::PI;

use crate::assets::bro_defs::ProjectileDef;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{CoopInputs, PlayerSlot};
use crate::doodads::{Mook, MookExtra, feet_of};
use crate::level::{CAMPAIGN_MISSIONS, Territory};
use crate::save::CampaignProgress;
use crate::terrain::{TerrainGrid, blast_ground};
use crate::vfx::{VfxEvent, emit_vfx};

use super::bros::spawn_strike;
use super::specials::{Explosion, UnitBlast, emit_missile_hit};
use super::*;

const ROW: usize = 11;
/// From this bro on the sheets have only eight rows.
const FIRST_WITHOUT_IT: usize = 41;
const LAST_COL: u32 = 23;
/// Another press starts it again from this frame on (`SetGestureAnimation`).
const REPEATS_FROM: u32 = 20;

/// `RemoteTeleportTarget.speed` (from prefab `Remote Teleport Target`).
const TELEPORT_SPEED: f32 = 160.0;
/// `RemoteTeleportTarget.Update` deceleration when directional input is released.
const TELEPORT_DAMPING: f32 = 700.0;
/// `RemoteTeleportTarget.teleportRange`.
const TELEPORT_RANGE: f32 = 98.0;
/// `RemoteTeleportTarget.life`.
const TELEPORT_LIFE: f32 = 5.0;

/// The four active Flex Powers unlocked by liberating `MuscleTemple1..=4`
/// (`PickupType.FlexGoldenLight`, `FlexInvulnerability`, `FlexAirJump`, `FlexTeleport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlexPower {
    /// `MuscleTemple1` (`PickupType.FlexGoldenLight = 12`): bursts 10 golden
    /// light projectiles across a wide upward fan on flex frames 8 and 18.
    GoldenLight,
    /// `MuscleTemple2` (`PickupType.FlexInvulnerability = 11`): grants `0.25 s`
    /// invulnerability, projectile deflection (`12 px`), and head-crush while flexing.
    Invulnerability,
    /// `MuscleTemple3` (`PickupType.FlexAirJump = 10`): grants a mid-air or
    /// ground Flex jump boost (`BroBase.AirFlexJump`).
    AirJump,
    /// `MuscleTemple4` (`PickupType.FlexTeleport = 13`): spawns a steerable
    /// `RemoteTeleportTarget` reticle (`98 px` range) that teleports and blasts
    /// terrain & enemies on arrival (`RemoteTeleportTarget.Death`).
    Teleport,
}

impl FlexPower {
    /// `0..4` frame index in `Flex Power Icon` (`128×32`, `PlayerHUD.cs:446-457`).
    pub const fn hud_frame(self) -> usize {
        match self {
            Self::GoldenLight => 0,
            Self::Invulnerability => 1,
            Self::AirJump => 2,
            Self::Teleport => 3,
        }
    }

    pub const fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::GoldenLight),
            1 => Some(Self::Invulnerability),
            2 => Some(Self::AirJump),
            3 => Some(Self::Teleport),
            _ => None,
        }
    }

    pub fn from_env(spec: &str) -> Option<Self> {
        match spec.trim().to_ascii_lowercase().as_str() {
            "golden" | "goldenlight" | "light" => Some(Self::GoldenLight),
            "invuln" | "invulnerable" | "invulnerability" | "invincible" => {
                Some(Self::Invulnerability)
            }
            "air" | "airjump" | "airflex" => Some(Self::AirJump),
            "teleport" | "tp" => Some(Self::Teleport),
            _ => None,
        }
    }
}

/// `PlayerProgress.GetUnlockedFlexPickups`: returns every Muscle Temple Flex Power
/// whose temple territory has been liberated (`CutsceneUnlockPickup` on `MuscleTemple1..=4`).
pub fn unlocked_flex_powers(progress: &CampaignProgress) -> Vec<FlexPower> {
    let is_free = |territory: Territory| {
        let mut any = false;
        for (idx, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
            if m.territory == territory {
                any = true;
                if !progress.is_completed(idx) {
                    return false;
                }
            }
        }
        any
    };
    let mut out = Vec::new();
    if is_free(Territory::MuscleTemple1) {
        out.push(FlexPower::GoldenLight);
    }
    if is_free(Territory::MuscleTemple2) {
        out.push(FlexPower::Invulnerability);
    }
    if is_free(Territory::MuscleTemple3) {
        out.push(FlexPower::AirJump);
    }
    if is_free(Territory::MuscleTemple4) {
        out.push(FlexPower::Teleport);
    }
    out
}

#[derive(Default)]
pub struct Flex {
    /// `None`: no gesture. It counts on after the last picture.
    frame: Option<u32>,
    time: f32,
    /// Active Muscle Temple Flex Power held by the player (`Player.flexPower`).
    pub power: Option<FlexPower>,
    /// `BroBase.flexInvulnerability` (`0.25 s` refreshed while flexing with Invulnerability).
    pub invuln_timer: f32,
    /// `BroBase.flexAirJumpsLeft` (`1` refreshed on ground, wall-drag, or ducking).
    pub air_jumps_left: u8,
    pub air_jump_cooldown: f32,
    pub teleport_cooldown: f32,
    /// Active steerable `RemoteTeleportTarget` reticle entity (`BroBase.remoteProjectile`).
    pub teleport_target: Option<Entity>,
    /// Set by `update_player` when Flex is pressed a second time to confirm teleport.
    pub teleport_confirm: bool,
}

impl Flex {
    /// `IsFlexing`.
    pub fn is_on(&self) -> bool {
        self.frame.is_some()
    }

    #[cfg(test)]
    pub(crate) fn step_for_test(&mut self, player: &Player, input: &PlayerInput, t: f32) -> bool {
        self.step(player, input, t)
    }

    pub fn tick_timers(&mut self, player: &Player, t: f32) {
        if self.invuln_timer > 0.0 {
            self.invuln_timer = (self.invuln_timer - t).max(0.0);
        }
        if self.air_jump_cooldown > 0.0 {
            self.air_jump_cooldown = (self.air_jump_cooldown - t).max(0.0);
        }
        if self.teleport_cooldown > 0.0 {
            self.teleport_cooldown = (self.teleport_cooldown - t).max(0.0);
        }
        if self.power == Some(FlexPower::AirJump)
            && (player.grounded || player.wall_dir != 0 || player.ducking)
        {
            self.air_jumps_left = 1;
        }
    }

    /// `AnimateGesture`. True in the moments in which he shows his muscles
    /// (`TriggerFlexEvent` on frames 8 and 18).
    pub(super) fn step(&mut self, player: &Player, input: &PlayerInput, t: f32) -> bool {
        let moves = input.move_x != 0.0 || input.move_y != 0.0;
        if input.flex_just_pressed && self.frame.is_none_or(|frame| frame >= REPEATS_FROM) {
            self.frame = Some(0);
            self.time = 0.0;
        } else if input.fire_just_pressed || moves && !input.flex_held {
            self.frame = None;
        }
        let Some(frame) = self
            .frame
            .as_mut()
            .filter(|_| player.action == Action::Idle)
        else {
            return false;
        };
        if self.power == Some(FlexPower::Invulnerability) {
            self.invuln_timer = 0.25;
        }
        self.time += t;
        let lasts = match *frame {
            7 | 12 | 19 => 0.24,
            8 | 18 => 0.1,
            _ => 0.0667,
        };
        if self.time < lasts {
            return false;
        }
        self.time -= lasts;
        *frame += 1;
        matches!(*frame, 8 | 18)
    }

    /// The cell of the body of a hero who stands still.
    pub(super) fn body_cell(&self, bro: usize, player: &Player) -> Option<(usize, usize)> {
        let shows = bro < FIRST_WITHOUT_IT && player.action == Action::Idle;
        let frame = self.frame.filter(|_| shows)?;
        Some((frame.min(LAST_COL) as usize, ROW))
    }
}

/// `BroBase.TriggerFlexEvent` (`PickupType.FlexGoldenLight`): spawns 10 golden
/// light projectiles fanning across `[-1.885 rad, +1.885 rad]` at `400 px/s`.
pub(super) fn spawn_golden_light_burst(
    commands: &mut Commands,
    image: Handle<Image>,
    feet: Vec2,
    rng: &mut u32,
) {
    *rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let count = 8 + ((*rng >> 24) as usize % 5);
    let origin = Vec2::new(feet.x, feet.y + 12.0);
    let pdef = ProjectileDef {
        class: "Projectile",
        sprite: Some("biomes/interactive/golden_light.rgba"),
        frame_w: 16.0,
        frame_h: 16.0,
        frames: 8,
        draw_w: 16.0,
        draw_h: 16.0,
        damage: 6,
        life: 0.23,
        size: 10.0,
        affect_scenery: true,
        wide: false,
        horizontal: false,
        explode_range: 0.0,
        gravity: 0.0,
        bounce_x: 0.0,
        bounce_y: 0.0,
        friction: 0.0,
        max_penetrations: 1,
    };
    for i in 0..count {
        let angle = -1.884_955_8 + (1.2 * PI / (count - 1) as f32) * i as f32;
        let dir = Vec2::new(angle.sin(), angle.cos());
        let vel = dir * 400.0;
        commands.spawn((
            Bullet {
                vel,
                life: pdef.life,
                anim_time: 0.0,
                def: pdef,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite {
                image: image.clone(),
                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                custom_size: Some(Vec2::splat(16.0)),
                color: Color::srgb(1.0, 0.92, 0.35),
                ..default()
            },
            Transform::from_xyz(origin.x, origin.y, Z_BULLET),
        ));
    }
}

/// `BroBase.Update` (`flexInvulnerability > 0`): deflects enemy projectiles
/// within `12 px` (`Map.DeflectProjectiles`).
pub(super) fn pulse_invulnerability_deflect(fb: &mut PlayerFeedback, feet: Vec2, facing: f32) {
    emit_missile_hit(
        &mut fb.missile_hits,
        feet + Vec2::new(facing.signum() * 2.0, 8.0),
        Vec2::splat(12.0),
        10,
        0.0,
    );
}

/// `BroBase.AirFlexJump`: boosts the hero upward on Flex press when holding
/// `FlexPower::AirJump`. Returns `true` if the jump fired.
pub(super) fn try_air_flex_jump(flex: &mut Flex, player: &mut Player, jump_force: f32) -> bool {
    if flex.power != Some(FlexPower::AirJump)
        || flex.air_jump_cooldown > 0.0
        || player.ducking
        || (!player.grounded && flex.air_jumps_left == 0)
    {
        return false;
    }
    flex.air_jump_cooldown = 0.1;
    if player.grounded {
        player.vel.y += jump_force;
    }
    let boost = (1.2 - player.vel.y / jump_force).clamp(0.5, 1.8) * jump_force;
    if player.vel.y < 0.0 {
        player.vel.y *= 0.5;
    }
    player.vel.y += boost;
    player.grounded = false;
    flex.air_jumps_left = 0;
    true
}

/// Steerable `RemoteTeleportTarget` reticle (`RemoteTeleportTarget.cs`).
#[derive(Component, Debug, Clone)]
pub struct RemoteTeleportTarget {
    pub slot: u8,
    pub vel: Vec2,
    pub life: f32,
    pub anim_time: f32,
    pub confirm: bool,
}

/// `BroBase.StartTeleportFlexing`: spawns the steerable teleport reticle.
pub(super) fn spawn_teleport_target(
    commands: &mut Commands,
    image: Handle<Image>,
    feet: Vec2,
    slot: u8,
) -> Entity {
    let start = Vec2::new(feet.x, feet.y + 12.0);
    commands
        .spawn((
            RemoteTeleportTarget {
                slot,
                vel: Vec2::ZERO,
                life: TELEPORT_LIFE,
                anim_time: 0.0,
                confirm: false,
            },
            Sprite {
                image,
                rect: Some(Rect::new(0.0, 0.0, 16.0, 16.0)),
                custom_size: Some(Vec2::splat(16.0)),
                ..default()
            },
            Transform::from_xyz(start.x, start.y, Z_BULLET + 0.5),
        ))
        .id()
}

/// Steps the active [`RemoteTeleportTarget`] reticle and executes
/// `RemoteTeleportTarget.Death` (hero teleport, dual `24 px` plasma craters,
/// `41` crush hit, and `48 px` knockback explosion).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_flex_teleport(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    coop_inputs: Option<Res<CoopInputs<PlayerInput>>>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut player_q: Query<
        (
            Option<&PlayerSlot>,
            &mut Player,
            &mut Transform,
            Option<&mut PlayerLife>,
        ),
        (Without<RemoteTeleportTarget>, Without<Mook>),
    >,
    mooks: Query<(&Mook, Option<&MookExtra>, &Transform), Without<RemoteTeleportTarget>>,
    mut targets: Query<(
        Entity,
        &mut RemoteTeleportTarget,
        &mut Transform,
        &mut Sprite,
    )>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);

    for (entity, mut target, mut tf, mut sprite) in &mut targets {
        let slot = target.slot;
        if fb
            .buffs_for(slot)
            .is_none_or(|b| b.flex.teleport_target != Some(entity))
        {
            commands.entity(entity).try_despawn();
            continue;
        }
        let Some((_, mut player, mut hero_tf, mut life)) = player_q
            .iter_mut()
            .find(|(ps, ..)| ps.copied().unwrap_or(PlayerSlot::P1).0 == slot)
        else {
            commands.entity(entity).try_despawn();
            continue;
        };
        let hero_feet = hero_tf.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
        if fb
            .buffs_for_mut(slot)
            .is_some_and(|b| std::mem::take(&mut b.flex.teleport_confirm))
        {
            target.confirm = true;
        }
        target.life -= dt;
        target.anim_time += dt;
        let frame = ((target.anim_time / 0.06) as usize) % 4;
        sprite.rect = Some(Rect::new(
            frame as f32 * 16.0,
            0.0,
            (frame + 1) as f32 * 16.0,
            16.0,
        ));

        let slot_input = if slot == 0 {
            *input
        } else {
            coop_inputs
                .as_deref()
                .map(|c| *c.get(slot))
                .unwrap_or_default()
        };
        let steer = Vec2::new(slot_input.move_x, slot_input.move_y);
        if steer.length_squared() > 0.01 {
            target.vel = steer.normalize() * TELEPORT_SPEED;
        } else {
            let speed = target.vel.length();
            let next = (speed - TELEPORT_DAMPING * dt).max(0.0);
            target.vel = if speed > 1e-4 {
                target.vel * (next / speed)
            } else {
                Vec2::ZERO
            };
        }
        tf.translation.x += target.vel.x * dt;
        tf.translation.y += target.vel.y * dt;

        let pos = tf.translation.truncate();
        let out_of_range = pos.distance(hero_feet) > TELEPORT_RANGE;
        if target.confirm || out_of_range || target.life <= 0.0 {
            // `RemoteTeleportTarget.Death`: snap to nearest enemy within 16 px or target - (0, 10).
            let mut dest = Vec2::new(pos.x, pos.y - 10.0);
            let mut best_d2 = 16.0 * 16.0;
            for (mook, extra, mtf) in &mooks {
                if !mook.alive {
                    continue;
                }
                let offset = extra.map_or(SPRITE_OFFSET_Y, |e| e.kind.frame_dims().2);
                let mfeet = feet_of(mtf, offset);
                let d2 = mfeet.distance_squared(pos);
                if d2 < best_d2 {
                    best_d2 = d2;
                    dest = mfeet;
                }
            }

            emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos: hero_feet });
            hero_tf.translation.x = dest.x;
            hero_tf.translation.y = dest.y + SPRITE_OFFSET_Y;
            player.vel.y = 20.0;
            player.grounded = false;
            if let Some(l) = life.as_deref_mut() {
                l.invuln = l.invuln.max(0.2);
            }
            emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos: dest });
            emit_sfx(&mut fb.sfx, Sfx::Explosion);

            // Dual 24 px plasma craters (`RemoteTeleportTarget.cs:62-63`).
            if let Some(hp) = fb.terrain_hp.as_deref_mut() {
                let mut changed = false;
                for dx in [-8.0_f32, 8.0] {
                    let hit = blast_ground(
                        &mut grid,
                        hp,
                        Vec2::new(dest.x + dx, dest.y + 12.2),
                        24.0,
                        23,
                    );
                    changed |= !hit.is_empty();
                }
                if changed && let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
            }

            // `Map.HitUnits(..., 41, Crush, 12f)` + `Map.ExplodeUnits(..., 0, Crush, 48f)`.
            spawn_strike(
                &mut commands,
                "flex_teleport",
                dest + Vec2::Y * 8.0,
                Vec2::splat(12.0),
                41,
                16,
                Vec2::new(0.0, 150.0),
            );
            if let Some(booms) = fb.booms.as_deref_mut() {
                booms.write(Explosion {
                    pos: dest,
                    radius: 48.0,
                    damage: 0,
                    units: UnitBlast::new(48.0, 48.0, 160.0, 130.0),
                    ..default()
                });
            }

            if let Some(b) = fb.buffs_for_mut(slot) {
                b.flex.teleport_target = None;
                b.flex.teleport_cooldown = 0.2;
            }
            commands.entity(entity).try_despawn();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::ammo_box::{SupplyDrop, SupplySprites};
    use crate::hud::{HudFlexIcon, update_hud_pips};
    use crate::level::{LevelData, load_mission_level};
    use crate::save::GameMode;
    use crate::terrain::{TerrainDirty, TerrainHealth};

    fn flat_level(width: usize, height: usize, wall_col: Option<usize>) -> LevelData {
        let mut raw_terrain = vec![vec![0u8; width]; height];
        for row in raw_terrain.iter_mut().take(2) {
            row.fill(1); // Dirt floor on rows 0..=1
        }
        if let Some(col) = wall_col {
            raw_terrain[2][col] = 1;
            raw_terrain[3][col] = 1;
        }
        LevelData {
            width,
            height,
            raw_back: vec![vec![0u8; width]; height],
            raw_terrain,
            ..Default::default()
        }
    }

    fn flex_test_app(wall_col: Option<usize>) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )));
        app.init_resource::<PlayerInput>();
        app.insert_resource(PlayerSprites {
            body: Handle::default(),
            gun: Handle::default(),
            grenade: Handle::default(),
            projectile: None,
            special: None,
            alt_body: None,
            alt_gun: None,
            alt_special: None,
            indicator: Handle::default(),
            extra: Vec::new(),
        });
        app.init_resource::<ActiveSpecialBuffs>();
        app.init_resource::<SupplySprites>();
        app.init_resource::<TerrainDirty>();
        app.add_message::<Explosion>();
        app.add_message::<super::super::specials::MissileHit>();
        app.add_message::<Sfx>();
        app.add_message::<VfxEvent>();

        let level = flat_level(24, 16, wall_col);
        let grid = TerrainGrid::from_level(&level);
        let hp = TerrainHealth::from_grid(&grid);
        app.insert_resource(grid);
        app.insert_resource(hp);

        let feet = Vec2::new(64.0, 24.0);
        let mut player = Player::standing(feet);
        player.special_ammo = 3;
        app.world_mut().spawn((
            player,
            PlayerLife::default(),
            Parachute::default(),
            Sprite::default(),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, Z_PLAYER),
        ));
        app.add_systems(Update, (update_player, update_flex_teleport).chain());
        app
    }

    #[test]
    fn unlocked_flex_powers_tracks_muscle_temples() {
        let mut progress = CampaignProgress::default();
        assert!(unlocked_flex_powers(&progress).is_empty());

        let complete_territory = |progress: &mut CampaignProgress, territory: Territory| {
            for (idx, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
                if m.territory == territory {
                    progress.mark_completed(idx);
                }
            }
        };

        // Liberate MuscleTemple1 -> GoldenLight.
        complete_territory(&mut progress, Territory::MuscleTemple1);
        assert_eq!(
            unlocked_flex_powers(&progress),
            vec![FlexPower::GoldenLight]
        );

        // Completing only the first stage of MuscleTemple2 must not unlock Invulnerability yet.
        let mt2_first = CAMPAIGN_MISSIONS
            .iter()
            .position(|m| m.territory == Territory::MuscleTemple2)
            .expect("MuscleTemple2 stage 1");
        progress.mark_completed(mt2_first);
        assert_eq!(
            unlocked_flex_powers(&progress),
            vec![FlexPower::GoldenLight]
        );

        // Completing all stages of MuscleTemple2..=4 unlocks all four Flex Powers.
        complete_territory(&mut progress, Territory::MuscleTemple2);
        complete_territory(&mut progress, Territory::MuscleTemple3);
        complete_territory(&mut progress, Territory::MuscleTemple4);
        assert_eq!(
            unlocked_flex_powers(&progress),
            vec![
                FlexPower::GoldenLight,
                FlexPower::Invulnerability,
                FlexPower::AirJump,
                FlexPower::Teleport,
            ]
        );
    }

    #[test]
    fn flex_golden_light_bursts_golden_bullets_on_frame_8() {
        let mut app = flex_test_app(None);
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .flex
            .power = Some(FlexPower::GoldenLight);

        // Press Flex on frame 1, then hold idle through frame 8 (~0.71 s).
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = true;
        app.update();
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = false;
        for _ in 0..50 {
            app.update();
        }

        let bullets: Vec<(i32, f32)> = app
            .world_mut()
            .query::<&Bullet>()
            .iter(app.world())
            .map(|b| (b.def.damage, b.vel.length()))
            .collect();
        assert!(
            (8..=12).contains(&bullets.len()),
            "GoldenLight Flex frame 8 must burst 8..=12 golden bullets, got {}",
            bullets.len()
        );
        assert!(
            bullets
                .iter()
                .all(|&(dmg, spd)| dmg == 6 && (spd - 400.0).abs() < 1.0)
        );
    }

    #[test]
    fn flex_invulnerability_grants_invuln_and_deflects_missiles() {
        let mut app = flex_test_app(None);
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .flex
            .power = Some(FlexPower::Invulnerability);

        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = true;
        app.update();

        let buffs = app.world().resource::<ActiveSpecialBuffs>();
        assert!(buffs.flex.invuln_timer > 0.2);
        assert!(buffs.is_invulnerable());
        let deflects = app
            .world()
            .resource::<Messages<super::super::specials::MissileHit>>()
            .len();
        assert!(
            deflects > 0,
            "Invulnerability Flex must emit projectile deflection"
        );
    }

    #[test]
    fn flex_air_jump_boosts_velocity_midair_and_refills_on_ground() {
        let mut app = flex_test_app(None);
        {
            let mut buffs = app.world_mut().resource_mut::<ActiveSpecialBuffs>();
            buffs.flex.power = Some(FlexPower::AirJump);
            buffs.flex.air_jumps_left = 1;
        }
        {
            let mut q = app.world_mut().query::<(&mut Player, &mut Transform)>();
            let (mut p, mut tf) = q.single_mut(app.world_mut()).unwrap();
            p.grounded = false;
            p.vel.y = -120.0;
            tf.translation.y = 120.0 + SPRITE_OFFSET_Y;
        }

        // First mid-air Flex press boosts upward and spends the air jump.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = true;
        app.update();
        let vy_after = app
            .world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .vel
            .y;
        assert!(
            vy_after > 150.0,
            "AirJump Flex must boost vel.y upward, got {vy_after}"
        );
        assert_eq!(
            app.world()
                .resource::<ActiveSpecialBuffs>()
                .flex
                .air_jumps_left,
            0
        );

        // Cooldown expires mid-air; a second mid-air Flex press does not boost again.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = false;
        for _ in 0..8 {
            app.update();
        }
        {
            let mut q = app.world_mut().query::<&mut Player>();
            let mut p = q.single_mut(app.world_mut()).unwrap();
            p.grounded = false;
            p.vel.y = -80.0;
        }
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = true;
        app.update();
        let vy_second = app
            .world_mut()
            .query::<&Player>()
            .single(app.world())
            .unwrap()
            .vel
            .y;
        assert!(
            vy_second < 0.0,
            "second mid-air Flex press must not fire without landing, got {vy_second}"
        );

        // Touching ground refills air_jumps_left back to 1.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = false;
        {
            let mut q = app.world_mut().query::<(&mut Player, &mut Transform)>();
            let (mut p, mut tf) = q.single_mut(app.world_mut()).unwrap();
            p.grounded = true;
            p.vel.y = 0.0;
            tf.translation.y = 24.0 + SPRITE_OFFSET_Y;
        }
        app.update();
        assert_eq!(
            app.world()
                .resource::<ActiveSpecialBuffs>()
                .flex
                .air_jumps_left,
            1
        );
    }

    #[test]
    fn flex_teleport_spawns_steerable_reticle_and_blasts_on_confirm() {
        // Place solid terrain column at col 8 (x = 128, y = 32..64) so arrival carves it.
        let mut app = flex_test_app(Some(8));
        app.world_mut()
            .resource_mut::<ActiveSpecialBuffs>()
            .flex
            .power = Some(FlexPower::Teleport);

        // First Flex press spawns the reticle and locks hero movement.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = true;
        app.update();
        {
            let buffs = app.world().resource::<ActiveSpecialBuffs>();
            assert!(buffs.flex.teleport_target.is_some());
            assert!(bros::input_locked(0, buffs));
        }

        // Steer reticle right for 24 frames (~0.4 s => ~64 px right, reaching x ~ 128).
        {
            let mut inp = app.world_mut().resource_mut::<PlayerInput>();
            inp.flex_just_pressed = false;
            inp.move_x = 1.0;
        }
        for _ in 0..24 {
            app.update();
        }
        let hero_x_before = app
            .world_mut()
            .query::<(&Player, &Transform)>()
            .single(app.world())
            .unwrap()
            .1
            .translation
            .x;
        assert!(
            (hero_x_before - 64.0).abs() < 2.0,
            "hero must stay put while steering teleport reticle, moved to {hero_x_before}"
        );

        // Second Flex press confirms teleport: hero warps right, gains 0.2 s invuln,
        // carves terrain, and despawns the reticle.
        app.world_mut()
            .resource_mut::<PlayerInput>()
            .flex_just_pressed = true;
        app.update();

        let (hero_x_after, invuln) = app
            .world_mut()
            .query::<(&Player, &Transform, &PlayerLife)>()
            .single(app.world())
            .map(|(_, tf, l)| (tf.translation.x, l.invuln))
            .unwrap();
        assert!(
            hero_x_after > 110.0,
            "hero must teleport to reticle position, got x={hero_x_after}"
        );
        assert!(
            invuln >= 0.19,
            "teleport arrival must grant 0.2 s invuln, got {invuln}"
        );
        assert!(
            app.world()
                .resource::<ActiveSpecialBuffs>()
                .flex
                .teleport_target
                .is_none()
        );
        assert_eq!(
            app.world_mut()
                .query::<&RemoteTeleportTarget>()
                .iter(app.world())
                .count(),
            0
        );
        assert!(
            !app.world().resource::<TerrainGrid>().is_solid(8, 2),
            "teleport arrival must carve 24 px plasma craters into solid terrain"
        );
    }

    #[test]
    fn hud_flex_icon_reflects_active_flex_power() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<ActiveSpecialBuffs>();
        app.init_resource::<SupplySprites>();
        app.world_mut().spawn(Player::standing(Vec2::ZERO));
        let icon = app
            .world_mut()
            .spawn((HudFlexIcon, Visibility::Hidden, Sprite::default()))
            .id();
        app.add_systems(Update, update_hud_pips);

        app.update();
        assert_eq!(
            *app.world().get::<Visibility>(icon).unwrap(),
            Visibility::Hidden
        );

        for power in [
            FlexPower::GoldenLight,
            FlexPower::Invulnerability,
            FlexPower::AirJump,
            FlexPower::Teleport,
        ] {
            app.world_mut()
                .resource_mut::<ActiveSpecialBuffs>()
                .flex
                .power = Some(power);
            app.update();
            assert_eq!(
                *app.world().get::<Visibility>(icon).unwrap(),
                Visibility::Inherited
            );
            let rect = app
                .world()
                .get::<Sprite>(icon)
                .unwrap()
                .rect
                .expect("Flex icon rect");
            let col = power.hud_frame() as f32;
            assert_eq!(rect, Rect::new(col * 32.0, 0.0, (col + 1.0) * 32.0, 32.0));
        }
    }

    #[test]
    fn hide_flex_prize_and_rescue_persistence_work_in_campaign() {
        let mut progress = CampaignProgress::default();
        for (idx, m) in CAMPAIGN_MISSIONS.iter().enumerate() {
            if m.territory == Territory::MuscleTemple1 {
                progress.mark_completed(idx);
            }
        }
        let level = load_mission_level(&local_assets_dir(), 1);
        let mut grid = TerrainGrid::load_for_campaign(&level, &progress, GameMode::Normal, true);
        let crate_cell = grid.rolled.iter().find_map(|(&(c, r), rolled)| {
            (SupplyDrop::from_crate_variant(rolled.variant)
                == Some(SupplyDrop::Flex(FlexPower::GoldenLight)))
            .then_some((c, r))
        });
        let (col, row) = crate_cell.expect("unlocked GoldenLight must spawn a Flex Prize crate");
        let mut hp = TerrainHealth::from_grid(&grid);
        let hit = crate::terrain::damage_terrain_cell(&mut grid, &mut hp, col, row, 99);
        assert!(matches!(
            hit,
            crate::terrain::CellDamageResult::Destroyed(_)
        ));
        assert!(
            grid.spilled
                .iter()
                .any(|&(_, drop)| drop == SupplyDrop::Flex(FlexPower::GoldenLight)),
            "breaking a Flex Prize crate must spill SupplyDrop::Flex(GoldenLight)"
        );

        // Live bro rescue preserves flex.power; death/restart clears it.
        let mut buffs = ActiveSpecialBuffs::default();
        buffs.flex.power = Some(FlexPower::AirJump);
        buffs.clear_modes_preserving_flex();
        assert_eq!(buffs.flex.power, Some(FlexPower::AirJump));
        assert_eq!(buffs.flex.air_jumps_left, 1);
        buffs.clear_modes();
        assert_eq!(buffs.flex.power, None);
    }
}
