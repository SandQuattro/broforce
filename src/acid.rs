//! Acid on the units (`TestVanDammeAnim.CoverInAcid`, `RunCoveredInAcid`, and
//! `Melt`): they lose their weapons and melt in a second. A checkpoint saves the
//! hero.

use bevy::prelude::*;

use crate::assets::gib_prefabs::{self as gibs, Remains};
use crate::audio::{Sfx, emit_sfx};
use crate::coop::{Bros, MAX_LOCAL_PLAYERS, PlayerSlot, all_slots, slot_of};
use crate::doodads::{
    Checkpoint, DoodadSprites, EnemyClock, Mook, MookCorpse, MookExtra, MookKind, Z_ENEMY, feet_of,
    unit_in_reach,
};
use crate::hanging::{chance, is_frozen};
use crate::input::PlayerInput;
use crate::player::{
    AcidExplosion, Action, GunVisual, HERO_MIDDLE, Player, PlayerIntro, PlayerLife, PlayerMelee,
    SPRITE_OFFSET_Y, Z_PLAYER,
};
use crate::terrain::quarter_turns;
use crate::undead::Undead;
use crate::undead_bomber::Fuse;
use crate::vfx::{DebrisParticle, SLIME, VfxEvent, emit_vfx};

/// `acidMeltTimer`.
const MELT_TIME: f32 = 1.0;
/// He may not even walk so long after that time.
const PARALYSIS_DELAY: f32 = 0.5;
const DRIP_TIME: f32 = 0.1;
/// `Map.GetNearbyCheckPoint` and `lastRecoveredFromAcidTime`.
const WASH_REACH: f32 = 26.0;
const WASH_PAUSE: f32 = 1.5;

const MELT_FRAME_TIME: f32 = 0.05;
const RESPAWN_TIME: f32 = 1.8;
/// `CoverInAcidRPC`.
const PANIC_TIME: f32 = 4.0;
/// `projectileSize` of `FlyVomit`.
const SPLASH_REACH: f32 = 3.0;

/// `mookCoveredInAcidMaterial` and the like.
#[derive(Clone, Default)]
pub struct AcidSprites {
    pub trooper: Handle<Image>,
    pub big_guy: Handle<Image>,
    pub grenadier: Handle<Image>,
    pub dog: Handle<Image>,
    pub mega_dog: Handle<Image>,
    pub soul_catcher: Handle<Image>,
}

impl AcidSprites {
    /// Loads only the acid-covered enemy sheets needed by the current level:
    /// `[trooper, big_guy, grenadier, dog, mega_dog, soul_catcher]`.
    pub fn load_filtered(mut load: impl FnMut(&str) -> Handle<Image>, mask: [bool; 6]) -> Self {
        let mut opt = |cond: bool, name: &str| -> Handle<Image> {
            if cond {
                load(&format!("biomes/enemies/acid_{name}.rgba"))
            } else {
                Handle::default()
            }
        };
        Self {
            trooper: opt(mask[0], "trooper"),
            big_guy: opt(mask[1], "big_guy"),
            grenadier: opt(mask[2], "grenadier"),
            dog: opt(mask[3], "dog"),
            mega_dog: opt(mask[4], "mega_dog"),
            soul_catcher: opt(mask[5], "soul_catcher"),
        }
    }

    pub fn body(&self, kind: MookKind) -> &Handle<Image> {
        match kind {
            MookKind::BigGuy => &self.big_guy,
            MookKind::Grenadier => &self.grenadier,
            MookKind::Dog => &self.dog,
            MookKind::MegaDog => &self.mega_dog,
            MookKind::SoulCatcher => &self.soul_catcher,
            _ => &self.trooper,
        }
    }
}

/// The kind that an enemy looks like under the acid. `None` if it runs off him.
fn covered_kind(kind: MookKind) -> Option<MookKind> {
    use MookKind::*;
    match kind {
        HellBoomer => None,
        _ if kind.is_alien() => None,
        BigGuy | HellBigGuy => Some(BigGuy),
        Dog | HellDog => Some(Dog),
        MegaDog | Grenadier | SoulCatcher => Some(kind),
        _ => Some(Regular),
    }
}

