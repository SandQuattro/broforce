//! **BroboCop (`id = 11`, `Brobocop.cs` + `RobrocopTargetingSystem.cs` +
//! `BulletGuidedRobrocop.cs`)** — exact 1-to-1 parity module.
//!
//! Extracted from `Brobocop.cs`, `RobrocopTargetingSystem.cs`,
//! `BulletGuidedRobrocop.cs`, and serialized `BroboCop.prefab` /
//! `Bullet BroboCop.prefab` / `BulletGuidedRobrocop.prefab`:
//! - **Primary (Auto-9 Charge-Burst — `RunFiring` / `UseFire` / `Update`):**
//!   - Hold fire to charge up to `2.65 s` (`AmmoLoading9` -> `AmmoLoadingFinish1`),
//!     flashing alternating red/blue police gun lights (`sin(t^1.5 * 15)`), then
//!     blinking bright white/red at full charge.
//!   - Exact `Brobocop.UseFire` burst curve: `ct = clamp(charge + 0.3, 0.01, 2.625)`,
//!     `bullets = clamp(((ct/0.075)*(ct/2.625)*0.5 + (ct/0.075)*0.5) as u32, 4, 35)`,
//!     `roundSize = clamp(bullets / 5, 1, 4)` fired every `0.033334 s` with
//!     progressive spread `bulletVariation = clamp(v + 0.04 + 0.15*v, 0, 2.5)`,
//!     `1.25×` muzzle speed (`375 px/s`), `damage = 3`, `life = 0.45 s`, and
//!     `0.25 s` post-burst `fireDelay`.
//! - **Special (`RobrocopTargetingSystem` + `BulletGuidedRobrocop`):**
//!   - Locks BroboCop's hero movement (`CheckInput`) so directional input steers
//!     only the `125 px/s` neon-green scanner crosshair in 4 cardinal directions,
//!     clamped inside the viewport with full-screen `h_line` / `v_line`, 4-edge
//!     screen border (`boxTop/Bot/Left/Right`), and blinking `TARGETING.` label.
//!   - Locks green `[ ]` reticles onto Mooks, Satan, and Cages (`TargetLock`),
//!     then on 2nd Special press or `5.0 s` expiry fires one guided
//!     `BulletGuidedRobrocop` (`damage = 6`, `life = 5.0 s`, `400 px/s`) per
//!     locked target every `0.12 s`, turning BroboCop toward each target.
//! - **Custom Melee (`meleeType = 11` — `AnimateCustomMelee` / `PerformBroboCopPunchAttack`):**
//!   - Heavy lunging cyborg punch (`row 8 cols 25..=31` ground with `1.7×`
//!     forward lunge on frames `2..=5`, `row 9 cols 25..=31` airborne), combo
//!     follow-up chaining, frame 3 anticipation pause, and frame 4 strike
//!     (`damage = 4`, carves soft adjacent walls / ignites barrels).

use crate::assets::PlayerSprites;
use crate::assets::bro_defs::{self, BroDef};
use crate::audio::{Sfx, emit_sfx};
use crate::cutscene::CutsceneState;
use crate::input::PlayerInput;
use crate::parallax::{ParallaxCamera, TILE, VIEW_HALF_WIDTH};
use crate::terrain::{
    CellDamageResult, TerrainGrid, damage_terrain_cell, schedule_bridge_crumble,
    schedule_collapse_above, sweep_hit_solid_cell,
};
use crate::vfx::{VfxEvent, emit_vfx};

use super::super::weapons::{spawn_primary_shot, spread_next};
use super::super::*;

/// Serialized `BroboCop.prefab` & `Brobocop.cs` constants.
pub(crate) const AUTO9_MAX_CHARGE: f32 = 2.65;
pub(crate) const AUTO9_USE_CLAMP: f32 = 2.625;
pub(crate) const AUTO9_CHARGE_PER_BULLET: f32 = 0.075;
pub(crate) const AUTO9_BURST_STEP: f32 = 0.033_334;
pub(crate) const AUTO9_POST_BURST_DELAY: f32 = 0.25;
pub(crate) const AUTO9_BULLET_DAMAGE: i32 = 3;
pub(crate) const AUTO9_BULLET_LIFE: f32 = 0.45;
pub(crate) const TARGET_SPEED: f32 = 125.0;
pub(crate) const TARGET_DURATION: f32 = 5.0;
pub(crate) const TARGET_SHOT_INTERVAL: f32 = 0.12;
pub(crate) const GUIDED_BULLET_DAMAGE: i32 = 6;
pub(crate) const GUIDED_BULLET_LIFE: f32 = 5.0;
pub(crate) const GUIDED_BULLET_SPEED: f32 = 400.0;
pub(crate) const MELEE_FRAME_STEP: f32 = 0.0334;
pub(crate) const PUNCH_DAMAGE: i32 = 4;
pub(crate) const PUNCH_LUNGE_MULT: f32 = 1.7;

