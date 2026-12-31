//! `DoorOfGuns` Concertina Jaws (`var = 2` Large, `var = 3` Small): telescoping alien jaws,
//! destructible motors/teeth, tendons, crush checks, and caged cell updates.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::Shell;
use crate::bosses::InteractiveSprites;
use crate::doodads::feet_of;
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{HURT_TIME, Z_ALIEN_TURRET, rect_llp};

const JAW_THINK_RATE: f32 = 0.15;
const JAW_SHAKE_TIME: f32 = 0.3;
const JAW_OPEN_SPEED: f32 = 115.0;
const JAW_FALL_ACCEL: f32 = 1000.0;
const JAW_MAX_FALL: f32 = 800.0;
const JAW_MOTOR_HP: i32 = 25;
const JAW_TOOTH_HP: i32 = 15;

struct JawSegment {
    /// Static local Y offset from its parent stage (negative for top jaw, positive for bottom).
    step_y: f32,
    /// Dynamic extension (`wallY`, `0..open_y` for bottom, `open_y..0` for top).
    ext: f32,
    speed: f32,
    open_y: f32,
    delay: f32,
    orig_delay: f32,
    shake: f32,
    opening: bool,
    opened: bool,
    retracting: bool,
    /// Motor block attached to this stage (`Motor 0` is base, `Motor 1..3` ride the 3 stages).
    hp: i32,
    alive: bool,
    hurt: f32,
    sprite_h: f32,
    sprite: Entity,
    /// Tendon connecting this motor to the previous motor (`FollowAveragePosition`).
    tendon: Option<Entity>,
}

struct JawTooth {
    local_x: f32,
    hp: i32,
    hurt: f32,
    sprite: Entity,
}

#[derive(Clone, Copy)]
pub(super) enum DoorHitTarget {
    Motor { top: bool, idx: usize },
    Tooth { top: bool, idx: usize },
}

#[derive(Component)]
pub struct AlienMouthDoor {
    pub root: Vec2,
    pub large: bool,
    pub opened: bool,
    retracting: bool,
    think_timer: f32,
    /// Bottom jaw (4 motors: anchor + 3 telescoping stages) & teeth on tip.
    bottom: Vec<JawSegment>,
    bottom_teeth: Vec<JawTooth>,
    /// Top jaw (4 motors: ceiling anchor + 3 telescoping stages) & teeth on tip.
    top: Vec<JawSegment>,
    top_teeth: Vec<JawTooth>,
    cells: Vec<(i32, i32)>,
}

impl AlienMouthDoor {
    fn axis_x(&self) -> f32 {
        self.root.x + 24.0
    }

    fn box_center_x(&self) -> f32 {
        if self.large {
            self.axis_x()
        } else {
            self.axis_x() - 16.0
        }
    }

    fn box_half_w(&self) -> f32 {
        if self.large { 32.0 } else { 16.0 }
    }

    fn motor_world_ys(&self, is_top: bool) -> [f32; 4] {
        let segs = if is_top { &self.top } else { &self.bottom };
        let mut ys = [0.0_f32; 4];
        let mut acc = self.root.y;
        for (i, seg) in segs.iter().enumerate() {
            acc += seg.step_y + seg.ext;
            ys[i] = acc;
        }
        ys
    }

    /// Total extension of the bottom jaw (for tests & crush checks).
    #[cfg(test)]
    pub fn bottom_extension(&self) -> f32 {
        self.bottom.iter().map(|s| s.ext).sum()
    }

    /// Total extension of the top jaw (negative as it descends).
    #[cfg(test)]
    pub fn top_extension(&self) -> f32 {
        self.top.iter().map(|s| s.ext).sum()
    }

    /// Number of intact motors across both jaws.
    #[cfg(test)]
    pub fn intact_motors(&self) -> usize {
        self.bottom.iter().filter(|s| s.alive).count() + self.top.iter().filter(|s| s.alive).count()
    }

    pub(super) fn apply_hit(&mut self, target: DoorHitTarget, dmg: i32) {
        match target {
            DoorHitTarget::Motor { top, idx } => {
                let seg = if top {
                    &mut self.top[idx]
                } else {
                    &mut self.bottom[idx]
                };
                if seg.alive {
                    seg.hp -= dmg;
                    seg.hurt = HURT_TIME;
                }
            }
            DoorHitTarget::Tooth { top, idx } => {
                let t = if top {
                    &mut self.top_teeth[idx]
                } else {
                    &mut self.bottom_teeth[idx]
                };
                t.hp -= dmg;
                t.hurt = HURT_TIME;
            }
        }
    }