/// The hero or a dead body is covered in acid. A living enemy has it in
/// [`MookExtra::acid`].
#[derive(Component, Clone, Copy, Debug)]
pub struct Acid {
    left: f32,
    /// `meltDuration`: with less time left than this he melts where he stands.
    melts_below: f32,
    drip: f32,
}

impl Acid {
    pub fn new(seed: f32) -> Self {
        Self {
            left: MELT_TIME,
            melts_below: 0.4 + 0.6 * chance(seed),
            drip: 0.0,
        }
    }

    /// `RunCoveredInAcid`: whether the unit melts now.
    fn eats(
        &mut self,
        dt: f32,
        (feet, vel, grounded): (Vec2, Vec2, bool),
        vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    ) -> bool {
        self.drip -= dt;
        if self.drip < 0.0 {
            self.drip = DRIP_TIME;
            let drops = VfxEvent::Dots {
                color: SLIME,
                pos: feet + Vec2::new(0.0, 14.0),
                spread: Vec2::new(3.0, 6.5),
                force: 5.0,
                vel: Vec2::new(vel.x * 0.5, (vel.y + 5.0).clamp(-2.0, 2.0)),
                count: 2,
            };
            emit_vfx(vfx, drops);
        }
        self.left -= dt;
        if self.left > 0.0 {
            vel.x.abs() <= 1.0 && self.left < self.melts_below
        } else {
            grounded
        }
    }

    /// `CheckInput` of a covered hero.
    pub fn hold(&self, input: &mut PlayerInput) {
        input.fire_held = false;
        input.fire_just_pressed = false;
        input.special_held = false;
        input.special_just_pressed = false;
        input.melee_held = false;
        input.melee_just_pressed = false;
        if self.left < 0.0 {
            input.jump_held = false;
            input.jump_just_pressed = false;
            input.jump_button_just_pressed = false;
        }
        if self.left < -PARALYSIS_DELAY {
            input.move_x = 0.0;
        }
    }
}

/// The puddle that is left of a unit (`unitMeltingPrefab`).
#[derive(Component)]
pub struct Melting {
    age: f32,
    first: Rect,
    frames: usize,
}

/// A bone of a skeleton that still stands.
#[derive(Component)]
pub struct Bone {
    left: f32,
    spin: f32,
    half: Vec2,
}

impl Bone {
    /// It falls or flies away.
    fn drop(&self, vel: Vec2) -> DebrisParticle {
        DebrisParticle {
            vel,
            spin: self.spin.to_radians(),
            life: 10.0,
            max_life: 10.0,
            half: self.half,
            bounce: 0.4,
        }
    }
}

/// `Melt` and `CreateSkeleton`. A `blow` throws the bones about at once.
pub fn leave_remains(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    look: &'static Remains,
    (feet, facing): (Vec2, f32),
    z: f32,
    blow: Option<Vec2>,
) {
    let sheet = sprites.map(|s| s.bro_melting.clone()).unwrap_or_default();
    let place = |at: [f32; 2]| Vec2::new(at[0] * facing, at[1]);
    if let Some((puddle, frames)) = &look.puddle {
        let [x, y, w, h] = puddle.rect;
        let first = Rect::new(x, y, x + w, y + h);
        commands.spawn((
            Melting {
                age: 0.0,
                first,
                frames: *frames,
            },
            Sprite {
                image: sheet.clone(),
                rect: Some(first),
                flip_x: facing < 0.0,
                ..default()
            },
            Transform::from_translation((feet + place(puddle.at)).extend(z)),
        ));
    }
    for (i, piece) in look.bones.iter().enumerate() {
        let [x, y, w, h] = piece.sprite.rect;
        let centre = place(piece.sprite.at);
        let bone = Bone {
            left: piece.falls.unwrap_or(f32::INFINITY),
            spin: piece.spin * facing,
            half: Vec2::new(w, h) * 0.5,
        };
        let mut entity = commands.spawn((
            Sprite {
                image: sheet.clone(),
                rect: Some(Rect::new(x, y, x + w, y + h)),
                flip_x: piece.mirrored != (facing < 0.0),
                ..default()
            },
            Transform::from_translation((feet + centre).extend(z - 0.2 + 0.01 * i as f32))
                .with_rotation(quarter_turns(piece.turns * facing as i32)),
        ));
        if let Some(blow) = blow {
            let away = (centre - Vec2::new(0.0, 6.0)).normalize_or_zero();
            entity.insert(bone.drop(away * look.force + blow));
        } else {
            entity.insert(bone);
        }
    }
}

