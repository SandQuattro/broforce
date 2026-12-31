//! Blood and body parts of the enemies (`EffectsController.CreateBloodParticles`,
//! `CreateBloodGushEffect` and `CreateGibs`).

use bevy::prelude::*;

use crate::assets::gib_prefabs::{
    BEEHIVE_GIBS, BIG_HEAD, BONE_GIBS, CROSS_GIBS, DOOR_LEAF_GIBS, EGG_GIBS, FACE_HUGGER_GIBS,
    GRENADIER_HEAD, GibPart, HEAVY_GIBS, HELICOPTER_GIBS, MEGA_DOG_GIBS, MOUTH_GIBS, OPEN_EGG_GIBS,
    OPEN_EGG_LEFT_GIBS, OPEN_EGG_RIGHT_GIBS, SAW_BLADE_GIBS, SOLDIER_GIBS, SOLDIER_HEAD,
    WORM_HEAD_GIBS, XENOMORPH_GIBS,
};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::boomer::Bursting;
use crate::doodads::{DoodadSprites, Dropped, EnemyClock, MookCorpse, MookKind, drop_another};
use crate::exit_portal::{BLOOD_WIND, ExitPortal, ROUND};
use crate::hanging::{cell_of, is_frozen};
use crate::stains::Side;
use crate::terrain::{TerrainGrid, collides_solid_centered, move_and_collide};
use crate::undead_bomber::Fuse;
use crate::vfx::{AnimatedVfx, Breakable, SLIME, VfxEvent, VfxSprites, emit_vfx, next_unit};

/// `gibThreshold`.
pub const BURSTS_BELOW: i32 = -10;
/// `BloodColor.Red`.
pub const RED: Color = Color::srgb(1.0, 0.0, 0.0);
/// `BloodBitRed`, `BloodBitGreen`, and `PoopBit` (`(117, 76, 36)`).
const RED_BIT: [f32; 3] = [0.718, 0.0, 0.0];
const GREEN_BIT: [f32; 3] = [0.486, 0.796, 0.169];
pub const SEWAGE_BIT: [f32; 3] = [117.0 / 255.0, 76.0 / 255.0, 36.0 / 255.0];
const SEWAGE: Color = Color::srgb(117.0 / 255.0, 76.0 / 255.0, 36.0 / 255.0);

/// Between the enemies and the hero.
const Z_PART: f32 = -92.0;
/// Behind the enemies.
const Z_DROP: f32 = -100.0;
/// Before everyone.
const Z_SPRAY: f32 = -76.0;

const PART_GRAVITY: f32 = 500.0;
const DROP_GRAVITY: f32 = 400.0;
const MAX_DROPS: usize = 1500;
/// `bloodTrailFrequency` of the big drops.
const TRAIL_TIME: f32 = 0.025;

impl MookKind {
    /// `bloodColor`.
    pub fn has_green_blood(self) -> bool {
        matches!(
            self,
            Self::AlienFaceHugger
                | Self::AlienXenomorph
                | Self::AlienBrute
                | Self::AlienMelter
                | Self::AlienMosquito
        )
    }

    /// `bloodCountAmount`.
    pub fn blood(self) -> u8 {
        match self {
            Self::AlienFaceHugger => 36,
            Self::AlienXenomorph | Self::AlienMelter | Self::AlienMosquito => 50,
            Self::AlienBrute => 100,
            Self::LostSoul => 32,
            _ => 80,
        }
    }

    /// `decapitationGib`.
    fn head(self) -> &'static [GibPart] {
        match self {
            Self::BigGuy | Self::HellBigGuy => &BIG_HEAD,
            Self::Grenadier => &GRENADIER_HEAD,
            _ => &SOLDIER_HEAD,
        }
    }

    /// The parts he flies apart into. None: `canGib` is off.
    fn gibs(self) -> &'static [GibPart] {
        match self {
            _ if self.is_heavy() => &HEAVY_GIBS,
            Self::MegaDog => &MEGA_DOG_GIBS,
            Self::AlienXenomorph => &XENOMORPH_GIBS,
            Self::AlienFaceHugger | Self::AlienMelter | Self::AlienMosquito => &FACE_HUGGER_GIBS,
            // The bones of the soul lie in an empty part of its sheet.
            Self::AlienBrute | Self::LostSoul => &[],
            _ => &SOLDIER_GIBS,
        }
    }
}

