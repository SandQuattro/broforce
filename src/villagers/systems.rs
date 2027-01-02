//! Villager runtime systems: arming (`arm_villagers`), damage/death
//! (`strike_villagers`, `kill_quietly`), follower AI & shooting (`run_villagers`),
//! stun stars (`star`), and reaction bubble updates (`run_bubbles`).

use bevy::ecs::message::MessageCursor;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{InputsMut, PlayerSlot, slot_of};
use crate::doodads::{
    Checkpoint, DoodadSprites, EnemyBullet, HeroPlace, Mook, MookExtra, MookKind, PureEvil, Stray,
    feet_of, fell_mook, frame_rect, nearest,
};
use crate::flame_worm::enemy_step;
use crate::footsteps::{Move, Walker, emit_tread};
use crate::gore;
use crate::hanging::chance;
use crate::idle::Idle;
use crate::parallax::ParallaxCamera;
use crate::pathing::{Cell, Keys, cell_at};
use crate::player::walker::{Gait, Ground, JUMP_TIME, MAX_FALL};
use crate::player::{
    Bullet, EnemyExplosion, Explosion, HERO_MIDDLE, Player, PlayerFeedback, SPRITE_OFFSET_Y,
    raycast_solid_terrain, spawn_primary_shot,
};
use crate::scenes::{Acting, Stance};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{AnimatedVfx, HARD_LANDING, PuffDrag, VfxEvent, emit_vfx, run_dust};

use super::spawn::spawn_bubble;
use super::types::{Bond, Bubble, Captive, Head, Leader, Switch, Villager, roll};
use super::*;

/// `PressHighFiveMelee` and `MobileSwitch`: the button hands over a gun before
/// it means a blow.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn arm_villagers(
    mut commands: Commands,
    time: Res<Time>,
    mut inputs: InputsMut,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    heroes: HeroPlace,
    mut switches: Query<(
        Entity,
        &mut Switch,
        &Transform,
        Option<&mut Villager>,
        Option<&Captive>,
    )>,
    mut high_fivers: Query<(&mut Villager, &Transform), Without<Switch>>,
    mut bubbles: Query<&mut Bubble>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let mut within_reach = Vec::new();
    for (owner, mut switch, tf, villager, captive) in &mut switches {
        let owner_at = tf.translation.truncate();
        let at = owner_at + switch.at;
        if let Some(left) = &mut switch.pressed {
            *left -= dt;
            if *left > 0.0 {
                continue;
            }
            emit_sfx(&mut fb.sfx, Sfx::VillagerArmed);
            if let Some(mut villager) = villager {
                villager.arm();
                commands.entity(switch.bubble).try_despawn();
                commands.entity(owner).remove::<Switch>();
            } else if let Some(captive) = captive {
                captive.free(&mut commands, &sprites, owner, owner_at, true);
            }
            continue;
        }
        for (slot, hero) in heroes.all() {
            let away = (hero - at).abs();
            if away.cmplt(BUBBLE_REACH).all()
                && let Ok(mut bubble) = bubbles.get_mut(switch.bubble)
            {
                bubble.show();
            }
            if away.cmplt(PRESS_REACH).all() {
                within_reach.push((slot, away.x, owner, at));
            }
        }
    }
    for (slot, hero) in heroes.all() {
        let Some(input) = inputs.of(slot).filter(|input| input.melee_just_pressed) else {
            continue;
        };
        let free = |&owner: &Entity| {
            let switch = switches.get(owner);
            switch.is_ok_and(|(_, switch, ..)| switch.pressed.is_none())
        };
        let nearest = within_reach
            .iter()
            .filter(|(of, _, owner, _)| *of == slot && free(owner))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some(&(.., owner, at)) = nearest
            && let Ok((_, mut switch, ..)) = switches.get_mut(owner)
        {
            input.melee_just_pressed = false;
            switch.pressed = Some(HAND_OVER);
            if let Ok(mut bubble) = bubbles.get_mut(switch.bubble) {
                bubble.go_away();
            }
            emit_sfx(&mut fb.sfx, Sfx::VillagerUsed);
            emit_vfx(&mut fb.vfx, VfxEvent::PuffRing { pos: at });
            continue;
        }
        // `Citizen.TryConnectHighFive`: high-fiving the President hops and makes him run right.
        for (mut villager, tf) in &mut high_fivers {
            if villager.run_right_after_high_five && !villager.high_fived {
                let feet = feet_of(tf, SPRITE_OFFSET_Y);
                if (hero - feet).abs().cmplt(PRESS_REACH).all() {
                    input.melee_just_pressed = false;
                    villager.high_fived = true;
                    villager.state.vel.y = 140.0;
                    villager.state.grounded = false;
                    fb.emit_voice(slot, Sfx::Cheer);
                    break;
                }
            }
        }
    }
}

