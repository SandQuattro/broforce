//! The zone of Mr. Anderbro (`ProjectileReturnZone`): the shots of the enemies
//! hang in it, and then they fly back as shots of the hero
//! (`Projectile.ReverseProjectile`).

use bevy::audio::Volume;

use crate::assets::bro_audio;
use crate::audio::SoundBank;
use crate::bombardment;
use crate::coop::{Bros, PlayerSlot, slot_of};
use crate::doodads::{EnemyBullet, feet_of};
use crate::enemies::{EnemyRocket, MISSILE_SIZE, Seeking};
use crate::fireballs::{Fireball, sink};
use crate::flame_worm::enemy_step;
use crate::save::GameSettings;
use crate::vfx::{
    AnimatedVfx, DistortionWaves, VfxEvent, Z_VFX, emit_vfx, next_unit, spawn_zone_end,
};

use super::super::*;

/// `life` and `deathGrace`.
const LIFE: f32 = 1.75;
const GRACE: f32 = 2.1;
/// `radius`: half the side of a square.
const RADIUS: f32 = 32.0;
/// The end of its sounds in `deathGrace`, and that of the rings.
const CRY: f32 = 1.0;
const LAST_RING: f32 = 0.3;
const VOLUME: f32 = 0.6;

/// `ExplosionPuffGreenSuckBig` and `ExplosionPuffRedSuckBig`.
const RING_RATE: f32 = 0.15;
const RING_SIZE: f32 = 80.0;
const RING_FRAMES: usize = 17;
const RING_FRAME: f32 = 0.033;
const GREEN: Color = Color::srgba(0.0, 0.6103, 0.0, 0.5176);
const RED: Color = Color::srgba(0.6103, 0.0, 0.0, 0.5098);
const Z_RING: f32 = Z_VFX + 0.5;

#[derive(Debug, Clone)]
pub struct ReturnZone {
    owner: PlayerSlot,
    pub at: Vec2,
    pub life: f32,
    /// Time up to its end, which begins after its life.
    grace: f32,
    ring: f32,
    has_cried: bool,
    hum: Option<Entity>,
}

impl ReturnZone {
    pub fn new(owner: PlayerSlot, feet: Vec2, facing: f32) -> Self {
        Self {
            owner,
            at: Self::place(feet, facing),
            life: LIFE,
            grace: GRACE,
            ring: 0.0,
            has_cried: false,
            hum: None,
        }
    }

    /// It is a child of the hero, who mirrors it.
    fn place(feet: Vec2, facing: f32) -> Vec2 {
        feet + Vec2::new(10.0 * facing.signum(), 7.0)
    }

    /// `Nebro.ReleaseSpecial`.
    pub fn shorten(&mut self) {
        self.life = (self.life - 1.0).clamp(0.01, LIFE);
    }

    fn age(&mut self, dt: f32, hero_is_dead: bool) {
        if hero_is_dead {
            self.life = 0.0;
            self.grace = self.grace.min(CRY);
        }
        if self.life > 0.0 {
            self.life = (self.life - dt).max(0.0);
        } else {
            self.grace -= dt;
        }
    }

    /// The zones of all players.
    pub fn all<'a>(players: impl Iterator<Item = &'a ActiveSpecialBuffs>) -> Vec<Self> {
        players.flat_map(|b| &b.return_zones).cloned().collect()
    }

    /// `ProjectileController.CheckReturnZone`.
    pub fn find(zones: &[Self], at: Vec2) -> Option<&Self> {
        let is_inside = |zone: &&Self| (zone.at - at).abs().max_element() < RADIUS;
        zones.iter().find(is_inside)
    }
}

/// The sound of a zone, which fades with it.
#[derive(Component)]
pub struct ZoneHum;

