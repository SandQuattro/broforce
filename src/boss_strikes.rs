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
    AlienSandwormBoss, MammothTankBoss, MechState, MookMech, SandwormPhase, WallOfGunsTurret,
    strike_boss_tank, strike_rail_boss,
};
use crate::enemies::Terrorcopter;
use crate::final_bosses::{FinalBoss, FinalBossKind};
use crate::player::{Bullet, PlayerFeedback, StrikeBox};
use crate::vehicles::trucks::MookTruck;
use crate::vfx::{VfxEvent, emit_vfx};

/// `Tank.Damage` / `Mech.Damage` / `TankWeapon.Damage` anti-burst window (`0.096 s`):
/// repeated hits within this window cap at `1` damage (`3` for melee).
pub const TANK_DAMAGE_COOLDOWN: f32 = 0.096;

/// Applies `Tank.Damage` / `Mech.Damage` anti-burst damage throttling.
pub fn apply_tank_damage(hp: &mut i32, cooldown: &mut f32, damage: i32, melee: bool) {
    if damage <= 0 {
        return;
    }
    let applied = if *cooldown > 0.0 {
        let cap = if melee { 3 } else { 1 };
        damage.min(cap)
    } else {
        *cooldown = TANK_DAMAGE_COOLDOWN;
        damage
    };
    *hp -= applied;
}

/// Scales single-player boss HP for 2..=4 player co-op matching
/// `Mookopter.Start` / `TankBig.Start` / `AlienMinibossSandWorm.Start` (`0.33`)
/// and `SatanMiniboss.Start` (`0.20`).
pub fn scale_coop_hp(base: i32, players: usize, per_extra_player: f32) -> i32 {
    if players <= 1 {
        base
    } else {
        (base as f32 * (1.0 + (players - 1) as f32 * per_extra_player)) as i32
    }
}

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

    fn hurt_melee(&mut self, damage: i32) {
        self.hurt(damage);
    }
}

fn plate(center: Vec2, x: f32, y: f32) -> Shell {
    Shell {
        center,
        half: Vec2::new(x, y),
        round: 0.0,
    }
}

impl Bulk for Terrorcopter {
    fn shell(&self, center: Vec2) -> Option<Shell> {
        // `Mookopter.Start`: `width = 20f; height = 25f;`.
        (!self.dead).then(|| plate(center, 20.0, 25.0))
    }

    fn hp(&mut self) -> &mut i32 {
        &mut self.hp
    }

    fn wake(&mut self) {
        self.alerted = true;
    }

    fn hurt(&mut self, damage: i32) {
        apply_tank_damage(&mut self.hp, &mut self.damage_cooldown, damage, false);
        self.wake();
    }

    fn hurt_melee(&mut self, damage: i32) {
        apply_tank_damage(&mut self.hp, &mut self.damage_cooldown, damage, true);
        self.wake();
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

    fn hurt(&mut self, damage: i32) {
        apply_tank_damage(&mut self.hp, &mut self.damage_cooldown, damage, false);
        self.wake();
    }

    fn hurt_melee(&mut self, damage: i32) {
        apply_tank_damage(&mut self.hp, &mut self.damage_cooldown, damage, true);
        self.wake();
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
            FinalBossKind::AlienQueen | FinalBossKind::MegaSatan
        )
    }

    fn hurt(&mut self, damage: i32) {
        match self.kind {
            FinalBossKind::GoliathMech | FinalBossKind::MammothKopter => {
                apply_tank_damage(&mut self.hp, &mut self.damage_cooldown, damage, false);
            }
            // `BossSlugFace.Damage`: `notReceivedDamageThisFrame` caps at 1 hit/frame.
            FinalBossKind::AlienQueen => {
                if !self.damaged_this_frame {
                    self.damaged_this_frame = true;
                    self.hp -= damage;
                }
            }
            FinalBossKind::MegaSatan => {
                self.hp -= damage;
            }
        }
        self.wake();
    }

    fn hurt_melee(&mut self, damage: i32) {
        match self.kind {
            FinalBossKind::GoliathMech | FinalBossKind::MammothKopter => {
                apply_tank_damage(&mut self.hp, &mut self.damage_cooldown, damage, true);
            }
            FinalBossKind::AlienQueen => {
                if !self.damaged_this_frame {
                    self.damaged_this_frame = true;
                    self.hp -= damage;
                }
            }
            FinalBossKind::MegaSatan => {
                self.hp -= damage;
            }
        }
        self.wake();
    }
}

