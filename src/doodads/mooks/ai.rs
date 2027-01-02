//! Status ticks (burning, panic, dance, stun) and per-frame AI / targeting / melee
//! decision logic for [`super::update_mooks`].

use bevy::prelude::*;

use super::{Mook, MookExtra, trigger_suicide_detonation, wall_ahead};
use crate::alien_war::{DOG_JAWS, Fighter, XENOMORPH_JAWS};
use crate::audio::{Sfx, emit_sfx};
use crate::beheading::Victim;
use crate::coop::PlayerSlot;
use crate::dogs::HOP;
use crate::doodads::DoodadSprites;
use crate::doodads::brutes::brute_strikes;
use crate::doodads::corpses::spawn_mook_corpse;
use crate::doodads::fire::Blaze;
use crate::doodads::mook_kinds::MookKind;
use crate::doodads::mook_mind::{Foe, Nature, Senses, Word};
use crate::doodads::nearest;
use crate::doors::{HALF_WIDTH, door_on_way};
use crate::gore;
use crate::hearing::{Whisper, ask, emit_whisper};
use crate::idle::Idle;
use crate::melter;
use crate::player::ActiveSpecialBuffs;
use crate::scenes::{Acting, Deed, Stance};
use crate::scout::{Led, Scout};
use crate::terrain::{TerrainGrid, sweep_solid_centered};
use crate::undead_bomber::leap;
use crate::vehicles::is_near;
use crate::vfx::{DustKind, VfxEvent, emit_vfx, puff_dust};

/// The flames on a burning enemy, and `fireSpreadRate`.
const FLAME_RATE: f32 = 0.13;
const FIRE_SPREAD_RATE: f32 = 0.067;

/// `Map.IsEnemyUnitNearby` of those who run at the hero.
const TOUCHES: Vec2 = Vec2::splat(24.0);

/// A hero whom the enemies can see.
#[derive(Clone, Copy)]
pub(super) struct Mark<'a> {
    pub slot: PlayerSlot,
    pub feet: Vec2,
    pub buffs: Option<&'a ActiveSpecialBuffs>,
}

impl Mark<'_> {
    fn is(&self, what: impl FnOnce(&ActiveSpecialBuffs) -> bool) -> bool {
        self.buffs.is_some_and(what)
    }
}

/// Frame-wide context shared across every enemy during `update_mooks`.
pub(super) struct WorldContext<'a> {
    pub grid: &'a TerrainGrid,
    pub view: Option<&'a Transform>,
    pub elapsed: f32,
    pub dt: f32,
    pub is_hard: bool,
    pub targets: &'a [Vec2],
    pub heroes: &'a [Vec2],
    pub villagers: &'a [(Foe, Vec2)],
    pub turkeys: &'a [Vec2],
    pub marks: &'a [Mark<'a>],
    pub riders: &'a [(Entity, Vec2)],
}

/// Active status flags after ticking burning, panic, dance, and stun.
#[derive(Clone, Copy)]
pub(super) struct StatusTick {
    pub burning: bool,
    pub panicking: bool,
    pub dancing: bool,
    pub stunned: bool,
    pub is_blind: bool,
}

/// Per-frame steering and combat decisions produced before movement.
pub(super) struct BehaviorDecision {
    pub kind: MookKind,
    pub nature: Option<Nature>,
    pub deed: Option<Deed>,
    pub alert: bool,
    pub is_alert: bool,
    pub is_curious: bool,
    pub on_chute: bool,
    pub flies: bool,
    pub attracted_turkey: Option<Vec2>,
    pub keys: Option<crate::pathing::Keys>,
    pub dir: f32,
    pub is_ball: bool,
    pub at_rest: bool,
    pub hunting: bool,
    pub thinks: bool,
    pub is_pig: bool,
    pub hero_melee_hit: Option<PlayerSlot>,
    pub rider_melee_hit: Option<(Entity, Vec2)>,
}

