//! The caged bros: the bars and their chains, the bubble, the canopy, and the rescue.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::DoodadSprites;
use super::alien_cage::{ALIEN_CAGE, Quiver, leave_remains, shut_cage};
use super::mook_spawn::canopy_sprite;
use super::mooks::{MOOK_GRAVITY, MOOK_HALF, MOOK_MAX_FALL};
use crate::assets::{HudSprites, L1TerrainSprites};
use crate::audio::{Sfx, Voices, emit_sfx, emit_voice};
use crate::blows::{Blows, Shell};
use crate::chains::{Bouncy, Chain, ChainLink};
use crate::coop::{CoopRoster, CoopState, PlayerSlot};
use crate::cutscene::{CutsceneQueue, CutsceneState, SeenIntros};
use crate::decor::layer;
use crate::hanging::cell_of;
use crate::hud::HudLivesText;
use crate::level::Doodad;
use crate::parallax::TILE;
use crate::player::{
    ActiveBroDef, BroUnlocks, PendingBroSwitch, Player, PlayerIntro, PlayerLife, PlayerLives,
    SPRITE_OFFSET_Y, Z_PLAYER, next_bro_def,
};
use crate::terrain::{CAGE_HEALTH, TerrainGrid, move_and_collide, standing_on_solid};
use crate::vfx::{VfxEvent, emit_vfx};
use crate::villagers::Z_BUBBLE;

/// The bars are before the units.
const Z_CAGE: f32 = layer(-10.0);

/// Where the links of its chains are: the lower row of their sheet and the upper one.
const Z_CHAIN: [f32; 2] = [layer(4.0), layer(5.0)];

/// Half the size of the bars.
pub const CAGE_HALF: Vec2 = Vec2::splat(16.0);
const SAVEME_FRAMES: usize = 23;
const SAVEME_FRAME_W: f32 = 32.0;
const SAVEME_FRAME_H: f32 = 32.0;
const SAVEME_INTERVAL: f32 = 1.5;
const SAVEME_POP_TIME: f32 = 0.6;

/// `Cage`. While it stands or hangs it is one of [`TerrainGrid::cages`], and the grid
/// knows when it breaks.
#[derive(Component)]
pub struct Cage {
    pub broken: bool,
    pub bubble: Option<Entity>,
    pub hobro: Option<Entity>,
    /// The lower left one of its cells. None is a cage that comes down under a
    /// parachute.
    cell: Option<(i32, i32)>,
    /// Its health and speed on the way down.
    health: i32,
    vel_y: f32,
    /// Which of its columns stand on a block.
    held: [bool; 2],
    /// `ChainAnchor` of its columns, in Hell only.
    pub chains: [Chain; 2],
    pub bouncy: Bouncy,
    lift: f32,
    /// Only a cage of the aliens has it.
    pub quiver: Option<Quiver>,
}

impl Cage {
    pub fn cell(&self) -> Option<(i32, i32)> {
        self.cell
    }

    fn new(cell: Option<(i32, i32)>) -> Self {
        Self {
            broken: false,
            bubble: None,
            hobro: None,
            cell,
            health: CAGE_HEALTH,
            vel_y: 0.0,
            held: [false; 2],
            chains: default(),
            bouncy: default(),
            lift: 0.0,
            quiver: None,
        }
    }
}

/// `RescueBro` state machine for the Hobro inside a cage:
/// 0 idle/awaiting proximity, 1 breaking ropes (21+frame clamp 0..9, 0.0667),
/// 2 awaiting hero spawn (30+frame%2, 0.0333), then rescued.
#[derive(Component)]
pub struct Rescue {
    pub freed: bool,
    pub vel_y: f32,
    pub state: u8,
    pub frame: i32,
    pub frame_counter: f32,
    pub timer: f32,
    pub done: bool,
    pub rescuer: u8,
}

/// `RescueBro.Update` SaveMe reaction bubble: `saveMeTimer += t * 0.33`;
/// every 1.5 it calls `RestartBubble(0.6)` (23-frame pop animation).
#[derive(Component)]
pub struct SaveMeBubble {
    pub timer: f32,
    pub anim: f32,
}