/// The puddles run off, and the bones fall one after another (`SkeletonGibs`).
pub fn drop_remains(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    mut puddles: Query<(Entity, &mut Melting, &mut Sprite)>,
    mut bones: Query<(Entity, &mut Bone)>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for (entity, mut puddle, mut sprite) in &mut puddles {
        puddle.age += dt;
        let frame = (puddle.age / MELT_FRAME_TIME) as usize;
        if frame >= puddle.frames {
            commands.entity(entity).try_despawn();
        }
        let shift = Vec2::new(puddle.first.width() * frame as f32, 0.0);
        sprite.rect = Some(Rect::from_corners(
            puddle.first.min + shift,
            puddle.first.max + shift,
        ));
    }
    for (entity, mut bone) in &mut bones {
        bone.left -= dt;
        if bone.left <= 0.0 {
            let mut bone_entity = commands.entity(entity);
            bone_entity.remove::<Bone>().insert(bone.drop(Vec2::ZERO));
        }
    }
}

/// `RunCoveredInAcid` of the hero.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn melt_heroes(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sheets: Option<Res<DoodadSprites>>,
    bros: Bros,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut heroes: Query<
        (
            Entity,
            Option<&PlayerSlot>,
            &mut Acid,
            &mut Player,
            &mut PlayerLife,
            &mut PlayerMelee,
            &Transform,
            &mut Sprite,
            &mut Visibility,
        ),
        Without<GunVisual>,
    >,
    mut guns: Query<(Option<&PlayerSlot>, &mut Visibility), With<GunVisual>>,
    checkpoints: Query<&Checkpoint>,
    mut washed: Local<[f32; MAX_LOCAL_PLAYERS]>,
    mut played: Local<[Option<usize>; MAX_LOCAL_PLAYERS]>,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    for washed in &mut *washed {
        *washed -= dt;
    }
    let plays = all_slots().map(|slot| bros.def(slot).map(|bro| bro.id));
    let is_new: Vec<bool> = (played.iter_mut().zip(plays))
        .map(|(played, plays)| std::mem::replace(played, plays) != plays)
        .collect();
    let sheets_ref = sheets.as_deref();
    for (hero, slot, mut acid, mut player, mut life, mut melee, tf, mut sprite, mut vis) in
        &mut heroes
    {
        let feet = feet_of(tf, SPRITE_OFFSET_Y);
        let slot = slot_of(slot);
        let skins = bros.sprites(slot);
        let washed = &mut washed[slot.index()];
        if acid.is_added() {
            player.using_special = false;
            player.special_thrown = false;
            *melee = PlayerMelee::default();
        }
        let at_checkpoint = checkpoints.iter().any(|flag| {
            (flag.cell - feet)
                .abs()
                .cmple(Vec2::splat(WASH_REACH))
                .all()
        });
        let is_washed = !life.dead && *washed <= 0.0 && at_checkpoint;
        if is_washed || is_new[slot.index()] {
            commands.entity(hero).remove::<Acid>();
            if let Some(skins) = skins {
                sprite.image = skins.body.clone();
            }
            if is_washed {
                *washed = WASH_PAUSE;
                let drops = VfxEvent::Dots {
                    color: SLIME,
                    pos: feet + Vec2::new(player.vel.x.clamp(-12.0, 12.0), 8.0),
                    spread: Vec2::splat(0.8),
                    force: 60.0,
                    vel: Vec2::new(player.vel.x * 0.5, 80.0),
                    count: 101,
                };
                emit_vfx(&mut vfx, drops);
            }
            continue;
        }

        if !life.dead {
            sprite.image = sheets_ref
                .map(|s| s.bro_in_acid.clone())
                .unwrap_or_default();
            for (_, mut gun) in guns.iter_mut().filter(|(of, _)| slot_of(*of) == slot) {
                *gun = Visibility::Hidden;
            }
            let on_ground = player.action != Action::Air;
            let melts = acid.eats(dt, (feet, player.vel, on_ground), &mut vfx);
            if !melts {
                continue;
            }
        }

        // `Melt`. A hit throws the bones about.
        let is_hit = life.dead;
        if !is_hit {
            life.dead = true;
            life.timer = RESPAWN_TIME;
            life.hit_applied = false;
        }
        *vis = Visibility::Hidden;
        commands.entity(hero).remove::<Acid>();
        if let Some(skins) = skins {
            sprite.image = skins.body.clone();
        }
        emit_sfx(&mut sfx, Sfx::Melt);
        let blow = is_hit.then_some(Vec2::ZERO);
        let place = (feet, player.facing);
        let look = &gibs::MELTED_SOLDIER;
        leave_remains(&mut commands, sheets_ref, look, place, Z_PLAYER, blow);
    }
}