/// `RobrocopTargetingSystem` active state for Brobocop (`id = 11`) special:
/// sweeps a neon-green crosshair, scan lines, and 4-edge viewport frame at
/// `125 px/s`, locks green `[ ]` reticles onto Mooks/Satan/Cages, and fires a
/// guided `BulletGuidedRobrocop` volley at every locked target on 2nd Special
/// press or `5.0 s` expiry.
#[derive(Component)]
pub struct BrobocopTargeting {
    pub pos: Vec2,
    pub dir: Vec2,
    pub timer: f32,
    pub beep_timer: f32,
    pub text_visible: bool,
    pub firing: bool,
    pub fire_timer: f32,
    pub visuals_spawned: bool,
    pub h_line: Option<Entity>,
    pub v_line: Option<Entity>,
    pub box_top: Option<Entity>,
    pub box_bot: Option<Entity>,
    pub box_left: Option<Entity>,
    pub box_right: Option<Entity>,
    pub reticle: Option<Entity>,
    pub label: Option<Entity>,
    pub locked: Vec<Entity>,
    pub lock_markers: Vec<(Entity, Entity)>,
}

impl BrobocopTargeting {
    pub fn new(pos: Vec2, dir: Vec2) -> Self {
        Self {
            pos,
            dir: if dir.length_squared() > 0.01 {
                dir.normalize()
            } else {
                Vec2::X
            },
            timer: TARGET_DURATION,
            beep_timer: 0.333,
            text_visible: true,
            firing: false,
            fire_timer: 0.0,
            visuals_spawned: false,
            h_line: None,
            v_line: None,
            box_top: None,
            box_bot: None,
            box_left: None,
            box_right: None,
            reticle: None,
            label: None,
            locked: Vec::new(),
            lock_markers: Vec::new(),
        }
    }

    fn hud_entities(&self) -> [Option<Entity>; 8] {
        [
            self.h_line,
            self.v_line,
            self.box_top,
            self.box_bot,
            self.box_left,
            self.box_right,
            self.reticle,
            self.label,
        ]
    }

    fn take_hud_entities(&mut self) -> [Option<Entity>; 8] {
        [
            self.h_line.take(),
            self.v_line.take(),
            self.box_top.take(),
            self.box_bot.take(),
            self.box_left.take(),
            self.box_right.take(),
            self.reticle.take(),
            self.label.take(),
        ]
    }
}

/// Tag on Brobocop's green scan lines, viewport frame, crosshair box,
/// `TARGETING.` label, and locked-enemy `[ ]` brackets.
#[derive(Component)]
pub struct BrobocopTargetVisual;

