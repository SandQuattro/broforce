//! The box of a telephone pole in the City (`TelephoneTransfomerBox`, a
//! `DoodadDestroyable`): it hangs there until the first blow, crushes those below it, and
//! shoots bolts of plasma when it lands.

use bevy::prelude::*;

use crate::assets::bro_defs;
use crate::assets::decor_prefabs::TransformerDef;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::cars::{
    ACTIVE_MARGIN, CRUSH_AT, CRUSH_DAMAGE, DAMAGE_DELAY, DAMAGED, Fall, WHOLE, WRECK, shake,
};
use crate::coop::{MAX_LOCAL_PLAYERS, PlayerSlot, slot_of};
use crate::doodads::{DoodadSprites, EnemyBullet, HeroPlace, Mook, MookExtra, unit_in_reach};
use crate::flame_worm::{enemy_step, strike_all};
use crate::parallax::ParallaxCamera;
use crate::player::{Bullet, EnemyExplosion, Player, PlayerFeedback, spawn_primary_shot};
use crate::terrain::TerrainGrid;
use crate::vehicles::{Footing, Roofs, is_near};
use crate::vfx::{VfxEvent, emit_vfx};

/// `StepOn`: the slowest fall of the hero that hurts it, and where his rays meet it.
const HARD_STEP: f32 = 250.0;
const STEP_REACH: Vec2 = Vec2::new(6.0, 5.0);
/// `plasmaProjectile`, and how fast the bolts are on both sides.
const PLASMA: bro_defs::ProjectileDef = bro_defs::BROS[18].projectile;
const BOLT_SPEEDS: [f32; 3] = [300.0, 200.0, 100.0];

#[derive(Component)]
#[require(Roofs)]
pub struct Transformer {
    def: &'static TransformerDef,
    fall: Fall,
    look: usize,
    health: i32,
    spared: f32,
    /// `waitForDamageToFall`.
    hangs: bool,
    /// `shootPlasmaBoltsOnGroundImpact`.
    is_charged: bool,
}

impl Transformer {
    pub fn new(def: &'static TransformerDef, at: Vec2) -> Self {
        Self {
            def,
            fall: Fall::from(at),
            look: WHOLE,
            health: def.health,
            spared: 0.0,
            hangs: true,
            is_charged: true,
        }
    }

    fn shell(&self) -> Shell {
        let [left, low, right, top] = self.def.shell;
        let (min, max) = (Vec2::new(left, low), Vec2::new(right, top));
        Shell {
            center: self.fall.at + (min + max) * 0.5,
            half: (max - min) * 0.5,
            round: 0.0,
        }
    }

    /// `Damage`.
    fn take(&mut self, damage: i32, fb: &mut PlayerFeedback) {
        self.hangs = false;
        if self.spared > 0.0 || self.look == WRECK {
            return;
        }
        self.health -= damage;
        if self.health <= 0 {
            self.burn_out(fb);
        } else if self.look == WHOLE {
            self.look = DAMAGED;
            self.spared = DAMAGE_DELAY;
        }
    }

    /// `Death`.
    fn burn_out(&mut self, fb: &mut PlayerFeedback) {
        self.look = WRECK;
        self.spark(fb);
    }

    /// `CreateSparkParticles`.
    fn spark(&self, fb: &mut PlayerFeedback) {
        let sparks = VfxEvent::Dots {
            color: Color::srgb(1.0, 0.875, 0.26),
            pos: self.fall.at,
            spread: Vec2::splat(self.def.half),
            force: 1.0,
            vel: Vec2::new(0.0, 50.0),
            count: 30,
        };
        emit_vfx(&mut fb.vfx, sparks);
    }

