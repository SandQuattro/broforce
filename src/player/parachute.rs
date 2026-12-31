//! The parachute of the hero (`Parachute`, `TestVanDammeAnim.IsParachuteActive`).
//! After a checkpoint with an air drop he comes back from the sky.

use bevy::prelude::*;

use super::bros::{cherry, demolition_bro};
use super::{
    ActiveBroDef, ActiveSpecialBuffs, GRAVITY, GunVisual, MAX_DT, Player, PlayerFeedback,
    PlayerLife, SPRITE_OFFSET_Y, raycast_solid_terrain,
};
use crate::doodads::{DoodadSprites, canopy_sprite};
use crate::parallax::ParallaxCamera;
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vehicles::is_near;

/// `parachuteDelay`, and the least height.
const OPENS_AFTER: f32 = 0.15;
const LEAST_HEIGHT: f32 = 32.0;
/// `maxFallSpeed` under the canopy, and the parts of the gravity.
const MAX_FALL: f32 = -50.0;
const FALLING: f32 = 0.17;
const RISING: f32 = 0.33;
/// The camera climbs so fast to a hero above it.
const EYE_SPEED: f32 = 250.0;
/// `invulnerableTime` without the canopy, after Down or a blow, and above the picture.
const SAFE: f32 = 0.33;
const LONG_SAFE: f32 = 1.33;
const UNSEEN_SAFE: f32 = 1.0;
/// `GetCheckPointPosition`: over the place where he would stand.
const DROP: Vec2 = Vec2::new(16.0, 128.0);
/// The middle of the picture and of the collider over his feet.
const CANOPY: f32 = 19.0;
const SHELL: f32 = 23.0;
const SHELL_HALF: Vec2 = Vec2::new(16.0, 8.0);

#[derive(Component, Default)]
pub struct Parachute {
    /// `airDropExtraHeight` of the last checkpoint, if one comes back to it by air.
    pub drop: Option<f32>,
    stage: Stage,
    /// `parachuteTemporyPositionY`.
    eye: f32,
    was_down: bool,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Stage {
    #[default]
    Packed,
    /// The hero comes back in this frame.
    Called,
    /// `parachuteDelay`.
    Late(f32),
    Open,
}

/// `TestVanDammeAnim.Knock` and its overrides.
pub(crate) fn knock_hero(
    hero: &mut Player,
    chute: &mut Parachute,
    bro: Option<&ActiveBroDef>,
    mut buffs: Option<&mut ActiveSpecialBuffs>,
    life: Option<&mut PlayerLife>,
    force: Vec2,
) {
    let id = bro.map(|bro| bro.0.id);
    if let (Some(22), Some(buffs)) = (id, buffs.as_deref_mut()) {
        cherry::apply_knock(hero, buffs, force);
        return;
    }
    if let Some(buffs) = buffs.as_deref_mut() {
        buffs.blast_x = (buffs.blast_x + force.x * 0.5).clamp(-200.0, 200.0);
    }
    hero.vel.x = (hero.vel.x + force.x * 0.5).clamp(-200.0, 200.0);
    hero.vel.y = (hero.vel.y + force.y).min(300.0);
    chute.knock(force.y, life);
    if let (Some(36), Some(buffs)) = (id, buffs) {
        demolition_bro::roll_over(hero, buffs);
    }
}

impl Parachute {
    /// `Player.WorkOutSpawnPosition`.
    pub(super) fn call(&mut self) {
        self.stage = match self.drop {
            Some(_) => Stage::Called,
            None => Stage::Packed,
        };
    }

    pub(super) fn is_open(&self) -> bool {
        self.stage == Stage::Open
    }

    /// The setter of `IsParachuteActive`.
    fn close(&mut self, life: Option<&mut PlayerLife>, safe: f32) {
        self.stage = Stage::Packed;
        if let Some(life) = life {
            life.invuln = safe;
        }
    }

    /// `GetFollowPosition`: the height that the camera looks at.
    pub fn view(&self, feet_y: f32) -> f32 {
        match self.stage {
            Stage::Packed => feet_y,
            _ => self.eye,
        }
    }

    /// `Land`, `ConstrainToWalls`, and `CheckInput`.
    pub(super) fn check(&mut self, player: &Player, down: bool, life: Option<&mut PlayerLife>) {
        let was_down = std::mem::replace(&mut self.was_down, down);
        if !self.is_open() {
            return;
        }
        if down && !was_down {
            self.close(life, LONG_SAFE);
        } else if player.grounded || player.wall_dir != 0 {
            self.close(life, SAFE);
        }
    }

    /// `TestVanDammeAnim.Knock`: a push upwards tears it off.
    pub(crate) fn knock(&mut self, up: f32, life: Option<&mut PlayerLife>) {
        if self.is_open() && up > 0.0 {
            self.close(life, SAFE);
        }
    }

