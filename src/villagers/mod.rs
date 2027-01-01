//! `Villager`: the people of the City. One who gets a gun follows the hero
//! (`FollowerMinion`). `TorturedVillager`: those who are tied up or hanged.

mod spawn;
mod systems;
mod types;

use bevy::prelude::*;

use crate::doodads::{Z_DOODAD, Z_ENEMY};

pub use spawn::{
    crucify, crucify_villager, drop_villager, free_prisoners, place_captive, place_villager,
    spawn_bubble,
};
pub(crate) use systems::star;
pub use systems::{
    Credit, arm_villagers, kill_quietly, run_bubbles, run_villagers, strike_villagers,
};
#[cfg(test)]
pub use types::Head;
pub use types::{AMMO_FULL, Bubble, Captive, GUN, RISING, Villager};

/// In front of the enemies and behind the hero.
pub(super) const Z_VILLAGER: f32 = Z_ENEMY + 2.5;
pub(super) const Z_CAPTIVE: f32 = Z_DOODAD + 0.33;
pub const Z_BUBBLE: f32 = -76.5;
pub(super) const CELL: f32 = 32.0;
/// `maxFallSpeed` under a parachute.
pub(super) const CHUTE_FALL: f32 = -48.0;
/// The cell of a `Head`.
pub(super) const HEAD: f32 = 8.0;
/// `height`.
pub(super) const HEIGHT: f32 = 8.0;

/// `HitUnits`: the middle and the half size of his body.
pub(super) const BODY: Vec2 = Vec2::new(0.0, 6.0);
pub(super) const BODY_HALF: Vec2 = Vec2::new(8.0, 9.0);
/// The hero is hit by a blast at this height and distance.
/// `FallDamage`: a fall at the full speed for longer than this.
pub(super) const DEADLY_FALL: f32 = 0.2;
pub(super) const OUT_OF_MAP: f32 = -64.0;

/// `fireDelay`, `fireRate`, and `UseFire`.
pub(super) const FIRST_SHOT: f32 = 0.15;
pub(super) const SHOT_TIME: f32 = 0.333;
pub(super) const SHOT_SPEED: f32 = 400.0;
pub(super) const MUZZLE: Vec2 = Vec2::new(10.0, 8.0);
/// `projectile` and `upgradedProjectile`.
pub(super) const DAMAGE: i32 = 1;
pub(super) const UPGRADED_DAMAGE: i32 = 3;
/// `ArmVillagerRPC`.
pub(super) const HOP: f32 = 150.0;

/// `DisableWhenOffCamera`: how far outside of the screen he stops.
pub const ACTIVE_MARGIN: Vec2 = Vec2::new(160.0, 128.0);
/// `Map.CanSeeNPCEnemyUnit`: how far outside the enemies notice him.
pub(super) const NOTICED_MARGIN: Vec2 = Vec2::new(80.0, 64.0);

/// `MobileSwitch`: the reach of the button and of the bubble, and `delay`.
pub(super) const PRESS_REACH: Vec2 = Vec2::new(16.0, 24.0);
pub(super) const BUBBLE_REACH: Vec2 = Vec2::splat(20.0);
pub(super) const HAND_OVER: f32 = 0.25;

/// `villager1` of the City from variation 2 on, the two of its
/// `TorturedVillager`, the `Denizen1` of Hell, and the 10 citizens/President/FBI
/// agents of `Themeholder America`.
pub(super) const PEOPLE: [&str; 19] = [
    "1",
    "3",
    "6",
    "7",
    "8",
    "9",
    "_man",
    "_woman",
    "_denizen",
    "america_citizen_1",
    "america_citizen_2",
    "america_citizen_3",
    "america_citizen_4",
    "america_citizen_5",
    "america_citizen_6",
    "america_citizen_7",
    "america_citizen_8",
    "america_president",
    "america_agent",
];
/// The pictures of `stunnedStars1Prefab` and the other two.
pub(super) const STAR_FRAMES: [usize; 3] = [21, 21, 18];
pub(super) const MAN: usize = 6;
pub(super) const WOMAN: usize = 7;
pub(super) const DENIZEN: usize = 8;
pub(super) const AMERICA_CITIZEN_0: usize = 9;
pub const AMERICA_PRESIDENT: usize = 17;
pub const AMERICA_AGENT: usize = 18;

