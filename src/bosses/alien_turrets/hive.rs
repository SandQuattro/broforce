//! `AlienMosquitoHive` (`var = 1` upward, `var = 4` downward): spawning, rubble,
//! sight/firing AI, and sprite/cell updates.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::Shell;
use crate::bosses::InteractiveSprites;
use crate::doodads::{DoodadSprites, MookExtra, MookKind, spawn_mook_with_vel};
use crate::hanging::cell_of;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{Player, PlayerFeedback, raycast_solid_terrain};
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx};

use super::{HURT_TIME, Z_ALIEN_TURRET, rect_llp};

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

    pub(super) fn hive_shell(&self) -> Shell {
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

    pub(super) fn extra_shell(&self) -> Shell {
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

    pub(super) fn rubble_shells(&self) -> Vec<(usize, Shell)> {
        self.rubble
            .iter()
            .enumerate()
            .map(|(ri, r)| {
                (
                    ri,
                    Shell {
                        center: r.world_pos,
                        half: r.half,
                        round: 0.0,
                    },
                )
            })
            .collect()
    }

    pub(super) fn apply_body_hit(&mut self, dmg: i32) {
        if !self.destroyed {
            self.hp -= dmg;
            self.hurt_timer = HURT_TIME;
        }
    }

    pub(super) fn apply_rubble_hit(&mut self, idx: usize, dmg: i32) {
        if let Some(r) = self.rubble.get_mut(idx) {
            r.hp -= dmg;
            r.hurt = HURT_TIME;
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

pub(super) fn spawn_mosquito_hive(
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

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub(super) fn update_mosquito_hives(
    commands: &mut Commands,
    dt: f32,
    grid: &mut TerrainGrid,
    sprites: Option<&InteractiveSprites>,
    doodad_sprites: Option<&DoodadSprites>,
    fb: &mut PlayerFeedback,
    hero_feet: Option<Vec2>,
    is_visible: &impl Fn(Vec2, Vec2) -> bool,
    hives: &mut Query<&mut AlienMosquitoHive>,
    visuals: &mut Query<(&mut Transform, &mut Sprite), (Without<Player>, Without<ParallaxCamera>)>,
) {
    for mut hive in hives.iter_mut() {
        let hive = &mut *hive;
        hive.hurt_timer = (hive.hurt_timer - dt).max(0.0);

        if !hive.destroyed && hive.hp <= 0 {
            hive.destroyed = true;
            let pos = hive.hive_pos();
            commands.entity(hive.hive_sprite).try_despawn();
            commands.entity(hive.extra_sprite).try_despawn();
            emit_sfx(&mut fb.sfx, Sfx::Explosion);
            emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 20.0 });
            if let Some(sp) = sprites {
                spawn_hive_rubble(commands, sp, hive);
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
            hive.update_cells(grid);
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
                && raycast_solid_terrain(grid, mouth_origin, ray, (ray.length() - 6.0).max(0.0))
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
                    if let Some(ds) = doodad_sprites {
                        let spawn_pos = hp + hive.fire_offset();
                        let vel = hive.launch_velocity();
                        let mosquito = spawn_mook_with_vel(
                            commands,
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
        hive.update_cells(grid);
    }
}