/// `Gib`.
#[derive(Component)]
pub struct FlyingPart {
    part: &'static GibPart,
    kind: MookKind,
    pub vel: Vec2,
    spin: f32,
    age: f32,
    life: f32,
    /// How long it would live without a touch of the ground.
    whole_life: f32,
    bled_at: Vec2,
}

#[derive(Clone, Copy, PartialEq)]
enum Size {
    Big,
    Small,
    Dot,
    Drip,
    /// Of water (`waterParticlesDrips`).
    Water,
}

/// A particle of the emitters `RedBloodParticlesBig`, `Small`, `Dots`, `Drips`,
/// and `PoopParticlesBig`/`Small`/`Dots` (`BloodColor.Sewerage`).
#[derive(Component)]
pub struct BloodDrop {
    size: Size,
    kind: MookKind,
    pub is_sewage: bool,
    vel: Vec2,
    /// `Particle.energy`.
    life: f32,
}

/// Whether [`burst_bodies`] tears a body with so much health.
pub fn flies_apart(kind: MookKind, hp: i32) -> bool {
    let explodes = kind.is_bomber() || kind.is_boomer() || kind == MookKind::AlienMelter;
    hp < BURSTS_BELOW && !explodes && !kind.gibs().is_empty()
}

/// The speed of a body after `TestVanDammeAnim.Death`: a part of the blow, 25
/// px/s, and a jump of 5 px. This speed gives the same time in the air as both.
pub fn thrown_by(blow: Vec2) -> Vec2 {
    Vec2::new(blow.x, blow.y.max(0.0)) * 0.3 + Vec2::new(0.0, 66.0)
}

/// `TestVanDammeAnim.Death`. `vel` is that of the body.
pub fn bleed(vfx: &mut Option<ResMut<Messages<VfxEvent>>>, kind: MookKind, feet: Vec2, vel: Vec2) {
    let blood = VfxEvent::Blood {
        kind,
        pos: feet + Vec2::new(0.0, 6.0),
        count: 10,
        force: 60.0,
        vel: vel * 0.5,
    };
    emit_vfx(vfx, blood);
}

/// `Gib` of a bomber after his own blast.
pub fn blow_apart(
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    who: impl Into<Victim>,
    feet: Vec2,
) {
    let Victim { kind, headless, .. } = who.into();
    let gibs = VfxEvent::Gibs {
        kind,
        headless,
        feet,
        vel: Vec2::new(0.0, 100.0),
        crushed: false,
    };
    emit_vfx(vfx, gibs);
}

/// `TestVanDammeAnim.Damage` by a bullet that flies at the height of `y`.
pub fn gush(
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    kind: MookKind,
    feet: Vec2,
    y: f32,
    vel: Vec2,
) {
    // Up to 2 px below `headHeight`.
    let pos = Vec2::new(feet.x, y.clamp(feet.y + 3.0, feet.y + 13.0));
    let is_wound = true;
    emit_vfx(
        vfx,
        VfxEvent::BloodGush {
            kind,
            pos,
            vel,
            is_wound,
        },
    );
}

/// `TestVanDammeAnim.Damage` by a blade or a fist.
pub fn cut(
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    kind: MookKind,
    feet: Vec2,
    damage: i32,
    blow: Vec2,
) {
    let (count, force, vel) = if damage >= 6 {
        (20, 50.0, blow * 0.3 + Vec2::new(0.0, 40.0))
    } else {
        (4, 25.0, blow * Vec2::new(0.3, 0.2) + Vec2::new(0.0, 30.0))
    };
    let pos = feet + Vec2::new(0.0, 6.0);
    let blood = VfxEvent::Blood {
        kind,
        pos,
        count,
        force,
        vel,
    };
    emit_vfx(vfx, blood);
}

/// `TestVanDammeAnim.Damage`: a body flies apart when nothing is left of it.
/// The boomer and the bomber of Hell explode in a way of their own.
#[allow(clippy::type_complexity)]
pub fn burst_bodies(
    mut commands: Commands,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    bodies: Query<
        (Entity, &MookCorpse, &Transform, Option<&Dropped>),
        (Without<Bursting>, Without<Fuse>),
    >,
) {
    for (entity, body, tf, grenade) in &bodies {
        if !flies_apart(body.kind, body.hp) {
            continue;
        }
        commands.entity(entity).try_despawn();
        if let Some(first) = grenade {
            drop_another(&mut commands, body, body.feet(tf), first);
        }
        emit_sfx(&mut sfx, Sfx::GibSplat);
        let gibs = VfxEvent::Gibs {
            kind: body.kind,
            headless: body.headless,
            feet: body.feet(tf),
            vel: body.blow,
            crushed: false,
        };
        emit_vfx(&mut vfx, gibs);
    }
}

