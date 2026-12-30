//! `DoodadType.AlienTurrets` (`65`, `activeTheme.alienTurrets[variation]`):
//! - `var = 1`: `Alien Turret Mosquito Hive` (floor-mounted upward hive, launches `AlienMosquito`
//!   with `launchVelocity = (0, 150)` and `FlyInstant(1.0)`).
//! - `var = 4`: `Alien Turret Mosquito Hive Downward` (ceiling-mounted downward hive, launches
//!   `AlienMosquito` with `launchVelocity = (0, -200)` and `FlyDownwards(0.8)`).
//! - `var = 2`: `Door Alien Mouth Concertina` (`DoorOfGuns`, 64 px wide telescoping alien jaws
//!   closing from floor and ceiling with `FollowAveragePosition` tendons, destructible `Motor`s,
//!   and `Teeth`).
//! - `var = 3`: `Door Mouth Concertina Small` (`DoorOfGuns`, 32 px wide telescoping alien jaws).

use bevy::prelude::*;

use super::InteractiveSprites;
use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{DoodadSprites, MookExtra, MookKind, Z_DOODAD, feet_of, spawn_mook_with_vel};
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, raycast_solid_terrain,
};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

const Z_ALIEN_TURRET: f32 = Z_DOODAD + 0.45;
const HURT_TIME: f32 = 0.05;

// --- AlienMosquitoHive (`var = 1` upward, `var = 4` downward) ----------------

const HIVE_HP: i32 = 15;
const HIVE_BROKEN_HP: i32 = 15;
const HIVE_FRAME_TIME: f32 = 0.045;
const HIVE_FIRE_DELAY: f32 = 1.3;
const HIVE_THINK_RATE: f32 = 0.5;
const HIVE_SIGHT: Vec2 = Vec2::new(220.0, 180.0);
const HIVE_SIGHT_OFF: Vec2 = Vec2::new(-24.0, 0.0);

struct HiveRubble {
    world_pos: Vec2,
    half: Vec2,
    hp: i32,
    hurt: f32,
    sprite: Entity,
}

#[derive(Component)]
pub struct AlienMosquitoHive {
    pub root: Vec2,
    pub downward: bool,
    pub hp: i32,
    pub destroyed: bool,
    pub revealed: bool,
    pub firing: bool,
    pub fired_count: u32,
    frame: usize,
    frame_timer: f32,
    think_timer: f32,
    hurt_timer: f32,
    hive_sprite: Entity,
    extra_sprite: Entity,
    rubble: Vec<HiveRubble>,
    cells: Vec<(i32, i32)>,
}

impl AlienMosquitoHive {
    fn hive_pos(&self) -> Vec2 {
        if self.downward {
            self.root
        } else {
            self.root + Vec2::new(8.0, 40.0)
        }
    }

    fn hive_shell(&self) -> Shell {
        let hp = self.hive_pos();
        if self.downward {
            Shell {
                center: hp + Vec2::new(8.0, 8.0),
                half: Vec2::new(16.0, 16.0),
                round: 0.0,
            }
        } else {
            Shell {
                center: hp + Vec2::new(0.0, -1.5),
                half: Vec2::new(16.0, 14.5),
                round: 0.0,
            }
        }
    }

    fn extra_shell(&self) -> Shell {
        let hp = self.hive_pos();
        if self.downward {
            Shell {
                center: hp + Vec2::new(8.0, 40.0),
                half: Vec2::new(16.0, 16.0),
                round: 0.0,
            }
        } else {
            Shell {
                center: hp + Vec2::new(0.0, -32.0),
                half: Vec2::new(16.0, 16.0),
                round: 0.0,
            }
        }
    }

    fn fire_offset(&self) -> Vec2 {
        if self.downward {
            Vec2::new(7.0, -20.0)
        } else {
            Vec2::ZERO
        }
    }

    pub fn launch_velocity(&self) -> Vec2 {
        if self.downward {
            Vec2::new(0.0, -200.0)
        } else {
            Vec2::new(0.0, 150.0)
        }
    }

    fn fire_frame(&self) -> usize {
        if self.downward { 6 } else { 2 }
    }

