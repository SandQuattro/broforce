//! The bruiser and the alien brute, who charge at the hero.

use bevy::prelude::*;

use super::corpses::spawn_mook_corpse;
use super::mook_kinds::MookKind;
use super::mooks::{
    Mook, MookExtra, ground_friction, stomps, stride, trigger_suicide_detonation, unit_in_reach,
    wall_ahead,
};
use super::{DoodadSprites, feet_of};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::gore;
use crate::hearing::{TURNS_AFTER, side_of};
use crate::parallax::{ParallaxCamera, TILE};
use crate::terrain::TerrainGrid;

/// `SteelBlock` in the raw terrain.
const STEEL: u8 = 13;

/// `halfWidth` of the `AlienBrute`: he keeps this distance from walls.
pub(super) const BRUTE_HALF_WIDTH: f32 = 24.0;
const BRUTE_CHARGE_SPEED: f32 = 160.0;
/// `attackRangeX` and `attackRangeY`, measured from 6 px behind him and 16 px
/// above his feet.
const BRUTE_REACH: Vec2 = Vec2::new(190.0, 64.0);

/// What an `AlienBrute` does after the first sight of a hero (`AlienBruteAI`):
/// he walks after the hero, charges straight ahead once the hero is in front of
/// him, skids to a halt, and stands for a while.
#[derive(Default, Debug, Clone)]
pub struct BruteHunt {
    pub on: bool,
    /// Time left of standing still, and the point he turns to after it.
    pub rest: f32,
    pub(super) look_at: Option<f32>,
    /// How long he stands still after that.
    looks_for: f32,
    /// Where he walks, and the time he has been held up by a wall.
    goal: Option<f32>,
    held_up: f32,
    /// Time left of the charge and its age.
    pub(super) charge: f32,
    charge_age: f32,
    pub(super) skidding: bool,
    pub(super) skid_dust: f32,
    /// Frames of the rise and of the fall since he left the ground.
    pub(super) air_frames: [i32; 2],
    /// Frames left of the crouch after a hard landing.
    pub(super) crouch: i32,
    /// For [`update_brute_charges`]: a shake of the camera (`SortOfFollow.Shake`)
    /// and a landing that breaks the ground.
    pub(super) shake: f32,
    pub(super) slam: bool,
}

impl BruteHunt {
    /// `PolymorphicAI.StopAllActions` and a wait.
    pub(super) fn halt(&mut self, rest: f32) {
        *self = Self {
            on: self.on,
            rest,
            shake: self.shake,
            ..default()
        };
    }

    /// `PolymorphicAI.HearSound` with a sound behind him.
    pub fn turn_to(&mut self, x: f32, looks_for: f32) {
        if self.look_at.is_none() {
            self.halt(TURNS_AFTER);
            (self.look_at, self.looks_for) = (Some(x), looks_for);
        }
    }

    /// `AlienBrute.RunFiring` after `damageDelay`.
    pub(super) fn hurts(&self) -> bool {
        self.charge > 0.0 && self.charge_age > 0.3
    }