/// Drives Brobocop's (`id = 11`) authentic `RobrocopTargetingSystem`:
/// freezes hero walking via `buffs.brobocop_targeting_active`, sweeps the
/// neon-green crosshair + 4-edge viewport frame at `125 px/s`, locks green
/// `[ ]` brackets onto nearby Mooks/Satan/Cages, then fires guided
/// `BulletGuidedRobrocop` rounds every `0.12 s` (`ShootSpecialEnumerator`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_brobocop_targeting(
    mut commands: Commands,
    time: Res<Time>,
    input: Res<PlayerInput>,
    active_bro: Option<Res<ActiveBroDef>>,
    mut buffs: Option<ResMut<ActiveSpecialBuffs>>,
    sprites: Res<PlayerSprites>,
    vfx_sprites: Option<Res<crate::vfx::VfxSprites>>,
    cutscene: Option<Res<CutsceneState>>,
    fail: Option<Res<crate::flow::MissionFail>>,
    mut sfx: Option<ResMut<Messages<Sfx>>>,
    mut vfx: Option<ResMut<Messages<VfxEvent>>>,
    mut tgt_q: Query<(Entity, &mut BrobocopTargeting)>,
    mut set: ParamSet<(
        Query<(&mut Player, &Transform, Option<&PlayerLife>), Without<BrobocopTargetVisual>>,
        Query<(&mut Transform, &mut Visibility), With<BrobocopTargetVisual>>,
        Query<
            (Entity, &Transform, &crate::doodads::Mook),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
        Query<
            (Entity, &Transform, &crate::doodads::PureEvil),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
        Query<
            (Entity, &Transform, &crate::doodads::Cage),
            (Without<BrobocopTargetVisual>, Without<Player>),
        >,
        Query<
            &Transform,
            (
                With<ParallaxCamera>,
                Without<BrobocopTargetVisual>,
                Without<Player>,
            ),
        >,
    )>,
) {
    if cutscene.is_some_and(|c| c.active) || fail.is_some_and(|f| f.active) {
        return;
    }
    if tgt_q.is_empty() {
        if let Some(b) = buffs.as_deref_mut() {
            b.brobocop_targeting_active = false;
        }
        return;
    }
    let dt = time.delta_secs().clamp(0.0, MAX_DT);
    let bro_ok = active_bro.as_deref().is_some_and(|a| a.0.id == 11);
    let player_info = {
        let pq = set.p0();
        pq.single().ok().and_then(|(p, tf, life)| {
            if life.is_some_and(|l| l.dead) {
                None
            } else {
                Some((
                    tf.translation.truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y),
                    p.facing,
                ))
            }
        })
    };
    let Some((player_feet, _player_facing)) = player_info.filter(|_| bro_ok) else {
        if let Some(b) = buffs.as_deref_mut() {
            b.brobocop_targeting_active = false;
        }
        for (e, tgt) in &tgt_q {
            for h in tgt.hud_entities().into_iter().flatten() {
                commands.entity(h).try_despawn();
            }
            for &(_, marker) in &tgt.lock_markers {
                commands.entity(marker).try_despawn();
            }
            commands.entity(e).try_despawn();
        }
        return;
    };

    let (cam_center, zoom) = set
        .p5()
        .iter()
        .next()
        .map(|tf| (tf.translation.truncate(), tf.scale.x))
        .unwrap_or((player_feet, 1.0));
    // Viewport bounds matching `RobrocopTargetingSystem.LateUpdate` (`8 px` inset).
    let half_w = VIEW_HALF_WIDTH * zoom - 8.0;
    let half_h = (VIEW_HALF_WIDTH * zoom / (16.0 / 9.0)) - 8.0;
    let min_x = cam_center.x - half_w;
    let max_x = cam_center.x + half_w;
    let min_y = cam_center.y - half_h;
    let max_y = cam_center.y + half_h;

    // Snapshot candidate targets (alive Mooks, alive Satan, unbroken Cages).
    let mut candidates: Vec<(Entity, Vec2)> = Vec::new();
    for (e, tf, m) in &set.p2() {
        if m.alive {
            candidates.push((e, tf.translation.truncate()));
        }
    }
    for (e, tf, ev) in &set.p3() {
        if ev.alive {
            candidates.push((e, tf.translation.truncate()));
        }
    }
    for (e, tf, c) in &set.p4() {
        if !c.broken {
            candidates.push((e, tf.translation.truncate()));
        }
    }

    let z_scan = Z_BULLET + 5.0;
    let green_line = Color::srgba(0.28, 1.0, 0.56, 0.72);
    let green_box = Color::srgba(0.28, 1.0, 0.56, 0.85);
    let tex = vfx_sprites.as_deref().map(|v| v.brobocop_targeting.clone());
    let mut any_scanning = false;

    for (entity, mut tgt) in &mut tgt_q {
        if !tgt.visuals_spawned {
            tgt.visuals_spawned = true;
            let frame_w = (max_x - min_x).max(64.0);
            let frame_h = (max_y - min_y).max(64.0);
            let h = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_line, Vec2::new(frame_w, 1.5)),
                    Transform::from_xyz(cam_center.x, tgt.pos.y, z_scan),
                ))
                .id();
            let v = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_line, Vec2::new(1.5, frame_h)),
                    Transform::from_xyz(tgt.pos.x, cam_center.y, z_scan + 0.01),
                ))
                .id();
            let bt = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_box, Vec2::new(frame_w, 2.0)),
                    Transform::from_xyz(cam_center.x, max_y, z_scan + 0.015),
                ))
                .id();
            let bb = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_box, Vec2::new(frame_w, 2.0)),
                    Transform::from_xyz(cam_center.x, min_y, z_scan + 0.016),
                ))
                .id();
            let bl = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_box, Vec2::new(2.0, frame_h)),
                    Transform::from_xyz(min_x, cam_center.y, z_scan + 0.017),
                ))
                .id();
            let br = commands
                .spawn((
                    BrobocopTargetVisual,
                    Sprite::from_color(green_box, Vec2::new(2.0, frame_h)),
                    Transform::from_xyz(max_x, cam_center.y, z_scan + 0.018),
                ))
                .id();
            let ret = if let Some(img) = tex.clone() {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(16.0, 0.0, 48.0, 32.0)),
                            custom_size: Some(Vec2::splat(34.0)),
                            ..default()
                        },
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.02),
                    ))
                    .id()
            } else {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite::from_color(green_line, Vec2::splat(20.0)),
                        Transform::from_xyz(tgt.pos.x, tgt.pos.y, z_scan + 0.02),
                    ))
                    .id()
            };
            let lbl = if let Some(img) = tex.clone() {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite {
                            image: img,
                            rect: Some(Rect::new(1.0, 35.0, 141.0, 48.0)),
                            custom_size: Some(Vec2::new(72.0, 7.0)),
                            ..default()
                        },
                        Transform::from_xyz(min_x + 48.0, min_y + 18.0, z_scan + 0.03),
                    ))
                    .id()
            } else {
                commands
                    .spawn((
                        BrobocopTargetVisual,
                        Sprite::from_color(green_line, Vec2::new(40.0, 4.0)),
                        Transform::from_xyz(min_x + 48.0, min_y + 18.0, z_scan + 0.03),
                    ))
                    .id()
            };
            tgt.h_line = Some(h);
            tgt.v_line = Some(v);
            tgt.box_top = Some(bt);
            tgt.box_bot = Some(bb);
            tgt.box_left = Some(bl);
            tgt.box_right = Some(br);
            tgt.reticle = Some(ret);
            tgt.label = Some(lbl);
        }

        if !tgt.firing {
            any_scanning = true;
            tgt.timer -= dt;
            // Exact `Brobocop.CheckInput` cardinal 4-way steering (`Up/Down/Left/Right`).
            if input.move_y > 0.1 {
                tgt.dir = Vec2::Y;
            } else if input.move_y < -0.1 {
                tgt.dir = Vec2::NEG_Y;
            } else if input.move_x < -0.1 {
                tgt.dir = Vec2::NEG_X;
            } else if input.move_x > 0.1 {
                tgt.dir = Vec2::X;
            }
            let dir = tgt.dir;
            tgt.pos += dir * TARGET_SPEED * dt;

            // Clamp inside viewport (`RobrocopTargetingSystem.LateUpdate`: stops at frame border).
            let cx = tgt.pos.x.clamp(min_x + 4.0, max_x - 4.0);
            let cy = tgt.pos.y.clamp(min_y + 4.0, max_y - 4.0);
            if (cx - tgt.pos.x).abs() > 0.01 || (cy - tgt.pos.y).abs() > 0.01 {
                tgt.dir = Vec2::ZERO;
            }
            tgt.pos = Vec2::new(cx, cy);

            // `RobrocopTargetingSystem.Update`: beep + blink `TARGETING.` every 0.333 s.
            tgt.beep_timer -= dt;
            if tgt.beep_timer <= 0.0 {
                tgt.beep_timer = 0.333;
                tgt.text_visible = true;
                emit_sfx(&mut sfx, Sfx::TargetBeep);
            } else if tgt.beep_timer < 0.1665 {
                tgt.text_visible = false;
            }

            // Lock onto nearby Mooks, Satan, and Cages within scanning radius.
            const SCAN_RADIUS: f32 = 34.0;
            for &(cand_e, cand_pos) in &candidates {
                if tgt.locked.len() < 12
                    && !tgt.locked.contains(&cand_e)
                    && cand_pos.distance(tgt.pos) <= SCAN_RADIUS
                {
                    tgt.locked.push(cand_e);
                    tgt.beep_timer = 0.4;
                    let marker = if let Some(img) = tex.clone() {
                        commands
                            .spawn((
                                BrobocopTargetVisual,
                                Sprite {
                                    image: img,
                                    rect: Some(Rect::new(16.0, 0.0, 48.0, 32.0)),
                                    custom_size: Some(Vec2::splat(26.0)),
                                    color: Color::srgb(0.45, 1.0, 0.65),
                                    ..default()
                                },
                                Transform::from_xyz(
                                    cand_pos.x,
                                    cand_pos.y,
                                    z_scan + 0.05 + tgt.locked.len() as f32 * 1e-3,
                                ),
                            ))
                            .id()
                    } else {
                        commands
                            .spawn((
                                BrobocopTargetVisual,
                                Sprite::from_color(green_line, Vec2::splat(16.0)),
                                Transform::from_xyz(cand_pos.x, cand_pos.y, z_scan + 0.05),
                            ))
                            .id()
                    };
                    tgt.lock_markers.push((cand_e, marker));
                    emit_sfx(&mut sfx, Sfx::TargetLock);
                }
            }

            // Sync scan lines, 4-edge viewport frame, crosshair, label, and lock markers.
            {
                let mut vq = set.p1();
                if let Some(h) = tgt.h_line
                    && let Ok((mut tf, _)) = vq.get_mut(h)
                {
                    tf.translation.x = cam_center.x;
                    tf.translation.y = tgt.pos.y;
                }
                if let Some(v) = tgt.v_line
                    && let Ok((mut tf, _)) = vq.get_mut(v)
                {
                    tf.translation.x = tgt.pos.x;
                    tf.translation.y = cam_center.y;
                }
                if let Some(bt) = tgt.box_top
                    && let Ok((mut tf, _)) = vq.get_mut(bt)
                {
                    tf.translation.x = cam_center.x;
                    tf.translation.y = max_y;
                }
                if let Some(bb) = tgt.box_bot
                    && let Ok((mut tf, _)) = vq.get_mut(bb)
                {
                    tf.translation.x = cam_center.x;
                    tf.translation.y = min_y;
                }
                if let Some(bl) = tgt.box_left
                    && let Ok((mut tf, _)) = vq.get_mut(bl)
                {
                    tf.translation.x = min_x;
                    tf.translation.y = cam_center.y;
                }
                if let Some(br) = tgt.box_right
                    && let Ok((mut tf, _)) = vq.get_mut(br)
                {
                    tf.translation.x = max_x;
                    tf.translation.y = cam_center.y;
                }
                if let Some(ret) = tgt.reticle
                    && let Ok((mut tf, _)) = vq.get_mut(ret)
                {
                    tf.translation.x = tgt.pos.x;
                    tf.translation.y = tgt.pos.y;
                }
                if let Some(lbl) = tgt.label
                    && let Ok((mut tf, mut vis)) = vq.get_mut(lbl)
                {
                    tf.translation.x = min_x + 48.0;
                    tf.translation.y = min_y + 18.0;
                    *vis = if tgt.text_visible {
                        Visibility::Inherited
                    } else {
                        Visibility::Hidden
                    };
                }
                for &(target_e, marker_e) in &tgt.lock_markers {
                    if let Some(&(_, tpos)) = candidates.iter().find(|&&(e, _)| e == target_e)
                        && let Ok((mut tf, _)) = vq.get_mut(marker_e)
                    {
                        tf.translation.x = tpos.x;
                        tf.translation.y = tpos.y;
                    }
                }
            }

            if tgt.timer <= 0.0 {
                tgt.firing = true;
                tgt.fire_timer = 0.0;
            }
        } else {
            // `Brobocop.FireSpecial` (`ShootSpecialEnumerator`): hide scanner HUD
            // and fire one `BulletGuidedRobrocop` per locked target every `0.12 s`.
            for h in tgt.take_hud_entities().into_iter().flatten() {
                commands.entity(h).try_despawn();
            }
            tgt.fire_timer -= dt;
            if tgt.fire_timer <= 0.0 {
                tgt.fire_timer = TARGET_SHOT_INTERVAL;
                let bro_def = active_bro
                    .as_deref()
                    .map(|a| a.0)
                    .unwrap_or(bro_defs::BROS[11]);
                let pimage = sprites.projectile.clone().unwrap_or_default();
                let mut ldef = bro_def.projectile;
                ldef.class = "BulletSeeking";
                ldef.damage = GUIDED_BULLET_DAMAGE;
                ldef.life = GUIDED_BULLET_LIFE;
                ldef.affect_scenery = false;

                if let Some(next_target) = tgt.locked.first().copied() {
                    tgt.locked.remove(0);
                    if let Some(pos_idx) = tgt
                        .lock_markers
                        .iter()
                        .position(|&(te, _)| te == next_target)
                    {
                        let (_, marker_e) = tgt.lock_markers.remove(pos_idx);
                        commands.entity(marker_e).try_despawn();
                    }
                    let origin = player_feet + Vec2::new(0.0, 6.5);
                    let target_pos = candidates
                        .iter()
                        .find(|&&(e, _)| e == next_target)
                        .map(|&(_, p)| p)
                        .unwrap_or(tgt.pos);
                    let dir = (target_pos - origin).normalize_or_zero();
                    let sign = if dir.x < 0.0 { -1.0 } else { 1.0 };
                    if let Ok((mut p, _, _)) = set.p0().single_mut() {
                        p.facing = sign;
                        p.gun_frame = 3;
                        p.gun_counter = 0.0;
                    }
                    commands.spawn((
                        Bullet {
                            vel: dir * GUIDED_BULLET_SPEED,
                            life: ldef.life,
                            anim_time: 0.0,
                            def: ldef,
                            pierce_left: 4,
                            hit_cooldown: 0.0,
                        },
                        Sprite {
                            image: pimage,
                            rect: Some(Rect::new(0.0, 0.0, ldef.frame_w, ldef.frame_h)),
                            custom_size: Some(Vec2::new(ldef.draw_w, ldef.draw_h)),
                            flip_x: dir.x < 0.0,
                            ..default()
                        },
                        Transform::from_xyz(origin.x + sign * 10.0, origin.y, Z_BULLET),
                    ));
                    emit_sfx(&mut sfx, Sfx::BroPrimary);
                    emit_vfx(
                        &mut vfx,
                        VfxEvent::MuzzleFlash {
                            pos: origin + Vec2::new(sign * 10.0, 0.0),
                            facing: sign,
                        },
                    );
                } else {
                    for &(_, marker_e) in &tgt.lock_markers {
                        commands.entity(marker_e).try_despawn();
                    }
                    commands.entity(entity).try_despawn();
                }
            }
        }
    }

    if let Some(b) = buffs.as_deref_mut() {
        b.brobocop_targeting_active = any_scanning;
    }
}

