//! Acid of a boomer on the hero (`TestVanDammeAnim.CoverInAcid`,
//! `RunCoveredInAcid`, and `Melt`): he loses his weapons and melts in a second
//! unless he reaches a checkpoint.

use bevy::prelude::*;

use crate::assets::PlayerSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{Checkpoint, DoodadSprites, EnemyClock, feet_of, frame_rect};
use crate::hanging::{chance, is_frozen};
use crate::input::PlayerInput;
use crate::player::{
    Action, ActiveBroDef, GunVisual, Player, PlayerLife, PlayerMelee, SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::vfx::{DebrisParticle, SLIME, VfxEvent, emit_vfx};

const CELL: f32 = 32.0;
/// `acidMeltTimer`.
const MELT_TIME: f32 = 1.0;
/// He may not even walk so long after that time.
const PARALYSIS_DELAY: f32 = 0.5;
const DRIP_TIME: f32 = 0.1;
/// `Map.GetNearbyCheckPoint` and `lastRecoveredFromAcidTime`.
const WASH_REACH: f32 = 26.0;
const WASH_PAUSE: f32 = 1.5;

const MELT_FRAMES: usize = 11;
const MELT_FRAME_TIME: f32 = 0.05;
/// The last bone has fallen by then.
const PUDDLE_TIME: f32 = 1.8;
const RESPAWN_TIME: f32 = 1.8;
/// `GibHolder.explosionForce`.
const BONE_FORCE: f32 = 50.0;

/// `unitSkeletonPrefab`: the centre from the feet, the picture, the time of the
/// fall (`boneCollapseOrder`), and the spin in degrees per second.
const BONES: [(Vec2, Rect, f32, f32); 6] = [
    (
        Vec2::new(0.19, 15.0),
        rect(46.0, 45.0, 5.0, 6.0),
        1.1,
        300.0,
    ),
    (
        Vec2::new(4.59, 8.6),
        rect(143.0, 44.0, 2.0, 9.0),
        1.2,
        300.0,
    ),
    (
        Vec2::new(-5.21, 8.6),
        rect(111.0, 44.0, 2.0, 9.0),
        1.3,
        -300.0,
    ),
    (
        Vec2::new(0.19, 9.1),
        rect(76.0, 43.0, 9.0, 10.0),
        1.5,
        -300.0,
    ),
    (
        Vec2::new(3.09, 3.1),
        rect(175.0, 45.0, 3.0, 6.0),
        1.6,
        200.0,
    ),
    (
        Vec2::new(-3.71, 3.1),
        rect(175.0, 45.0, 3.0, 6.0),
        1.7,
        -200.0,
    ),
];

const fn rect(left: f32, top: f32, width: f32, height: f32) -> Rect {
    Rect {
        min: Vec2::new(left, top),
        max: Vec2::new(left + width, top + height),
    }
}

/// The hero is covered in acid.
#[derive(Component)]
pub struct Acid {
    left: f32,
    /// `meltDuration`: with less time left than this he melts where he stands.
    melts_below: f32,
    drip: f32,
}

impl Acid {
    pub fn new(seed: f32) -> Self {
        Self {
            left: MELT_TIME,
            melts_below: 0.4 + 0.6 * chance(seed),
            drip: 0.0,
        }
    }

    /// `CheckInput` of a covered hero.
    pub fn hold(&self, input: &mut PlayerInput) {
        input.fire_held = false;
        input.fire_just_pressed = false;
        input.special_held = false;
        input.special_just_pressed = false;
        input.melee_held = false;
        input.melee_just_pressed = false;
        if self.left < 0.0 {
            input.jump_held = false;
            input.jump_just_pressed = false;
            input.jump_button_just_pressed = false;
        }
        if self.left < -PARALYSIS_DELAY {
            input.move_x = 0.0;
        }
    }
}

/// What is left of a melting hero (`unitMeltingPrefab`).
#[derive(Component)]
pub struct Melting {
    age: f32,
}

/// A bone of his skeleton that still stands.
#[derive(Component)]
pub struct Bone {
    left: f32,
    spin: f32,
    half: Vec2,
}

impl Bone {
    /// It falls or flies away.
    fn drop(&self, vel: Vec2) -> DebrisParticle {
        DebrisParticle {
            vel,
            spin: self.spin.to_radians(),
            life: 10.0,
            max_life: 10.0,
            half: self.half,
            bounce: 0.4,
        }
    }
}

/// `RunCoveredInAcid`, `Melt`, and `SkeletonGibs`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn melt_heroes(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sheets: Option<Res<DoodadSprites>>,
    skins: Option<Res<PlayerSprites>>,
    bro: Option<Res<ActiveBroDef>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut heroes: Query<
        (
            Entity,
            &mut Acid,
            &mut Player,
            &mut PlayerLife,
            &mut PlayerMelee,
            &Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        (Without<GunVisual>, Without<Melting>),
    >,
    mut guns: Query<&mut Visibility, With<GunVisual>>,
    checkpoints: Query<&Checkpoint>,
    mut puddles: Query<(Entity, &mut Melting, &mut Sprite)>,
    mut bones: Query<(Entity, &mut Bone)>,
    mut washed: Local<f32>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    *washed -= dt;
    for (entity, mut puddle, mut sprite) in &mut puddles {
        puddle.age += dt;
        let frame = (puddle.age / MELT_FRAME_TIME) as usize;
        sprite.rect = Some(frame_rect(frame.min(MELT_FRAMES - 1), 0, CELL));
        if puddle.age > PUDDLE_TIME {
            commands.entity(entity).try_despawn();
        }
    }
    for (entity, mut bone) in &mut bones {
        bone.left -= dt;
        if bone.left <= 0.0 {
            let mut bone_entity = commands.entity(entity);
            bone_entity.remove::<Bone>().insert(bone.drop(Vec2::ZERO));
        }
    }

    let Ok((hero, mut acid, mut player, mut life, mut melee, tf, mut sprite, mut vis)) =
        heroes.single_mut()
    else {
        return;
    };
    let feet = feet_of(tf, SPRITE_OFFSET_Y);
    if acid.is_added() {
        player.using_special = false;
        player.special_thrown = false;
        *melee = PlayerMelee::default();
    }
    let at_checkpoint = checkpoints.iter().any(|flag| {
        (flag.cell - feet)
            .abs()
            .cmple(Vec2::splat(WASH_REACH))
            .all()
    });
    let is_washed = !life.dead && *washed <= 0.0 && at_checkpoint;
    if is_washed || bro.is_some_and(|bro| bro.is_changed()) {
        commands.entity(hero).remove::<Acid>();
        if let Some(skins) = &skins {
            sprite.image = skins.body.clone();
        }
        if is_washed {
            *washed = WASH_PAUSE;
            let drops = VfxEvent::Dots {
                color: SLIME,
                pos: feet + Vec2::new(player.vel.x.clamp(-12.0, 12.0), 8.0),
                spread: Vec2::splat(0.8),
                force: 60.0,
                vel: Vec2::new(player.vel.x * 0.5, 80.0),
                count: 101,
            };
            emit_vfx(&mut vfx, drops);
        }
        return;
    }

    let sheets = sheets.as_deref();
    if !life.dead {
        sprite.image = sheets.map(|s| s.bro_in_acid.clone()).unwrap_or_default();
        for mut gun in &mut guns {
            *gun = Visibility::Hidden;
        }
        acid.drip -= dt;
        if acid.drip < 0.0 {
            acid.drip = DRIP_TIME;
            let drops = VfxEvent::Dots {
                color: SLIME,
                pos: feet + Vec2::new(0.0, 14.0),
                spread: Vec2::new(3.0, 6.5),
                force: 5.0,
                vel: Vec2::new(player.vel.x * 0.5, (player.vel.y + 5.0).clamp(-2.0, 2.0)),
                count: 2,
            };
            emit_vfx(&mut vfx, drops);
        }
        acid.left -= dt;
        let stands = player.vel.x.abs() <= 1.0 && acid.left < acid.melts_below;
        let melts = if acid.left > 0.0 {
            stands
        } else {
            player.action != Action::Air
        };
        if !melts {
            return;
        }
    }

    // `Melt`. A hit throws the bones about.
    let is_hit = life.dead;
    if !is_hit {
        life.dead = true;
        life.timer = RESPAWN_TIME;
        life.hit_applied = false;
    }
    *vis = Visibility::Hidden;
    commands.entity(hero).remove::<Acid>();
    if let Some(skins) = &skins {
        sprite.image = skins.body.clone();
    }
    emit_sfx(&mut sfx, Sfx::Melt);
    let sheet = sheets.map(|s| s.bro_melting.clone()).unwrap_or_default();
    commands.spawn((
        Melting { age: 0.0 },
        Sprite {
            image: sheet.clone(),
            rect: Some(frame_rect(0, 0, CELL)),
            flip_x: player.facing < 0.0,
            ..default()
        },
        Transform::from_xyz(tf.translation.x, tf.translation.y, Z_PLAYER),
    ));
    for (i, (centre, rect, left, spin)) in BONES.into_iter().enumerate() {
        let at = (feet + centre).extend(Z_PLAYER - 0.2 + 0.01 * i as f32);
        let bone = Bone {
            left,
            spin,
            half: rect.size() * 0.5,
        };
        let flies = bone.drop((centre - Vec2::new(0.0, 6.0)).normalize_or_zero() * BONE_FORCE);
        let mut entity = commands.spawn((
            Sprite {
                image: sheet.clone(),
                rect: Some(rect),
                ..default()
            },
            Transform::from_translation(at),
        ));
        if is_hit {
            entity.insert(flies);
        } else {
            entity.insert(bone);
        }
    }
}
