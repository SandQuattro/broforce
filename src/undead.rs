//! The undead of Hell (`UndeadTrooper`): a dead one stands up again as soon as
//! a hero comes near, until his body bursts.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, EnemyClock, Mook, MookCorpse, MookExtra, MookGun, MookKind, feet_of, frame_rect,
    settle, spawn_mook_corpse, spawn_mook_entity, unit_in_reach,
};
use crate::hanging::{chance, is_frozen};
use crate::player::{Player, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, StrikeBox};
use crate::spikes::Impaled;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

/// `gibThreshold`.
const BURSTS_BELOW: i32 = -10;
const REACH: Vec2 = Vec2::new(96.0, 24.0);
const BLINK_TIME: f32 = 0.41;
/// `Resurrect`.
const RISEN_HEALTH: i32 = 2;
const FIRST_FRAME: i32 = 23;
const CRY_FRAME: i32 = 15;
const LAST_COL: i32 = 13;
const RISE_ROW: usize = 9;
const FRAME_TIME: f32 = 0.0333;
/// `AddAction(EnemyActionType.Wait, 1f)`.
const DAZED: f32 = 1.0;

/// The body of an undead who may stand up again.
#[derive(Component, Debug)]
pub struct Undead {
    /// What is left of his health: 0 or less.
    pub health: i32,
    /// `resurrectionDelay`, once a hero has come near.
    wakes: Option<f32>,
}

impl Undead {
    pub fn new(health: i32) -> Self {
        Self {
            health,
            wakes: None,
        }
    }

    pub fn hurt(&mut self, damage: i32) {
        *self = Self::new(self.health - damage);
    }
}

/// `UndeadTrooper.isAssissinated`: attacks with `DamageType.SilencedBullet`.
pub fn is_silent(class: &str, strike: Option<&StrikeBox>) -> bool {
    matches!(class, "BulletBroHard" | "ThrowingKnife" | "BrobocopPunch")
        || strike.is_some_and(|strike| match strike.tag {
            "brofessional_stab" => true,
            // Not in his dash.
            "broffy_knife" => strike.force == Vec2::ZERO,
            _ => false,
        })
}

/// `UndeadStartDead` of the levels.
pub fn lay_undead(commands: &mut Commands, sprites: &DoodadSprites, feet: Vec2) {
    let facing = if chance(feet.x) < 0.5 { -1.0 } else { 1.0 };
    let at = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
    let kind = MookKind::Undead;
    spawn_mook_corpse(
        commands,
        Some(sprites),
        at,
        Vec2::ZERO,
        facing,
        kind,
        Some(0),
    );
}

/// `UndeadTrooper.Update` and `Resurrect`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn raise_undead(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    hero: Query<(&Transform, Option<&PlayerIntro>, Option<&PlayerLife>), With<Player>>,
    mut bodies: Query<
        (Entity, &mut Undead, &MookCorpse, &Transform, &mut Sprite),
        Without<Impaled>,
    >,
) {
    let (Some(sprites), false) = (sprites, is_frozen(&clock)) else {
        return;
    };
    let dt = clock.step(&time);
    let boarded = clock.extraction.as_deref().is_some_and(|e| e.is_boarded());
    let hard = clock.settings.as_deref().is_some_and(|s| s.mode.is_hard());
    let hero = hero.single().ok().and_then(|(tf, intro, life)| {
        let away =
            boarded || intro.is_some_and(|i| i.pending) || life.is_some_and(|life| life.dead);
        (!away).then(|| feet_of(tf, SPRITE_OFFSET_Y))
    });
    for (entity, mut undead, corpse, tf, mut sprite) in &mut bodies {
        let pos = tf.translation.truncate();
        if undead.health < BURSTS_BELOW {
            commands.entity(entity).try_despawn();
            emit_sfx(&mut sfx, Sfx::GibSplat);
            let vel = corpse.vel;
            emit_vfx(&mut vfx, VfxEvent::GibSplat { pos, vel });
            continue;
        }
        if !corpse.grounded {
            sprite.rect = Some(frame_rect(4, 0, 32.0));
            continue;
        }
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let size = MookKind::Regular.unit_size();
        let near = hero.is_some_and(|hero| unit_in_reach(feet, REACH, hero, size));
        let Some(mut left) = undead.wakes.or_else(|| {
            let least = if hard { 0.4 } else { 1.0 };
            near.then(|| least + 0.5 * chance(feet.x + time.elapsed_secs()))
        }) else {
            sprite.rect = Some(frame_rect(5, 0, 32.0));
            continue;
        };
        left -= dt;
        undead.wakes = Some(left);
        if left > 0.0 {
            let dark = left < BLINK_TIME && left % 0.1 < 0.05;
            let (col, row) = if dark { (0, RISE_ROW) } else { (5, 0) };
            sprite.rect = Some(frame_rect(col, row, 32.0));
            continue;
        }
        commands.entity(entity).try_despawn();
        let kind = MookKind::Undead;
        let mook = spawn_mook_entity(&mut commands, &sprites, feet, kind, false, false);
        let facing = if sprite.flip_x { -1.0 } else { 1.0 };
        let mut mook = commands.entity(mook);
        mook.insert(Rising {
            frame: FIRST_FRAME,
            time: 0.0,
        });
        mook.entry::<Mook>()
            .and_modify(move |mut mook| mook.facing = facing);
        mook.entry::<MookExtra>()
            .and_modify(|mut ex| ex.hp = RISEN_HEALTH);
        emit_sfx(&mut sfx, Sfx::UndeadWake);
        emit_vfx(&mut vfx, VfxEvent::UndeadRise { pos: feet });
    }
}

/// He gets up and does nothing else (`resurrectionFrame`).
#[derive(Component)]
pub struct Rising {
    frame: i32,
    time: f32,
}

/// `UndeadTrooper.IncreaseFrame` and `AnimateIdle`.
#[allow(clippy::type_complexity)]
pub fn animate_rising(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    clock: EnemyClock,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut undead: Query<(
        Entity,
        &mut Rising,
        &mut Mook,
        &MookExtra,
        &mut Transform,
        &mut Sprite,
    )>,
    mut guns: Query<&mut Visibility, With<MookGun>>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (entity, mut rising, mut mook, ex, mut tf, mut sprite) in &mut undead {
        rising.time += dt;
        if rising.time > FRAME_TIME {
            rising.time -= FRAME_TIME;
            rising.frame -= 1;
            if rising.frame == CRY_FRAME {
                emit_sfx(&mut sfx, Sfx::UndeadRise);
            }
        }
        let disturbed =
            ex.hp < RISEN_HEALTH || ex.panic > 0.0 || ex.burning > 0.0 || mook.stun > 0.0;
        if disturbed || rising.frame < 0 {
            commands.entity(entity).remove::<Rising>();
            if !disturbed {
                mook.stun = DAZED;
            }
            continue;
        }
        settle(&grid, &mut mook, &mut tf, dt);
        let col = LAST_COL - rising.frame.min(LAST_COL);
        sprite.rect = Some(frame_rect(col as usize, RISE_ROW, 32.0));
        sprite.flip_x = mook.facing < 0.0;
        if let Ok(mut gun) = guns.get_mut(mook.gun) {
            *gun = Visibility::Hidden;
        }
    }
}