/// Ticks burning, panic, dance, and stun timers. Returns `None` if the mook died
/// from fire or is a `LostSoul` (handled by `lost_soul::fly_souls`).
#[allow(clippy::too_many_arguments)]
pub(super) fn tick_status(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    entity: Entity,
    kind_init: MookKind,
    pos: Vec2,
    corpse_pos: Vec2,
    dt: f32,
    mook: &mut Mook,
    mut extra: Option<&mut MookExtra>,
    sprite: &mut Sprite,
    booms: &mut Option<ResMut<Messages<crate::player::Explosion>>>,
    enemy_booms: &mut Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
) -> Option<(Victim, StatusTick)> {
    // Tick burning, panic & dance timers.
    let mut burning = false;
    let mut panicking = false;
    let mut dancing = false;
    let mut is_burnt = false;
    if let Some(ex) = extra.as_deref_mut() {
        if ex.burning > 0.0 {
            // The fire neither frightens nor stops an `AlienBrute`.
            burning = ex.kind != MookKind::AlienBrute;
            ex.burn_vfx -= dt;
            if ex.burn_vfx <= 0.0 {
                ex.burn_vfx += FLAME_RATE;
                let height = ex.kind.unit_size().y;
                let pos = pos + Vec2::new(0.0, height);
                emit_vfx(vfx, VfxEvent::BodyFlame { pos });
            }
            // `BurnOthers`.
            ex.burn_spread -= dt;
            if ex.burn_spread <= 0.0 {
                ex.burn_spread += FIRE_SPREAD_RATE;
                commands.spawn(Blaze::new(16.0, 0).at(pos));
            }
            // `RunBurning` and `StopBurning`.
            ex.burning = (ex.burning - 2.0 * dt).max(0.0);
            if ex.burning <= 0.0 {
                ex.panic = 0.0;
                mook.vel.x = 0.0;
                ex.hp -= ex.burn_damage;
                is_burnt = ex.hp <= 0 || ex.kind.is_bomber();
            }
        }
        if ex.panic > 0.0 {
            panicking = true;
            ex.panic = (ex.panic - dt).max(0.0);
        }
        if ex.dance > 0.0 {
            dancing = true;
            ex.dance = (ex.dance - dt).max(0.0);
        }
    }
    let who = Victim::of(extra.as_deref());
    if let Some(ex) = extra.as_deref_mut()
        && ex.jetpack_spiral.tick_timers(mook, pos, dt, sfx, vfx)
    {
        super::explode_jetpack(commands, entity, mook, Some(ex), who, pos, booms, sfx, vfx);
        return None;
    }
    if is_burnt {
        mook.alive = false;
        if let Some(para) = extra.as_deref_mut().and_then(|e| e.parachute.take()) {
            commands.entity(para).try_despawn();
        }
        commands.entity(entity).try_despawn();
        commands.entity(mook.gun).try_despawn();
        if kind_init.is_bomber() {
            // `MookSuicide.StopBurning -> MakeEffects` (`MookSuicide.cs:496`):
            // ignited dynamite bomber detonates when its burn expires.
            trigger_suicide_detonation(commands, who, pos, booms, enemy_booms, sfx, vfx);
        } else {
            spawn_mook_corpse(
                commands,
                Some(sprites),
                corpse_pos,
                Vec2::ZERO,
                mook.facing,
                who,
                extra.as_deref().map(|ex| ex.hp),
            );
            emit_sfx(sfx, kind_init.voice(Sfx::MookDeath));
            emit_sfx(sfx, Sfx::GibSplat);
            gore::bleed(vfx, kind_init, pos, Vec2::ZERO);
        }
        return None;
    }

    let stunned = mook.stun > 0.0;
    let is_blind = extra.as_deref().is_some_and(|ex| ex.blind > 0.0);
    if stunned {
        mook.stun = (mook.stun - dt).max(0.0);
    } else if sprite.color != Color::WHITE {
        sprite.color = Color::WHITE;
    }
    if kind_init == MookKind::LostSoul {
        // [`lost_soul::fly_souls`] moves it.
        return None;
    }

    Some((
        who,
        StatusTick {
            burning,
            panicking,
            dancing,
            stunned,
            is_blind,
        },
    ))
}