/// Runs after `resolve_doodad_hits`, which forgets the hits of the last frame.
pub fn strike_bulks() -> ScheduleConfigs<ScheduleSystem> {
    (
        strike::<MookTruck>,
        strike::<Terrorcopter>,
        strike::<WallOfGunsTurret>,
        strike::<MookMech>,
        strike::<AlienSandwormBoss>,
        strike::<MammothTankBoss>,
        strike_boss_tank,
        strike_rail_boss,
        strike::<FinalBoss>,
    )
        .chain()
}

/// Every strike hurts everything in its box once, and the hero learns of it.
fn strike<T: Bulk>(
    mut fb: PlayerFeedback,
    strikes: Query<(&Bullet, &Transform, &StrikeBox)>,
    mut bulks: Query<(Entity, &mut T, &Transform)>,
) {
    // A strike lives for a frame, also while the picture stands still.
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    for (bullet, strike_tf, strike) in &strikes {
        let at = strike_tf.translation.truncate();
        for (target, mut bulk, tf) in &mut bulks {
            let shell = bulk.shell(tf.translation.truncate());
            if !shell.is_some_and(|shell| shell.touches(at, strike.half)) {
                continue;
            }
            let max_hp = *bulk.hp();
            bulk.hurt_melee(bullet.def.damage.max(1));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tank_damage_throttles_bursts_and_caps_melee_like_tank_cs() {
        let mut hp = 100;
        let mut cd = 0.0;
        // Rocket direct hit (25) + simultaneous explosion (25) -> 25 + 1 = 26, not 50.
        apply_tank_damage(&mut hp, &mut cd, 25, false);
        assert_eq!(hp, 75);
        assert!((cd - TANK_DAMAGE_COOLDOWN).abs() < 1e-6);
        apply_tank_damage(&mut hp, &mut cd, 25, false);
        assert_eq!(hp, 74);

        // Melee within 0.096 s window caps at 3.
        apply_tank_damage(&mut hp, &mut cd, 12, true);
        assert_eq!(hp, 71);

        // After 0.096 s cools down, next hit deals full damage again.
        cd = (cd - 0.1).max(0.0);
        apply_tank_damage(&mut hp, &mut cd, 25, false);
        assert_eq!(hp, 46);
    }

    #[test]
    fn alien_queen_takes_at_most_one_hit_per_frame_like_boss_slug_face() {
        let mut queen = FinalBoss {
            kind: FinalBossKind::AlienQueen,
            hp: 450,
            max_hp: 450,
            phase2: false,
            dead: false,
            alerted: false,
            home: Vec2::ZERO,
            vel: Vec2::ZERO,
            facing: -1.0,
            attack_timer: 1.0,
            attack_cycle: 0,
            anim_timer: 0.0,
            hp_bar_spawned: false,
            death_blasts: 14,
            death_timer: 0.0,
            damage_cooldown: 0.0,
            damaged_this_frame: false,
        };
        // 6 pellets in a single frame only apply the first hit.
        for _ in 0..6 {
            queen.hurt(10);
        }
        assert_eq!(queen.hp, 440);
        // Next frame resets `damaged_this_frame`.
        queen.damaged_this_frame = false;
        queen.hurt(10);
        assert_eq!(queen.hp, 430);
    }

    #[test]
    fn coop_boss_hp_scaling_matches_original_multipliers() {
        // Mookopter (100), MammothTank (350), AlienSandworm (150) use +33%/extra player.
        assert_eq!(scale_coop_hp(100, 1, 0.33), 100);
        assert_eq!(scale_coop_hp(100, 2, 0.33), 133);
        assert_eq!(scale_coop_hp(100, 3, 0.33), 166);
        assert_eq!(scale_coop_hp(100, 4, 0.33), 199);
        assert_eq!(scale_coop_hp(350, 2, 0.33), 465);
        assert_eq!(scale_coop_hp(150, 2, 0.33), 199);
        // SatanMiniboss (300) uses +20%/extra player.
        assert_eq!(scale_coop_hp(300, 1, 0.20), 300);
        assert_eq!(scale_coop_hp(300, 2, 0.20), 360);
        assert_eq!(scale_coop_hp(300, 4, 0.20), 480);
    }
}
