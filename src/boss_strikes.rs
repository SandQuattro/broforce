//! The blows of the heroes at the vehicles, the machines and the bosses
//! (`Map.HitUnits`, `Map.HitClosestUnit`). `update_bullets` takes a strike away
//! before most of them move, so one system hands them all out before it.

use bevy::ecs::component::Mutable;
use bevy::ecs::schedule::ScheduleConfigs;
use bevy::ecs::system::ScheduleSystem;
use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::Shell;
use crate::bosses::{
    AlarmEntity, AlienSandwormBoss, MammothTankBoss, MechState, MookMech, SandwormPhase,
    WallOfGunsTurret,
};
use crate::enemies::{MookTank, MookTruck, Terrorcopter};
use crate::final_bosses::{FinalBoss, FinalBossKind};
use crate::flame_worm::WormCall;
use crate::player::{Bullet, PlayerFeedback, StrikeBox};
use crate::vfx::{VfxEvent, emit_vfx};

/// An enemy that is too big for a [`crate::doodads::Mook`].
pub trait Bulk: Component<Mutability = Mutable> {
    /// `None` when nothing can hurt it any more.
    fn shell(&self, center: Vec2) -> Option<Shell>;

    fn hp(&mut self) -> &mut i32;

    fn wake(&mut self) {}

    fn bleeds(&self) -> bool {
        false
    }

    fn is_hit(&self, tf: &Transform, at: Vec2) -> bool {
        self.shell(tf.translation.truncate())
            .is_some_and(|shell| shell.touches(at, Vec2::ZERO))
    }

    fn hurt(&mut self, damage: i32) {
        *self.hp() -= damage;
        self.wake();
    }
}

fn plate(center: Vec2, x: f32, y: f32) -> Shell {
    Shell {
        center,
        half: Vec2::new(x, y),
        round: 0.0,
    }
}

impl Bulk for MookTruck {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (!self.dead).then(|| plate(center - Vec2::new(0.0, 6.0), 34.0, 24.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }
}

impl Bulk for Terrorcopter {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (!self.dead).then(|| plate(center, 36.0, 24.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }

    fn wake(&mut self) {
        self.alerted = true;
    }
}

impl Bulk for MookTank {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (!self.dead).then(|| plate(center, 30.0, 24.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }
}

impl Bulk for AlarmEntity {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (!self.destroyed).then(|| plate(center, 18.0, 26.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }
}

impl Bulk for WallOfGunsTurret {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (!self.destroyed).then(|| plate(center, 28.0, 16.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }
}

impl Bulk for MookMech {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (self.state == MechState::EnemyPiloted).then(|| plate(center, 20.0, 24.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }
}

impl Bulk for AlienSandwormBoss {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (self.phase != SandwormPhase::Dying).then_some(Shell {
            center,
            half: Vec2::ZERO,
            round: 36.0,
        })
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }

    fn bleeds(&self) -> bool {
        true
    }
}

impl Bulk for MammothTankBoss {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        (!self.dead).then(|| plate(center, 56.0, 28.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }

    fn wake(&mut self) {
        self.alerted = true;
    }
}

impl Bulk for FinalBoss {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        let half = self.kind.hit_half();
        (!self.dead).then(|| plate(center, half.x, half.y))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }

    fn wake(&mut self) {
        self.alerted = true;
    }

    fn bleeds(&self) -> bool {
        matches!(
            self.kind,
            FinalBossKind::AlienQueen | FinalBossKind::BeefySatan | FinalBossKind::MegaSatan
        )
    }
}

/// Runs after `resolve_doodad_hits`, which forgets the hits of the last frame.
pub fn strike_bulks() -> ScheduleConfigs<ScheduleSystem> {
    (
        strike::<MookTruck>,
        strike::<Terrorcopter>,
        strike::<MookTank>,
        strike::<AlarmEntity>,
        strike::<WallOfGunsTurret>,
        strike::<MookMech>,
        strike::<AlienSandwormBoss>,
        strike::<MammothTankBoss>,
        strike::<FinalBoss>,
    )
        .chain()
}

/// Every strike hurts everything in its box once, and the hero learns of it.
fn strike<T: Bulk>(
    mut fb: PlayerFeedback,
    strikes: Query<(&Bullet, &Transform, &StrikeBox)>,
    mut bulks: Query<(Entity, &mut T, &Transform, Option<&WormCall>)>,
) {
    // A strike lives for a frame, also while the picture stands still.
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    for (bullet, strike_tf, strike) in &strikes {
        let at = strike_tf.translation.truncate();
        for (target, mut bulk, tf, call) in &mut bulks {
            let shell = bulk.shell(tf.translation.truncate());
            if !shell.is_some_and(|shell| shell.touches(at, strike.half))
                || call.is_some_and(WormCall::is_out_of_reach)
            {
                continue;
            }
            let max_hp = *bulk.hp();
            bulk.hurt(bullet.def.damage.max(1));
            if bulk.bleeds() {
                let vel = Vec2::new(0.0, 75.0);
                emit_vfx(&mut fb.vfx, VfxEvent::BloodDrop { pos: at, vel });
            } else {
                emit_sfx(&mut fb.sfx, Sfx::TileBreakStone);
                emit_vfx(&mut fb.vfx, VfxEvent::BarrelSparks { pos: at });
            }
            if let Some(strikes) = fb.strikes.as_deref_mut() {
                strikes.hits.push(strike.hit(target, at, max_hp));
            }
        }
    }
}
