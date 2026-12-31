//! Bro special types, timers, active buff/deflection updates, thrown grenades,
//! decoys, RC cars, teleport FX, and delayed/barrel explosions.

mod buffs;
mod grenades;
mod rc_and_fx;
mod release;
mod types;

pub use buffs::{update_special_buffs, update_special_retriggers};
pub(crate) use grenades::launch_out_of_wall;
pub use grenades::update_grenades;
pub use rc_and_fx::{
    update_barrel_explosions, update_delay_explosions, update_hologram_decoys, update_rc_cars,
    update_teleport_fx,
};
pub(super) use release::execute_special_release;
pub use types::{
    AcidExplosion, BARREL_DAMAGE, BOMBER_BLAST, BarrelExplosion, BroSpecialKind, ClusterChild,
    ClusterWaves, DelayExplosion, EnemyExplosion, Explosion, Flee, FreezePulse, GRENADE_FORCE,
    GRENADE_LIFT, Grenade, GrenadeBlast, HERO_MIDDLE, HologramDecoy, MissileHit, MolotovFire,
    NoisyExplosion, PIPE_BLAST, PanicPulse, PipeBlast, RemoteControlCar, TeleportFx, UnitBlast,
    WreckBlast, special_kind,
};
pub(crate) use types::{blow_up_grenade, emit_missile_hit, emit_panic, warn_of_grenade};