/// His sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub(super) person: usize,
    pub(super) armed: bool,
}

#[derive(Clone, Default)]
pub struct VillagerSprites {
    pub(super) people: [Person; PEOPLE.len()],
    pub(super) upgraded_gun: Handle<Image>,
    pub(super) bullet: Handle<Image>,
    pub(super) upgraded_bullet: Handle<Image>,
    pub(super) tied: Handle<Image>,
    pub(super) hanged: Handle<Image>,
    pub(super) crucified: Handle<Image>,
    pub(super) heads: Handle<Image>,
    pub(super) villager_crucified: Handle<Image>,
    pub(super) villager_heads: Handle<Image>,
    pub(super) bubble: Handle<Image>,
    pub(super) promoted: Handle<Image>,
    pub(super) stars: [Handle<Image>; STAR_FRAMES.len()],
}

#[derive(Clone, Default)]
pub(super) struct Person {
    pub(super) armed: Handle<Image>,
    pub(super) unarmed: Handle<Image>,
    pub(super) gun: Handle<Image>,
}

impl VillagerSprites {
    /// Loads `stun_stars` unconditionally (used for stunned enemies on any level)
    /// and only the villager/captive sheets actually needed by the current level.
    pub fn load_filtered(
        mut load: impl FnMut(&str) -> Handle<Image>,
        city_and_hell: bool,
        america: bool,
        captives: bool,
    ) -> Self {
        let any_people = city_and_hell || america;
        let bullet = if any_people {
            load("proj/0.rgba")
        } else {
            Handle::default()
        };
        let mut load = |name: &str| load(&format!("biomes/interactive/{name}.rgba"));
        let gun = if any_people {
            load("villager_gun")
        } else {
            Handle::default()
        };
        let people = PEOPLE.map(|name| {
            if name.starts_with("america_") {
                if !america {
                    return Person::default();
                }
                let sheet = load(name);
                let gun_sheet = if name == "america_agent" {
                    load("america_agent_gun")
                } else {
                    gun.clone()
                };
                Person {
                    armed: sheet.clone(),
                    unarmed: sheet,
                    gun: gun_sheet,
                }
            } else {
                if !city_and_hell {
                    return Person::default();
                }
                Person {
                    armed: load(&format!("villager{name}_armed")),
                    unarmed: load(&format!("villager{name}_unarmed")),
                    gun: match name {
                        "_man" | "_woman" => gun.clone(),
                        _ => load(&format!("villager{name}_gun")),
                    },
                }
            }
        });
        Self {
            people,
            upgraded_gun: if any_people {
                load("villager_gun_upgraded")
            } else {
                Handle::default()
            },
            bullet,
            upgraded_bullet: if any_people {
                load("villager_bullet_upgraded")
            } else {
                Handle::default()
            },
            tied: if captives {
                load("beehive")
            } else {
                Handle::default()
            },
            hanged: if captives {
                load("villager_hanging")
            } else {
                Handle::default()
            },
            crucified: if captives {
                load("denizen_tied")
            } else {
                Handle::default()
            },
            heads: if captives || city_and_hell {
                load("denizen_heads")
            } else {
                Handle::default()
            },
            villager_crucified: if captives {
                load("villager_crucified")
            } else {
                Handle::default()
            },
            villager_heads: if captives || city_and_hell {
                load("villager_heads")
            } else {
                Handle::default()
            },
            bubble: if any_people || captives {
                load("villager_bubble")
            } else {
                Handle::default()
            },
            promoted: if any_people || captives {
                load("promoted_bubble")
            } else {
                Handle::default()
            },
            stars: ["1", "2", "3"].map(|kind| load(&format!("stun_stars{kind}"))),
        }
    }

    pub fn body(&self, look: Look) -> &Handle<Image> {
        let person = &self.people[look.person];
        if look.armed {
            &person.armed
        } else {
            &person.unarmed
        }
    }

    pub(super) fn gun(&self, person: usize, is_promoted: bool) -> &Handle<Image> {
        if is_promoted && (MAN..=WOMAN).contains(&person) {
            &self.upgraded_gun
        } else {
            &self.people[person].gun
        }
    }
}