    /// Chooses what to do and returns the direction to walk or to run in.
    /// `chance` is a random number from 0 to 1.
    pub(super) fn think(
        &mut self,
        grid: &TerrainGrid,
        mook: &mut Mook,
        feet: Vec2,
        prey: Option<Vec2>,
        chance: f32,
        dt: f32,
    ) -> f32 {
        // `PolymorphicAI.GetInput`: no steps in the air.
        let steps = f32::from(u8::from(mook.grounded));
        // `AlienBruteAI.IsEnemyNearbyInAttackRange`: he needs no line of sight.
        let in_reach = |mook: &Mook| {
            prey.filter(|prey| {
                let ahead = (prey.x - feet.x) * mook.facing + 6.0;
                let above = prey.y - feet.y - 16.0;
                mook.grounded
                    && (0.0..=BRUTE_REACH.x).contains(&ahead)
                    && above.abs() <= BRUTE_REACH.y
            })
        };
        if self.charge > 0.0 {
            self.charge -= dt;
            self.charge_age += dt;
            if in_reach(mook).is_some() {
                self.charge = self.charge.max(0.125);
            }
            if self.charge > 0.0 {
                return mook.facing * steps;
            }
            self.rest = 0.75 + 0.75 * chance;
            if mook.vel.x.abs() > 10.0 {
                self.skidding = true;
                mook.vel.x = 66.0 * mook.facing;
            }
        }
        if self.rest > 0.0 {
            self.rest -= dt;
            if self.rest > 0.0 {
                return 0.0;
            }
            if let Some(x) = self.look_at.take() {
                mook.facing = side_of(x, feet.x);
                self.rest = std::mem::take(&mut self.looks_for);
                if self.rest > 0.0 {
                    return 0.0;
                }
            }
        }
        let Some(prey) = prey else {
            // `PolymorphicAI.TryForgetPlayer`.
            *self = Self::default();
            return 0.0;
        };
        // `PolymorphicAI.IsBlockedForward`.
        let blocked = |dir: f32| {
            let from = feet + Vec2::new(0.0, 6.0);
            wall_ahead(grid, from, dir, BRUTE_HALF_WIDTH + 2.0).is_some()
        };
        if let Some(goal) = self.goal {
            let dir = (goal - feet.x).signum();
            if blocked(dir) {
                self.held_up += dt;
            }
            if (goal - feet.x).abs() >= BRUTE_HALF_WIDTH && self.held_up <= 0.3 {
                mook.facing = dir;
                return dir * steps;
            }
            self.goal = None;
            self.held_up = 0.0;
        }
        // `AlienBruteAI.DoAlertedThink`.
        if let Some(prey) = in_reach(mook) {
            let way = (prey.x - feet.x).abs() + 60.0 * (0.5 + chance);
            self.charge = (way / BRUTE_CHARGE_SPEED).clamp(0.3, 1.5);
            self.charge_age = 0.0;
            self.look_at = Some(prey.x);
            return mook.facing;
        }
        let towards = if blocked(mook.facing) {
            chance - 0.5
        } else {
            prey.x - feet.x
        };
        mook.facing = towards.signum();
        self.goal = Some(((feet.x / TILE).round() + 3.0 * mook.facing) * TILE);
        mook.facing * steps
    }

    /// The speed in the next frame (`AlienBrute.AddSpeedLeft` and `Update`).
    pub(super) fn pace(&mut self, mook: &Mook, dir: f32, walk: f32, dt: f32) -> f32 {
        if !mook.grounded {
            return mook.vel.x;
        }
        if self.skidding {
            // `skidToHaltDecel`.
            let left = (mook.vel.x.abs() - 100.0 * dt).max(0.0);
            self.skidding = left > 0.0;
            return left * mook.vel.x.signum();
        }
        if dir == 0.0 {
            return ground_friction(mook.vel.x, dt);
        }
        let speed = if self.charge > 0.0 {
            BRUTE_CHARGE_SPEED
        } else if stomps(mook.frame) {
            0.0
        } else {
            walk
        };
        stride(stride(mook.vel.x, dir, speed, dt), dir, speed, dt)
    }

    /// Time per frame and the body cell.
    pub(super) fn pose(&self, mook: &Mook, walks: bool) -> (f32, (usize, usize)) {
        let frame = mook.frame.max(0);
        let (rate, col, row) = if !mook.grounded {
            // `AlienBrute.AnimateActualJumpingFrames`.
            let [rise, fall] = self.air_frames;
            let col = match fall {
                _ if mook.vel.y > 50.0 => rise.min(5),
                0..3 => 6 + fall,
                _ => 9 + fall % 3,
            };
            (0.0334, col, 2)
        } else if self.skidding {
            (0.0333, 12, 2)
        } else if self.charge > 0.0 {
            (0.0333, frame % 7, 5)
        } else if walks {
            (if stomps(frame) { 0.05 } else { 0.0333 }, frame % 20, 1)
        } else if self.crouch > 0 {
            (0.0667, 18 - self.crouch, 2)
        } else {
            (0.0667, 0, 0)
        };
        (rate, (col as usize, row))
    }
}

/// The blow of a charging brute: 7 px around a point in front of him.
pub(super) fn brute_strikes(brute_feet: Vec2, side: f32, feet: Vec2, size: Vec2) -> bool {
    let point = brute_feet + Vec2::new(16.0 * side, 6.0);
    unit_in_reach(point, Vec2::splat(7.0), feet, size)
}