    pub(super) fn active_shells(&self) -> Vec<(DoorHitTarget, Shell)> {
        let mut out = Vec::new();
        let bx = self.box_center_x();
        let hw = self.box_half_w();
        let bys = self.motor_world_ys(false);
        for (i, seg) in self.bottom.iter().enumerate() {
            if seg.alive {
                out.push((
                    DoorHitTarget::Motor { top: false, idx: i },
                    Shell {
                        center: Vec2::new(bx, bys[i]),
                        half: Vec2::new(hw, seg.sprite_h * 0.5),
                        round: 0.0,
                    },
                ));
            }
        }
        let b_tip = bys[3] + 32.0;
        for (i, t) in self.bottom_teeth.iter().enumerate() {
            out.push((
                DoorHitTarget::Tooth { top: false, idx: i },
                Shell {
                    center: Vec2::new(self.axis_x() + t.local_x, b_tip - 8.0),
                    half: Vec2::splat(8.0),
                    round: 0.0,
                },
            ));
        }

        let tys = self.motor_world_ys(true);
        for (i, seg) in self.top.iter().enumerate() {
            if seg.alive {
                out.push((
                    DoorHitTarget::Motor { top: true, idx: i },
                    Shell {
                        center: Vec2::new(bx, tys[i]),
                        half: Vec2::new(hw, seg.sprite_h * 0.5),
                        round: 0.0,
                    },
                ));
            }
        }
        let t_tip = tys[3] - 24.0;
        for (i, t) in self.top_teeth.iter().enumerate() {
            out.push((
                DoorHitTarget::Tooth { top: true, idx: i },
                Shell {
                    center: Vec2::new(self.axis_x() + t.local_x, t_tip),
                    half: Vec2::splat(8.0),
                    round: 0.0,
                },
            ));
        }
        out
    }

    fn update_cells(&mut self, grid: &mut TerrainGrid) {
        for cell in &self.cells {
            grid.caged.remove(cell);
        }
        self.cells.clear();
        let shells: Vec<Shell> = self.active_shells().into_iter().map(|(_, s)| s).collect();
        let min_col = cell_of(self.box_center_x() - self.box_half_w());
        let max_col = cell_of(self.box_center_x() + self.box_half_w());
        let min_row = cell_of(self.root.y - 64.0).max(0);
        let max_row = cell_of(self.root.y + 440.0).min(grid.height as i32 - 1);
        for row in min_row..=max_row {
            for col in min_col..=max_col {
                if grid.is_solid_cell_only(col, row) {
                    continue;
                }
                let mid = Vec2::new(col as f32 * TILE, row as f32 * TILE);
                if shells
                    .iter()
                    .any(|s| (mid - s.center).abs().cmplt(s.half).all())
                {
                    grid.caged.insert((col, row));
                    self.cells.push((col, row));
                }
            }
        }
    }
}