    /// `Land`. No pole is so low that it is whole after its fall.
    fn land(&mut self, commands: &mut Commands, fb: &mut PlayerFeedback) {
        if self.look != WRECK {
            self.burn_out(fb);
        }
        emit_sfx(&mut fb.sfx, Sfx::CarLand);
        shake(fb, 0.3);
        if !std::mem::take(&mut self.is_charged) {
            return;
        }
        self.spark(fb);
        for side in [-1.0, 1.0] {
            let from = self.fall.at + Vec2::X * side * (self.def.half + 2.0);
            for speed in BOLT_SPEEDS {
                let vel = Vec2::X * side * speed;
                spawn_primary_shot(commands, from, vel, PLASMA, 1, None, Color::NONE, false);
            }
        }
    }
}

/// `DoodadDestroyable.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_transformers(
    time: Res<Time>,
    grid: Res<TerrainGrid>,
    mut blows: Blows,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    heroes: Query<(Option<&PlayerSlot>, &Player)>,
    mut fell: Local<[f32; MAX_LOCAL_PLAYERS]>,
    views: Query<&Transform, (With<ParallaxCamera>, Without<Transformer>)>,
    mut boxes: Query<
        (
            Entity,
            &mut Transformer,
            &mut Sprite,
            &mut Roofs,
            &mut Transform,
        ),
        (
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
            Without<EnemyBullet>,
        ),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
) {
    let whole = boxes.iter().filter(|(_, thing, ..)| thing.look != WRECK);
    let (whole, shells): (Vec<Entity>, Vec<Shell>) = whole
        .map(|(entity, thing, ..)| (entity, thing.shell()))
        .unzip();
    let struck = blows.at_doodads(&shells);
    let Some(dt) = enemy_step(&blows.fb, &time) else {
        return;
    };
    let places = hero.all_feet();
    let fell_before = std::mem::take(&mut *fell);
    for (slot, hero) in &heroes {
        fell[slot_of(slot).index()] = hero.vel.y;
    }
    let steps_hard = |slot: PlayerSlot| fell_before[slot.index()] < -HARD_STEP;
    let sprites = sprites.as_deref();
    let (commands, fb) = (&mut blows.commands, &mut blows.fb);
    for (entity, mut thing, mut sprite, mut roofs, mut tf) in &mut boxes {
        let before = thing.look;
        thing.spared -= dt;
        for (i, damage) in &struck {
            if whole[*i] == entity {
                thing.take(*damage, fb);
            }
        }
        let shell = thing.shell();
        let top = shell.center + Vec2::Y * shell.half.y;
        let reach = STEP_REACH + Vec2::X * shell.half.x;
        let is_on_it = |feet: Vec2| (feet - top).abs().cmple(reach).all();
        for (slot, feet) in hero.all() {
            if steps_hard(slot) && is_on_it(feet) {
                thing.take(1, fb);
            }
        }
        let is_active = views
            .single()
            .map_or(true, |view| is_near(view, thing.fall.at, ACTIVE_MARGIN));
        if is_active && !thing.hangs {
            let ground = Footing::feel(&grid, thing.fall.at, [0.0]).ground;
            if thing.fall.go(ground, dt).is_some() {
                thing.land(commands, fb);
            }
            if thing.fall.speed < 0.0 && thing.look != WRECK {
                let point = thing.fall.at + CRUSH_AT;
                let reach = Vec2::new(thing.def.half - 4.0, 6.0);
                strike_all(
                    commands,
                    fb,
                    &mut enemy_booms,
                    sprites,
                    &mut mooks,
                    &places,
                    (CRUSH_DAMAGE, Vec2::new(0.0, thing.fall.speed)),
                    |kind, feet| unit_in_reach(point, reach, feet, kind.unit_size()),
                );
            }
        }
        if let Some(rect) = sprite.rect.as_mut() {
            let aside = Vec2::X * rect.width() * (thing.look - before) as f32;
            *rect = Rect::from_corners(rect.min + aside, rect.max + aside);
        }
        let [left, _, right, top] = thing.def.shell;
        *roofs = match thing.look {
            WRECK => Roofs::default(),
            _ => Roofs::over(thing.fall.at, &[[left, right, top]]),
        };
        (tf.translation.x, tf.translation.y) = thing.fall.seen_at().into();
    }
}