/// Damage of one enemy to another. A dead one flies off with `force`. Returns
/// his body.
#[allow(clippy::too_many_arguments)]
pub(crate) fn batter_mook(
    commands: &mut Commands,
    fb: &mut crate::player::PlayerFeedback,
    enemy_booms: &mut Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sprites: Option<&DoodadSprites>,
    (victim, mook, ex, tf): (Entity, &mut Mook, &mut MookExtra, &Transform),
    damage: i32,
    force: Vec2,
) -> Option<Entity> {
    let pos = tf.translation.truncate();
    ex.hp -= damage;
    let dies = ex.hp <= 0;
    emit_sfx(&mut fb.sfx, Sfx::GibSplat);
    if !dies {
        return None;
    }
    let feet = feet_of(tf, ex.kind.frame_dims().2);
    let who = Victim::of(Some(ex));
    gore::bleed(&mut fb.vfx, ex.kind, feet, force);
    mook.alive = false;
    if let Some(para) = ex.parachute.take() {
        commands.entity(para).try_despawn();
    }
    commands.entity(victim).try_despawn();
    commands.entity(mook.gun).try_despawn();
    if who.headless && ex.kind == MookKind::Jetpack {
        trigger_suicide_detonation(
            commands,
            who,
            feet,
            &mut fb.booms,
            enemy_booms,
            &mut fb.sfx,
            &mut fb.vfx,
        );
        None
    } else {
        emit_sfx(&mut fb.sfx, ex.kind.voice(Sfx::MookDeath));
        spawn_mook_corpse(commands, sprites, pos, force, mook.facing, who, Some(ex.hp))
    }
}

/// What an `AlienBrute` runs into (`AlienBrute.Update` and `RunFiring`): the
/// wall in front of him breaks, a steel one throws him back, and an enemy in
/// his way takes 20 damage. [`update_mooks`] sees to the hero.
pub fn update_brute_charges(
    mut commands: Commands,
    mut grid: ResMut<TerrainGrid>,
    mut fb: crate::player::PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    camera: Query<&Transform, (With<ParallaxCamera>, Without<Mook>)>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let mut charges = vec![];
    let mut slams = vec![];
    for (entity, mut mook, mut ex, tf) in &mut mooks {
        if !mook.alive || ex.kind != MookKind::AlienBrute {
            continue;
        }
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        let mut blows = vec![];
        if std::mem::take(&mut ex.brute.slam) {
            // `DamageGroundBelow`: 8 px around two points 11 px to the sides,
            // plus `Map.HitUnits(this, 15, Crush, 8f, X±4, Y+4, 0, -200)`.
            blows.extend([-17.0, -5.0, 5.0, 17.0].map(|x| {
                let under = ((feet + Vec2::new(x, -1.0)) / TILE).round();
                (under.x as i32, under.y as i32, 10)
            }));
            slams.push((entity, feet));
            crate::player::bros::blow_doodads(&mut fb, feet);
        }
        if ex.brute.charge > 0.0 && mook.grounded {
            let walls = [10.0, 23.0].map(|height| {
                let from = feet + Vec2::new(0.0, height);
                wall_ahead(&grid, from, mook.facing, BRUTE_HALF_WIDTH + 1.0)
            });
            let mut walls = walls.into_iter().flatten().peekable();
            if walls.peek().is_some() {
                ex.brute.shake = 0.5;
                crate::player::bros::blow_doodads(
                    &mut fb,
                    feet + Vec2::new(mook.facing * BRUTE_HALF_WIDTH, 8.0),
                );
            }
            for (col, row) in walls {
                blows.push((col, row, 15));
                if grid.raw(col, row) == STEEL {
                    daze_brute(&mut mook, &mut ex);
                }
            }
        }
        for (col, row, damage) in blows {
            crate::player::bros::damage_single_cell(
                &mut grid,
                &mut fb,
                col as usize,
                row as usize,
                Vec2::new(col as f32, row as f32) * TILE,
                damage,
            );
        }
        if ex.brute.hurts() {
            charges.push((entity, feet, mook.facing));
        }
        let shake = std::mem::take(&mut ex.brute.shake);
        if let Some(sh) = fb.shake.as_deref_mut()
            && let Ok(camera) = camera.single()
        {
            // `SortOfFollow.Shake` moves the camera by up to 6 px times the
            // shake, and less for a distant source.
            let away = (feet - camera.translation.truncate()).abs() / Vec2::new(250.0, 160.0);
            let near = (Vec2::splat(2.0) - away).clamp(Vec2::ZERO, Vec2::ONE);
            sh.trauma = sh.trauma.max((shake * near.x * near.y * 0.8).sqrt());
        }
    }
    for (brute, landing_feet) in slams {
        let victims: Vec<Entity> = mooks
            .iter()
            .filter_map(|(entity, mook, ex, tf)| {
                if entity == brute || !mook.alive {
                    return None;
                }
                let feet = feet_of(tf, ex.kind.frame_dims().2);
                let hit = [-4.0_f32, 4.0].iter().any(|&dx| {
                    unit_in_reach(
                        landing_feet + Vec2::new(dx, 4.0),
                        Vec2::splat(8.0),
                        feet,
                        ex.kind.unit_size(),
                    )
                });
                hit.then_some(entity)
            })
            .collect();
        for victim in victims {
            if let Ok((_, mut mook, mut ex, tf)) = mooks.get_mut(victim)
                && mook.alive
            {
                batter_mook(
                    &mut commands,
                    &mut fb,
                    &mut enemy_booms,
                    sprites.as_deref(),
                    (victim, &mut mook, &mut ex, tf),
                    15,
                    Vec2::new(0.0, -200.0),
                );
            }
        }
    }
    for (brute, from, side) in charges {
        let victim = mooks.iter().find(|(entity, mook, ex, tf)| {
            let feet = feet_of(tf, ex.kind.frame_dims().2);
            // `HeadCollision`, or his enemies.
            let is_struck = ex.kind == MookKind::AlienBrute || !ex.kind.is_enemy_of_mooks();
            let is_near = brute_strikes(from, side, feet, ex.kind.unit_size());
            *entity != brute && mook.alive && is_struck && is_near
        });
        let Some(victim) = victim.map(|(entity, ..)| entity) else {
            continue;
        };
        let Ok([(_, mut brute, mut hunt, _), (_, mut mook, mut ex, tf)]) =
            mooks.get_many_mut([brute, victim])
        else {
            continue;
        };
        if ex.kind == MookKind::AlienBrute {
            if mook.facing != side {
                daze_brute(&mut brute, &mut hunt);
                daze_brute(&mut mook, &mut ex);
            }
            continue;
        }
        batter_mook(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            (victim, &mut mook, &mut ex, tf),
            20,
            Vec2::new(side * BRUTE_CHARGE_SPEED, 120.0),
        );
    }
}