/// `CoverInAcidRPC` of a living enemy. No acid takes his health.
pub fn cover_enemy(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    (entity, mook, ex, tf): (Entity, &mut Mook, &mut MookExtra, &Transform),
    blow: Vec2,
    seed: f32,
) {
    if ex.acid.is_some() {
        return;
    }
    if ex.kind == MookKind::LostSoul {
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        let place = (feet, mook.facing);
        let look = &gibs::MELTED_LOST_SOUL;
        leave_remains(commands, sprites, look, place, Z_ENEMY, Some(blow));
        let blood = VfxEvent::Dots {
            color: SLIME,
            pos: feet,
            spread: Vec2::splat(8.0),
            force: 120.0,
            vel: blow * 0.4 + Vec2::new(0.0, 70.0),
            count: 7,
        };
        emit_vfx(vfx, blood);
        mook.alive = false;
        commands.entity(entity).try_despawn();
        return;
    }
    let Some(kind) = covered_kind(ex.kind) else {
        return;
    };
    ex.acid = Some(Acid::new(seed));
    ex.kind = kind;
    // The next hit breaks his bones.
    ex.hp = 1;
    ex.headless = None;
    ex.has_shield = false;
    ex.suicide_armed = false;
    ex.panic = PANIC_TIME;
    ex.panic_dir = if chance(seed + 1.0) < 0.5 { -1.0 } else { 1.0 };
    commands.entity(mook.gun).try_despawn();
}

/// `CoverInAcidRPC` of a dead one. He does not rise or explode any more.
pub fn cover_body(commands: &mut Commands, entity: Entity, body: &mut MookCorpse, seed: f32) {
    let Some(kind) = covered_kind(body.kind).filter(|kind| !kind.is_boomer()) else {
        return;
    };
    body.kind = kind;
    body.headless = false;
    let mut body = commands.entity(entity);
    body.remove::<(Undead, Fuse)>();
    body.insert_if_new(Acid::new(seed));
}

/// What is left of an enemy.
fn remains(kind: MookKind, is_dead: bool) -> &'static Remains {
    match (kind, is_dead) {
        (MookKind::BigGuy, false) => &gibs::MELTED_BIG_GUY,
        (MookKind::BigGuy, true) => &gibs::MELTED_BIG_CORPSE,
        (MookKind::Grenadier, false) => &gibs::MELTED_GRENADIER,
        (MookKind::Grenadier, true) => &gibs::MELTED_DEAD_GRENADIER,
        (MookKind::Dog, false) => &gibs::MELTED_DOG,
        (MookKind::Dog, true) => &gibs::MELTED_DEAD_DOG,
        (MookKind::MegaDog, false) => &gibs::MELTED_MEGA_DOG,
        (MookKind::MegaDog, true) => &gibs::MELTED_DEAD_MEGA_DOG,
        (_, false) => &gibs::MELTED_SOLDIER,
        (_, true) => &gibs::MELTED_CORPSE,
    }
}

/// The bones of an enemy in acid whom something else has killed.
pub fn break_bones(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    kind: MookKind,
    pos: Vec2,
    facing: f32,
    blow: Vec2,
) {
    let feet = pos - Vec2::new(0.0, kind.frame_dims().2);
    let look = remains(kind, false);
    leave_remains(
        commands,
        Some(sprites),
        look,
        (feet, facing),
        Z_ENEMY,
        Some(blow),
    );
}