/// What the enemies do to villagers and captives (`playerNum = 5`). Player
/// bullets and explosions also hurt `Citizen`s with `becomeTerroristOnGunfire`
/// (President & FBI agents in `WM_Whitehouse`).
#[allow(clippy::too_many_arguments)]
pub fn strike_villagers(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    mut blasts: MessageReader<EnemyExplosion>,
    mut hero_blast_cursor: Local<MessageCursor<Explosion>>,
    bullets: Query<(Entity, &EnemyBullet, &Transform), Without<Stray>>,
    hero_bullets: Query<(Entity, &Bullet, &Transform), Without<EnemyBullet>>,
    mut villagers: Query<(Entity, &mut Villager, &Transform)>,
    captives: Query<(Entity, &Captive, &Transform)>,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let blasts: Vec<EnemyExplosion> = blasts.read().copied().collect();
    let hero_blasts: Vec<Explosion> = fb
        .booms
        .as_deref()
        .map(|msgs| hero_blast_cursor.read(msgs).copied().collect())
        .unwrap_or_default();
    let mut spent = Vec::new();
    let mut spent_hero = Vec::new();
    // The blow and the damage of the first who strikes the body over `feet`.
    let mut struck = |feet: Vec2, by_hero: bool| {
        let middle = feet + BODY;
        for (bullet, shot, tf) in &bullets {
            let at = tf.translation.truncate();
            let nearest = at
                + (middle - at).clamp(Vec2::ZERO.min(shot.vel * dt), {
                    Vec2::ZERO.max(shot.vel * dt)
                });
            if !spent.contains(&bullet) && (nearest - middle).abs().cmple(BODY_HALF).all() {
                spent.push(bullet);
                return Some((shot.vel, 1, Some(nearest.y)));
            }
        }
        if by_hero {
            for (bullet, shot, tf) in &hero_bullets {
                let at = tf.translation.truncate();
                let nearest = at
                    + (middle - at).clamp(Vec2::ZERO.min(shot.vel * dt), {
                        Vec2::ZERO.max(shot.vel * dt)
                    });
                if !spent_hero.contains(&bullet) && (nearest - middle).abs().cmple(BODY_HALF).all()
                {
                    spent_hero.push(bullet);
                    return Some((shot.vel, shot.def.damage.max(1), Some(nearest.y)));
                }
            }
            if let Some(blast) = hero_blasts
                .iter()
                .find(|blast| blast.pos.distance(feet + HERO_MIDDLE) < blast.radius)
            {
                let away = if feet.x >= blast.pos.x { 1.0 } else { -1.0 };
                return Some((Vec2::new(away * 200.0, 220.0), blast.damage.max(1), None));
            }
        }
        let blast = blasts
            .iter()
            .find(|blast| blast.pos.distance(feet + HERO_MIDDLE) < blast.radius)?;
        let away = if feet.x >= blast.pos.x { 1.0 } else { -1.0 };
        Some((Vec2::new(away * 200.0, 220.0), blast.damage, None))
    };
    for (entity, mut villager, tf) in &mut villagers {
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let kind = MookKind::Villager(villager.look);
        let Some((blow, damage, hole)) = struck(feet, villager.killable_by_hero) else {
            continue;
        };
        if let Some(y) = hole {
            gore::gush(&mut fb.vfx, kind, feet, y, blow);
        }
        villager.health -= damage;
        if villager.health <= 0 {
            kill(
                &mut commands,
                &mut fb,
                &sprites,
                entity,
                &villager,
                feet,
                blow,
                damage,
            );
        }
    }
    for (entity, captive, tf) in &captives {
        let at = tf.translation.truncate();
        if matches!(captive.bond, Bond::Stake) && struck(at - BODY, false).is_some() {
            captive.free(&mut commands, &sprites, entity, at, false);
        }
    }
    for bullet in spent.into_iter().chain(spent_hero) {
        commands.entity(bullet).try_despawn();
    }
}