/// A cage with a captive whose root is at `pos`.
fn spawn_cage(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    pos: Vec2,
    cage: Cage,
) -> Option<Entity> {
    let (bars, hobro) = (terrain.cage_broken.as_ref()?, terrain.cage_hobro.as_ref()?);
    // Hobro uses the original 32-column `Hobro_anim` sheet; frame 0
    // equals the extracted composite. He is behind the CageBig bars and
    // before the enemies.
    let hobro_entity = commands
        .spawn((
            Sprite {
                image: sprites.hobro_sheet.clone(),
                rect: Some(Rect::new(0.0, 0.0, 32.0, 32.0)),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(
                pos.x + hobro.center.x,
                pos.y + hobro.center.y,
                Z_PLAYER - 0.15,
            ),
            Rescue {
                freed: false,
                vel_y: 0.0,
                state: 0,
                frame: 0,
                frame_counter: 0.0,
                timer: 0.0,
                done: false,
                rescuer: 0,
            },
        ))
        .id();
    let bubble = spawn_saveme_bubble(commands, sprites, pos);
    let look = if cage.quiver.is_some() {
        shut_cage(sprites)
    } else {
        let sprite = Sprite {
            image: bars.image.clone(),
            custom_size: Some(bars.size),
            ..default()
        };
        (sprite, Anchor::CENTER)
    };
    let cage = commands.spawn((
        look,
        Transform::from_xyz(pos.x + bars.center.x, pos.y + bars.center.y, Z_CAGE),
        Cage {
            bubble: Some(bubble),
            hobro: Some(hobro_entity),
            ..cage
        },
    ));
    Some(cage.id())
}

/// The parachute over a falling cage.
#[derive(Component)]
pub struct CageCanopy;

/// The parachute canopy over a falling airdropped ammo crate (`CrateBlock.parachute`).
#[derive(Component)]
pub struct CrateCanopy;

/// Attached to a falling ammo crate while its parachute was spawned.
#[derive(Component, Clone, Copy)]
pub struct CrateParachute {
    pub canopy: Entity,
}

/// The middle of the canopy and of its collider over the middle of the cage.
const CANOPY: Vec2 = Vec2::new(0.0, 24.0);
const CANOPY_SHELL: Vec2 = Vec2::new(0.0, 28.0);
/// Canopy offset above a single 16x16 ammo crate (`CrateBlock.parachute`).
const CRATE_CANOPY: Vec2 = Vec2::new(0.0, 18.0);

/// `TriggerManager.CreateScriptedBlock` of a cage: its upper left cell is at
/// `corner`.
pub fn spawn_parachuted_cage(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    corner: Vec2,
) -> Option<Entity> {
    let bars = terrain.cage_broken.as_ref()?;
    let pos = corner + Vec2::new(8.0, -8.0) - bars.center;
    let cage = spawn_cage(commands, sprites, terrain, pos, Cage::new(None))?;
    let at = Transform::from_translation(CANOPY.extend(-0.002));
    let canopy = commands
        .spawn((canopy_sprite(sprites), at, CageCanopy))
        .id();
    commands.entity(cage).add_child(canopy);
    Some(cage)
}

/// `AirdropTriggerDoodad` / `TriggerManager.CreateScriptedBlock` (`GroundType.AmmoCrate`,
/// `disturbed = true`): spawns a falling wooden ammo crate descending under a parachute.
pub fn spawn_parachuted_ammo_crate(
    commands: &mut Commands,
    sprites: Option<&DoodadSprites>,
    terrain: Option<&L1TerrainSprites>,
    is_hell: bool,
    col: i32,
    row: i32,
) {
    use crate::terrain::{AMMO_CRATE, FallingBlock, loose_sprite};

    let pos = Vec2::new(col as f32, row as f32) * TILE;
    let look = terrain.map(|art| loose_sprite(art, is_hell, 18, AMMO_CRATE));
    let tf = Transform::from_translation(pos.extend(crate::vfx::Z_VFX + 0.45));
    let canopy_tf = Transform::from_translation(CRATE_CANOPY.extend(-0.002));
    let canopy_look = sprites.map(canopy_sprite).unwrap_or_default();
    let canopy = commands.spawn((canopy_look, canopy_tf, CrateCanopy)).id();
    let crate_ent = commands
        .spawn((
            FallingBlock {
                vel_y: 0.0,
                raw: 18,
                variant: AMMO_CRATE,
                home: (col.max(0) as usize, row.max(0) as usize),
            },
            CrateParachute { canopy },
            look.unwrap_or_default(),
            tf,
        ))
        .id();
    commands.entity(crate_ent).add_child(canopy);
}

/// `Parachute.Damage`: without it the cage falls to pieces on the ground. It can also
/// be shot to pieces on its way. Also detaches `CrateCanopy` on airdropped ammo crates.
pub fn strike_canopies(
    mut blows: Blows,
    canopies: Query<(Entity, &GlobalTransform), Or<(With<CageCanopy>, With<CrateCanopy>)>>,
    mut cages: Query<(&mut Cage, &GlobalTransform)>,
) {
    let mut falling: Vec<_> = cages
        .iter_mut()
        .filter(|(cage, _)| cage.cell.is_none() && !cage.broken)
        .collect();
    let shell = |at: &GlobalTransform, off: Vec2, half: Vec2| Shell {
        center: at.translation().truncate() + off,
        half,
        round: 0.0,
    };
    let (canopies, mut shells): (Vec<_>, Vec<_>) = canopies
        .iter()
        .map(|(canopy, at)| {
            (
                canopy,
                shell(at, CANOPY_SHELL - CANOPY, Vec2::new(16.0, 8.0)),
            )
        })
        .unzip();
    shells.extend(
        falling
            .iter()
            .map(|(_, at)| shell(at, Vec2::ZERO, CAGE_HALF)),
    );
    if shells.is_empty() {
        return;
    }
    for (i, damage) in blows.at(&shells) {
        match canopies.get(i) {
            Some(&canopy) => blows.commands.entity(canopy).try_despawn(),
            None => falling[i - canopies.len()].0.health -= damage,
        }
    }
}

pub(super) fn spawn_level_cage(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    terrain: &L1TerrainSprites,
    grid: &TerrainGrid,
    d: &Doodad,
    pos: Vec2,
) {
    let mut cage = Cage::new(Some((d.x, d.y - 1)));
    if d.dtype != 2 {
        cage.quiver = (d.dtype == ALIEN_CAGE).then(Quiver::default);
        if grid.is_hell {
            // `ChainAnchor.Start`.
            cage.chains = [0, 1].map(|side| {
                if grid.is_solid(d.x + side, d.y - 2) {
                    return Chain::default();
                }
                let foot = pos + Vec2::new(side as f32 * TILE, 8.0);
                Chain::hang(commands, &sprites.chain, grid, foot, Z_CHAIN)
            });
        }
        spawn_cage(commands, sprites, terrain, pos, cage);
    } else if let Some(bars) = &terrain.cage_broken {
        // `CageTemporary`: there is nobody in it as long as one plays alone.
        commands.spawn((
            Sprite {
                image: bars.image.clone(),
                custom_size: Some(bars.size),
                ..default()
            },
            Transform::from_xyz(pos.x + bars.center.x, pos.y + bars.center.y, Z_CAGE),
            cage,
        ));
    }
}

fn spawn_saveme_bubble(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) -> Entity {
    // SaveMe child local position is (1, 20) relative to Hobro's transform
    // (live transform y root -22), so its 32x32 sprite centre is at root (9, -2).
    commands
        .spawn((
            Sprite {
                image: sprites.saveme_sheet.clone(),
                rect: Some(Rect::new(0.0, 0.0, SAVEME_FRAME_W, SAVEME_FRAME_H)),
                custom_size: Some(Vec2::new(SAVEME_FRAME_W, SAVEME_FRAME_H)),
                ..default()
            },
            Transform::from_xyz(pos.x + 9.0, pos.y - 2.0, Z_BUBBLE),
            Visibility::Hidden,
            SaveMeBubble {
                timer: 0.0,
                anim: 0.0,
            },
        ))
        .id()
}

pub fn update_saveme_bubbles(
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut bubbles: Query<(&mut SaveMeBubble, &mut Sprite, &mut Visibility)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.05);
    for (mut bubble, mut sprite, mut vis) in &mut bubbles {
        bubble.timer += dt * 0.33;
        if bubble.timer > SAVEME_INTERVAL && bubble.anim <= 0.0 {
            bubble.timer -= SAVEME_INTERVAL;
            bubble.anim = SAVEME_POP_TIME;
        }
        if bubble.anim > 0.0 {
            bubble.anim -= dt;
            *vis = Visibility::Inherited;
            let elapsed = (SAVEME_POP_TIME - bubble.anim).max(0.0);
            let frame = ((elapsed / SAVEME_POP_TIME * SAVEME_FRAMES as f32) as usize)
                .min(SAVEME_FRAMES - 1);
            sprite.rect = Some(Rect::new(
                frame as f32 * SAVEME_FRAME_W,
                0.0,
                (frame + 1) as f32 * SAVEME_FRAME_W,
                SAVEME_FRAME_H,
            ));
            if bubble.anim <= 0.0 {
                *vis = Visibility::Hidden;
            }
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// `RescueBro.Free` + `CheckRescueBros` + `RunBreakingConstraintsAnim` /
/// `RunAwaitingSpawnAnim`: freed Hobro plays rope-break animation when the
/// hero is within 12 px, then grants +1 life and swaps to the rescued bro.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rescue(
    time: Res<Time>,
    (grid, active, cutscene, fail, settings): (
        Option<Res<TerrainGrid>>,
        Option<Res<ActiveBroDef>>,
        Option<Res<CutsceneState>>,
        Option<Res<crate::flow::MissionFail>>,
        Option<Res<crate::save::GameSettings>>,
    ),
    coop: CoopState,
    (mut sfx, mut voices): (Option<ResMut<Messages<Sfx>>>, Option<ResMut<Voices>>),
    player_q: Query<
        (
            Option<&PlayerSlot>,
            &Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        With<Player>,
    >,
    mut rescues: Query<
        (&mut Rescue, &mut Sprite, &mut Transform, &mut Visibility),
        (Without<HudLivesText>, Without<Player>),
    >,
    mut lives: ResMut<PlayerLives>,
    hud_sprites: ResMut<HudSprites>,
    mut lives_text: Query<
        (Option<&PlayerSlot>, &mut Sprite),
        (With<HudLivesText>, Without<Rescue>),
    >,
    mut pending: ResMut<PendingBroSwitch>,
    mut unlocks: Option<ResMut<BroUnlocks>>,
    mut cutscene_queue: ResMut<CutsceneQueue>,
    mut seen_intros: ResMut<SeenIntros>,
) {
    let CoopState {
        mut roster,
        art: coop_art,
        pending: mut coop_pending,
        mut revive_queue,
        ..
    } = coop;
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let alive_players: Vec<(u8, Vec2)> = player_q
        .iter()
        .filter(|(_, _, intro, life)| {
            !intro.is_some_and(|i| i.pending) && !life.is_some_and(|l| l.dead)
        })
        .map(|(slot, ptf, ..)| {
            (
                slot.copied().unwrap_or(PlayerSlot::P1).0,
                ptf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
            )
        })
        .collect();
    if alive_players.is_empty() {
        return;
    }
    let t = time.delta_secs().clamp(0.0, 0.0334);
    for (mut r, mut sprite, mut tf, mut vis) in &mut rescues {
        if r.done {
            continue;
        }
        if r.freed
            && r.state == 0
            && let Some(grid) = grid.as_deref()
        {
            let hfeet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
            if !standing_on_solid(grid, hfeet, MOOK_HALF.x) || r.vel_y != 0.0 {
                r.vel_y = (r.vel_y - MOOK_GRAVITY * t).max(MOOK_MAX_FALL);
                let (moved, _, hit_y) =
                    move_and_collide(grid, hfeet, MOOK_HALF, Vec2::new(0.0, r.vel_y * t));
                tf.translation.x = moved.x;
                tf.translation.y = moved.y + SPRITE_OFFSET_Y;
                if hit_y && r.vel_y < 0.0 {
                    r.vel_y = 0.0;
                }
                if moved.y < -TILE * 3.0 {
                    r.done = true;
                    *vis = Visibility::Hidden;
                    continue;
                }
            }
        }
        let hfeet = tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y);
        match r.state {
            0 => {
                sprite.rect = Some(Rect::new(0.0, 0.0, 32.0, 32.0));
                if r.freed
                    && let Some(&(who, _)) = alive_players.iter().find(|(_, feet)| {
                        (feet.x - hfeet.x).abs() <= 12.0 && (feet.y - hfeet.y).abs() <= 12.0
                    })
                {
                    r.state = 1;
                    r.rescuer = who;
                    r.frame = 0;
                    r.frame_counter = 0.0;
                    *vis = Visibility::Inherited;
                }
            }
            1 => {
                r.frame_counter += t;
                while r.frame_counter > 0.0667 {
                    r.frame_counter -= 0.0667;
                    r.frame += 1;
                }
                let col = 21 + r.frame.clamp(0, 9) as usize;
                sprite.rect = Some(Rect::new(
                    col as f32 * 32.0,
                    0.0,
                    (col + 1) as f32 * 32.0,
                    32.0,
                ));
                if r.frame >= 11 {
                    r.state = 2;
                    r.frame = 0;
                    r.frame_counter = 0.0;
                    r.timer = 0.0;
                }
            }
            2 => {
                r.frame_counter += t;
                while r.frame_counter > 0.0333 {
                    r.frame_counter -= 0.0333;
                    r.frame += 1;
                }
                let col = 30 + r.frame.rem_euclid(2) as usize;
                sprite.rect = Some(Rect::new(
                    col as f32 * 32.0,
                    0.0,
                    (col + 1) as f32 * 32.0,
                    32.0,
                ));
                r.timer += t;
                if r.timer > 0.45 {
                    r.done = true;
                    *vis = Visibility::Hidden;
                    emit_voice(&mut sfx, &mut voices, PlayerSlot(r.rescuer), Sfx::Rescue);
                    let ironbro = settings.as_deref().is_some_and(|s| s.mode.is_ironbro());

                    // Original `HeroController.MayIRescueThisBro`: if a co-op
                    // teammate is dead, revive them in FIFO death order right at
                    // the captive's feet instead of awarding an extra life!
                    let revived_slot = roster.as_deref_mut().and_then(CoopRoster::take_revive_slot);
                    if let Some(dead_slot) = revived_slot {
                        let cur = if dead_slot == 0 {
                            active.as_ref().map(|a| a.0)
                        } else {
                            coop_art.as_deref().and_then(|a| a.def(dead_slot))
                        }
                        .unwrap_or(crate::assets::bro_defs::BROS[0]);
                        let (next, _) = if let Some(u) = unlocks.as_deref_mut() {
                            u.free_bro();
                            u.select_next_bro_for_mode(cur.id, true, ironbro)
                        } else {
                            (next_bro_def(cur), false)
                        };
                        if let Some(r_mut) = roster.as_deref_mut() {
                            r_mut.mark_alive(dead_slot);
                            if r_mut.lives(dead_slot) <= 0 {
                                r_mut.set_lives(dead_slot, 1);
                            }
                            if dead_slot == 0 {
                                lives.0 = r_mut.lives(0) as u32;
                            }
                            let digit = (r_mut.lives(dead_slot) as usize).min(9);
                            if let Some(handle) = hud_sprites.lives.get(digit) {
                                for (ps, mut text) in &mut lives_text {
                                    if ps.copied().unwrap_or(PlayerSlot::P1).0 == dead_slot {
                                        text.image = handle.clone();
                                    }
                                }
                            }
                        }
                        if let Some(rq) = revive_queue.as_deref_mut() {
                            rq.pending.push((dead_slot, hfeet, next));
                        }
                        continue;
                    }

                    let who = r.rescuer;
                    let new_lives = if let Some(r_mut) = roster.as_deref_mut() {
                        let updated = r_mut.add_lives(who, 1) as u32;
                        if who == 0 {
                            lives.0 = updated;
                        }
                        updated
                    } else {
                        lives.0 += 1;
                        lives.0
                    };
                    let digit = (new_lives as usize).min(9);
                    if let Some(handle) = hud_sprites.lives.get(digit) {
                        for (ps, mut text) in &mut lives_text {
                            if ps.copied().unwrap_or(PlayerSlot::P1).0 == who {
                                text.image = handle.clone();
                            }
                        }
                    }
                    let cur = if who == 0 {
                        pending.0.or_else(|| active.as_ref().map(|a| a.0))
                    } else {
                        coop_art.as_deref().and_then(|a| a.def(who))
                    }
                    .unwrap_or(crate::assets::bro_defs::BROS[0]);
                    let (next, play_intro) = if let Some(u) = unlocks.as_deref_mut() {
                        u.free_bro();
                        u.select_next_bro_for_mode(cur.id, true, ironbro)
                    } else {
                        (next_bro_def(cur), true)
                    };
                    if who == 0 {
                        pending.0 = Some(next);
                        pending.1 = false;
                    } else if let Some(cp) = coop_pending.as_deref_mut() {
                        cp.queue(who, next, false);
                    }
                    if play_intro
                        && let Some(slot) = seen_intros.0.get_mut(next.id)
                        && !*slot
                    {
                        *slot = true;
                        if crate::assets::bro_intros::by_id(next.id).is_some() {
                            cutscene_queue.0 = Some(next.id);
                        } else {
                            emit_voice(&mut sfx, &mut voices, PlayerSlot(who), Sfx::AnnouncerBro);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// `parachhuteFallSpeed`.
const CANOPY_FALL: f32 = -110.0;

/// `Cage.Update`, `ChainAnchor.Update` and `Cage.DestroyBlockInternal`: a cage breaks and
/// lets the captive go as soon as it loses a block below it or the chain on its right.
/// One that comes from the sky stays whole under its parachute.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_rescue_cages(
    mut commands: Commands,
    time: Res<Time>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    sprites: Option<Res<DoodadSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut shake: Option<ResMut<crate::vfx::CameraShake>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    canopies: Query<(), With<CageCanopy>>,
    mut cages: Query<
        (
            Entity,
            &mut Cage,
            &mut Transform,
            &mut Visibility,
            Option<&Children>,
        ),
        Without<ChainLink>,
    >,
    mut rescues: Query<(&mut Rescue, &mut Transform), (Without<Cage>, Without<ChainLink>)>,
    mut bubbles: Query<
        &mut Transform,
        (
            With<SaveMeBubble>,
            Without<Cage>,
            Without<Rescue>,
            Without<ChainLink>,
        ),
    >,
    mut links: Query<&mut Transform, (With<ChainLink>, Without<Player>)>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let sheet = sprites
        .as_deref()
        .map(|s| s.chain.clone())
        .unwrap_or_default();
    for (entity, mut cage, mut tf, mut vis, parts) in &mut cages {
        let cage = &mut *cage;
        let lift = cage.bouncy.lift(dt);
        let [left, right] = &mut cage.chains;
        let mut pull =
            |chain: &mut Chain| chain.update(&mut commands, &sheet, &grid, &mut links, lift, dt);
        if pull(left) {
            // `BroforceObject.Disturb`: `chainAnchor` is the last one.
            right.let_go();
        }
        let is_torn = pull(right);
        if cage.broken {
            continue;
        }
        let mut parts = parts.into_iter().flatten();
        let canopy = parts.find(|&&part| canopies.contains(part)).copied();
        let bottom = tf.translation.y - CAGE_HALF.y * tf.scale.y;
        let mut way = lift - cage.lift;
        cage.lift = lift;
        let mut breaks = false;
        if let Some((x, y)) = cage.cell {
            let held = [x, x + 1].map(|x| grid.is_solid(x, y - 1));
            // `ShowBottomEdge` and `CollapseSurroundingBlocksOnFall`.
            let has_lost = (cage.held.iter().zip(held)).any(|(&was, is)| was && !is);
            cage.held = held;
            if is_torn || has_lost {
                grid.break_cage((x, y));
            }
            breaks = !grid.has_cage((x, y));
        } else {
            let max_fall = canopy.map_or(-1200.0, |_| CANOPY_FALL);
            cage.vel_y = (cage.vel_y - 1000.0 * dt).max(max_fall);
            way = cage.vel_y * dt;
            if let Some(top) = ground_top(&grid, tf.translation.x, bottom, bottom + way) {
                way = top - bottom;
                if let Some(shake) = shake.as_deref_mut() {
                    shake.add(0.22);
                }
                if canopy.is_some() {
                    emit_sfx(&mut sfx, Sfx::TileBreakWood);
                    let cell = (cell_of(tf.translation.x - 8.0), cell_of(top + 8.0));
                    grid.stand_cage(cell, cage.health, false);
                    cage.cell = Some(cell);
                }
                breaks = canopy.is_none();
            }
            breaks |= cage.health <= 0;
            if let Some(canopy) = canopy.filter(|_| breaks || cage.cell.is_some()) {
                commands.entity(canopy).try_despawn();
            }
        }

        let quiver = cage.quiver.as_mut();
        let stretch = quiver.map(|quiver| if breaks { 1.0 } else { quiver.stretch(dt) });
        let shift = |tf: &mut Transform| {
            tf.translation.y += way;
            // `AlienCage.Update`: its foot stays where it is.
            if let Some(stretch) = stretch {
                tf.translation.y = bottom + (tf.translation.y - bottom) * stretch / tf.scale.y;
                tf.scale.y = stretch;
            }
        };
        shift(&mut tf);
        let mut captive = cage.hobro.and_then(|hobro| rescues.get_mut(hobro).ok());
        if let Some((_, tf)) = &mut captive {
            shift(tf);
        }
        if let Some(mut tf) = cage.bubble.and_then(|bubble| bubbles.get_mut(bubble).ok()) {
            shift(&mut tf);
        }
        let is_lost = tf.translation.y < -64.0;
        if breaks || is_lost {
            cage.broken = true;
            *vis = Visibility::Hidden;
            if let Some(bubble) = cage.bubble.take() {
                commands.entity(bubble).try_despawn();
            }
        }
        if breaks {
            let pos = tf.translation.truncate();
            if cage.quiver.is_some() {
                emit_sfx(&mut sfx, Sfx::EggDeath);
                leave_remains(&mut commands, sprites.as_deref(), pos);
            } else {
                emit_sfx(&mut sfx, Sfx::TileBreakWood);
                emit_vfx(&mut vfx, VfxEvent::CageDebris { pos });
            }
            if let Some((mut captive, _)) = captive {
                captive.freed = true;
                if cage.quiver.is_some() {
                    captive.vel_y = 200.0;
                }
            }
        } else if is_lost {
            if let Some(hobro) = cage.hobro {
                commands.entity(hobro).try_despawn();
            }
            commands.entity(entity).try_despawn();
        }
    }
}

/// `Cage.ClampToGround`: the ground under either column of a cage on its way down.
pub(super) fn ground_top(grid: &TerrainGrid, middle: f32, from: f32, to: f32) -> Option<f32> {
    let rows = cell_of(to - 2.0)..=cell_of(from + 2.0);
    let tops = [middle - 8.0, middle + 8.0].into_iter().filter_map(|x| {
        (rows.clone().rev())
            .filter(|&row| grid.is_solid(cell_of(x), row))
            .map(|row| row as f32 * TILE + 8.0)
            .find(|&top| top <= from + 2.0 && top >= to - 0.5)
    });
    tops.reduce(f32::max)
}
