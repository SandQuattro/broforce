//! Barrels and propane tanks that burn, fly, and roll.

mod crates;
mod lit;
mod propane;
mod rolling;

pub use crates::update_explosive_crates;
#[cfg(test)]
pub use lit::BarrelWarning;
pub use lit::{flash_lit_barrels, update_lit_barrels};
pub use propane::{PropaneRocket, push_off_tanks, update_propane_rockets};
pub use rolling::update_rolling_barrels;