#[allow(clippy::too_many_arguments)]
fn kill(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    sprites: &DoodadSprites,
    entity: Entity,
    villager: &Villager,
    feet: Vec2,
    blow: Vec2,
    damage: i32,
) {
    let kind = MookKind::Villager(villager.look);
    gore::bleed(&mut fb.vfx, kind, feet, gore::thrown_by(blow));
    emit_sfx(&mut fb.sfx, Sfx::VillagerDeath);
    let body = feet + Vec2::new(0.0, SPRITE_OFFSET_Y);
    let facing = villager.state.facing;
    fell_mook(
        commands,
        Some(sprites),
        body,
        blow,
        facing,
        kind,
        Some(1 - damage),
    );
    commands.entity(entity).try_despawn();
}

/// `Unit.QuietDeath`: turns a living villager silently into a lying corpse with no
/// scream, blood burst, or kill credit.
pub fn kill_quietly(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    entity: Entity,
    villager: &Villager,
    body: Vec2,
) {
    let kind = MookKind::Villager(villager.look);
    fell_mook(
        commands,
        sprites,
        body,
        Vec2::ZERO,
        villager.state.facing,
        kind,
        Some(0),
    );
    commands.entity(entity).try_despawn();
}

/// A bullet of this villager (`Projectile.firedBy`).
#[derive(Component)]
pub struct ShotBy(Entity);

/// `YouKilledMe`.
#[derive(SystemParam)]
pub struct Credit<'w, 's> {
    shots: Query<'w, 's, &'static ShotBy>,
    villagers: Query<'w, 's, &'static mut Villager>,
}

impl Credit<'_, '_> {
    pub fn give(&mut self, bullet: Entity) {
        if let Ok(&ShotBy(villager)) = self.shots.get(bullet)
            && let Ok(mut villager) = self.villagers.get_mut(villager)
        {
            villager.has_killed = true;
        }
    }
}