/// `Brobocop.RunFiring` & `UseFire` & `Update`: exact hold-to-charge Auto-9
/// (`4..=35` rounds, `1..=4` bullets per `0.033334 s` burst tick, progressive
/// `bulletVariation` spread `0 -> 2.5`, `0.25 s` post-burst `fireDelay`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_auto9_firing(
    commands: &mut Commands,
    player: &mut Player,
    def: &BroDef,
    sprites: &PlayerSprites,
    fb: &mut PlayerFeedback,
    input: &PlayerInput,
    rng: &mut u32,
    new_pos: Vec2,
    fire: bool,
    can_fire: bool,
    t: f32,
) {
    let mut shots_now = 0u32;
    let mut variation = 0.0_f32;
    if let Some(b) = fb.buffs.as_deref_mut() {
        if b.brobocop_fire_delay > 0.0 {
            b.brobocop_fire_delay = (b.brobocop_fire_delay - t).max(0.0);
        }
        if fire && b.brobocop_burst_left == 0 && b.brobocop_fire_delay <= 0.0 {
            if !b.brobocop_charging {
                b.brobocop_charging = true;
                b.brobocop_charge_time = 0.0;
                b.brobocop_charge_ready = false;
                emit_sfx(&mut fb.sfx, Sfx::BrobocopCharge);
            }
            if b.brobocop_charge_time < AUTO9_MAX_CHARGE {
                b.brobocop_charge_time = (b.brobocop_charge_time + t).min(AUTO9_MAX_CHARGE);
                if b.brobocop_charge_time >= AUTO9_MAX_CHARGE && !b.brobocop_charge_ready {
                    b.brobocop_charge_ready = true;
                    emit_sfx(&mut fb.sfx, Sfx::BrobocopChargeReady);
                }
            }
        } else if !fire && b.brobocop_charging {
            b.brobocop_charging = false;
            // Exact `Brobocop.UseFire` quadratic charge curve (`4..=35` rounds).
            let ct = (b.brobocop_charge_time + 0.30).clamp(0.01, AUTO9_USE_CLAMP);
            let ratio = ct / AUTO9_USE_CLAMP;
            let raw =
                (ct / AUTO9_CHARGE_PER_BULLET) * ratio * 0.5 + (ct / AUTO9_CHARGE_PER_BULLET) * 0.5;
            let total = (raw as u32).clamp(4, 35);
            b.brobocop_burst_left = total;
            b.brobocop_burst_round = (total / 5).clamp(1, 4);
            b.brobocop_burst_timer = 0.0;
            b.brobocop_variation = 0.0;
            b.brobocop_charge_time = 0.0;
            b.brobocop_charge_ready = false;
        }
        if b.brobocop_burst_left > 0 && can_fire {
            b.brobocop_burst_timer -= t;
            if b.brobocop_burst_timer <= 0.0 {
                b.brobocop_burst_timer = AUTO9_BURST_STEP;
                shots_now = b.brobocop_burst_round.min(b.brobocop_burst_left);
                b.brobocop_burst_left -= shots_now;
                if b.brobocop_burst_left == 0 {
                    b.brobocop_fire_delay = AUTO9_POST_BURST_DELAY;
                }
            }
            variation = b.brobocop_variation;
        }
    } else if fire && (!player.was_fire || input.fire_just_pressed) {
        shots_now = 1;
    }

    let mut pdef = def.projectile;
    pdef.damage = AUTO9_BULLET_DAMAGE;
    pdef.life = AUTO9_BULLET_LIFE;
    for _ in 0..shots_now {
        variation = (variation + 0.04 + variation * 0.15).clamp(0.0, 2.5);
        player.gun_frame = 3;
        player.gun_counter = 0.0;
        let muzzle_y = if player.ducking { 6.5 } else { 10.5 };
        let origin = new_pos + Vec2::new(player.facing * 15.0, muzzle_y);
        let r1 = spread_next(rng) / BULLET_SPREAD; // [-1, 1]
        let r2 = spread_next(rng) / BULLET_SPREAD;
        let r3 = spread_next(rng) / BULLET_SPREAD;
        let vx = (player.facing * 300.0 + 25.0 * r1 * variation) * 1.25;
        let vy = r2 * 50.0 * variation + r3 * 10.0;
        spawn_primary_shot(
            commands,
            origin,
            Vec2::new(vx, vy),
            pdef,
            1,
            sprites.projectile.clone(),
            Color::WHITE,
            player.facing < 0.0,
        );
        emit_sfx(&mut fb.sfx, Sfx::BroPrimary);
        emit_vfx(
            &mut fb.vfx,
            VfxEvent::MuzzleFlash {
                pos: origin,
                facing: player.facing,
            },
        );
    }
    if shots_now > 0
        && let Some(b) = fb.buffs.as_deref_mut()
    {
        b.brobocop_variation = variation;
    }
}