/// Makes the blood and the parts that the enemies asked for.
struct Butcher<'a, 'w, 's> {
    commands: Commands<'w, 's>,
    sprites: &'a VfxSprites,
    rng: &'a mut u32,
    /// Count of the drops in the air.
    drops: usize,
}

impl Butcher<'_, '_, '_> {
    fn unit(&mut self) -> f32 {
        next_unit(self.rng)
    }

    /// From -1 to 1.
    fn both(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    fn depth(&mut self, z: f32) -> f32 {
        z + self.unit()
    }

    /// `CreateBloodParticlesBig`, `Small` and `Dots`: the way from the middle is
    /// the way of the force.
    fn drop(&mut self, size: Size, kind: MookKind, at: Vec2, spread: f32, force: f32, vel: Vec2) {
        self.drop_fluid(size, kind, false, at, spread, force, vel);
    }

    #[allow(clippy::too_many_arguments)]
    fn drop_fluid(
        &mut self,
        size: Size,
        kind: MookKind,
        is_sewage: bool,
        at: Vec2,
        spread: f32,
        force: f32,
        vel: Vec2,
    ) {
        if self.drops >= MAX_DROPS {
            return;
        }
        self.drops += 1;
        let way = Vec2::new(self.both(), self.both());
        let (width, life) = match size {
            Size::Big => ((3.5, 4.2), (3.0, 4.0)),
            Size::Small => ((2.0, 2.5), (2.0, 4.0)),
            Size::Dot if is_sewage || kind.has_green_blood() => ((1.0, 2.0), (1.0, 2.0)),
            Size::Dot => ((1.0, 2.0), (0.7, 2.0)),
            Size::Drip | Size::Water => ((1.0, 1.2), (1.0, 2.0)),
        };
        let width = width.0 + (width.1 - width.0) * self.unit();
        let life = life.0 + (life.1 - life.0) * self.unit();
        let light = 0.8 + 0.2 * self.unit();
        let green = kind.has_green_blood();
        let sprite = if is_sewage {
            let [r, g, b] = SEWAGE_BIT.map(|c| c * light);
            Sprite::from_color(Color::srgb(r, g, b), Vec2::splat(width))
        } else if size == Size::Big {
            Sprite {
                image: if green {
                    self.sprites.blood_drop_green.clone()
                } else {
                    self.sprites.blood_drop.clone()
                },
                color: Color::srgb(light, light, light),
                custom_size: Some(Vec2::splat(width)),
                ..default()
            }
        } else if size == Size::Water {
            Sprite::from_color(Color::WHITE, Vec2::splat(width))
        } else {
            let [r, g, b] = if green { GREEN_BIT } else { RED_BIT }.map(|c| c * light);
            Sprite::from_color(Color::srgb(r, g, b), Vec2::splat(width))
        };
        let z = self.depth(Z_DROP);
        self.commands.spawn((
            BloodDrop {
                size,
                kind,
                is_sewage,
                vel: vel + way * force,
                life,
            },
            sprite,
            Transform::from_translation((at + way * spread).extend(z)),
        ));
    }

    /// `CreateBloodParticles(BloodColor.Sewerage, ...)`.
    fn splash_sewage(&mut self, at: Vec2, count: u8, force: f32, vel: Vec2) {
        for (size, count) in [
            (Size::Big, count / 3),
            (Size::Small, count / 2 + 1),
            (Size::Dot, count / 2 + 1),
        ] {
            for _ in 0..count {
                self.drop_fluid(size, MookKind::Regular, true, at, 0.8, force, vel);
            }
        }
    }

    /// `CreateBloodParticles`.
    fn splash(&mut self, kind: MookKind, at: Vec2, count: u8, force: f32, vel: Vec2) {
        for (size, count) in [
            (Size::Big, count / 3),
            (Size::Small, count / 2 + 1),
            (Size::Dot, count / 2 + 1),
        ] {
            for _ in 0..count {
                self.drop(size, kind, at, 0.4, force, vel);
            }
        }
    }

    /// One of `count`.
    fn pick(&mut self, count: usize) -> usize {
        ((self.unit() * count as f32) as usize).min(count - 1)
    }

    fn spray(
        &mut self,
        image: &Handle<Image>,
        kind: MookKind,
        at: Vec2,
        flip_x: bool,
        (side, frames, frame_time): (f32, usize, f32),
    ) {
        let color = if kind.has_green_blood() { SLIME } else { RED };
        self.spray_tinted(image, color, at, flip_x, (side, frames, frame_time));
    }

    fn spray_tinted(
        &mut self,
        image: &Handle<Image>,
        color: Color,
        at: Vec2,
        flip_x: bool,
        (side, frames, frame_time): (f32, usize, f32),
    ) {
        let z = self.depth(Z_SPRAY);
        self.commands.spawn((
            Sprite {
                image: image.clone(),
                rect: Some(Rect::new(0.0, 0.0, side, side)),
                color,
                flip_x,
                ..default()
            },
            Transform::from_translation(at.extend(z)),
            AnimatedVfx {
                frame_w: side,
                frame_h: side,
                start_frame: 0,
                frames,
                frame_time,
                delay: 0.0,
                elapsed: 0.0,
                vel: Vec2::ZERO,
            },
        ));
    }

    /// `CreateBloodGushEffect`.
    fn gush(&mut self, kind: MookKind, at: Vec2, vel: Vec2, is_wound: bool) {
        let sprites = self.sprites;
        let way = if vel.x < 0.0 { -1.0 } else { 1.0 };
        for (images, backs, frames) in [
            (&sprites.blood_gush, [12.0, 12.0, 12.0], 7),
            (&sprites.blood_glob, [15.0, 11.0, 11.0], 16),
        ] {
            let which = self.pick(images.len());
            let at = at - Vec2::new(backs[which] * way, 0.0);
            let look = (32.0, frames, 0.025);
            self.spray(&images[which], kind, at, way < 0.0, look);
        }
        if !is_wound {
            return;
        }
        let vel = Vec2::new(vel.x * -0.1, vel.y * 0.5 + 64.0);
        for _ in 0..3 + self.pick(3) {
            self.drop(Size::Dot, kind, at, 4.0, 90.0, vel);
        }
    }

    /// `CreateGibEffects` and `CreateGibs`.
    fn tear(
        &mut self,
        sheet: &Handle<Image>,
        kind: MookKind,
        feet: Vec2,
        vel: Vec2,
        crushed: bool,
    ) {
        let (force, throw) = if crushed {
            let side = if self.unit() < 0.5 { -1.0 } else { 1.0 };
            let at = feet + Vec2::new(0.0, 6.0);
            for (way, force) in [(side, 45.0), (-side, 45.0), (side, 25.0), (-side, 25.0)] {
                let speed = if force > 30.0 {
                    Vec2::new(200.0, 25.0)
                } else {
                    Vec2::new(100.0 + 100.0 * self.unit(), 25.0 + 200.0 * self.unit())
                };
                let vel = Vec2::new(vel.x * 0.5 + way * speed.x, speed.y);
                self.splash(kind, at, kind.blood() / 4, force, vel);
            }
            (Vec2::new(180.0, 40.0), Vec2::new(vel.x * 0.5, 100.0))
        } else {
            (Vec2::splat(100.0), vel * 0.25 + Vec2::new(0.0, 60.0))
        };
        for part in kind.gibs() {
            let place = Vec2::from(part.sprite.at);
            let strength = 0.8 + 0.4 * Vec2::new(self.unit(), self.unit());
            let vel = place / 16.0 * force * strength + throw;
            self.throw_part(sheet, kind, part, (feet + place, 0.0), vel, false);
        }
    }

    /// `Doodad.DropGibs`.
    fn shatter(
        &mut self,
        (sheet, kind): (&Handle<Image>, MookKind),
        parts: &'static [GibPart],
        at: Vec2,
        force: Vec2,
        vel: Vec2,
    ) {
        for part in parts {
            let place = Vec2::from(part.sprite.at);
            let strength = 0.8 + 0.4 * Vec2::new(self.unit(), self.unit());
            let vel = place / 16.0 * force * strength + vel;
            self.throw_part(sheet, kind, part, (at + place, 0.0), vel, false);
        }
    }

    /// `GibHolder.ExplodeFromPoint`: the parts of the head of a bone worm, whose
    /// sheet lies upside down.
    fn behead(&mut self, sheet: &Handle<Image>, joint: Vec2, angle: f32) {
        for part in &WORM_HEAD_GIBS {
            let place = Vec2::from_angle(angle).rotate(part.sprite.at.into());
            let reach = Vec2::splat(200.0);
            let vel = (place.normalize_or_zero() * 300.0).clamp(-reach, reach);
            let vel = vel + Vec2::new(30.0, 150.0);
            let place = (joint + place, angle);
            self.throw_part(sheet, MookKind::Undead, part, place, vel, true);
        }
    }

    fn throw_part(
        &mut self,
        sheet: &Handle<Image>,
        kind: MookKind,
        part: &'static GibPart,
        (at, angle): (Vec2, f32),
        vel: Vec2,
        flip_y: bool,
    ) {
        let life = (2.0 + self.unit()) * part.life;
        let spin = -vel.x.signum() * (200.0 + 300.0 * self.unit()).to_radians();
        let [left, top, width, height] = part.sprite.rect;
        let z = self.depth(Z_PART);
        let fly = FlyingPart {
            part,
            kind,
            vel,
            spin,
            age: 0.0,
            life,
            whole_life: life,
            bled_at: at,
        };
        let sprite = Sprite {
            image: sheet.clone(),
            rect: Some(Rect::new(left, top, left + width, top + height)),
            custom_size: Some(Vec2::new(width, height)),
            flip_y,
            ..default()
        };
        let tf =
            Transform::from_translation(at.extend(z)).with_rotation(Quat::from_rotation_z(angle));
        self.commands.spawn((fly, sprite, tf));
    }
}