    fn max_frame(&self) -> usize {
        if self.downward { 21 } else { 22 }
    }

    fn update_cells(&mut self, grid: &mut TerrainGrid) {
        for cell in &self.cells {
            grid.caged.remove(cell);
        }
        self.cells.clear();
        let shells: Vec<Shell> = if !self.destroyed {
            vec![self.hive_shell(), self.extra_shell()]
        } else {
            self.rubble
                .iter()
                .map(|r| Shell {
                    center: r.world_pos,
                    half: r.half,
                    round: 0.0,
                })
                .collect()
        };
        let min_col = cell_of(self.root.x - 16.0);
        let max_col = cell_of(self.root.x + 24.0);
        let min_row = cell_of(self.root.y - 16.0).max(0);
        let max_row = cell_of(self.root.y + 64.0).min(grid.height as i32 - 1);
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

fn rect_llp(llx: f32, lly: f32, w: f32, h: f32) -> Rect {
    Rect::new(llx, lly - h, llx + w, lly)
}

fn spawn_hive_rubble(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    hive: &mut AlienMosquitoHive,
) {
    let base = if hive.downward {
        hive.hive_pos() + Vec2::new(8.0, 40.0)
    } else {
        hive.hive_pos()
    };
    let image = if hive.downward {
        sprites.alien_hive_extra_downward.clone()
    } else {
        sprites.alien_hive_extra.clone()
    };
    // Exact 8 `BrokenState` 16x16 blocks from Unity prefab (`llp` `(32|48, 16|32|48|64)`).
    let defs: [(Vec2, Vec2, f32, f32); 8] = [
        (Vec2::new(-8.0, 8.0), Vec2::new(8.0, 6.5), 32.0, 16.0),
        (Vec2::new(8.0, 8.0), Vec2::new(8.0, 6.5), 48.0, 16.0),
        (Vec2::new(-8.0, -8.0), Vec2::new(8.0, 8.0), 32.0, 32.0),
        (Vec2::new(8.0, -8.0), Vec2::new(8.0, 8.0), 48.0, 32.0),
        (Vec2::new(-8.0, -24.0), Vec2::new(8.0, 8.0), 32.0, 48.0),
        (Vec2::new(8.0, -24.0), Vec2::new(8.0, 8.0), 48.0, 48.0),
        (Vec2::new(-8.0, -40.0), Vec2::new(8.0, 8.0), 32.0, 64.0),
        (Vec2::new(8.0, -40.0), Vec2::new(8.0, 8.0), 48.0, 64.0),
    ];
    for (i, (off, half, llx, lly)) in defs.into_iter().enumerate() {
        let pos = base + off;
        let sprite = commands
            .spawn((
                Sprite {
                    image: image.clone(),
                    rect: Some(rect_llp(llx, lly, 16.0, 16.0)),
                    custom_size: Some(Vec2::splat(16.0)),
                    ..default()
                },
                Transform::from_xyz(pos.x, pos.y, Z_ALIEN_TURRET + 0.05 + i as f32 * 0.002),
            ))
            .id();
        hive.rubble.push(HiveRubble {
            world_pos: pos,
            half,
            hp: HIVE_BROKEN_HP,
            hurt: 0.0,
            sprite,
        });
    }
}

pub fn spawn_mosquito_hive(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    root: Vec2,
    downward: bool,
    z_seq: f32,
) {
    let z = Z_ALIEN_TURRET + z_seq;
    let hive_pos = if downward {
        root
    } else {
        root + Vec2::new(8.0, 40.0)
    };
    let (hive_img, hive_off) = if downward {
        (sprites.alien_hive_downward.clone(), Vec2::new(8.0, -8.0))
    } else {
        (sprites.alien_hive_top.clone(), Vec2::new(8.0, 16.0))
    };
    let (extra_img, extra_rect, extra_pos) = if downward {
        (
            sprites.alien_hive_extra_downward.clone(),
            rect_llp(0.0, 32.0, 32.0, 32.0),
            hive_pos + Vec2::new(8.0, 40.0),
        )
    } else {
        (
            sprites.alien_hive_extra.clone(),
            rect_llp(0.0, 64.0, 32.0, 32.0),
            hive_pos + Vec2::new(0.0, -32.0),
        )
    };

    let extra_sprite = commands
        .spawn((
            Sprite {
                image: extra_img,
                rect: Some(extra_rect),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(extra_pos.x, extra_pos.y, z),
        ))
        .id();

    let hive_sprite = commands
        .spawn((
            Sprite {
                image: hive_img,
                rect: Some(Rect::new(0.0, 0.0, 48.0, 64.0)),
                custom_size: Some(Vec2::new(48.0, 64.0)),
                ..default()
            },
            Transform::from_xyz(hive_pos.x + hive_off.x, hive_pos.y + hive_off.y, z + 0.15),
        ))
        .id();

    commands.spawn((
        AlienMosquitoHive {
            root,
            downward,
            hp: HIVE_HP,
            destroyed: false,
            revealed: false,
            firing: false,
            fired_count: 0,
            frame: 0,
            frame_timer: 0.0,
            think_timer: HIVE_THINK_RATE,
            hurt_timer: 0.0,
            hive_sprite,
            extra_sprite,
            rubble: Vec::new(),
            cells: Vec::new(),
        },
        Transform::from_xyz(root.x, root.y, z),
    ));
}

// --- DoorOfGuns Concertina Jaws (`var = 2` Large, `var = 3` Small) -----------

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

    fn active_shells(&self) -> Vec<(DoorHitTarget, Shell)> {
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

#[derive(Clone, Copy)]
enum DoorHitTarget {
    Motor { top: bool, idx: usize },
    Tooth { top: bool, idx: usize },
}

pub fn spawn_mouth_door(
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

pub fn spawn_turret(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    pos: Vec2,
    variation: i32,
    z_seq: f32,
) {
    match variation {
        1 => spawn_mosquito_hive(commands, sprites, pos, false, z_seq),
        2 => spawn_mouth_door(commands, sprites, pos, true, z_seq),
        3 => spawn_mouth_door(commands, sprites, pos, false, z_seq),
        4 => spawn_mosquito_hive(commands, sprites, pos, true, z_seq),
        _ => spawn_mosquito_hive(commands, sprites, pos, false, z_seq),
    }
}

/// Applies bullets, melee `StrikeBox`es, and explosions (`Blows`) to all
/// `AlienMosquitoHive`s and `AlienMouthDoor`s in a single `blows.at` pass so
/// explosions hit every turret/door in range.
pub fn strike_alien_turrets(
    mut blows: Blows,
    mut hives: Query<&mut AlienMosquitoHive>,
    mut doors: Query<&mut AlienMouthDoor>,
) {
    enum TurretTarget {
        HiveBody(usize),
        HiveRubble(usize, usize),
        Door(usize, DoorHitTarget),
    }

    let mut hive_list: Vec<_> = hives.iter_mut().collect();
    let mut door_list: Vec<_> = doors.iter_mut().collect();
    let mut targets = Vec::new();
    let mut shells = Vec::new();

    for (hi, hive) in hive_list.iter().enumerate() {
        if !hive.destroyed {
            targets.push(TurretTarget::HiveBody(hi));
            shells.push(hive.hive_shell());
            targets.push(TurretTarget::HiveBody(hi));
            shells.push(hive.extra_shell());
        } else {
            for (ri, r) in hive.rubble.iter().enumerate() {
                targets.push(TurretTarget::HiveRubble(hi, ri));
                shells.push(Shell {
                    center: r.world_pos,
                    half: r.half,
                    round: 0.0,
                });
            }
        }
    }

    for (di, door) in door_list.iter().enumerate() {
        for (dt, sh) in door.active_shells() {
            targets.push(TurretTarget::Door(di, dt));
            shells.push(sh);
        }
    }

    if shells.is_empty() {
        return;
    }

    for (idx, dmg) in blows.at(&shells) {
        match targets[idx] {
            TurretTarget::HiveBody(hi) => {
                let hive = &mut *hive_list[hi];
                if !hive.destroyed {
                    hive.hp -= dmg;
                    hive.hurt_timer = HURT_TIME;
                }
            }
            TurretTarget::HiveRubble(hi, ri) => {
                if let Some(r) = hive_list[hi].rubble.get_mut(ri) {
                    r.hp -= dmg;
                    r.hurt = HURT_TIME;
                }
            }
            TurretTarget::Door(di, DoorHitTarget::Motor { top, idx: mi }) => {
                let door = &mut *door_list[di];
                let seg = if top {
                    &mut door.top[mi]
                } else {
                    &mut door.bottom[mi]
                };
                if seg.alive {
                    seg.hp -= dmg;
                    seg.hurt = HURT_TIME;
                }
            }
            TurretTarget::Door(di, DoorHitTarget::Tooth { top, idx: ti }) => {
                let door = &mut *door_list[di];
                let t = if top {
                    &mut door.top_teeth[ti]
                } else {
                    &mut door.bottom_teeth[ti]
                };
                t.hp -= dmg;
                t.hurt = HURT_TIME;
            }
        }
    }
}

/// Updates all `AlienMosquitoHive` (`var = 1, 4`) and `AlienMouthDoor` (`var = 2, 3`) turrets.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_alien_turrets(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<InteractiveSprites>>,
    doodad_sprites: Option<Res<DoodadSprites>>,
    mut fb: PlayerFeedback,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<Player>)>,
    mut hero_q: Query<
        (
            &mut Player,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&mut PlayerLife>,
        ),
        Without<ParallaxCamera>,
    >,
    mut hives: Query<&mut AlienMosquitoHive>,
    mut doors: Query<&mut AlienMouthDoor>,
    mut visuals: Query<(&mut Transform, &mut Sprite), (Without<Player>, Without<ParallaxCamera>)>,
) {
    if fb.cutscene.as_deref().is_some_and(|c| c.active)
        || fb.fail.as_deref().is_some_and(|f| f.active)
    {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);
    let view = cameras.single().ok();
    let is_visible = |at: Vec2, margin: Vec2| {
        view.is_none_or(|cam| {
            let away = (at - cam.translation.truncate()).abs();
            away.cmple(view_half(cam) + margin).all()
        })
    };
    let mut hero = hero_q.single_mut().ok().filter(|(_, _, intro, life)| {
        !intro.is_some_and(|i| i.pending) && !life.as_ref().is_some_and(|l| l.dead)
    });
    let hero_feet = hero
        .as_ref()
        .map(|(_, tf, ..)| feet_of(tf, SPRITE_OFFSET_Y));

    // --- 1. AlienMosquitoHive (`var = 1, 4`) ---
    for mut hive in &mut hives {
        let hive = &mut *hive;
        hive.hurt_timer = (hive.hurt_timer - dt).max(0.0);

        if !hive.destroyed && hive.hp <= 0 {
            hive.destroyed = true;
            let pos = hive.hive_pos();
            commands.entity(hive.hive_sprite).try_despawn();
            commands.entity(hive.extra_sprite).try_despawn();
            emit_sfx(&mut fb.sfx, Sfx::Explosion);
            emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 20.0 });
            if let Some(sp) = sprites.as_deref() {
                spawn_hive_rubble(&mut commands, sp, hive);
            }
        }

        if hive.destroyed {
            let mut i = 0;
            while i < hive.rubble.len() {
                hive.rubble[i].hurt = (hive.rubble[i].hurt - dt).max(0.0);
                if hive.rubble[i].hp <= 0 {
                    let r = hive.rubble.remove(i);
                    commands.entity(r.sprite).try_despawn();
                    emit_sfx(&mut fb.sfx, Sfx::FleshBreak);
                    emit_vfx(&mut fb.vfx, VfxEvent::Scrap { pos: r.world_pos });
                } else {
                    if let Ok((_, mut sp)) = visuals.get_mut(hive.rubble[i].sprite) {
                        sp.color = if hive.rubble[i].hurt > 0.0 {
                            Color::srgb(1.0, 0.35, 0.35)
                        } else {
                            Color::WHITE
                        };
                    }
                    i += 1;
                }
            }
            hive.update_cells(&mut grid);
            continue;
        }

        // Sight & firing state machine (`BossBlockWeapon` + `AlienMosquitoHive`).
        // `HeroController.CanSeePlayer` checks range from `eye` (`fireOffset + sightOffset`),
        // and Unity `Physics.Raycast` ignores colliders that contain the ray origin (the rim
        // block beside a recessed pit hive), so raycast from the clear hive mouth opening.
        let hp = hive.hive_pos();
        let eye = hp + hive.fire_offset() + HIVE_SIGHT_OFF;
        let mouth_origin = if hive.downward {
            hp + Vec2::new(8.0, -20.0)
        } else {
            hp + Vec2::new(0.0, 20.0)
        };
        let can_see = hero_feet.is_some_and(|hf| {
            let d = hf - eye;
            let ray = (hf + Vec2::new(0.0, 6.0)) - mouth_origin;
            d.x <= 16.0
                && d.x >= -HIVE_SIGHT.x
                && (d.y - 10.0).abs() <= HIVE_SIGHT.y
                && raycast_solid_terrain(&grid, mouth_origin, ray, (ray.length() - 6.0).max(0.0))
                    .is_none()
        });
        let visible = is_visible(hp, Vec2::splat(32.0));

        if !hive.revealed {
            hive.think_timer -= dt;
            if hive.think_timer <= 0.0 {
                hive.think_timer += HIVE_THINK_RATE;
                if visible && can_see {
                    hive.revealed = true;
                    hive.frame = 1;
                    hive.think_timer = 0.25;
                }
            }
        } else if !hive.firing {
            hive.think_timer -= dt;
            if hive.think_timer <= 0.0 {
                hive.think_timer += 0.25;
                if visible && can_see {
                    hive.firing = true;
                    hive.frame = 1;
                    hive.frame_timer = 0.0;
                } else if !visible {
                    hive.think_timer += 0.25;
                }
            }
        } else {
            hive.frame_timer += dt;
            if hive.frame_timer >= HIVE_FRAME_TIME {
                hive.frame_timer -= HIVE_FRAME_TIME;
                hive.frame += 1;
                if hive.frame == hive.fire_frame() {
                    hive.fired_count += 1;
                    emit_sfx(&mut fb.sfx, Sfx::WormSpit);
                    if let Some(ds) = doodad_sprites.as_deref() {
                        let spawn_pos = hp + hive.fire_offset();
                        let vel = hive.launch_velocity();
                        let mosquito = spawn_mook_with_vel(
                            &mut commands,
                            ds,
                            spawn_pos,
                            vel,
                            MookKind::AlienMosquito,
                            false,
                            true,
                        );
                        // Match `AlienMosquitoHive.FireWeapon`: `FlyInstant` upward vs
                        // `FlyDownwards` downward so ceiling hives dive into the cave.
                        let target_hover = if hive.downward {
                            (spawn_pos.y - 56.0).max(24.0)
                        } else {
                            spawn_pos.y + 48.0
                        };
                        commands
                            .entity(mosquito)
                            .entry::<MookExtra>()
                            .and_modify(move |mut ex| {
                                ex.jetpack_y = target_hover;
                            });
                    }
                }
                if hive.frame >= hive.max_frame() {
                    hive.frame = 1;
                    hive.firing = false;
                    hive.think_timer = HIVE_FIRE_DELAY;
                }
            }
        }

        // Update sprite frame & hurt tint.
        let frame_idx = hive.frame.min(hive.max_frame().saturating_sub(1));
        let hurt_col = if hive.hurt_timer > 0.0 {
            Color::srgb(1.0, 0.35, 0.35)
        } else {
            Color::WHITE
        };
        if let Ok((_, mut sp)) = visuals.get_mut(hive.hive_sprite) {
            let fx = frame_idx as f32 * 48.0;
            sp.rect = Some(Rect::new(fx, 0.0, fx + 48.0, 64.0));
            sp.color = hurt_col;
        }
        if let Ok((_, mut sp)) = visuals.get_mut(hive.extra_sprite) {
            sp.color = hurt_col;
        }
        hive.update_cells(&mut grid);
    }

    // --- 2. AlienMouthDoor (`var = 2` Large, `var = 3` Small) ---
    for mut door in &mut doors {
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
        let dmg_sheet = sprites.as_deref().map(|s| {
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
            && let Some((_, tf, _, Some(life))) = &mut hero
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

        door.update_cells(&mut grid);
    }
}