/// Police-light gun tint while charging Auto-9 (`Brobocop.RunFiring`).
pub(crate) fn charge_gun_color(b: &ActiveSpecialBuffs, elapsed: f32) -> Color {
    if !b.brobocop_charging {
        return Color::WHITE;
    }
    if b.brobocop_charge_ready {
        if (elapsed % 0.4) < 0.2 {
            Color::srgb(1.0, 0.35, 0.35)
        } else {
            Color::WHITE
        }
    } else if (b.brobocop_charge_time.powf(1.5) * 15.0).sin() > 0.0 {
        Color::srgb(1.0, 0.45, 0.45)
    } else {
        Color::srgb(0.45, 0.72, 1.0)
    }
}

/// `Brobocop.StartCustomMelee`: starts BroboCop's lunging cyborg punch
/// (`row 8 cols 25..=31` ground, `row 9 cols 25..=31` airborne).
pub(crate) fn start_custom_melee(player: &Player, fb: &mut PlayerFeedback) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if b.brobocop_melee_active && b.brobocop_melee_frame <= 4 {
        b.brobocop_melee_followup = true;
        return;
    }
    b.brobocop_melee_active = true;
    b.brobocop_melee_air = !player.grounded;
    b.brobocop_melee_frame = 0;
    b.brobocop_melee_counter = -0.05;
    b.brobocop_melee_hit = false;
    b.brobocop_melee_followup = false;
    emit_sfx(&mut fb.sfx, Sfx::Melee);
}