/// `RunCoveredInAcid` of the enemies, dead and alive.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn melt_enemies(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Res<DoodadSprites>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    splashes: Query<(Entity, &Transform), With<AcidSplash>>,
    mut mooks: Query<(Entity, &Mook, &mut MookExtra, &Transform, &mut Sprite)>,
    mut bodies: Query<
        (
            Entity,
            &mut MookCorpse,
            Option<&mut Acid>,
            &Transform,
            &mut Sprite,
        ),
        Without<Mook>,
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    let dt = clock.step(&time);
    for (splash, tf) in &splashes {
        commands.entity(splash).try_despawn();
        let at = tf.translation.truncate();
        for (entity, mut body, _, tf, _) in &mut bodies {
            let size = body.kind.unit_size();
            if unit_in_reach(at, Vec2::splat(SPLASH_REACH), body.feet(tf), size) {
                cover_body(&mut commands, entity, &mut body, time.elapsed_secs() + at.x);
            }
        }
    }
    let mut melted = vec![];
    for (entity, mook, mut ex, tf, mut sprite) in &mut mooks {
        let kind = ex.kind;
        let Some(acid) = ex.acid.as_mut().filter(|_| mook.alive) else {
            continue;
        };
        wear(&mut sprite, sprites.acid.body(kind));
        let feet = feet_of(tf, kind.frame_dims().2);
        if acid.eats(dt, (feet, mook.vel, mook.grounded), &mut vfx) {
            melted.push((entity, remains(kind, false), feet, mook.facing));
        }
    }
    for (entity, body, acid, tf, mut sprite) in &mut bodies {
        let Some(mut acid) = acid else {
            continue;
        };
        wear(&mut sprite, sprites.acid.body(body.kind));
        let feet = body.feet(tf);
        if acid.eats(dt, (feet, body.vel, body.grounded), &mut vfx) {
            let facing = if sprite.flip_x { -1.0 } else { 1.0 };
            melted.push((entity, remains(body.kind, true), feet, facing));
        }
    }
    for (entity, look, feet, facing) in melted {
        commands.entity(entity).try_despawn();
        emit_sfx(&mut sfx, Sfx::Melt);
        let sprites = Some(&*sprites);
        leave_remains(&mut commands, sprites, look, (feet, facing), Z_ENEMY, None);
    }
}

fn wear(sprite: &mut Mut<Sprite>, sheet: &Handle<Image>) {
    if sprite.image != *sheet {
        sprite.image = sheet.clone();
    }
}

/// A burst drop of slime that covers the dead (`SlimeDrop.hitCorpsesOnPop`).
#[derive(Component)]
pub struct AcidSplash;

/// `Map.ExplodeUnits` of an acid barrel on the hero.
#[allow(clippy::type_complexity)]
pub fn splash_heroes(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    mut blasts: MessageReader<AcidExplosion>,
    heroes: Query<
        (
            Entity,
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerIntro>,
            &PlayerLife,
        ),
        (With<Player>, Without<Acid>),
    >,
) {
    if is_frozen(&clock) {
        return;
    }
    for AcidExplosion {
        blast,
        heroes: reach,
        ..
    } in blasts.read()
    {
        for (hero, slot, tf, intro, life) in &heroes {
            let middle = feet_of(tf, SPRITE_OFFSET_Y) + HERO_MIDDLE;
            let slot = slot_of(slot);
            let is_safe = life.invuln > 0.0 || clock.buffs.is(slot, |b| b.is_invulnerable());
            if is_in_play(&clock, slot, intro, Some(life))
                && !is_safe
                && middle.distance(blast.pos) < *reach
            {
                let seed = time.elapsed_secs() + blast.pos.x;
                commands.entity(hero).insert(Acid::new(seed));
            }
        }
    }
}

/// Whether acid can reach the hero himself.
pub fn is_in_play(
    clock: &EnemyClock,
    slot: PlayerSlot,
    intro: Option<&PlayerIntro>,
    life: Option<&PlayerLife>,
) -> bool {
    !intro.is_some_and(|i| i.pending)
        && !life.is_some_and(|life| life.dead)
        && !clock.buffs.is(slot, |b| b.tank_bro.piloting.is_some())
        && !clock.extraction.as_deref().is_some_and(|e| e.is_boarded())
}
