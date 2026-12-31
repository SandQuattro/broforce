//! `Pig` (`Animal`, `AnimalAI`): it strolls about its place, runs from the noises of
//! the heroes, crushes those on whom it falls, and carries a hero on its back.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::brotality::Counted;
use crate::coop::PlayerSlot;
use crate::cross::Noises;
use crate::doodads::{
    DoodadSprites, Mook, MookCorpse, MookExtra, MookKind, batter_mook, feet_of, spawn_mook_entity,
    unit_in_reach,
};
use crate::player::{
    ActiveSpecialBuffs, CoopBuffs, EnemyExplosion, Player, PlayerFeedback, SPRITE_OFFSET_Y,
};
use crate::vehicles::Roofs;

/// `Platform` over its feet: the left and the right end, and the top.
const BACK: [[f32; 3]; 1] = [[-7.0, 7.0, 12.0]];

pub fn place_pig(commands: &mut Commands, sprites: &DoodadSprites, feet: Vec2) {
    let pig = spawn_mook_entity(commands, sprites, feet, MookKind::Pig, false, false);
    // Only a `Mook` tells the statistics of his death.
    let mut pig = commands.entity(pig);
    pig.insert(Counted);
    pig.entry::<Mook>().and_modify(|mut mook| mook.facing = 1.0);
}

/// `Map.DisturbWildLife` and `Animal.Alert`.
pub fn scare_pigs(
    mut fb: PlayerFeedback,
    mut noises: Noises,
    mut mooks: Query<(&mut MookExtra, &Transform), With<Mook>>,
) {
    /// `hearingRangeX` and `hearingRangeY`.
    const HEARS: Vec2 = Vec2::new(50.0, 200.0);
    const PANICS: f32 = 0.9;

    let noises = noises.listen(&fb);
    for (mut ex, tf) in &mut mooks {
        if ex.kind != MookKind::Pig {
            continue;
        }
        let feet = feet_of(tf, ex.kind.frame_dims().2);
        for noise in noises.iter().filter(|noise| !noise.is_hostile) {
            let way = feet - noise.at;
            if !way.abs().cmplt(HEARS + noise.range).all() {
                continue;
            }
            if ex.panic <= 0.0 {
                ex.panic_dir = if way.x < 0.0 { -1.0 } else { 1.0 };
                emit_sfx(&mut fb.sfx, ex.kind.voice(Sfx::MookPanic));
            }
            ex.panic = ex.panic.max(PANICS);
        }
    }
}

/// `Animal.RunFalling` of a live and of a dead one: it crushes one enemy and bounces.
pub fn fall_on_others(
    mut commands: Commands,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    mut bodies: Query<(Entity, &mut MookCorpse, &Transform, &Sprite)>,
) {
    const FALLS: f32 = -50.0;
    /// `squashRange`.
    const REACH: Vec2 = Vec2::splat(7.0);
    const DAMAGE: i32 = 3;
    const BOUNCE: f32 = 160.0;

    let live = mooks.iter().filter(|(_, mook, ex, _)| {
        ex.kind == MookKind::Pig && mook.alive && !mook.grounded && mook.vel.y < FALLS
    });
    let live =
        live.map(|(pig, mook, ex, tf)| (pig, feet_of(tf, ex.kind.frame_dims().2), mook.facing));
    let dead = bodies
        .iter()
        .filter(|(_, body, ..)| body.kind == MookKind::Pig && !body.grounded && body.vel.y < FALLS);
    let dead = dead.map(|(pig, body, tf, sprite)| {
        let facing = if sprite.flip_x { -1.0 } else { 1.0 };
        (pig, body.feet(tf), facing)
    });
    let falling: Vec<_> = live.chain(dead).collect();
    for (pig, feet, facing) in falling {
        let below = mooks.iter_mut().find(|(other, mook, ex, tf)| {
            let theirs = feet_of(tf, ex.kind.frame_dims().2);
            let size = ex.kind.unit_size();
            *other != pig && mook.alive && unit_in_reach(feet + Vec2::Y * 2.0, REACH, theirs, size)
        });
        let Some((victim, mut mook, mut ex, tf)) = below else {
            continue;
        };
        batter_mook(
            &mut commands,
            &mut fb,
            &mut enemy_booms,
            sprites.as_deref(),
            (victim, &mut mook, &mut ex, tf),
            DAMAGE,
            Vec2::new(facing * 100.0, 30.0),
        );
        emit_sfx(&mut fb.sfx, Sfx::PigSquash);
        if let Ok((_, mut mook, mut ex, _)) = mooks.get_mut(pig) {
            mook.vel.y = BOUNCE;
            ex.fall_start_y = feet.y;
        } else if let Ok((_, mut body, ..)) = bodies.get_mut(pig) {
            body.vel.y = BOUNCE;
        }
    }
}

/// The back goes along with the pig, also with a dead one.
#[allow(clippy::type_complexity)]
pub fn lay_backs(
    mut commands: Commands,
    pigs: Query<
        (Entity, &Transform, Option<&MookExtra>, Option<&MookCorpse>),
        Or<(With<Mook>, With<MookCorpse>)>,
    >,
    heroes: Query<(Option<&PlayerSlot>, &Transform), With<Player>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    mut coop_buffs: Option<ResMut<CoopBuffs>>,
) {
    let mut over_slot = [false; crate::coop::MAX_LOCAL_PLAYERS];
    for (pig, tf, ex, body) in &pigs {
        let kind = ex.map(|ex| ex.kind).or(body.map(|body| body.kind));
        if kind == Some(MookKind::Pig) {
            let feet = feet_of(tf, MookKind::Pig.frame_dims().2);
            let back = Roofs::over(feet, &BACK);
            for (slot, hero) in &heroes {
                let idx = slot.copied().unwrap_or(PlayerSlot::P1).index();
                over_slot[idx] |= is_over(hero, &back);
            }
            commands.entity(pig).try_insert(back);
        }
    }
    if let Some(p1) = buffs.as_deref_mut() {
        p1.is_over_pig = over_slot[0];
        if let Some(cb) = coop_buffs.as_deref_mut() {
            for (i, slot) in cb.slots.iter_mut().enumerate() {
                slot.is_over_pig = over_slot[i + 1];
            }
        }
    }
}

/// The three rays of `BroBase.StartMelee`.
fn is_over(hero: &Transform, back: &Roofs) -> bool {
    const FROM: f32 = 5.0;
    const LENGTH: f32 = 16.0;
    let feet = hero.translation.truncate() - Vec2::Y * SPRITE_OFFSET_Y;
    let from = feet.y + FROM;
    back.0.iter().any(|back| {
        (from - LENGTH..from).contains(&back.top)
            && [0.0, 4.0, -4.0]
                .iter()
                .any(|dx| (back.min_x..=back.max_x).contains(&(feet.x + dx)))
    })
}