    /// `TestVanDammeAnim.Damage`: it takes a deadly blow for the hero.
    pub(super) fn shields(&mut self, life: &mut PlayerLife) -> bool {
        let is_open = self.is_open();
        if is_open {
            life.dead = false;
            self.close(Some(life), LONG_SAFE);
        }
        is_open
    }

    /// `Parachute.Damage`: whether one of the points of a shot hits it over these feet.
    pub(crate) fn takes_shot(
        &mut self,
        feet: Vec2,
        shot: &[Vec2],
        life: Option<&mut PlayerLife>,
    ) -> bool {
        let away = |&point: &Vec2| (feet + Vec2::new(0.0, SHELL) - point).abs();
        let is_hit = |point: &Vec2| away(point).cmple(SHELL_HALF).all();
        let falls = self.is_open() && shot.iter().any(is_hit);
        if falls {
            self.close(life, SAFE);
        }
        falls
    }
}

/// `ApplyFallingGravity` under the canopy.
pub(super) fn fall(vel: &mut Vec2, t: f32) {
    let part = if vel.y <= 0.0 { FALLING } else { RISING };
    vel.x *= 1.0 - t;
    vel.y = (vel.y - GRAVITY * part * t).max(MAX_FALL);
}

#[derive(Component)]
pub struct HeroCanopy;

/// `HeroController.GetCheckPointPosition` and the part of `TestVanDammeAnim.Update`
/// about the parachute.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_parachute(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
    fb: PlayerFeedback,
    view: Query<&Transform, (With<ParallaxCamera>, Without<Player>, Without<GunVisual>)>,
    mut heroes: Query<
        (
            Entity,
            Option<&crate::coop::PlayerSlot>,
            &mut Player,
            &mut PlayerLife,
            &mut Parachute,
            &mut Transform,
        ),
        Without<GunVisual>,
    >,
    mut guns: Query<(Option<&crate::coop::PlayerSlot>, &mut Transform), With<GunVisual>>,
    canopies: Query<(Entity, Option<&ChildOf>), With<HeroCanopy>>,
) {
    let Ok(view) = view.single() else {
        return;
    };
    let t = time.delta_secs().min(MAX_DT);
    for (hero, slot, mut player, mut life, mut chute, mut tf) in &mut heroes {
        let slot = slot.copied().unwrap_or(crate::coop::PlayerSlot::P1);
        if chute.stage == Stage::Called {
            let extra = chute.drop.unwrap_or_default();
            let top = view.translation.y + view_half(view).y;
            let at = player.spawn + DROP;
            let at = Vec2::new(at.x, at.y.max(top) + extra + SPRITE_OFFSET_Y);
            (tf.translation.x, tf.translation.y) = (at.x, at.y);
            for (gs, mut gun) in &mut guns {
                if gs.copied().unwrap_or(crate::coop::PlayerSlot::P1) == slot {
                    (gun.translation.x, gun.translation.y) = (at.x, at.y);
                }
            }
            chute.eye = view.translation.y;
            chute.stage = Stage::Late(OPENS_AFTER);
            continue;
        }
        if life.dead {
            chute.stage = Stage::Packed;
        }
        if !chute.is_open() {
            for (canopy, parent) in &canopies {
                if parent.is_none_or(|p| p.parent() == hero) {
                    commands.entity(canopy).try_despawn();
                }
            }
        }
        if fb.cutscene.as_deref().is_some_and(|c| c.active) {
            continue;
        }
        let feet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        match chute.stage {
            Stage::Packed | Stage::Called => {}
            Stage::Late(left) if left > t => chute.stage = Stage::Late(left - t),
            Stage::Late(_) => {
                let ground = raycast_solid_terrain(&grid, feet, Vec2::NEG_Y, LEAST_HEIGHT);
                if ground.is_some() {
                    chute.stage = Stage::Packed;
                    continue;
                }
                player.vel.x *= 0.5;
                chute.stage = Stage::Open;
                if let Some(sprites) = sprites.as_deref() {
                    let at = Transform::from_xyz(0.0, CANOPY - SPRITE_OFFSET_Y, -0.002);
                    let canopy = (canopy_sprite(sprites), at, HeroCanopy);
                    let canopy = commands.spawn(canopy).id();
                    commands.entity(hero).add_child(canopy);
                }
            }
            Stage::Open => {
                chute.eye = if chute.eye < feet.y {
                    chute.eye + EYE_SPEED * t
                } else {
                    feet.y
                };
                if !is_near(view, feet, Vec2::ZERO) {
                    life.invuln = UNSEEN_SAFE;
                }
            }
        }
    }
}