/// `VillagerAI`, `FollowerMinion` and `Villager.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_villagers(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    heroes: HeroPlace,
    players: Query<(Option<&PlayerSlot>, &Player)>,
    cameras: Query<&Transform, With<ParallaxCamera>>,
    checkpoints: Query<&Checkpoint>,
    foes: Query<(&Transform, Option<&MookExtra>), Or<(With<Mook>, With<PureEvil>)>>,
    mut villagers: Query<
        (
            Entity,
            &mut Villager,
            &mut Idle,
            Option<&mut Acting>,
            &mut Transform,
            &mut Sprite,
        ),
        (
            Without<Player>,
            Without<Mook>,
            Without<PureEvil>,
            Without<ParallaxCamera>,
        ),
    >,
    mut guns: Query<
        (&mut Transform, &mut Sprite, &mut Visibility),
        (
            Without<Villager>,
            Without<Player>,
            Without<Mook>,
            Without<PureEvil>,
            Without<ParallaxCamera>,
        ),
    >,
) {
    let (Some(dt), Some(sprites)) = (enemy_step(&fb, &time), sprites) else {
        return;
    };
    let platforms = fb.platforms.as_ref().map(|p| p.0.clone());
    let ground = Ground {
        grid: &grid,
        platforms: platforms.as_deref().unwrap_or_default(),
    };
    let leaders: Vec<Leader> = heroes
        .all()
        .filter_map(|(slot, feet)| {
            let (_, player) = players.iter().find(|(of, _)| slot_of(*of) == slot)?;
            Some(Leader {
                slot,
                feet,
                airborne: player.place(feet).airborne,
            })
        })
        .collect();
    let view = cameras.single().ok();
    let foes: Vec<Vec2> = foes
        .iter()
        .map(|(tf, extra)| feet_of(tf, extra.map_or(SPRITE_OFFSET_Y, |e| e.kind.frame_dims().2)))
        .collect();
    for (entity, mut villager, mut idle, acting, mut tf, mut sprite) in &mut villagers {
        let villager = &mut *villager;
        let feet = feet_of(&tf, SPRITE_OFFSET_Y);
        let is_seen = |margin: Vec2| {
            view.is_none_or(|camera| {
                let away = (feet - camera.translation.truncate()).abs();
                away.cmple(view_half(camera) + margin).all()
            })
        };
        villager.is_on_screen = is_seen(NOTICED_MARGIN);
        let is_still = !villager.state.place(feet).airborne;
        if is_still && acting.is_none() && !is_seen(ACTIVE_MARGIN) {
            continue;
        }

        let place = villager.state.place(feet);
        let deed = acting.and_then(|mut acting| {
            let stance = Stance {
                feet,
                facing: villager.state.facing,
                grounded: place.grounded,
                half_width: None,
            };
            let deed = acting.step(&grid, stance, dt);
            if deed.is_none() {
                commands.entity(entity).remove::<Acting>();
            }
            deed
        });
        if let Some(seconds) = deed.and_then(|deed| deed.panics) {
            if villager.panic <= 0.0 {
                emit_sfx(&mut fb.sfx, Sfx::VillagerPanic);
            }
            villager.panic = villager.panic.max(seconds);
        }
        let mut roll = || roll(&mut villager.rolls);
        let mut keys = Keys::default();
        let mut foe = None;
        if let Some(follower) = &mut villager.follower {
            let goal = next_checkpoint(&checkpoints, feet);
            keys = follower.think(&grid, &place, &leaders, goal, &mut roll, dt);
            let facing = villager.state.facing;
            if follower.leader.is_some() {
                follower.climb_on(&mut keys, facing, dt);
                foe = foe_in_sight(&grid, &foes, feet, facing);
            }
            if let Some(side) = foe {
                keys.turn(if side == facing { 0.0 } else { side });
                follower.move_delay = 0.1 + roll() * 1.3;
            }
        } else if villager.high_fived && villager.run_right_after_high_five {
            keys.turn(1.0);
        } else if let Some(deed) = deed {
            idle.forget();
            keys.turn(deed.side);
        } else if place.grounded {
            let facing = &mut villager.state.facing;
            let now = time.elapsed_secs();
            keys.turn(idle.step(dt, now, &grid, MookKind::Regular, feet, facing));
        }

        keys.leaps = keys.jump && !villager.held_jump;
        villager.held_jump = keys.jump;
        let gait = Gait {
            speed: 80.0,
            jump: match villager.look.person {
                DENIZEN => 260.0,
                MAN | WOMAN => 180.0,
                _ => 200.0,
            },
            jump_time: JUMP_TIME,
            max_fall: if villager.chute.is_some() {
                CHUTE_FALL
            } else {
                MAX_FALL
            },
            climbs_walls: true,
        };
        let before = villager.state.clone();
        let falls_to_death = villager.fall_time > DEADLY_FALL;
        let next = villager.state.walk(ground, feet, &keys, &gait, dt);
        let state = &villager.state;
        villager.fall_time = if state.vel.y <= MAX_FALL {
            villager.fall_time + dt
        } else {
            0.0
        };
        if state.grounded
            && let Some(chute) = villager.chute.take()
        {
            commands.entity(chute).try_despawn();
        }
        if next.y < OUT_OF_MAP {
            commands.entity(entity).try_despawn();
            continue;
        }
        if falls_to_death && state.grounded {
            kill(
                &mut commands,
                &mut fb,
                &sprites,
                entity,
                villager,
                next,
                Vec2::new(0.0, 450.0),
                5,
            );
            continue;
        }
        if state.wall_dir == 0 && keys.side() != 0.0 && state.vel.x == 0.0 {
            idle.give_up();
        }
        let who = Walker::Unit(MookKind::Villager(villager.look));
        for what in state.moves_since(&before, &keys) {
            if what == Move::Step {
                emit_vfx(&mut fb.vfx, run_dust(next, state.facing, false));
            }
            emit_tread(&mut fb.treads, who, what, next);
        }
        if state.grounded && !before.grounded && before.vel.y < -HARD_LANDING {
            emit_vfx(&mut fb.vfx, VfxEvent::HardLanding { feet: next, who });
        }

        if villager.panic > 0.0 {
            villager.star_clock += dt;
            if villager.star_clock > 0.1 {
                villager.star_clock -= 0.5;
                let star = star(&sprites, [roll(), roll()], HEIGHT, SPRITE_OFFSET_Y);
                commands.entity(entity).with_child(star);
            }
            villager.panic -= dt;
            if villager.panic <= 0.0 {
                villager.state.vel.x = 0.0;
            }
        }

        villager.fire_delay -= dt;
        if foe.is_none() {
            villager.state.fire_counter = 0.0;
        } else if villager.fire_delay <= 0.0 {
            villager.state.fire_counter += dt;
        }
        if villager.state.fire_counter >= SHOT_TIME {
            villager.state.fire_counter -= SHOT_TIME;
            villager.state.gun_frame = 3;
            villager.state.gun_counter = 0.0;
            let spread = roll() * 40.0 - 20.0;
            shoot(
                &mut commands,
                &mut fb,
                &sprites,
                entity,
                villager,
                next,
                spread,
            );
        }
        if villager.has_killed && !villager.is_promoted {
            villager.is_promoted = true;
            emit_sfx(&mut fb.sfx, Sfx::VillagerPromoted);
            let image = sprites.villagers.promoted.clone();
            let bottom = (next + Vec2::new(0.0, 8.0)).extend(Z_BUBBLE);
            spawn_bubble(&mut commands, image, &RISING, bottom);
        }

        let state = &villager.state;
        (tf.translation.x, tf.translation.y) = (next.x, next.y + SPRITE_OFFSET_Y);
        let (col, row) = state.body_cell(next);
        sprite.rect = Some(frame_rect(col, row, CELL));
        sprite.flip_x = state.facing < 0.0;
        let body = sprites.villagers.body(villager.look);
        if sprite.image != *body {
            sprite.image = body.clone();
        }
        let Ok((mut tf, mut sprite, mut visibility)) = guns.get_mut(villager.gun) else {
            continue;
        };
        let cell = state.gun_cell().filter(|_| villager.is_armed());
        visibility.set_if_neq(if cell.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let Some(((col, row), offset)) = cell {
            sprite.rect = Some(frame_rect(col, row, CELL));
            sprite.flip_x = state.facing < 0.0;
            (tf.translation.x, tf.translation.y) = (offset.x * state.facing, offset.y);
            let gun = sprites
                .villagers
                .gun(villager.look.person, villager.is_promoted);
            if sprite.image != *gun {
                sprite.image = gun.clone();
            }
        }
    }
}

/// `EffectsController.CreateShrapnelBlindStar` over the head of its owner with this
/// `height`. His picture is `offset_y` over his feet.
pub(crate) fn star(
    sprites: &DoodadSprites,
    [kind, side]: [f32; 2],
    height: f32,
    offset_y: f32,
) -> impl Bundle + use<> {
    let over_feet = 6.0 + height * 1.4;
    let kind = ((kind * STAR_FRAMES.len() as f32) as usize).min(STAR_FRAMES.len() - 1);
    let sprite = Sprite {
        image: sprites.villagers.stars[kind].clone(),
        rect: Some(frame_rect(0, 0, CELL)),
        ..default()
    };
    let puff = AnimatedVfx {
        frame_w: CELL,
        frame_h: CELL,
        start_frame: 0,
        frames: STAR_FRAMES[kind],
        frame_time: 0.033,
        delay: 0.0,
        elapsed: 0.0,
        vel: Vec2::new(0.0, 20.0),
    };
    let place = Vec2::new(side * 2.0 - 1.0, over_feet - offset_y);
    let place = Transform::from_translation(place.extend(0.01));
    (puff, PuffDrag, sprite, place)
}

/// `Map.GetNearestCheckPointToRight`.
fn next_checkpoint(checkpoints: &Query<&Checkpoint>, feet: Vec2) -> Option<Cell> {
    let ahead = checkpoints
        .iter()
        .filter(|cp| !cp.activated && cp.cell.x > feet.x - 32.0)
        .map(|cp| cp.cell);
    let away = |at: &Vec2| (at.x - feet.x).abs() + (at.y + 6.0 - feet.y).abs();
    let nearest = ahead.min_by(|a, b| away(a).total_cmp(&away(b)))?;
    Some(cell_at(nearest))
}

/// `CanSeeEnemy`: the side of the nearest one.
fn foe_in_sight(grid: &TerrainGrid, foes: &[Vec2], feet: Vec2, facing: f32) -> Option<f32> {
    let sight = Rect::from_center_half_size(
        feet + Vec2::new(facing * 32.0, 0.5),
        Vec2::new(64.0 + 8.0, 8.0),
    );
    let eye = Vec2::new(0.0, 4.0);
    let mut seen: Vec<Vec2> = foes
        .iter()
        .copied()
        .filter(|&at| sight.contains(at))
        .collect();
    seen.sort_by(|a, b| a.distance(feet).total_cmp(&b.distance(feet)));
    let is_open = |foe: &Vec2| {
        let way = *foe - feet;
        raycast_solid_terrain(grid, feet + eye, way, way.length()).is_none()
    };
    let foe = seen.into_iter().find(is_open)?;
    Some(if foe.x > feet.x { 1.0 } else { -1.0 })
}

/// `UseFire`.
fn shoot(
    commands: &mut Commands,
    fb: &mut PlayerFeedback,
    sprites: &DoodadSprites,
    entity: Entity,
    villager: &Villager,
    feet: Vec2,
    spread: f32,
) {
    let facing = villager.state.facing;
    let muzzle = feet + MUZZLE * Vec2::new(facing, 1.0);
    let mut shot = bro_defs::BROS[0].projectile;
    let sheets = &sprites.villagers;
    // The denizen has the voice of Rambro and never gets better bullets.
    let is_denizen = villager.look.person == DENIZEN;
    let (image, damage, sfx) = match (villager.is_promoted, is_denizen) {
        (false, false) => (&sheets.bullet, DAMAGE, Sfx::VillagerShot),
        (false, true) => (&sheets.bullet, DAMAGE, Sfx::VillagerUpgradedShot),
        (true, true) => (&sheets.bullet, DAMAGE, Sfx::DenizenUpgradedShot),
        (true, false) => {
            let image = &sheets.upgraded_bullet;
            (image, UPGRADED_DAMAGE, Sfx::VillagerUpgradedShot)
        }
    };
    shot.damage = damage;
    let bullet = spawn_primary_shot(
        commands,
        muzzle,
        Vec2::new(facing * SHOT_SPEED, spread),
        shot,
        1,
        Some(image.clone()),
        Color::WHITE,
        facing < 0.0,
    );
    commands.entity(bullet).insert(ShotBy(entity));
    emit_sfx(&mut fb.sfx, sfx);
    let pos = muzzle;
    emit_vfx(&mut fb.vfx, VfxEvent::MuzzleFlash { pos, facing });
}

/// `ReactionBubble.Update`, the swinging of the hanged one, `LookAtPLayerFlipX`
/// of those who are tied up, and `LookAtPLayer`.
#[allow(clippy::type_complexity)]
pub fn run_bubbles(
    mut commands: Commands,
    time: Res<Time>,
    fb: PlayerFeedback,
    heroes: HeroPlace,
    mut bubbles: Query<
        (
            Entity,
            &mut Bubble,
            &mut Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        (Without<Player>, Without<Captive>, Without<Head>),
    >,
    mut captives: Query<(&mut Captive, &Transform, &mut Sprite), (Without<Bubble>, Without<Head>)>,
    mut heads: Query<(&ChildOf, &Head, &mut Sprite)>,
) {
    /// `rangeX` and `rangeY`.
    const LOOKS_FOR_HERO: Vec2 = Vec2::new(80.0, 32.0);
    const BUBBLE_FRAME: f32 = 0.0334;
    const SWING_FRAME: f32 = 0.1;
    const SWING_CELLS: f32 = 4.0;

    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    for (entity, mut bubble, mut tf, mut sprite, mut visibility) in &mut bubbles {
        let course = bubble.course;
        if let Some(cell) = bubble.cell {
            bubble.clock += dt;
            if bubble.clock > BUBBLE_FRAME {
                bubble.clock -= BUBBLE_FRAME;
                bubble.cell = Some(cell + 1).filter(|&cell| cell < course.ends_at);
                if course.rises {
                    tf.translation.y += 1.0;
                }
                if bubble.cell == Some(course.rests_at) {
                    bubble.clock -= course.rest;
                }
            }
        }
        if let Some(cell) = bubble.cell {
            sprite.rect = Some(frame_rect(cell, 0, course.size));
            visibility.set_if_neq(Visibility::Inherited);
        } else if course.rises {
            commands.entity(entity).try_despawn();
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
    let heroes = heroes.all_feet();
    for (mut captive, tf, mut sprite) in &mut captives {
        let at = tf.translation.truncate();
        if let Bond::Rope(clock) = &mut captive.bond {
            // Below zero he hangs still.
            *clock += dt;
            if *clock >= SWING_FRAME * SWING_CELLS {
                *clock = -5.0 - 5.0 * chance(at.x + time.elapsed_secs());
            }
            let cell = (clock.max(0.0) / SWING_FRAME) as usize;
            sprite.rect = Some(frame_rect(cell, 0, CELL));
        } else if matches!(captive.bond, Bond::Stake)
            && let Some(way) = nearest(heroes.iter().copied(), at).map(|hero| hero - at)
            && way.abs().cmplt(LOOKS_FOR_HERO).all()
        {
            sprite.flip_x = way.x < 0.0;
        }
    }
    for (owner, head, mut sprite) in &mut heads {
        let Ok((_, tf, _)) = captives.get(owner.parent()) else {
            continue;
        };
        let Some(hero) = nearest(heroes.iter().copied(), tf.translation.truncate()) else {
            continue;
        };
        let way = (hero.x - tf.translation.x) / LOOKS_FOR_HERO.x;
        let edges = [-0.6, -0.2, 0.2, 0.6];
        let cell = edges.iter().filter(|&&edge| way > edge).count();
        sprite.rect = Some(frame_rect(cell, head.0, HEAD));
    }
}
