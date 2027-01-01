//! Head shots (`HeadShot` of the enemies, `Mook.AnimateDecapitated`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{
    DoodadSprites, GAS_GRENADE, Mook, MookExtra, MookKind, Shock, batter_mook, feet_of,
};
use crate::flame_worm::enemy_step;
use crate::hanging::chance;
use crate::player::{EnemyExplosion, PlayerFeedback, StrikeBox};
use crate::vfx::{VfxEvent, emit_vfx};

/// `frameRate` of `AnimateDecapitated`, whose every fourth frame squirts blood.
const SQUIRT_TIME: f32 = 4.0 * 0.044455;

/// An enemy who dies, with or without his head, or covered in acid.
#[derive(Clone, Copy, Default, Debug)]
pub struct Victim {
    pub kind: MookKind,
    pub headless: bool,
    pub in_acid: bool,
    /// `ScoutMook.disarmedMaterial`.
    pub disarmed: bool,
    /// It goes on after his death.
    pub shock: Shock,
}

impl Victim {
    pub fn of(extra: Option<&MookExtra>) -> Self {
        extra.map_or_else(default, |ex| Self {
            kind: ex.kind,
            headless: ex.headless.is_some(),
            in_acid: ex.acid.is_some(),
            disarmed: ex.disarmed,
            shock: ex.shock,
        })
    }
}

impl From<MookKind> for Victim {
    fn from(kind: MookKind) -> Self {
        Self { kind, ..default() }
    }
}

/// `decapitatedMaterial` of the prefabs.
#[derive(Clone, Default)]
pub struct HeadlessSprites {
    pub trooper: Handle<Image>,
    pub jetpack: Handle<Image>,
    pub bomber: Handle<Image>,
    pub big_guy: Handle<Image>,
    pub hell_brute: Handle<Image>,
    pub grenadier: Handle<Image>,
    pub undead: Handle<Image>,
}

impl HeadlessSprites {
    /// Loads only the decapitated sheets for enemy kinds present in the level:
    /// `[trooper, jetpack, bomber, big_guy, hell_brute, grenadier, undead]`.
    pub fn load_filtered(mut load: impl FnMut(&str) -> Handle<Image>, mask: [bool; 7]) -> Self {
        let mut opt = |cond: bool, name: &str| -> Handle<Image> {
            if cond {
                load(&format!("biomes/enemies/headless_{name}.rgba"))
            } else {
                Handle::default()
            }
        };
        Self {
            trooper: opt(mask[0], "trooper"),
            jetpack: opt(mask[1], "jetpack"),
            bomber: opt(mask[2], "bomber"),
            big_guy: opt(mask[3], "big_guy"),
            hell_brute: opt(mask[4], "hell_brute"),
            grenadier: opt(mask[5], "grenadier"),
            undead: opt(mask[6], "undead"),
        }
    }

    /// The skinless one keeps his sheet.
    pub fn body(&self, kind: MookKind) -> Option<&Handle<Image>> {
        match kind {
            MookKind::Regular | MookKind::Bazooka => Some(&self.trooper),
            MookKind::Jetpack => Some(&self.jetpack),
            MookKind::Suicide => Some(&self.bomber),
            MookKind::BigGuy | MookKind::SuicideBig => Some(&self.big_guy),
            MookKind::HellBigGuy => Some(&self.hell_brute),
            MookKind::Grenadier => Some(&self.grenadier),
            MookKind::Undead => Some(&self.undead),
            _ => None,
        }
    }
}

/// The strikes of the sword of the Brolander (`Map.DecapitateUnits`).
pub const HEADSMAN: &str = "brolander_sword";

/// What a hit does to an enemy.
#[derive(Clone, Copy, Debug)]
pub enum Wound {
    /// `Damage`.
    Body(i32),
    /// He falls as soon as his head is off.
    Falls,
    /// He runs on without his head for this time.
    Runs(f32),
}

/// Whether an attack that reaches a head can tear it off (`DamageType`). `None`:
/// it does not aim at the heads (`canHeadshot`).
fn severs(class: &str, strike: Option<&StrikeBox>) -> Option<bool> {
    let class = strike.map_or(class, |strike| strike.tag);
    match class {
        "Boomerang"
        | "BrominatorUppercut"
        | "BulletBroHard"
        | "BulletDesperabro"
        | "BulletRambro"
        | "BulletSeeking"
        | "BulletSnakeBroskin"
        | "BulletTimeBro"
        | "Chakram"
        | "NoisyCricket"
        | "Projectile"
        | "broden_uppercut"
        | "broheart_sword_proj"
        | "bronan_uppercut"
        | "xebro_flip"
        | HEADSMAN => Some(true),
        GAS_GRENADE
        | "BulletPredabroShoulderCannon"
        | "DrunkRocket"
        | "FlameBullet"
        | "HeavyShell"
        | "PlasmaBullet"
        | "RemoteRocket"
        | "Rocket"
        | "RocketBombardment"
        | "RocketMassive"
        | "RocketSeeking"
        | "RocketTankbro" => Some(false),
        _ => None,
    }
}