/// `ProjectileReturnZone.LateUpdate`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_return_zones(
    mut commands: Commands,
    time: Res<Time>,
    bros: Bros,
    (bank, settings): (Option<Res<SoundBank>>, Option<Res<GameSettings>>),
    mut distortion: Option<ResMut<DistortionWaves>>,
    mut fb: PlayerFeedback,
    heroes: Query<(
        &Player,
        &Transform,
        Option<&PlayerLife>,
        Option<&PlayerSlot>,
    )>,
    mut hums: Query<(Entity, Option<&mut AudioSink>), With<ZoneHum>>,
    (mut seed, mut rings): (Local<u32>, Local<u32>),
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let scale = settings.map_or(1.0, |settings| settings.volume_scale());
    for (hum, sink) in &mut hums {
        let mut zones = fb.all_buffs().flat_map(|b| &b.return_zones);
        let Some(zone) = zones.find(|zone| zone.hum == Some(hum)) else {
            commands.entity(hum).try_despawn();
            continue;
        };
        if let Some(mut sink) = sink {
            let volume = VOLUME - (CRY - zone.grace).max(0.0);
            sink.set_volume(Volume::Linear(volume.max(0.0) * scale));
        }
    }
    for (player, tf, life, slot) in &heroes {
        let slot = slot_of(slot);
        let Some(buffs) = fb.buffs_for_mut(slot.0) else {
            return;
        };
        let zones = &mut buffs.return_zones;
        // The zone goes away with him.
        if bros.def(slot).is_some_and(|def| def.id != 14) {
            zones.clear();
        }
        let volume = Volume::Linear(VOLUME * scale);
        let mut play = |clip: &[u16]| {
            let clip = bank.as_deref()?.clip(usize::from(clip[0]))?;
            let settings = PlaybackSettings::DESPAWN.with_volume(volume);
            Some(commands.spawn((AudioPlayer::new(clip), settings)).id())
        };
        let (mut new_rings, mut new_hums) = (vec![], vec![]);
        zones.retain_mut(|zone| {
            zone.at = ReturnZone::place(feet_of(tf, SPRITE_OFFSET_Y), player.facing);
            zone.age(dt, life.is_some_and(|life| life.dead));
            if zone.hum.is_none() {
                zone.hum = play(bro_audio::WORLD_RETURN_ZONE);
                new_hums.extend(zone.hum);
            }
            if zone.grace <= CRY && !zone.has_cried {
                zone.has_cried = true;
                play(bro_audio::WORLD_RETURN_ZONE_END);
            }
            zone.ring -= dt;
            if zone.ring <= 0.0 && (zone.life > 0.0 || zone.grace > LAST_RING) {
                zone.ring += RING_RATE;
                new_rings.push((zone.at, if zone.life > 0.0 { GREEN } else { RED }));
                if let Some(waves) = distortion.as_deref_mut() {
                    let aside = Vec2::new(next_unit(&mut seed), next_unit(&mut seed)) * 48.0 - 24.0;
                    waves.spawn_pinch(zone.at + aside);
                }
            }
            let goes_on = zone.grace > 0.0;
            if !goes_on && let Some(waves) = distortion.as_deref_mut() {
                spawn_zone_end(waves, zone.at);
            }
            goes_on
        });
        for hum in new_hums {
            commands.entity(hum).insert(ZoneHum);
        }
        let image = (bros.sprites(slot)).and_then(|sprites| sprites.alt_special.clone());
        let image = image.unwrap_or_default();
        for (at, color) in new_rings {
            *rings = (*rings + 1) % 1000;
            commands.spawn((
                AnimatedVfx {
                    frame_w: RING_SIZE,
                    frame_h: RING_SIZE,
                    start_frame: 0,
                    frames: RING_FRAMES,
                    frame_time: RING_FRAME,
                    delay: 0.0,
                    elapsed: 0.0,
                    vel: Vec2::ZERO,
                },
                Sprite {
                    image: image.clone(),
                    rect: Some(Rect::from_corners(Vec2::ZERO, Vec2::splat(RING_SIZE))),
                    custom_size: Some(Vec2::splat(RING_SIZE)),
                    color,
                    ..default()
                },
                Transform::from_translation(at.extend(Z_RING + *rings as f32 * 1e-4)),
            ));
        }
    }
}

/// `heldDelay`, `reverseXI`, and `reverseYI`.
#[derive(Debug, Clone)]
pub struct Reversal {
    back: Vec2,
    delay: f32,
    /// Whose zone holds it.
    holder: Option<PlayerSlot>,
}

