//! Villager, follower AI, captive, switch, and reaction bubble state types.

use bevy::prelude::*;

use crate::coop::PlayerSlot;
use crate::doodads::DoodadSprites;
use crate::hanging::chance;
use crate::pathing::{Cell, Keys, PathAgent, Place, VILLAGER, cell_at, find_path};
use crate::player::Player;
use crate::terrain::TerrainGrid;

use super::spawn::spawn_villager;
use super::*;

#[derive(Component)]
pub struct Villager {
    pub(super) look: Look,
    pub(super) state: Player,
    pub(super) gun: Entity,
    pub(super) follower: Option<Follower>,
    pub(super) chute: Option<Entity>,
    /// `fallingTerminalSpeedTime`.
    pub(super) fall_time: f32,
    /// `blindTime` and `blindCounter`.
    pub(super) panic: f32,
    pub(super) star_clock: f32,
    pub(super) fire_delay: f32,
    pub(super) held_jump: bool,
    pub(super) has_killed: bool,
    pub(super) is_promoted: bool,
    /// The enemies may notice him.
    pub is_on_screen: bool,
    /// `Unit.health` (`1` for citizens/President, `4` for FBI agents).
    pub health: i32,
    /// `Citizen.becomeTerroristOnGunfire`: player shots/explosions can hurt and kill
    /// this citizen (President & Secret Service agents in `WM_Whitehouse`).
    pub killable_by_hero: bool,
    /// `Citizen.runRightAfterHighFive`: Bill Clinton runs right after a high-five.
    pub run_right_after_high_five: bool,
    pub high_fived: bool,
    pub(super) rolls: f32,
}

impl Villager {
    pub(super) fn new(person: usize, feet: Vec2, gun: Entity) -> Self {
        let look = Look {
            person,
            armed: false,
        };
        Self {
            look,
            state: Player::standing(feet),
            gun,
            follower: None,
            chute: None,
            fall_time: 0.0,
            panic: 0.0,
            star_clock: 0.0,
            fire_delay: FIRST_SHOT,
            held_jump: false,
            has_killed: false,
            is_promoted: false,
            is_on_screen: false,
            health: 1,
            killable_by_hero: false,
            run_right_after_high_five: false,
            high_fived: false,
            rolls: feet.x + feet.y,
        }
    }

    pub fn is_armed(&self) -> bool {
        self.look.armed
    }

    pub fn vel(&self) -> Vec2 {
        self.state.vel
    }

    #[cfg(test)]
    pub fn person(&self) -> usize {
        self.look.person
    }

    /// `ArmVillagerRPC`.
    pub(super) fn arm(&mut self) {
        self.look.armed = true;
        self.state.vel.y += HOP;
        self.state.grounded = false;
        let mut roll = || roll(&mut self.rolls);
        self.follower = Some(Follower::new(&mut roll));
    }
}

/// `Random.value`.
pub(super) fn roll(rolls: &mut f32) -> f32 {
    *rolls += 1.7;
    chance(*rolls)
}

/// `FollowerMinion`.
pub(super) struct Follower {
    pub(super) agent: PathAgent,
    pub(super) leader: Option<PlayerSlot>,
    /// `waitingForBroToCatchUp`.
    pub(super) waits: bool,
    pub(super) path_delay: f32,
    pub(super) move_delay: f32,
    pub(super) climb_time: f32,
    /// `maxDistanceFromLeader` and `broCatchupDistance`, in cells.
    pub(super) leash: u32,
    pub(super) near: u32,
}

/// A hero as his followers see him.
#[derive(Clone, Copy)]
pub(super) struct Leader {
    pub(super) slot: PlayerSlot,
    pub(super) feet: Vec2,
    pub(super) airborne: bool,
}

impl Follower {
    pub(super) fn new(roll: &mut impl FnMut() -> f32) -> Self {
        let delay = roll();
        Self {
            agent: PathAgent::new(VILLAGER),
            leader: None,
            waits: false,
            path_delay: delay,
            move_delay: delay,
            climb_time: 0.0,
            leash: 13 + (roll() * 7.0) as u32,
            near: 3 + (roll() * 3.0) as u32,
        }
    }

