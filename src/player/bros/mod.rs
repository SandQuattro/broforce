//! Dedicated modules for bros with deep, self-contained mechanics.

mod dispatch;
mod melee;
mod strikes;

pub mod anderbro;
pub mod ash;
pub mod boondock;
pub mod brade;
pub mod bro_caesar;
pub mod bro_lee;
pub mod bro_max;
pub mod brobocop;
pub mod broc_snipes;
pub mod brochete;
pub mod brocketeer;
pub mod brodator;
pub mod broddock;
pub mod brodell;
pub mod broden;
pub mod brofessional;
pub mod broffy;
pub mod brohard;
pub mod broheart;
pub mod broinblack;
pub mod brolander;
pub mod brominator;
pub mod brommando;
pub mod bronan;
pub mod broney_ross;
pub mod broniversal;
pub mod bronnar_jensen;
pub mod broracus;
pub mod burt_brommer;
pub mod cherry;
pub mod demolition_bro;
pub mod desperabro;
pub mod dirty_brory;
pub mod double_bro_seven;
pub mod dredd;
pub mod electric_zap;
pub mod flame_wall;
pub mod ground_wave;
pub mod indiana;
pub mod lee_broxmas;
pub mod macbrover;
pub mod punch;
pub mod rambro;
pub mod return_zone;
pub mod ripbro;
pub mod seth_brondle;
pub mod snake;
pub mod tank_bro;
pub mod tank_bro_tank;
pub mod the_brode;
pub mod time_bro;
pub mod toll_broad;
pub mod trent_broser;
pub mod van_damme_kick;
pub mod xebro;

pub(crate) use dispatch::{
    body_look, can_duck, can_grab_ladder, can_wall_climb, can_wall_jump, climbs_while_locked,
    gun_look, input_locked, intercept_death, run_dead, run_frame, run_movement, run_primary,
    run_special, stat_scale, uses_broc_deflect, uses_knife,
};
pub(crate) use melee::{cancel_melee, end_spent_melee, melee_running, start_melee, tick_melee};
pub(crate) use strikes::{
    BodyLook, BroCtx, GunLook, Motion, blow_doodads, blow_doodads_at, damage_ground_range,
    damage_single_cell,
};
pub use strikes::{
    BroGrenadeQuery, BroShotQuery, ShockWaveState, ShotOutcome, StrikeBox, StrikeHit, StrikeHits,
    damage_ground, spares_doodads, spawn_strike, strike_wall,
};