/// `Map.HitUnits` and `HeadShot` of the enemies: a hit `height` px above the feet.
/// `seed` stands for `Random`.
pub fn wound(
    ex: &MookExtra,
    (class, strike): (&str, Option<&StrikeBox>),
    damage: i32,
    height: f32,
    seed: f32,
) -> Wound {
    use MookKind::*;
    // He does not look at the height.
    let is_sword = strike.is_some_and(|strike| strike.tag == HEADSMAN);
    let neck = ex.kind.unit_size().y * 1.5 + if strike.is_some() { 3.0 } else { 4.0 };
    let Some(severs) = severs(class, strike).filter(|_| height > neck || is_sword) else {
        return Wound::Body(damage);
    };
    if ex.headless.is_some() || ex.acid.is_some() {
        return Wound::Body(damage);
    }
    if ex.kind.is_big_guy() && ex.hp > damage {
        return Wound::Body(damage * 3);
    }
    // `DamageType.Normal`.
    let is_blunt = class == "Chakram";
    if !severs || damage * 3 < ex.hp {
        return Wound::Body(damage);
    }
    let some = chance(seed);
    match ex.kind {
        Regular | Bazooka | Jetpack | Undead => Wound::Runs(0.4 + some),
        BigGuy | HellBigGuy => Wound::Runs(0.3 + 0.4 * some),
        Grenadier if !is_blunt => Wound::Runs(0.7 + 0.7 * some),
        Suicide | SuicideBig if !is_blunt => Wound::Runs(0.4 + 0.4 * some),
        Skinless if !is_blunt => match some {
            ..0.75 => Wound::Falls,
            ..0.875 => Wound::Runs(0.4 + 0.4 * chance(seed + 1.0)),
            _ => Wound::Runs(0.0),
        },
        _ => Wound::Body(damage),
    }
}

/// The head flies off. `blow` is the speed of the bullet or the force of the blow.
pub fn tear_head_off(
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    kind: MookKind,
    feet: Vec2,
    blow: Vec2,
) {
    let is_big = kind.is_big_guy();
    let blood = VfxEvent::Blood {
        kind,
        pos: feet + Vec2::new(0.0, 16.0),
        count: match kind {
            MookKind::Skinless | MookKind::Grenadier | MookKind::Suicide | MookKind::SuicideBig => {
                40
            }
            _ => 10,
        },
        force: 50.0,
        vel: blow * Vec2::new(0.5, 0.4) + Vec2::new(50.0 * blow.x.signum(), 80.0),
    };
    emit_vfx(vfx, blood);
    let head = VfxEvent::Head {
        kind,
        feet,
        vel: blow * Vec2::new(if is_big { 0.25 } else { 0.5 }, 0.4) + Vec2::new(0.0, 60.0),
    };
    emit_vfx(vfx, head);
    emit_sfx(sfx, Sfx::Behead);
}

/// `AnimateDecapitated` and `decapitationCounter`: blood squirts out of the neck,
/// and he dies when his time is up. [`crate::doodads::update_mooks`] lets him run.
pub fn run_headless(
    mut commands: Commands,
    time: Res<Time>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    mut mooks: Query<(
        Entity,
        &mut Mook,
        &mut MookExtra,
        &mut Transform,
        &mut Sprite,
    )>,
) {
    let (Some(sprites), Some(dt)) = (sprites, enemy_step(&fb, &time)) else {
        return;
    };
    for (entity, mut mook, mut ex, mut tf, mut sprite) in &mut mooks {
        let Some(before) = ex.headless.filter(|_| mook.alive) else {
            continue;
        };
        let left = before - dt;
        ex.headless = Some(left);
        let kind = ex.kind;
        let sheet = sprites.body(Victim::of(Some(&ex)));
        if sprite.image != *sheet {
            sprite.image = sheet.clone();
        }
        let feet = feet_of(&tf, kind.frame_dims().2);
        if left <= 0.0 {
            let more = match kind {
                MookKind::Grenadier => 4,
                MookKind::Skinless | MookKind::Suicide | MookKind::SuicideBig => 15,
                _ => 1,
            };
            tf.translation.y += 2.0;
            let damage = ex.hp + more;
            batter_mook(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                Some(&sprites),
                (entity, &mut mook, &mut ex, &tf),
                damage,
                Vec2::new(0.0, 12.0),
            );
            continue;
        }
        let squirts = |time: f32| (before / time).floor() > (left / time).floor();
        if squirts(SQUIRT_TIME) {
            emit_sfx(&mut fb.sfx, Sfx::NeckSquirt);
        }
        let (often, height) = if kind.is_big_guy() {
            (SQUIRT_TIME * 0.5, 20.0)
        } else {
            (SQUIRT_TIME, 12.0)
        };
        if squirts(often) {
            let blood = VfxEvent::Blood {
                kind,
                pos: feet + Vec2::new(0.0, height),
                count: 3,
                force: 60.0,
                vel: mook.vel * Vec2::new(0.2, 0.5) + Vec2::new(0.0, 130.0),
            };
            emit_vfx(&mut fb.vfx, blood);
        }
    }
}