/// Runs scripted scenes, turkey attraction, `Mind`, LOS target scanning, steering,
/// melee contact checks, and suicide detonation. Returns `None` if the mook leaped
/// (undead bomber) or detonated this frame.
#[allow(clippy::too_many_arguments)]
pub(super) fn decide_behavior(
    world: &WorldContext<'_>,
    foes: &[Fighter],
    entity: Entity,
    kind_init: MookKind,
    pos: Vec2,
    is_still: bool,
    who: Victim,
    status: StatusTick,
    mook: &mut Mook,
    mut extra: Option<&mut MookExtra>,
    idle: &mut Idle,
    mut led: Option<&mut Led>,
    scout: Option<Mut<'_, Scout>>,
    acting: &mut Option<Mut<'_, Acting>>,
    commands: &mut Commands,
    booms: &mut Option<ResMut<Messages<crate::player::Explosion>>>,
    enemy_booms: &mut Option<ResMut<Messages<crate::player::EnemyExplosion>>>,
    sfx: &mut Option<ResMut<Messages<Sfx>>>,
    vfx: &mut Option<ResMut<Messages<VfxEvent>>>,
    whispers: &mut Option<ResMut<Messages<Whisper>>>,
) -> Option<BehaviorDecision> {
    let StatusTick {
        burning,
        panicking,
        dancing,
        stunned,
        is_blind,
    } = status;
    let dt = world.dt;
    let grid = world.grid;

    let mut deed = None;
    if let Some(actor) = acting.as_deref_mut() {
        let stance = Stance {
            feet: pos,
            facing: mook.facing,
            grounded: mook.grounded,
            half_width: Some(kind_init.half_width().unwrap_or(HALF_WIDTH)),
        };
        let is_upset = panicking || burning;
        if !(stunned || dancing || is_upset) {
            deed = actor.step(grid, stance, dt);
        }
        if is_upset || deed.is_none() && !(stunned || dancing) {
            if let Some(ex) = extra.as_deref_mut() {
                ex.mind.end_scene(actor.is_alerted);
                if ex.kind == MookKind::AlienBrute && actor.is_alerted {
                    ex.brute.on = true;
                }
            }
            commands.entity(entity).remove::<Acting>();
            *acting = None;
        }
    }

    // `SachelPackTurkey` (`Map.AttractMooks(X, Y, 200f, 100f)`): Mooks within
    // 200×100 px enter `MentalState.Attracted`, forget the hero, do not shoot,
    // and walk straight up to the delicious turkey decoy!
    let lure = extra.as_deref().and_then(|e| e.lure);
    let attracted_turkey = if stunned || dancing || panicking || burning || acting.is_some() {
        None
    } else if lure.is_some() {
        lure
    } else {
        world
            .turkeys
            .iter()
            .copied()
            .filter(|t| {
                (t.x - pos.x).abs() <= crate::player::bros::macbrover::TURKEY_ATTRACT_X + 8.0
                    && (t.y - (pos.y + 8.0)).abs()
                        <= crate::player::bros::macbrover::TURKEY_ATTRACT_Y + 8.0
            })
            .min_by(|a, b| {
                a.distance_squared(pos)
                    .partial_cmp(&b.distance_squared(pos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    };
    // `AnimalAI.Attract` does nothing.
    let is_pig = kind_init == MookKind::Pig;
    let mut attracted_turkey = attracted_turkey.filter(|_| !is_pig);

    // A soldier looks for the others only when his mind tells him to.
    let nature = Nature::of(kind_init, world.is_hard);
    let mut thinks = false;
    if let (Some(nature), Some(ex)) = (&nature, extra.as_deref_mut()) {
        let seed = world.elapsed + pos.x;
        if panicking || burning {
            ex.mind.panic(true);
        } else {
            ex.mind.recover();
            if lure.is_some() {
                ex.mind.follow();
            } else if let Some(turkey) = attracted_turkey.take() {
                ex.mind.attract(turkey, seed);
            }
            let is_sent = led.is_some() && !ex.mind.is_busy();
            thinks = !(stunned || dancing || acting.is_some() || is_sent || lure.is_some());
        }
        if thinks {
            let others: Vec<_> = (world.villagers.iter().copied())
                .chain(foes.iter().map(|foe| (Foe::Alien, foe.middle())))
                .collect();
            let is_touched = foes.iter().any(|foe| foe.is_in_reach(pos, TOUCHES))
                || (world.villagers.iter()).any(|(_, at)| (*at - pos).abs().cmplt(TOUCHES).all());
            let senses = Senses {
                grid,
                feet: pos,
                stands: is_still,
                heroes: world.heroes,
                others: &others,
                is_touched,
                is_blind,
                seed,
            };
            deed = Some(ex.mind.step(nature, &senses, mook.facing, dt));
            ex.attracted = ex.mind.is_attracted();
        }
        // `CanLaugh`: the sounds of these have no laughter.
        let is_mute = matches!(kind_init, MookKind::Dog | MookKind::MegaDog);
        let word = (ex.mind.says.take()).filter(|word| !is_mute || *word != Word::Laugh);
        let sound = match word {
            Some(Word::Greeting) => Some(kind_init.voice(Sfx::MookAlert)),
            Some(Word::Laugh) => Some(kind_init.voice(Sfx::MookMocks)),
            Some(Word::Scream) => Some(match kind_init {
                MookKind::UndeadBomber => Sfx::BomberCharge,
                MookKind::Skinless => Sfx::SkinlessScream,
                _ => Sfx::SuicideScream,
            }),
            Some(Word::Question) => {
                ask(sfx, vfx, entity, kind_init);
                None
            }
            Some(Word::Start) | None => None,
        };
        if let Some(sound) = sound {
            emit_sfx(sfx, sound);
        }
        if matches!(word, Some(Word::Greeting | Word::Laugh | Word::Start)) {
            let pos = pos + Vec2::new(0.0, 28.0);
            emit_vfx(vfx, VfxEvent::AlertBubble { pos });
        }
        if word == Some(Word::Greeting) && kind_init.is_dog() {
            // `MookDog.PlayGreetingSound`.
            let (at, reach) = (pos, Vec2::new(80.0, 32.0));
            emit_whisper(whispers, Whisper::Around { at, reach });
        }
        if word == Some(Word::Scream) {
            let at = pos + Vec2::X * 20.0 * mook.facing;
            emit_whisper(whispers, Whisper::Cry { at, range: 70.0 });
        }
    }
    let targets = || {
        world
            .targets
            .iter()
            .copied()
            .chain(foes.iter().map(|foe| foe.feet))
    };

    // Hologram decoys and the hero are equally valid alert targets when
    // within range and unobstructed by solid terrain (superseded by turkey lure).
    let sight_x = match kind_init {
        MookKind::Scout | MookKind::AlienBrute => 300.0,
        MookKind::AlienMelter => 240.0,
        _ => 180.0,
    };
    // `sightRangeY` of the scout and the brute, who see only what is in front
    // of them.
    let facing = mook.facing;
    let is_lit = extra.as_deref().is_some_and(|ex| ex.suicide_armed);
    let notices = |d: Vec2| match kind_init {
        MookKind::Scout | MookKind::AlienBrute => (d.y - 10.0).abs() <= 20.0 && d.x * facing > -5.0,
        MookKind::AlienMelter => is_still && d.y.abs() <= 32.0 && (is_lit || d.x * facing > 0.0),
        // [`crate::warlock::cast_spells`], [`boomer::vomit_at_hero`],
        // [`crate::hell_brute::raise_flames`], and
        // [`crate::alien_ai::run_climbers`] look for the hero.
        MookKind::Warlock
        | MookKind::HellBigGuy
        | MookKind::AlienFaceHugger
        | MookKind::AlienXenomorph
        | MookKind::Pig => false,
        kind => nature.is_none() && !kind.is_boomer(),
    };
    let target = if stunned
        || dancing
        || panicking
        || burning
        || attracted_turkey.is_some()
        || acting.is_some()
    {
        None
    } else {
        let eye = pos + Vec2::new(0.0, 10.0);
        targets()
            .filter(|p| {
                let d = *p - pos;
                d.x.abs() < sight_x
                    && d.y.abs() < 90.0
                    && notices(d)
                    && !sweep_solid_centered(grid, eye, *p + Vec2::new(0.0, 10.0), Vec2::splat(2.0))
                    && door_on_way(grid, eye, *p + Vec2::new(0.0, 10.0)).is_none()
            })
            .min_by(|a, b| {
                a.distance_squared(pos)
                    .partial_cmp(&b.distance_squared(pos))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    };
    let target = match (scout, target) {
        (Some(mut scout), Some(hero)) => {
            // `PolymorphicAI.LookForPlayer`.
            if world
                .view
                .is_none_or(|view| is_near(view, pos, Vec2::splat(-8.0)))
            {
                scout.alert(hero, Some(hero));
            }
            None
        }
        (_, target) => target,
    };
    let is_alert = acting.is_none() && extra.as_deref().is_some_and(|ex| ex.mind.is_alert());
    let is_curious = extra.as_deref().is_some_and(|ex| ex.mind.is_curious());
    let (alert, dx) = match target {
        Some(p) => (true, p.x - pos.x),
        None => (is_alert, 0.0),
    };
    let kind = extra.as_deref().map(|e| e.kind).unwrap_or_default();
    let on_chute = extra.as_deref().is_some_and(|e| e.parachute.is_some());
    let mut flies = false;
    if let Some(ex) = extra.as_deref_mut() {
        // `MookJetpack.Update`.
        if alert || is_curious {
            ex.alerted_for += dt;
        }
        flies = ex.flies();
    }
    let led_by = led.as_deref_mut().and_then(|led| led.keys.take());
    let led_by = led_by.filter(|_| !on_chute);
    let mut keys = None;
    let mut dir: f32 = 0.0;
    let is_fuse_out = (nature.as_ref().zip(extra.as_deref_mut()))
        .is_some_and(|(nature, ex)| ex.mind.burn_fuse(nature, dt));
    // `IsIncapacitated`: one who is stunned presses nothing.
    let mut detonate_suicide = is_fuse_out && !stunned;
    let mut is_ball = false;
    let mut touches_hero = None;
    let mut touches_rider = None;
    let mut at_rest = false;
    let hunting = extra.as_deref().is_some_and(|e| e.brute.on);

    // `Map.HitLivingUnits`: a blow hits one unit, so it hurts the mook on the
    // hero's back only where it does not reach the hero.
    let meets = |reaches: &dyn Fn(Vec2) -> bool| {
        let hero = (world.marks.iter().copied())
            .filter(|mark| reaches(mark.feet))
            .min_by(|a, b| {
                let [a, b] = [a, b].map(|mark| mark.feet.distance_squared(pos));
                a.total_cmp(&b)
            });
        let rider = world.riders.iter().find(|(_, feet)| reaches(*feet));
        (
            hero,
            rider.map(|(rider, _)| *rider).filter(|_| hero.is_none()),
        )
    };

    if stunned || dancing {
        // FlashBang / Freeze stun or Mariachi dance: stand still, no turning or firing.
        if hunting && let Some(ex) = extra.as_deref_mut() {
            ex.brute.halt((ex.brute.rest - dt).max(0.0));
        }
    } else if let Some(deed) = deed {
        if deed.greets {
            emit_sfx(sfx, kind.voice(Sfx::MookAlert));
            let pos = pos + Vec2::new(0.0, 28.0);
            emit_vfx(vfx, VfxEvent::AlertBubble { pos });
        }
        if deed.special_sound {
            emit_sfx(sfx, kind.special_sound());
        }
        if deed.questions {
            ask(sfx, vfx, entity, kind);
        }
        if deed.laughs && !matches!(kind, MookKind::Dog | MookKind::MegaDog) {
            emit_sfx(sfx, kind.voice(Sfx::MookMocks));
            emit_vfx(
                vfx,
                VfxEvent::AlertBubble {
                    pos: pos + Vec2::new(0.0, 28.0),
                },
            );
        }
        dir = deed.side;
        if dir != 0.0 {
            mook.facing = dir;
        }
        at_rest = thinks && !alert;
        detonate_suicide |= kind.is_bomber() && deed.fires;
        if kind.is_bomber() && deed.leaps && !detonate_suicide {
            leap(commands, entity, mook, sfx);
            return None;
        }
        if let Some(ex) = extra.as_deref_mut().filter(|_| kind.is_dog()) {
            if deed.leaps {
                let is_wall = wall_ahead(grid, pos + Vec2::Y * 6.0, mook.facing, 14.0);
                let force = if is_wall.is_some() {
                    HOP
                } else {
                    kind.pounce()
                };
                let dust = puff_dust(DustKind::Jump, pos, mook.vel.x, mook.facing, false);
                emit_vfx(vfx, dust);
                (mook.vel.y, mook.grounded) = (force, false);
                emit_sfx(sfx, kind.leap_cry());
            }
            ex.numb_jaws -= dt;
            ex.bites = deed.fires && ex.numb_jaws <= 0.0;
            if ex.bites {
                let size = MookKind::Regular.unit_size();
                (touches_hero, touches_rider) =
                    meets(&|at| DOG_JAWS.hold(pos, mook.facing, at, size));
            }
            if ex.blast_x.abs() > 20.0 {
                dir = 0.0;
            }
        }
    } else if kind == MookKind::AlienMelter
        && let Some(ex) = extra.as_deref_mut()
        && (ex.suicide_armed || mook.grounded && (alert || ex.roused && !world.marks.is_empty()))
    {
        // `AlienMelterAI.GetInput`.
        is_ball = true;
        if !ex.suicide_armed {
            ex.suicide_armed = true;
            let heroes = world.marks.iter().map(|mark| mark.feet);
            if let Some(hero) = nearest(heroes, pos).filter(|_| ex.roused && !alert) {
                mook.facing = (hero.x - pos.x).signum();
            }
            ex.suicide_timer = melter::FUSE_TIME;
            (mook.frame, mook.frame_counter) = (0, 0.0);
            emit_sfx(sfx, kind.voice(Sfx::MookAlert));
            emit_sfx(sfx, Sfx::MelterCurl);
            let bubble = VfxEvent::AlertBubble {
                pos: pos + Vec2::new(0.0, 28.0),
            };
            emit_vfx(vfx, bubble);
        }
        ex.suicide_timer -= dt * melter::FUSE_SPEED;
        detonate_suicide = ex.suicide_timer <= 0.0;
        if alert && dx.abs() > 2.0 {
            mook.facing = dx.signum();
        }
        if panicking {
            mook.facing = ex.panic_dir;
        }
        if !melter::curls(ex.suicide_timer) {
            dir = mook.facing;
            let is_near = targets().any(|hero| {
                let way = hero - pos;
                way.x * dir > 0.0 && way.abs().cmple(melter::NEAR).all()
            });
            if is_near {
                ex.suicide_timer = ex.suicide_timer.min(melter::NEAR_FUSE);
            }
            if foes
                .iter()
                .any(|foe| foe.is_in_reach(pos, melter::FOE_NEAR))
            {
                ex.suicide_timer = ex.suicide_timer.min(melter::FOE_FUSE);
            }
        }
    } else if kind == MookKind::AlienBrute
        && attracted_turkey.is_none()
        && let Some(ex) = extra.as_deref_mut()
        && (alert || hunting || ex.brute.rest > 0.0)
    {
        let prey = targets().min_by(|a, b| {
            let [a, b] = [a, b].map(|p| p.distance_squared(pos));
            a.total_cmp(&b)
        });
        if alert && !hunting {
            // `PolymorphicAI.FullyAlert`.
            ex.brute.on = true;
            ex.brute.halt(0.42);
            ex.brute.look_at = target.map(|p| p.x);
        }
        let chance = (mook.frame as f32 * 37.0 + pos.x * 0.7).sin() * 0.5 + 0.5;
        dir = ex.brute.think(grid, mook, pos, prey, chance, dt);
        if ex.brute.hurts() {
            let size = MookKind::Regular.unit_size();
            (touches_hero, touches_rider) = meets(&|at| brute_strikes(pos, mook.facing, at, size));
        }
    } else if panicking || burning {
        if let Some(ex) = extra.as_deref_mut() {
            if ex.panic_dir == 0.0 {
                ex.panic_dir = if mook.facing != 0.0 { mook.facing } else { 1.0 };
            }
            dir = ex.panic_dir;
            mook.facing = dir.signum();
        }
    } else if let Some(tpos) = attracted_turkey {
        if let Some(ex) = extra.as_deref_mut()
            && !ex.attracted
            && lure.is_none()
        {
            ex.attracted = true;
            emit_sfx(sfx, kind.voice(Sfx::MookAlert));
            emit_vfx(
                vfx,
                VfxEvent::AlertBubble {
                    pos: pos + Vec2::new(0.0, 28.0),
                },
            );
        }
        let tdx = tpos.x - pos.x;
        if tdx.abs() > 2.0 {
            mook.facing = tdx.signum();
        }
        if tdx.abs() > if lure.is_some() { 1.0 } else { 10.0 } {
            dir = mook.facing;
        }
    } else if alert {
        if let Some(ex) = extra.as_deref_mut() {
            ex.attracted = false;
        }
        // `AlienMosquito`.
        if dx.abs() > 2.0 {
            mook.facing = dx.signum();
        }
        if dx.abs() > 72.0 {
            dir = mook.facing;
        }
    } else if let Some(led_by) = led_by {
        dir = led_by.side();
        keys = Some(led_by);
        if kind == MookKind::AlienXenomorph && led.as_deref().is_some_and(|led| led.bites) {
            let size = MookKind::Regular.unit_size();
            (touches_hero, touches_rider) =
                meets(&|at| XENOMORPH_JAWS.hold(pos, mook.facing, at, size));
        }
    } else {
        if let Some(ex) = extra.as_deref_mut() {
            ex.attracted = false;
        }
        at_rest = true;
        dir = idle.step(dt, world.elapsed, grid, kind, pos, &mut mook.facing);
        if std::mem::take(&mut idle.asks) {
            ask(sfx, vfx, entity, kind);
        }
    }

    if !at_rest {
        idle.forget();
    }
    if let Some(ex) = extra.as_deref().filter(|ex| ex.reflexes.stumbles())
        && dir == 0.0
        && mook.grounded
        && ex.blast_x != 0.0
    {
        // `MookTrooper.CheckFacingDirection`.
        mook.facing = -ex.blast_x.signum();
    }

    if is_blind && kind != MookKind::AlienBrute {
        // Only the others feel the bites of a blind one (`firingPlayerNum`,
        // [`crate::alien_war::wage_war`]).
        (touches_hero, touches_rider) = (None, None);
    }
    let mut hero_melee_hit = None;
    if let Some(hero) = touches_hero.filter(|hero| !hero.is(|b| b.tank_bro.piloting.is_some())) {
        if hero.is(|b| b.metal_timer > 0.0) && kind.is_dog() {
            // `Brominator.Damage`: the bite scares the dog itself.
            if let Some(ex) = extra.as_deref_mut() {
                ex.panic = 2.0;
                ex.panic_dir = -mook.facing;
            }
            emit_sfx(sfx, kind.voice(Sfx::MookPanic));
        } else if hero.is(|b| b.deflect_timer > 0.0) {
            mook.stun = mook.stun.max(0.6);
            mook.vel = Vec2::new(-mook.facing * 110.0, 120.0);
            mook.grounded = false;
            emit_sfx(sfx, Sfx::Melee);
        } else if !hero.is(|b| b.is_invulnerable()) {
            hero_melee_hit = Some(hero.slot);
            emit_sfx(sfx, kind.voice(Sfx::Melee));
        }
    }

    let mut rider_melee_hit = None;
    if let Some(rider) = touches_rider {
        rider_melee_hit = Some((rider, mook.vel));
        emit_sfx(sfx, kind.voice(Sfx::Melee));
    }

    if detonate_suicide {
        mook.alive = false;
        if let Some(para) = extra.and_then(|e| e.parachute.take()) {
            commands.entity(para).try_despawn();
        }
        commands.entity(entity).try_despawn();
        commands.entity(mook.gun).try_despawn();
        trigger_suicide_detonation(commands, who, pos, booms, enemy_booms, sfx, vfx);
        return None;
    }

    Some(BehaviorDecision {
        kind,
        nature,
        deed,
        alert,
        is_alert,
        is_curious,
        on_chute,
        flies,
        attracted_turkey,
        keys,
        dir,
        is_ball,
        at_rest,
        hunting,
        thinks,
        is_pig,
        hero_melee_hit,
        rider_melee_hit,
    })
}
