use bevy::prelude::*;
use bevy::sprite::Anchor;

use crate::alien_war::Sides;
use crate::audio::{Sfx, emit_sfx};
use crate::climbers::{Climbing, Dangling, Hold, let_go};
use crate::coop::PlayerSlot;
use crate::dogs::Growing;
use crate::doodads::{HeroPlace, Mook, MookExtra, MookKind, ThrownMook, feet_of, means_one_of};
use crate::face_hugger::Leap;
use crate::flame_worm::enemy_step;
use crate::hanging::Strung;
use crate::idle::Idle;
use crate::parallax::ParallaxCamera;
use crate::pathing::{Keys, Place};
use crate::player::{ActiveSpecialBuffs, HologramDecoy, Player, PlayerFeedback};
use crate::scenes::{Acting, Order, Stance};
use crate::scout::{Errand, Led, is_distracted};
use crate::terrain::TerrainGrid;
use crate::vehicles::is_near;
use crate::villagers::{ACTIVE_MARGIN, Villager};
use crate::warlock::Lifted;

use super::{BITE_TIME, COMING_TIME, Climber, HALF_WIDTH, Me, Mind, Nature, Prey};

/// The aliens that climb: what they think, and how they move on walls and
/// ceilings. On their feet they move in [`crate::doodads::update_mooks`].
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_climbers(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    hero: HeroPlace,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    others: Query<
        (&Transform, Option<&Villager>),
        (Or<(With<HologramDecoy>, With<Villager>)>, Without<Mook>),
    >,
    lures: Query<
        (&Transform, &crate::ammo_box::AlienPheromoneLure),
        (Without<Mook>, Without<HologramDecoy>, Without<Villager>),
    >,
    sides: Option<Res<Sides>>,
    held: Query<(), Or<(With<ThrownMook>, With<Strung>, With<Lifted>)>>,
    mut aliens: Query<
        (
            Entity,
            (&mut Climber, &mut Led, &mut Idle),
            (&mut Mook, &mut MookExtra),
            (&mut Transform, &mut Sprite, &mut Anchor),
            Option<&mut Dangling>,
            Option<&mut Acting>,
            Has<Leap>,
        ),
        (
            Without<Growing>,
            Without<Player>,
            Without<HologramDecoy>,
            Without<Villager>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let is = |slot: PlayerSlot, what: fn(&ActiveSpecialBuffs) -> bool| {
        fb.buffs_for(slot.0).is_some_and(what)
    };
    let boarded = fb.extraction.as_deref().is_some_and(|e| e.is_boarded());
    let (mut prey, mut lost, mut others_feet) = (vec![], vec![], vec![]);
    for (slot, at) in hero.all() {
        if !boarded && !is(slot, |b| b.hides_player()) {
            prey.push(Prey { at, is_hero: true });
        }
        if is(slot, |b| {
            b.double_bro_seven.forget_mooks_pending || b.has_just_hid
        }) {
            lost.push(at);
        } else {
            others_feet.push(at);
        }
    }
    for (tf, villager) in &others {
        if villager.is_none_or(|villager| villager.is_on_screen) {
            prey.push(Prey {
                at: feet_of(tf, crate::player::SPRITE_OFFSET_Y),
                is_hero: false,
            });
        }
    }
    let soldiers = sides.as_deref().map_or(&[][..], |sides| &sides.soldiers);
    prey.extend(soldiers.iter().map(|soldier| Prey {
        at: soldier.feet,
        is_hero: false,
    }));
    let active_lures: Vec<Vec2> = lures
        .iter()
        .filter(|(_, lure)| lure.is_active())
        .map(|(tf, _)| tf.translation.truncate())
        .collect();
    prey.extend(active_lures.iter().map(|&at| Prey { at, is_hero: false }));
    let view = cameras.single().ok();
    for (alien, minds, body, look, mut grip, mut acting, leaps) in &mut aliens {
        let (mut climber, mut led, mut idle) = minds;
        let (mut mook, mut ex) = body;
        let (mut tf, mut sprite, mut anchor) = look;
        let kind = ex.kind;
        let Some(nature) = Nature::of(kind).filter(|_| mook.alive) else {
            continue;
        };
        let offset = kind.frame_dims().2;
        let mut feet = feet_of(&tf, offset);
        // `Map.AttractAliens` (`GrenaderAlienPheromones.cs:35`): draws nearby aliens
        // within `128 × 96` px around `lure + (0, 32)`.
        for &lure_pos in &active_lures {
            let center = lure_pos + Vec2::Y * crate::ammo_box::PHEROMONE_Y_OFFSET;
            let dx = (feet.x - center.x).abs();
            let dy = (feet.y + offset - center.y).abs();
            if dx < crate::ammo_box::PHEROMONE_X_RANGE && dy < crate::ammo_box::PHEROMONE_Y_RANGE {
                climber.become_alert(Prey {
                    at: lure_pos,
                    is_hero: false,
                });
            }
        }
        (led.keys, led.bites) = (None, false);
        let landed_with = led.landed_with.take();
        let is_held = held.contains(alien);
        let is_scripted = acting.is_some() || matches!(climber.mind, Mind::Comes(..));
        mook.grounded &= grip.is_none();
        let is_still = mook.grounded || grip.is_some();
        if is_still
            && !is_held
            && !is_scripted
            && view.is_some_and(|view| !is_near(view, feet, ACTIVE_MARGIN))
        {
            continue;
        }
        let hold = grip.as_deref().map(|grip| grip.hold);
        let falls = hold == Some(Hold::Roof) && kind != MookKind::AlienXenomorph;
        climber.feel(&mut mook, ex.hp, falls, dt);
        let forgets = match climber.prey {
            Prey { at, is_hero: true } => means_one_of(&lost, &others_feet, at),
            _ => !lost.is_empty(),
        };
        if forgets || ex.attracted || ex.lure.is_some() {
            climber.mind = Mind::Calm;
        }
        if let Some(fall_speed) = landed_with {
            climber.land(kind, fall_speed, &mut idle);
        }
        let is_upset = is_held || mook.stun > 0.0 || is_distracted(&ex);
        let rolls = kind == MookKind::AlienMelter
            && mook.grounded
            && (ex.suicide_armed || !climber.is_led());
        // `Launch` out of an egg.
        let is_launched = leaps && climber.is_calm();
        let mut keys = Keys::default();
        let mut led_by_scene = false;
        if is_upset {
            climber.pause();
        } else if matches!(climber.mind, Mind::Comes(..)) && acting.is_some() {
            // Wait for the active `Order::Path` errand (`Mind::Comes`) to reach its
            // waypoint or expire before advancing to the next scripted command
            // (`TestVanDammeAnim.CheckTriggerActionInput`).
            led_by_scene = false;
        } else if let Some(script) = acting.as_deref_mut() {
            led_by_scene = true;
            let me = Me {
                id: alien,
                grid: &grid,
                kind,
                feet,
                facing: mook.facing,
                place: Place {
                    feet,
                    grounded: mook.grounded,
                    airborne: !mook.grounded && hold != Some(Hold::Roof),
                    on_wall: matches!(hold, Some(Hold::Left | Hold::Right)),
                    on_roof: hold == Some(Hold::Roof),
                },
                hold,
                prey: &prey,
                nature,
            };
            match script.front() {
                None => {
                    commands.entity(alien).remove::<Acting>();
                    led_by_scene = false;
                }
                Some(Order::Path(goal)) => {
                    script.pop_front();
                    climber.mind = Mind::Comes(Errand::to(goal, me.nature.skills), COMING_TIME);
                    // `Mind::Comes` handles climbing to `goal` and noticing enemies on arrival.
                    if matches!(script.front(), None | Some(Order::Look)) {
                        commands.entity(alien).remove::<Acting>();
                    }
                    led_by_scene = false;
                }
                Some(Order::Alert) => {
                    script.pop_front();
                    if let Some(target) = me.nearest_hero(feet).or_else(|| me.notices()) {
                        climber.become_alert(target);
                    }
                    if script.is_empty() {
                        commands.entity(alien).remove::<Acting>();
                    }
                    led_by_scene = false;
                }
                Some(Order::Look) => {
                    script.pop_front();
                    if let Some(target) = me.notices() {
                        climber.alert(target);
                    }
                    if script.is_empty() {
                        commands.entity(alien).remove::<Acting>();
                    }
                    led_by_scene = false;
                }
                Some(_) => {
                    climber.pause();
                    let stance = Stance {
                        feet,
                        facing: mook.facing,
                        grounded: mook.grounded,
                        half_width: Some(HALF_WIDTH),
                    };
                    if let Some(deed) = script.step(&grid, stance, dt) {
                        keys.left = deed.side < 0.0;
                        keys.right = deed.side > 0.0;
                        if deed.side != 0.0 {
                            mook.facing = deed.side;
                        }
                    } else {
                        commands.entity(alien).remove::<Acting>();
                    }
                }
            }
        }
        if !led_by_scene && !is_upset {
            if rolls {
                // From here on [`crate::doodads::update_mooks`] leads it.
                match std::mem::replace(&mut climber.mind, Mind::Calm) {
                    Mind::Calm => {}
                    Mind::Drops => (ex.suicide_armed, ex.suicide_timer) = (true, 0.0),
                    _ => ex.roused = true,
                }
            } else if !is_launched {
                let me = Me {
                    id: alien,
                    grid: &grid,
                    kind,
                    feet,
                    facing: mook.facing,
                    place: Place {
                        feet,
                        grounded: mook.grounded,
                        airborne: !mook.grounded && hold != Some(Hold::Roof),
                        on_wall: matches!(hold, Some(Hold::Left | Hold::Right)),
                        on_roof: hold == Some(Hold::Roof),
                    },
                    hold,
                    prey: &prey,
                    nature,
                };
                let clock = (time.elapsed_secs(), dt);
                keys = climber.act(&me, &mut idle, &mut mook.facing, &mut fb, clock);
                if std::mem::take(&mut climber.winds_up) {
                    commands
                        .entity(alien)
                        .insert(Leap::wind_up(climber.prey.is_hero));
                    emit_sfx(&mut fb.sfx, Sfx::HuggerWindup);
                }
                led.gait.jump = if climber.strike > 0.0 {
                    me.nature.lunge
                } else {
                    me.nature.jump
                };
            }
        }
        led.bites = match climber.mind {
            Mind::Drops => true,
            _ => (0.0..BITE_TIME).contains(&climber.strike) && climber.strike > 0.0,
        };
        let is_calm = climber.is_calm() && !led_by_scene;
        led.hurries = !is_calm;
        if mook.grounded {
            let (calm, alerted, _) = kind.run_speeds();
            led.gait.speed = if is_calm { calm } else { alerted };
        }
        if !matches!(climber.mind, Mind::Calm) || led_by_scene {
            idle.forget();
            led.keys = (!is_upset).then_some(Keys {
                up: false,
                down: false,
                ..keys
            });
        }

        let can_climb = !leaps && climber.numb <= 0.0;
        let mut found = None;
        let grip = match grip.as_deref_mut() {
            Some(grip) => grip,
            None if !(can_climb && keys.climb) => continue,
            None => match Dangling::grip(&grid, &mut feet, mook.grounded, &keys) {
                Some(grip) => found.insert(grip),
                None => continue,
            },
        };
        let climbing = Climbing::of(kind, led.gait.speed);
        if can_climb && grip.climb(&grid, &climbing, &keys, &mut feet, &mut mook.vel, dt) {
            if grip.hold == Hold::Roof && keys.side() != 0.0 {
                mook.facing = keys.side();
            }
            grip.animate(kind, &keys, dt);
            grip.pose(kind, mook.facing, &mut tf, &mut sprite, &mut anchor);
            if let Some(grip) = found {
                commands.entity(alien).insert(grip);
            }
        } else {
            let_go(&grid, kind, &mut feet, &mut tf, &mut sprite, &mut anchor);
            mook.frame = 0;
            commands.entity(alien).remove::<Dangling>();
        }
        tf.translation.x = feet.x;
        tf.translation.y = feet.y + offset;
    }
}