pub(super) fn spawn_mouth_door(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    root: Vec2,
    large: bool,
    z_seq: f32,
) {
    let z = Z_ALIEN_TURRET + z_seq;
    let sheet = if large {
        sprites.alien_mouth_large.clone()
    } else {
        sprites.alien_mouth_small.clone()
    };
    let axis_x = root.x + 24.0;
    let step_open = if large { 32.0_f32 } else { 16.0_f32 };
    let delays = if large {
        [0.0_f32, 0.0, 0.55, 1.10]
    } else {
        [0.0_f32, 0.0, 0.425, 0.85]
    };

    // Bottom jaw: anchor + 3 nested telescoping motors (llp y = 512/496, 464, 432, 400).
    let bot_specs: [(f32, f32, f32); 4] = if large {
        [
            (-48.0, 48.0, 512.0),
            (40.0, 32.0, 464.0),
            (32.0, 32.0, 432.0),
            (32.0, 32.0, 400.0),
        ]
    } else {
        [
            (-8.0, 32.0, 496.0),
            (32.0, 32.0, 464.0),
            (32.0, 32.0, 432.0),
            (32.0, 32.0, 400.0),
        ]
    };
    let bot_tendon_rect = if large {
        rect_llp(0.0, 56.0, 64.0, 48.0)
    } else {
        rect_llp(0.0, 32.0, 64.0, 32.0)
    };
    let bot_tendon_h = if large { 48.0 } else { 32.0 };

    let mut bottom = Vec::with_capacity(4);
    let mut acc_y = root.y;
    for (i, (step_y, h, lly)) in bot_specs.into_iter().enumerate() {
        acc_y += step_y;
        let rect = rect_llp(0.0, lly, 64.0, h);
        let sprite = commands
            .spawn((
                Sprite {
                    image: sheet.clone(),
                    rect: Some(rect),
                    custom_size: Some(Vec2::new(64.0, h)),
                    ..default()
                },
                Transform::from_xyz(axis_x, acc_y, z + 0.10 + i as f32 * 0.005),
            ))
            .id();
        let tendon = if i > 0 {
            Some(
                commands
                    .spawn((
                        Sprite {
                            image: sheet.clone(),
                            rect: Some(bot_tendon_rect),
                            custom_size: Some(Vec2::new(64.0, bot_tendon_h)),
                            ..default()
                        },
                        Transform::from_xyz(
                            axis_x,
                            acc_y - step_y * 0.5,
                            z - 0.05 + i as f32 * 0.002,
                        ),
                    ))
                    .id(),
            )
        } else {
            None
        };
        bottom.push(JawSegment {
            step_y,
            ext: 0.0,
            speed: JAW_OPEN_SPEED,
            open_y: if i == 0 { 0.0 } else { step_open },
            delay: delays[i],
            orig_delay: delays[i],
            shake: 0.0,
            opening: false,
            opened: false,
            retracting: false,
            hp: JAW_MOTOR_HP,
            alive: true,
            hurt: 0.0,
            sprite_h: h,
            sprite,
            tendon,
        });
    }

    let tooth_xs: &[f32] = if large {
        &[-24.0, -8.0, 8.0, 24.0]
    } else {
        &[-24.0, -8.0]
    };
    let mut bottom_teeth = Vec::new();
    for (ti, &lx) in tooth_xs.iter().enumerate() {
        let sprite = commands
            .spawn((
                Sprite {
                    image: sheet.clone(),
                    rect: Some(rect_llp(ti as f32 * 16.0, 368.0, 16.0, 28.0)),
                    custom_size: Some(Vec2::new(16.0, 28.0)),
                    ..default()
                },
                Transform::from_xyz(axis_x + lx, acc_y + 30.0, z + 0.16 + ti as f32 * 0.002),
            ))
            .id();
        bottom_teeth.push(JawTooth {
            local_x: lx,
            hp: JAW_TOOTH_HP,
            hurt: 0.0,
            sprite,
        });
    }

    // Top jaw: ceiling anchor + 3 descending telescoping motors (llp y = 208, 240, 272, 304).
    let top_specs: [(f32, f32, f32); 4] = if large {
        [
            (416.0, 48.0, 208.0),
            (-40.0, 32.0, 240.0),
            (-32.0, 32.0, 272.0),
            (-32.0, 32.0, 304.0),
        ]
    } else {
        [
            (344.0, 32.0, 208.0),
            (-32.0, 32.0, 240.0),
            (-32.0, 32.0, 272.0),
            (-32.0, 32.0, 304.0),
        ]
    };
    let top_tendon_rect = rect_llp(0.0, 32.0, 64.0, 32.0);
    let mut top = Vec::with_capacity(4);
    let mut top_y = root.y;
    for (i, (step_y, h, lly)) in top_specs.into_iter().enumerate() {
        top_y += step_y;
        let rect = rect_llp(0.0, lly, 64.0, h);
        let sprite = commands
            .spawn((
                Sprite {
                    image: sheet.clone(),
                    rect: Some(rect),
                    custom_size: Some(Vec2::new(64.0, h)),
                    ..default()
                },
                Transform::from_xyz(axis_x, top_y, z + 0.12 + i as f32 * 0.005),
            ))
            .id();
        let tendon = if i > 0 {
            Some(
                commands
                    .spawn((
                        Sprite {
                            image: sheet.clone(),
                            rect: Some(top_tendon_rect),
                            custom_size: Some(Vec2::new(64.0, 32.0)),
                            ..default()
                        },
                        Transform::from_xyz(
                            axis_x,
                            top_y - step_y * 0.5,
                            z - 0.04 + i as f32 * 0.002,
                        ),
                    ))
                    .id(),
            )
        } else {
            None
        };
        top.push(JawSegment {
            step_y,
            ext: 0.0,
            speed: -JAW_OPEN_SPEED,
            open_y: if i == 0 { 0.0 } else { -step_open },
            delay: delays[i],
            orig_delay: delays[i],
            shake: 0.0,
            opening: false,
            opened: false,
            retracting: false,
            hp: JAW_MOTOR_HP,
            alive: true,
            hurt: 0.0,
            sprite_h: h,
            sprite,
            tendon,
        });
    }

    let mut top_teeth = Vec::new();
    for (ti, &lx) in tooth_xs.iter().enumerate() {
        let sprite = commands
            .spawn((
                Sprite {
                    image: sheet.clone(),
                    rect: Some(rect_llp(ti as f32 * 16.0, 320.0, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    ..default()
                },
                Transform::from_xyz(axis_x + lx, top_y - 23.5, z + 0.18 + ti as f32 * 0.002),
            ))
            .id();
        top_teeth.push(JawTooth {
            local_x: lx,
            hp: JAW_TOOTH_HP,
            hurt: 0.0,
            sprite,
        });
    }

    commands.spawn((
        AlienMouthDoor {
            root,
            large,
            opened: false,
            retracting: false,
            think_timer: 0.0,
            bottom,
            bottom_teeth,
            top,
            top_teeth,
            cells: Vec::new(),
        },
        Transform::from_xyz(root.x, root.y, z),
    ));
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_mouth_doors(
    commands: &mut Commands,
    dt: f32,
    grid: &mut TerrainGrid,
    sprites: Option<&InteractiveSprites>,
    fb: &mut PlayerFeedback,
    hero: &mut Option<(
        Mut<'_, Player>,
        Mut<'_, Transform>,
        Option<&PlayerIntro>,
        Option<Mut<'_, PlayerLife>>,
    )>,
    hero_feet: Option<Vec2>,
    is_visible: &impl Fn(Vec2, Vec2) -> bool,
    doors: &mut Query<&mut AlienMouthDoor>,
    visuals: &mut Query<(&mut Transform, &mut Sprite), (Without<Player>, Without<ParallaxCamera>)>,
) {
    for mut door in doors.iter_mut() {
        let door = &mut *door;
        let look_off = if door.large {
            Vec2::new(-16.0, 160.0)
        } else {
            Vec2::new(-16.0, 144.0)
        };
        let look_rng = if door.large {
            Vec2::new(100.0, 256.0)
        } else {
            Vec2::new(80.0, 256.0)
        };

        // `DoorOfGuns.Think` (rate `0.15 s`).
        door.think_timer += dt;
        if door.think_timer > JAW_THINK_RATE {
            door.think_timer -= JAW_THINK_RATE;
            let probe = door.root + look_off;
            if !door.opened {
                let vis = is_visible(Vec2::new(door.root.x, probe.y), Vec2::new(10.0, 20.0));
                let near = hero_feet.is_some_and(|hf| {
                    let d = hf - probe;
                    d.x <= 8.0 && d.x >= -look_rng.x && d.y.abs() <= look_rng.y
                });
                if vis && near {
                    door.opened = true;
                    door.retracting = false;
                    for seg in door
                        .bottom
                        .iter_mut()
                        .skip(1)
                        .chain(door.top.iter_mut().skip(1))
                    {
                        if !seg.opening && !seg.opened {
                            seg.opening = true;
                            seg.retracting = false;
                            seg.shake = JAW_SHAKE_TIME;
                            seg.delay = seg.orig_delay;
                            seg.speed = seg.open_y.signum() * JAW_OPEN_SPEED;
                        }
                    }
                }
            } else if !door.retracting {
                let vis = is_visible(Vec2::new(door.root.x, probe.y), Vec2::new(-96.0, -32.0));
                let far = hero_feet.is_none_or(|hf| {
                    let d = hf - Vec2::new(door.root.x + look_rng.x * 0.8, probe.y);
                    d.x.abs() > look_rng.x * 3.0 || d.y.abs() > look_rng.y
                });
                if !vis && far {
                    door.retracting = true;
                    door.opened = false;
                    for seg in door
                        .bottom
                        .iter_mut()
                        .skip(1)
                        .chain(door.top.iter_mut().skip(1))
                    {
                        seg.retracting = true;
                        seg.opened = false;
                        seg.opening = false;
                    }
                }
            }
        }

        // Process damage/deaths on motors and teeth.
        let dmg_sheet = sprites.map(|s| {
            if door.large {
                s.alien_mouth_large_damaged.clone()
            } else {
                s.alien_mouth_small_damaged.clone()
            }
        });
        for is_top in [false, true] {
            let ys = door.motor_world_ys(is_top);
            let segs = if is_top {
                &mut door.top
            } else {
                &mut door.bottom
            };
            for (i, seg) in segs.iter_mut().enumerate() {
                seg.hurt = (seg.hurt - dt).max(0.0);
                if seg.alive && seg.hp <= 0 {
                    seg.alive = false;
                    seg.opening = false;
                    seg.opened = true;
                    let pos = Vec2::new(door.root.x + 24.0, ys[i]);
                    emit_sfx(&mut fb.sfx, Sfx::Explosion);
                    emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 18.0 });
                    if let (Some(ds), Ok((_, mut sp))) =
                        (dmg_sheet.as_ref(), visuals.get_mut(seg.sprite))
                    {
                        sp.image = ds.clone();
                        sp.color = Color::srgba(0.65, 0.65, 0.65, 0.55);
                    }
                    if let Some(te) = seg.tendon {
                        commands.entity(te).try_despawn();
                        seg.tendon = None;
                    }
                }
            }
            let teeth = if is_top {
                &mut door.top_teeth
            } else {
                &mut door.bottom_teeth
            };
            let tip_y = if is_top { ys[3] - 24.0 } else { ys[3] + 24.0 };
            let mut ti = 0;
            while ti < teeth.len() {
                teeth[ti].hurt = (teeth[ti].hurt - dt).max(0.0);
                if teeth[ti].hp <= 0 {
                    let t = teeth.remove(ti);
                    commands.entity(t.sprite).try_despawn();
                    emit_sfx(&mut fb.sfx, Sfx::FleshBreak);
                    emit_vfx(
                        &mut fb.vfx,
                        VfxEvent::Scrap {
                            pos: Vec2::new(door.root.x + 24.0 + t.local_x, tip_y),
                        },
                    );
                } else {
                    ti += 1;
                }
            }
        }

        // Advance `WallOfGuns` stages (each stage `i >= 1` checks motor `i - 1` vitality!).
        for is_top in [false, true] {
            let segs = if is_top {
                &mut door.top
            } else {
                &mut door.bottom
            };
            let mut vitals = [false; 4];
            for i in 0..4 {
                vitals[i] = segs[i].alive;
            }
            for i in 1..4 {
                let vital_alive = vitals[i - 1];
                let seg = &mut segs[i];
                if !vital_alive {
                    // Motor destroyed -> collapse back toward `ext = 0`.
                    seg.opening = false;
                    seg.opened = true;
                    if (!is_top && seg.ext > 0.0) || (is_top && seg.ext < 0.0) {
                        let accel = if is_top {
                            JAW_FALL_ACCEL
                        } else {
                            -JAW_FALL_ACCEL
                        };
                        seg.speed = (seg.speed + accel * dt).clamp(-JAW_MAX_FALL, JAW_MAX_FALL);
                        seg.ext += seg.speed * dt;
                        if (!is_top && seg.ext <= 0.0) || (is_top && seg.ext >= 0.0) {
                            seg.ext = 0.0;
                            seg.speed = 0.0;
                        }
                    }
                    continue;
                }
                if seg.opening {
                    if seg.delay > 0.0 {
                        seg.delay -= dt;
                    } else if seg.shake > 0.0 {
                        seg.shake -= dt;
                    } else {
                        seg.speed += seg.speed * dt;
                        seg.ext += seg.speed * dt;
                        let done = if seg.open_y > 0.0 {
                            seg.ext >= seg.open_y
                        } else {
                            seg.ext <= seg.open_y
                        };
                        if done {
                            seg.ext = seg.open_y;
                            seg.opening = false;
                            seg.opened = true;
                            if !is_top {
                                emit_sfx(&mut fb.sfx, Sfx::TurretStop);
                                if let Some(sh) = fb.shake.as_deref_mut() {
                                    sh.add(0.18);
                                }
                            }
                        }
                    }
                } else if seg.retracting && seg.ext.abs() > 0.0 {
                    let back = -seg.open_y.signum() * JAW_OPEN_SPEED * 0.25;
                    seg.ext += back * dt;
                    if (seg.open_y > 0.0 && seg.ext <= 0.0) || (seg.open_y < 0.0 && seg.ext >= 0.0)
                    {
                        seg.ext = 0.0;
                        seg.retracting = false;
                        seg.opened = false;
                    }
                }
            }
        }

        // `tryCrush`: if both jaws clamp onto the hero (`gap <= 14 px`), crush the hero!
        let bys = door.motor_world_ys(false);
        let tys = door.motor_world_ys(true);
        let bot_tip = bys[3] + 32.0;
        let top_tip = tys[3] - 32.0;
        let closing = door
            .bottom
            .iter()
            .skip(1)
            .any(|s| s.opening && s.delay <= 0.0 && s.shake <= 0.0)
            || door
                .top
                .iter()
                .skip(1)
                .any(|s| s.opening && s.delay <= 0.0 && s.shake <= 0.0);
        if closing
            && (top_tip - bot_tip) <= 18.0
            && let Some((_, tf, _, Some(life))) = hero
        {
            let hf = feet_of(tf, SPRITE_OFFSET_Y);
            if (hf.x - door.box_center_x()).abs() <= door.box_half_w()
                && hf.y >= bot_tip - 16.0
                && hf.y <= top_tip + 8.0
                && life.invuln <= 0.0
            {
                life.dead = true;
                emit_sfx(&mut fb.sfx, Sfx::GibSplat);
                emit_vfx(
                    &mut fb.vfx,
                    VfxEvent::BloodDrop {
                        pos: hf,
                        vel: Vec2::new(0.0, 90.0),
                    },
                );
            }
        }

        // Sync transforms, tendons (`FollowAveragePosition`), teeth, and `grid.caged`.
        let axis_x = door.axis_x();
        for (i, seg) in door.bottom.iter().enumerate() {
            let sway = if seg.opening && seg.delay <= 0.0 && seg.shake > 0.0 {
                (seg.shake * 80.0).sin() * seg.shake * 3.33
            } else {
                0.0
            };
            if let Ok((mut tf, mut sp)) = visuals.get_mut(seg.sprite) {
                tf.translation.x = axis_x + sway;
                tf.translation.y = bys[i];
                if seg.alive {
                    sp.color = if seg.hurt > 0.0 {
                        Color::srgb(1.0, 0.35, 0.35)
                    } else {
                        Color::WHITE
                    };
                }
            }
            if let Some(te) = seg.tendon
                && let Ok((mut tf, _)) = visuals.get_mut(te)
            {
                let off_y = if i == 1 || !door.large { 4.0 } else { 0.0 };
                tf.translation.x = axis_x;
                tf.translation.y = (bys[i - 1] + bys[i]) * 0.5 + off_y;
            }
        }
        for t in &door.bottom_teeth {
            if let Ok((mut tf, mut sp)) = visuals.get_mut(t.sprite) {
                tf.translation.x = axis_x + t.local_x;
                tf.translation.y = bys[3] + 30.0;
                sp.color = if t.hurt > 0.0 {
                    Color::srgb(1.0, 0.35, 0.35)
                } else {
                    Color::WHITE
                };
            }
        }

        for (i, seg) in door.top.iter().enumerate() {
            let sway = if seg.opening && seg.delay <= 0.0 && seg.shake > 0.0 {
                (seg.shake * 80.0).sin() * seg.shake * 3.33
            } else {
                0.0
            };
            if let Ok((mut tf, mut sp)) = visuals.get_mut(seg.sprite) {
                tf.translation.x = axis_x + sway;
                tf.translation.y = tys[i];
                if seg.alive {
                    sp.color = if seg.hurt > 0.0 {
                        Color::srgb(1.0, 0.35, 0.35)
                    } else {
                        Color::WHITE
                    };
                }
            }
            if let Some(te) = seg.tendon
                && let Ok((mut tf, _)) = visuals.get_mut(te)
            {
                let off_y = if !door.large {
                    4.0
                } else if i == 1 {
                    -4.0
                } else {
                    0.0
                };
                tf.translation.x = axis_x;
                tf.translation.y = (tys[i - 1] + tys[i]) * 0.5 + off_y;
            }
        }
        for t in &door.top_teeth {
            if let Ok((mut tf, mut sp)) = visuals.get_mut(t.sprite) {
                tf.translation.x = axis_x + t.local_x;
                tf.translation.y = tys[3] - 23.5;
                sp.color = if t.hurt > 0.0 {
                    Color::srgb(1.0, 0.35, 0.35)
                } else {
                    Color::WHITE
                };
            }
        }

        door.update_cells(grid);
    }
}