impl Reversal {
    /// `chance` from 0 to 1 stands for `Random`.
    pub fn new(back: Vec2, zone: &ReturnZone, chance: f32) -> Self {
        Self {
            back,
            delay: chance * 0.333,
            holder: (zone.life > 0.0).then_some(zone.owner),
        }
    }

    /// `IsHeldByZone`.
    pub fn hangs(&mut self, zones: &[ReturnZone], dt: f32) -> bool {
        self.delay -= dt;
        // Only the last of the zones of a player can be alive.
        let holds = |owner: &PlayerSlot| {
            let mut zones = zones.iter().filter(|zone| zone.owner == *owner);
            zones.any(|zone| zone.life > 0.0)
        };
        self.holder = self.holder.filter(holds);
        self.holder.is_some() || self.delay > 0.0
    }

    /// `RunReversing`.
    pub fn steer(&self, vel: Vec2, hangs: bool, rate: f32, dt: f32) -> Vec2 {
        if hangs {
            vel.lerp(Vec2::ZERO, 12.0 * dt)
        } else {
            vel.lerp(self.back, rate * dt)
        }
    }
}

/// What a caught shot was.
pub enum Shot {
    Bullet,
    Missile(Option<Seeking>),
    Fire {
        /// `flameRate`.
        trail: f32,
        /// `dropAfterTime` of the fire that falls.
        drops_in: Option<f32>,
    },
}

/// A [`Bullet`] of the hero that an enemy has fired.
#[derive(Component)]
pub struct Returned {
    turn: Reversal,
    shot: Shot,
    trail: f32,
}

impl Returned {
    fn fly(&mut self, bullet: &mut Bullet, at: Vec2, zones: &[ReturnZone], dt: f32) {
        let hangs = self.turn.hangs(zones, dt);
        if let Shot::Missile(Some(seek)) = &mut self.shot {
            // `RocketSeeking.RunProjectile`.
            if !hangs {
                seek.look(dt, at, None);
            }
            let (speed, full) = (bullet.vel.length(), self.turn.back.length());
            let goal = if hangs { 0.0 } else { full };
            bullet.vel = seek.turn(dt) * speed.lerp(goal, 8.0 * dt);
        } else {
            bullet.vel = self.turn.steer(bullet.vel, hangs, 9.0, dt);
        }
        if let Shot::Fire {
            drops_in: Some(wait),
            ..
        } = &mut self.shot
        {
            *wait -= dt;
            if *wait <= 0.0 {
                bullet.vel = sink(bullet.vel, dt);
            }
        }
        bullet.life += dt * if hangs { 1.5 } else { 0.5 };
        // It passes the enemies while it hangs.
        bullet.hit_cooldown = if hangs { 1.0 } else { 0.0 };
    }

    /// `SetRotation` of the shots that turn on their way.
    fn pose(&self, vel: Vec2, sprite: &Sprite, tf: &mut Transform) {
        let looks_left = match self.shot {
            Shot::Bullet => return,
            Shot::Missile(_) => true,
            Shot::Fire { .. } => false,
        };
        let nose = if sprite.flip_x == looks_left {
            vel
        } else {
            -vel
        };
        tf.rotation = Quat::from_rotation_z(nose.to_angle());
    }

    fn leave_trail(&mut self, at: Vec2, vel: Vec2, dt: f32) -> Option<VfxEvent> {
        let (period, puff) = match self.shot {
            Shot::Bullet => return None,
            Shot::Missile(_) => {
                let pos = at - Vec2::new(vel.x.signum() * 8.0, 0.0);
                (0.0334, VfxEvent::RocketSmoke { pos })
            }
            Shot::Fire { trail, .. } => (trail, VfxEvent::FlamePuff { pos: at }),
        };
        self.trail += dt;
        let is_due = self.trail > period;
        if is_due {
            self.trail -= period;
        }
        is_due.then_some(puff)
    }
}