/// Applies `Brobocop.RunCustomMeleeMovement` forward cyborg punch lunge
/// (`0` on frames `0..1`, `1.7 * speed` on frames `2..=5`, `0` on `6..=7`).
pub(crate) fn apply_melee_lunge(player: &mut Player, b: &ActiveSpecialBuffs, speed: f32) {
    if !b.brobocop_melee_active || b.brobocop_melee_air {
        return;
    }
    if b.brobocop_melee_frame < 2 || b.brobocop_melee_frame > 5 {
        player.vel.x = 0.0;
    } else {
        player.vel.x = player.facing * speed * PUNCH_LUNGE_MULT;
    }
}

/// Steps BroboCop's custom punch (`AnimateCustomMelee` / `PerformBroboCopPunchAttack`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tick_custom_melee(
    commands: &mut Commands,
    player: &Player,
    grid: &mut TerrainGrid,
    fb: &mut PlayerFeedback,
    feet: Vec2,
    t: f32,
) {
    let Some(b) = fb.buffs.as_deref_mut() else {
        return;
    };
    if !b.brobocop_melee_active {
        return;
    }

    b.brobocop_melee_counter += t;
    while b.brobocop_melee_counter >= MELEE_FRAME_STEP {
        b.brobocop_melee_counter -= MELEE_FRAME_STEP;
        b.brobocop_melee_frame += 1;
        if b.brobocop_melee_frame == 3 {
            b.brobocop_melee_counter -= MELEE_FRAME_STEP;
        }
    }

    if b.brobocop_melee_frame >= 4 && !b.brobocop_melee_hit {
        b.brobocop_melee_hit = true;
        let hit_pos = feet + Vec2::new(player.facing * 13.0, 8.0);
        let punch_def = bro_defs::ProjectileDef {
            class: "BrobocopPunch",
            sprite: None,
            frame_w: 16.0,
            frame_h: 16.0,
            frames: 1,
            draw_w: 16.0,
            draw_h: 16.0,
            damage: PUNCH_DAMAGE,
            life: 0.05,
            size: 12.0,
            affect_scenery: false,
            wide: true,
            horizontal: true,
            explode_range: 0.0,
            gravity: 0.0,
            bounce_x: 0.0,
            bounce_y: 0.0,
            friction: 0.0,
            max_penetrations: 1,
        };
        commands.spawn((
            Bullet {
                vel: Vec2::new(player.facing * 140.0, 40.0),
                life: punch_def.life,
                anim_time: 0.0,
                def: punch_def,
                pierce_left: 1,
                hit_cooldown: 0.0,
            },
            Sprite {
                color: Color::NONE,
                ..default()
            },
            Transform::from_xyz(hit_pos.x, hit_pos.y, Z_BULLET),
        ));
        if let Some((tx, ty, tile_hit)) = sweep_hit_solid_cell(
            grid,
            feet + Vec2::new(0.0, 8.0),
            feet + Vec2::new(player.facing * 18.0, 8.0),
            Vec2::splat(3.5),
        ) {
            if grid.raw(tx as i32, ty as i32) == 16 {
                let variant = crate::terrain::barrel_variant_at(grid, fb.level.as_deref(), tx, ty);
                grid.cells[ty][tx] = 0;
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                let (radius, fire) = match variant {
                    2 => (64.0, false),
                    1 => (48.0, true),
                    _ => (48.0, false),
                };
                commands.spawn((
                    BarrelExplosion {
                        timer: 0.24,
                        radius,
                        damage: crate::player::BARREL_DAMAGE,
                        fire,
                    },
                    Transform::from_xyz(tx as f32 * TILE, ty as f32 * TILE, 0.0),
                ));
            } else if let Some(hp) = fb.terrain_hp.as_deref_mut()
                && let CellDamageResult::Destroyed(raw) = damage_terrain_cell(grid, hp, tx, ty, 3)
            {
                if let Some(d) = fb.dirty.as_deref_mut() {
                    d.0 = true;
                }
                if let Some(pending) = fb.bridges.as_deref_mut() {
                    schedule_bridge_crumble(grid, pending, tx, ty, raw == 4);
                }
                if let Some(pending) = fb.collapses.as_deref_mut() {
                    schedule_collapse_above(grid, pending, tx, ty, raw, 0.55);
                }
                let wood = matches!(raw, 4 | 18);
                emit_sfx(
                    &mut fb.sfx,
                    if wood {
                        Sfx::TileBreakWood
                    } else {
                        Sfx::TileBreakDirt
                    },
                );
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::TileChip {
                        pos: tile_hit,
                        wood,
                        count: 4,
                    },
                );
            }
        }
    }

    if b.brobocop_melee_frame >= 7 {
        if b.brobocop_melee_followup {
            b.brobocop_melee_frame = 0;
            b.brobocop_melee_counter = -0.05;
            b.brobocop_melee_hit = false;
            b.brobocop_melee_followup = false;
            emit_sfx(&mut fb.sfx, Sfx::Melee);
        } else {
            b.brobocop_melee_active = false;
            b.brobocop_melee_frame = 0;
        }
    }
}

/// Body sprite frame for BroboCop's custom punch (`cols 25..=31`, `row 8`
/// ground, `row 9` airborne).
pub(crate) fn melee_body_frame(b: &ActiveSpecialBuffs) -> (usize, usize) {
    (
        25 + b.brobocop_melee_frame.clamp(0, 6) as usize,
        if b.brobocop_melee_air { 9 } else { 8 },
    )
}