pub fn spawn_gore(
    commands: Commands,
    sprites: Option<Res<VfxSprites>>,
    bodies: Option<Res<DoodadSprites>>,
    mut events: MessageReader<VfxEvent>,
    drops: Query<(), With<BloodDrop>>,
    mut rng: Local<u32>,
) {
    let (Some(sprites), Some(bodies)) = (sprites, bodies) else {
        events.clear();
        return;
    };
    let mut butcher = Butcher {
        commands,
        sprites: &sprites,
        rng: &mut rng,
        drops: drops.iter().count(),
    };
    for &event in events.read() {
        match event {
            VfxEvent::Gibs {
                kind,
                headless,
                feet,
                vel,
                crushed,
            } => {
                let sheet = bodies.body(Victim {
                    kind,
                    headless,
                    ..default()
                });
                butcher.tear(sheet, kind, feet, vel, crushed);
            }
            VfxEvent::Head { kind, feet, vel } => {
                butcher.shatter(
                    (bodies.body(kind), MookKind::Regular),
                    kind.head(),
                    feet,
                    Vec2::splat(100.0),
                    vel,
                );
            }
            VfxEvent::Blood {
                kind,
                pos,
                count,
                force,
                vel,
            } => butcher.splash(kind, pos, count, force, vel),
            VfxEvent::Sewage {
                pos,
                count,
                force,
                vel,
            } => butcher.splash_sewage(pos, count, force, vel),
            VfxEvent::BloodGush {
                kind,
                pos,
                vel,
                is_wound,
            } => butcher.gush(kind, pos, vel, is_wound),
            VfxEvent::BloodDrip { kind, pos } => {
                butcher.drop(Size::Drip, kind, pos, 0.0, 0.0, Vec2::ZERO);
            }
            VfxEvent::WaterDrip { pos } => {
                let nobody = MookKind::Regular;
                butcher.drop(Size::Water, nobody, pos, 0.0, 0.0, Vec2::ZERO);
            }
            VfxEvent::DoodadGibs {
                doodad,
                pos,
                force,
                vel,
            } => {
                let leaf = bodies.decor("decor/factorymookdoor.rgba");
                let (sheet, parts): (_, &[GibPart]) = match doodad {
                    Breakable::DoorLeaf => (&leaf, &DOOR_LEAF_GIBS),
                    Breakable::SawBlade => (&bodies.saw_blade_broken, &SAW_BLADE_GIBS),
                    Breakable::Beehive => (&bodies.beehive, &BEEHIVE_GIBS),
                    Breakable::Cross => (&bodies.torture_devices, &CROSS_GIBS),
                    Breakable::Egg => (&bodies.egg, &EGG_GIBS),
                    Breakable::OpenEgg(1) => (&bodies.egg, &OPEN_EGG_LEFT_GIBS),
                    Breakable::OpenEgg(-1) => (&bodies.egg, &OPEN_EGG_RIGHT_GIBS),
                    Breakable::OpenEgg(_) => (&bodies.egg, &OPEN_EGG_GIBS),
                    Breakable::Mouth => (&bodies.mouth_gibs, &MOUTH_GIBS),
                    Breakable::Bone(stain) => (&bodies.bone_gibs[stain as usize], &BONE_GIBS),
                    Breakable::Helicopter => (&bodies.helicopter_gibs, &HELICOPTER_GIBS),
                };
                let kind = match doodad {
                    Breakable::Egg | Breakable::OpenEgg(_) | Breakable::Mouth => {
                        MookKind::AlienFaceHugger
                    }
                    _ => MookKind::Regular,
                };
                butcher.shatter((sheet, kind), parts, pos, force, vel);
            }
            VfxEvent::WormHead { pos, angle } => {
                butcher.behead(&bodies.bone_worm_head, pos, angle);
            }
            _ => {}
        }
    }
}