/// `Projectile.CheckReturnZones` and `RunReversing`. [`update_bullets`] moves
/// the returned shots.
#[allow(clippy::type_complexity)]
pub fn turn_shots(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut shots: Query<
        (
            Entity,
            Option<&EnemyBullet>,
            Option<&EnemyRocket>,
            Option<&Fireball>,
            &Transform,
            &mut Sprite,
        ),
        Or<(With<EnemyBullet>, With<EnemyRocket>, With<Fireball>)>,
    >,
    mut turned: Query<
        (&mut Returned, &mut Bullet, &Sprite, &mut Transform),
        (
            Without<EnemyBullet>,
            Without<EnemyRocket>,
            Without<Fireball>,
        ),
    >,
    mut seed: Local<u32>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let zones = ReturnZone::all(fb.all_buffs());
    for (mut returned, mut bullet, sprite, mut tf) in &mut turned {
        let at = tf.translation.truncate();
        returned.fly(&mut bullet, at, &zones, dt);
        returned.pose(bullet.vel, sprite, &mut tf);
        if let Some(puff) = returned.leave_trail(at, bullet.vel, dt) {
            emit_vfx(&mut fb.vfx, puff);
        }
    }
    for (entity, bullet, rocket, fire, tf, mut sprite) in &mut shots {
        let at = tf.translation.truncate();
        let Some(zone) = ReturnZone::find(&zones, at) else {
            continue;
        };
        let (vel, shot, def) = if let Some(bullet) = bullet {
            // `friendlyMaterial`.
            sprite.custom_size = Some(Vec2::splat(16.0));
            (bullet.vel, Shot::Bullet, bullet_def(bullet.life))
        } else if let Some(rocket) = rocket.filter(|rocket| rocket.health > 0) {
            let mut seek = rocket.seek.clone();
            if let Some(seek) = &mut seek {
                seek.turn_away(at);
            }
            (rocket.vel, Shot::Missile(seek), missile_def(rocket))
        } else if let Some(fire) = fire {
            fire.returned(&mut commands.entity(entity))
        } else {
            // The hero has shot this missile down: it is his already.
            continue;
        };
        sprite.color = Color::WHITE;
        let returned = Returned {
            turn: Reversal::new(-vel, zone, next_unit(&mut seed)),
            shot,
            trail: 0.0,
        };
        let bullet = Bullet {
            vel: vel * 0.7,
            life: def.life + 0.6,
            anim_time: 0.0,
            def,
            pierce_left: 1,
            hit_cooldown: 1.0,
        };
        commands
            .entity(entity)
            .remove::<(EnemyBullet, EnemyRocket, Fireball)>()
            .insert((returned, bullet));
    }
}

/// `damageInternal` after `ReverseProjectile`.
pub fn returned_damage(damage: i32) -> i32 {
    damage * 2 + 12
}

/// `Bullet Mook`.
fn bullet_def(life: f32) -> bro_defs::ProjectileDef {
    bro_defs::ProjectileDef {
        damage: returned_damage(1),
        life,
        ..bro_defs::BROS[0].projectile
    }
}

/// `Rocket Mook Bazooka` or `Shell Bombardment`.
fn missile_def(rocket: &EnemyRocket) -> bro_defs::ProjectileDef {
    if rocket.is_shell {
        return bro_defs::ProjectileDef {
            class: "RocketBombardment",
            sprite: Some("biomes/interactive/heavy_shell.rgba"),
            frame_w: 32.0,
            frame_h: 32.0,
            frames: 1,
            draw_w: 32.0,
            draw_h: 32.0,
            damage: returned_damage(bombardment::DAMAGE),
            size: MISSILE_SIZE,
            explode_range: bombardment::RANGE,
            ..bullet_def(rocket.life)
        };
    }
    bro_defs::ProjectileDef {
        class: "RocketSeeking",
        sprite: Some("props/enemy_rocket.rgba"),
        frame_w: 32.0,
        frame_h: 16.0,
        frames: 4,
        draw_w: 32.0,
        draw_h: 16.0,
        damage: returned_damage(25),
        size: MISSILE_SIZE,
        explode_range: 30.0,
        ..bullet_def(rocket.life)
    }
}