    /// `FollowerMinion.GetInput`. `goal` is the next checkpoint.
    pub(super) fn think(
        &mut self,
        grid: &TerrainGrid,
        place: &Place,
        leaders: &[Leader],
        goal: Option<Cell>,
        roll: &mut impl FnMut() -> f32,
        dt: f32,
    ) -> Keys {
        /// `FindLeader`.
        const FINDS_LEADER: f32 = 128.0;
        let mut keys = Keys::default();
        let own = leaders
            .iter()
            .find(|leader| self.leader == Some(leader.slot));
        let near = || {
            let gap = |leader: &Leader| (leader.feet - place.feet).abs();
            let close = leaders
                .iter()
                .filter(|leader| gap(leader).max_element() < FINDS_LEADER);
            close.min_by(|a, b| gap(a).length_squared().total_cmp(&gap(b).length_squared()))
        };
        let leader = own.or_else(near);
        self.leader = leader.map(|leader| leader.slot);
        let Some(leader) = leader else {
            return keys;
        };
        let here = place.cell_on(grid);
        let hero = cell_at(leader.feet);
        let apart = here.0.abs_diff(hero.0) + here.1.abs_diff(hero.1);
        self.path_delay -= dt;
        if !self.agent.has_way() && self.path_delay < 0.0 {
            if self.waits && apart < self.near {
                self.waits = false;
            } else if self.waits {
                if !leader.airborne {
                    let beside = hero.0 - (roll() * 2.0) as i32;
                    self.agent
                        .follow(find_path(grid, here, (beside, hero.1), VILLAGER));
                    // Without a way the original looks for one in every frame.
                    self.path_delay = 0.1;
                }
            } else if !place.airborne && !leader.airborne {
                if let Some((col, row)) = goal {
                    let beside = col - (roll() * 3.0) as i32;
                    self.agent
                        .follow(find_path(grid, here, (beside, row), VILLAGER));
                }
                self.path_delay = 0.1 + roll() * 2.0;
            }
        }
        if self.agent.has_way() {
            self.move_delay -= dt;
        }
        if self.agent.has_way() && self.move_delay < 0.0 {
            if !self.waits && apart > self.leash {
                self.waits = true;
                self.agent.follow(None);
                self.path_delay = 3.0 + (roll() * 3.0).floor();
            } else {
                keys = self.agent.steer(grid, place, dt);
                if self.agent.climbs() {
                    self.climb_time = 0.3;
                }
            }
            if self.waits && apart < self.near {
                self.waits = false;
                self.agent.follow(None);
                self.path_delay = 1.0 + roll();
            }
        }
        keys
    }

    /// Over the edge of a wall.
    pub(super) fn climb_on(&mut self, keys: &mut Keys, facing: f32, dt: f32) {
        if self.climb_time > 0.0 {
            self.climb_time -= dt;
            keys.up = true;
            keys.jump = true;
            keys.left |= facing < 0.0;
            keys.right |= facing > 0.0;
        }
    }
}

/// One who is tied up, hanged, or on a cross.
#[derive(Component)]
pub struct Captive {
    /// Where he stands after that, seen from here.
    pub(super) lands: Vec2,
    pub(super) bond: Bond,
}

pub(super) enum Bond {
    Stake,
    /// With the clock of the swinging.
    Rope(f32),
    Cross,
    /// `Torture DoodadCrucifix` (Jungle villager, `MAN` or `WOMAN`).
    Crucifix(usize),
}

/// `LookAtPLayer`: the head of one on a cross, with its sprite row.
#[derive(Component)]
pub struct Head(pub usize);

/// `MobileSwitch` of an owner who takes a gun.
#[derive(Component)]
pub struct Switch {
    /// Seen from the owner.
    pub(super) at: Vec2,
    pub(super) bubble: Entity,
    /// Time left after the press.
    pub(super) pressed: Option<f32>,
}

/// `ReactionBubble`.
#[derive(Component)]
pub struct Bubble {
    pub(super) course: &'static Course,
    /// None: it is hidden.
    pub(super) cell: Option<usize>,
    pub(super) clock: f32,
}

pub struct Course {
    pub(super) size: f32,
    /// `animatedRestFrame`, `restTime` and `animatedFinishFrame`.
    pub(super) rests_at: usize,
    pub(super) rest: f32,
    pub(super) ends_at: usize,
    /// `slowlyRise`; it is shown once, and at once.
    pub(super) rises: bool,
}

/// `Arm Villager Bubble`, and the bubble over an alarm switch.
pub static GUN: Course = Course {
    size: 32.0,
    rests_at: 14,
    rest: 0.2,
    ends_at: 20,
    rises: false,
};
/// `Ammo Full Bubble`.
pub static AMMO_FULL: Course = Course {
    size: 32.0,
    rests_at: 17,
    rest: 0.3,
    ends_at: 26,
    rises: false,
};
/// `Promoted Bubble` and `AmmoBonus`.
pub static RISING: Course = Course {
    size: 64.0,
    rests_at: 22,
    rest: 0.0,
    ends_at: 31,
    rises: true,
};

impl Bubble {
    pub fn is_hidden(&self) -> bool {
        self.cell.is_none()
    }

    /// `ShowBubble`.
    pub fn show(&mut self) {
        match self.cell {
            Some(cell) if cell < self.course.rests_at => {}
            Some(cell) if cell == self.course.rests_at => self.clock = -0.1,
            _ => (self.cell, self.clock) = (Some(0), 0.0),
        }
    }

    /// `GoAway`.
    pub(super) fn go_away(&mut self) {
        let rests_at = self.course.rests_at;
        if self.cell.is_some_and(|cell| cell <= rests_at) {
            (self.cell, self.clock) = (Some(rests_at + 1), 0.0);
        }
    }
}

impl Captive {
    /// `TorturedVillager.FreeVillagerRPC`. `at` is his place, `entity` is he.
    pub fn free(
        &self,
        commands: &mut Commands,
        sprites: &DoodadSprites,
        entity: Entity,
        at: Vec2,
        is_armed: bool,
    ) {
        commands.entity(entity).try_despawn();
        let person = match self.bond {
            Bond::Cross => DENIZEN,
            Bond::Crucifix(person) => person,
            _ if chance(at.x) < 0.5 => MAN,
            _ => WOMAN,
        };
        spawn_villager(commands, sprites, person, at + self.lands, is_armed);
    }
}