/// `Shrapnel.Update` and `BloodyShrapnel.Update`.
#[allow(clippy::too_many_arguments)]
pub fn fly_parts(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<VfxSprites>>,
    drops: Query<(), With<BloodDrop>>,
    mut rng: Local<u32>,
    mut parts: Query<(Entity, &mut FlyingPart, &mut Transform, &mut Sprite)>,
) {
    let (Some(sprites), false) = (sprites, is_frozen(&clock)) else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let mut torn = vec![];
    for (entity, mut fly, mut tf, mut sprite) in &mut parts {
        fly.age += dt;
        fly.life -= dt;
        fly.vel.y -= PART_GRAVITY * dt;
        let from = tf.translation.truncate();
        let half = Vec2::splat(fly.part.size);
        // `destroyInsideWalls`.
        if fly.life <= 0.0 || collides_solid_centered(&grid, from, half * 0.25) {
            commands.entity(entity).try_despawn();
            continue;
        }
        let low = Vec2::new(0.0, half.y);
        let (at, wall, floor) = move_and_collide(&grid, from - low, half, fly.vel * dt);
        let at = at + low;
        if wall {
            fly.vel *= Vec2::new(-0.6, 0.8);
        }
        if floor {
            fly.vel *= Vec2::new(0.4, -0.4);
            fly.life -= 0.1;
            fly.spin *= 0.8;
        }
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
        tf.rotate_z(fly.spin * dt);
        let [_, _, width, height] = fly.part.sprite.rect;
        if fly.part.shrinks {
            let left = (1.0 - fly.age / fly.whole_life).max(0.0);
            sprite.custom_size = Some(Vec2::new(width, height) * left);
        }
        // `_bloodyMLeft`.
        let wet = 1.0 - fly.age * 1.4;
        let count = (at.distance(fly.bled_at) * 0.2 * wet) as i32;
        if fly.part.bleeds && count > 0 {
            fly.bled_at = at;
            torn.push((fly.kind, at, half.x, fly.vel * 0.6, wet, count));
        }
    }
    let mut butcher = Butcher {
        commands,
        sprites: &sprites,
        rng: &mut rng,
        drops: drops.iter().count(),
    };
    for (kind, at, size, vel, wet, count) in torn {
        for _ in 0..count {
            if butcher.unit() > wet - 0.5 {
                butcher.drop(Size::Dot, kind, at, size, 9.0, vel);
            } else {
                butcher.drop(Size::Big, kind, at, 0.0, 12.0, vel);
            }
        }
    }
}