/// `AlienBrute.HeadCollision`: `blindTime` 1.2 s and a wait of 1.6 s.
fn daze_brute(brute: &mut Mook, ex: &mut MookExtra) {
    ex.brute.on = true;
    ex.brute.halt(1.6);
    ex.dazed = ex.dazed.max(1.2);
    brute.stun = brute.stun.max(1.2);
    brute.vel = Vec2::new(-70.0 * brute.facing, 50.0);
    brute.grounded = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blows::DoodadBlow;
    use crate::level::LevelData;

    #[test]
    fn brute_slam_crushes_units_under_him_and_emits_doodad_blow() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        let mut raw_terrain = vec![vec![0u8; 16]; 8];
        raw_terrain[0].fill(1);
        let level = LevelData {
            width: 16,
            height: 8,
            raw_back: vec![vec![0u8; 16]; 8],
            raw_terrain,
            ..Default::default()
        };
        app.insert_resource(TerrainGrid::from_level(&level));
        app.add_message::<DoodadBlow>();
        app.add_systems(Update, update_brute_charges);

        let brute_feet = Vec2::new(80.0, 8.0);
        let mut brute_extra = MookExtra {
            kind: MookKind::AlienBrute,
            hp: 40,
            ..Default::default()
        };
        brute_extra.brute.slam = true;
        app.world_mut().spawn((
            Mook {
                vel: Vec2::ZERO,
                facing: 1.0,
                grounded: true,
                alive: true,
                stun: 0.0,
                fire_timer: 0.0,
                fire_anim: 0.0,
                gun_frame: 0,
                frame: 0,
                frame_counter: 0.0,
                gun: Entity::PLACEHOLDER,
            },
            brute_extra,
            Transform::from_xyz(
                brute_feet.x,
                brute_feet.y + MookKind::AlienBrute.frame_dims().2,
                -90.0,
            ),
        ));

        let victim = app
            .world_mut()
            .spawn((
                Mook {
                    vel: Vec2::ZERO,
                    facing: -1.0,
                    grounded: true,
                    alive: true,
                    stun: 0.0,
                    fire_timer: 0.0,
                    fire_anim: 0.0,
                    gun_frame: 0,
                    frame: 0,
                    frame_counter: 0.0,
                    gun: Entity::PLACEHOLDER,
                },
                MookExtra {
                    kind: MookKind::Regular,
                    hp: 1,
                    ..Default::default()
                },
                Transform::from_xyz(brute_feet.x + 4.0, brute_feet.y + 15.0, -90.0),
            ))
            .id();

        app.update();
        assert!(
            app.world().get_entity(victim).is_err(),
            "AlienBrute hard landing must crush enemies under him"
        );
        assert!(
            !app.world().resource::<Messages<DoodadBlow>>().is_empty(),
            "AlienBrute slam must emit DoodadBlow to damage static doodads"
        );
    }
}