/// `ParticleCollisionAnimator`.
#[allow(clippy::too_many_arguments)]
pub fn fly_drops(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    grid: Res<TerrainGrid>,
    sprites: Option<Res<VfxSprites>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut rng: Local<u32>,
    mut since_trail: Local<f32>,
    mut drops: Query<(Entity, &mut BloodDrop, &mut Transform, &Sprite)>,
    mut portals: Query<(&mut ExitPortal, &Transform), Without<BloodDrop>>,
) {
    let (Some(sprites), false) = (sprites, is_frozen(&clock)) else {
        return;
    };
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    *since_trail += dt;
    let mut count = 0;
    let mut trails = vec![];
    let mut splashes = vec![];
    for (entity, mut drop, mut tf, sprite) in &mut drops {
        count += 1;
        // `dampeningM`, `collisionEnergyLoss`, and `minEnergyDecal`.
        let (damp, loss, stains_above) = match drop.size {
            Size::Big => (0.1, 0.4, 0.5),
            Size::Small => (0.2, 0.6, 0.4),
            Size::Dot => (2.0, 0.5, f32::INFINITY),
            Size::Drip => (0.7, 0.5, f32::INFINITY),
            Size::Water => (0.7, 10.0, f32::INFINITY),
        };
        drop.life -= dt;
        drop.vel *= 1.0 - damp * dt;
        let mut portal = portals.iter_mut().next();
        let wind = portal.as_ref().and_then(|(portal, at)| {
            portal.wind(&grid, at.translation.truncate(), tf.translation.truncate())
        });
        drop.vel += match wind {
            Some(wind) => wind * BLOOD_WIND * dt,
            None => Vec2::new(0.0, -DROP_GRAVITY * dt),
        };
        let half = sprite.custom_size.unwrap_or_default() * 0.5;
        let low = Vec2::new(0.0, half.y);
        let from = tf.translation.truncate() - low;
        let (at, wall, floor) = move_and_collide(&grid, from, half, drop.vel * dt);
        if drop.life > stains_above && !drop.is_sewage {
            let mut stain = |way: Vec2, side| {
                let hit = at + low + way * (half.x + 1.0);
                let stain = VfxEvent::StainBlock {
                    cell: (cell_of(hit.x), cell_of(hit.y)),
                    side,
                    kind: drop.kind,
                    fully: false,
                    drop: Some(hit.x),
                };
                emit_vfx(&mut vfx, stain);
            };
            if wall {
                let is_left = drop.vel.x > 0.0;
                let (way, side) = if is_left {
                    (Vec2::X, Side::Left)
                } else {
                    (Vec2::NEG_X, Side::Right)
                };
                stain(way, side);
            }
            if floor {
                let (way, side) = if drop.vel.y < 0.0 {
                    (Vec2::NEG_Y, Side::Top)
                } else {
                    (Vec2::Y, Side::Bottom)
                };
                stain(way, side);
            }
        }
        if floor && drop.vel.y < 0.0 && drop.size == Size::Big {
            splashes.push((drop.kind, drop.is_sewage, at));
            drop.life = 0.0;
        }
        if wall || floor {
            let mirror = Vec2::new(
                if wall { -1.0 } else { 1.0 },
                if floor { -1.0 } else { 1.0 },
            );
            drop.vel *= mirror * 0.35;
            drop.life -= loss;
        }
        if drop.life <= 0.0 || at.y < 0.0 {
            commands.entity(entity).try_despawn();
            continue;
        }
        let mut at = at + low;
        if let Some((portal, middle)) = portal.as_mut().filter(|(p, _)| !p.is_open()) {
            let middle = middle.translation.truncate();
            let out = (at - middle).normalize_or(Vec2::Y);
            let reach = ROUND + half.x;
            if at.distance(middle) < reach && drop.vel.dot(out) < 0.0 {
                if drop.life > stains_above && !drop.is_sewage {
                    portal.stain();
                }
                at = middle + out * reach;
                drop.vel = drop.vel.reflect(out) * 0.35;
                drop.life -= loss;
            }
        }
        (tf.translation.x, tf.translation.y) = (at.x, at.y);
        if drop.size == Size::Big {
            let count = (*since_trail / TRAIL_TIME * (drop.life * 0.4 - 1.0)) as i32;
            if count > 0 {
                trails.push((drop.kind, drop.is_sewage, at, drop.vel * 0.6, count.min(3)));
            }
        }
    }
    if !trails.is_empty() {
        *since_trail = 0.0;
    }
    let mut butcher = Butcher {
        commands,
        sprites: &sprites,
        rng: &mut rng,
        drops: count,
    };
    for (kind, is_sewage, at, vel, count) in trails {
        for _ in 0..count {
            butcher.drop_fluid(Size::Dot, kind, is_sewage, at, 0.0, 3.0, vel);
        }
    }
    for (kind, is_sewage, at) in splashes {
        // `CreateBloodSplashEffect` takes one of four, and has only two.
        if butcher.unit() < 0.5 {
            let at = at + Vec2::new(0.0, 2.0);
            let image = &sprites.blood_splash[butcher.pick(2)];
            let color = if is_sewage {
                SEWAGE
            } else if kind.has_green_blood() {
                SLIME
            } else {
                RED
            };
            butcher.spray_tinted(image, color, at, false, (8.0, 8, 0.0334));
        }
    }
}
