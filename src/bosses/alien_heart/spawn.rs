use bevy::prelude::*;

use super::specs::STACK_SPECS;
use super::{
    AlienHeartBoss, CrownTooth, HEART_LOCAL_POS, HEART_MAX_HP, HEART_SPRITE_OFFSET, LegVisual,
    RubbleBlock, STACK_X_OFFSET, SpineStack, Z_HEART_BASE, heart_frame_rect, rect_from_llp,
};
use crate::bosses::InteractiveSprites;

pub fn spawn(commands: &mut Commands, sprites: &InteractiveSprites, root: Vec2) {
    let cx = root.x + STACK_X_OFFSET;
    let mut stacks = Vec::with_capacity(STACK_SPECS.len());

    for (si, spec) in STACK_SPECS.iter().enumerate() {
        let y = root.y + spec.init_y;
        let tendon_z = Z_HEART_BASE - 0.30 + si as f32 * 0.005;
        let motor_z = Z_HEART_BASE + si as f32 * 0.02;

        let [tl, tt, tw, th] = spec.tendon_rect;
        let tendon_sprite = commands
            .spawn((
                Sprite {
                    image: sprites.alien_heart_elevator.clone(),
                    rect: Some(Rect::new(tl, tt, tl + tw, tt + th)),
                    custom_size: Some(Vec2::new(tw, th)),
                    ..default()
                },
                Transform::from_xyz(
                    cx + spec.tendon_sprite_off.x,
                    y + spec.tendon_sprite_off.y,
                    tendon_z,
                ),
            ))
            .id();

        let [ml, mt, mw, mh] = spec.motor_rect;
        let motor_sprite = commands
            .spawn((
                Sprite {
                    image: sprites.alien_heart_elevator.clone(),
                    rect: Some(Rect::new(ml, mt, ml + mw, mt + mh)),
                    custom_size: Some(Vec2::new(mw, mh)),
                    ..default()
                },
                Transform::from_xyz(
                    cx + spec.motor_sprite_off.x,
                    y + spec.motor_sprite_off.y,
                    motor_z,
                ),
            ))
            .id();

        let mut legs = Vec::new();
        if spec.has_legs {
            // `WormLeg1` (right, side=+1) & `WormLeg2` (left, side=-1) at `(±26, +22)`.
            for (li, side) in [1.0_f32, -1.0_f32].into_iter().enumerate() {
                let leg_z = Z_HEART_BASE + 0.30 + si as f32 * 0.01 + li as f32 * 0.004;
                let seg_rects = [
                    rect_from_llp(67.0, 510.0, 22.0, 8.0),
                    rect_from_llp(90.0, 510.0, 17.0, 8.0),
                    rect_from_llp(110.0, 510.0, 18.0, 8.0),
                ];
                let seg_sizes = [
                    Vec2::new(22.0, 8.0),
                    Vec2::new(17.0, 8.0),
                    Vec2::new(18.0, 8.0),
                ];
                let mut segs = [Entity::PLACEHOLDER; 3];
                for j in 0..3 {
                    segs[j] = commands
                        .spawn((
                            Sprite {
                                image: sprites.alien_heart_elevator.clone(),
                                rect: Some(seg_rects[j]),
                                custom_size: Some(seg_sizes[j]),
                                flip_x: side < 0.0,
                                ..default()
                            },
                            Transform::from_xyz(
                                cx + side * (26.0 + j as f32 * 12.0),
                                y + 22.0,
                                leg_z + j as f32 * 0.001,
                            ),
                        ))
                        .id();
                }
                legs.push(LegVisual {
                    side,
                    phase: si as f32 * 0.9 + li as f32 * 1.7,
                    segs,
                });
            }
        }

        stacks.push(SpineStack {
            spec_idx: si,
            y,
            vel_y: 0.0,
            open_offset: 0.0,
            open_vel: 0.0,
            opening: false,
            delay: spec.delay,
            motor_hp: spec.motor_hp,
            motor_alive: true,
            motor_hurt: 0.0,
            motor_sprite,
            tendon_sprite,
            legs,
            rubble: Vec::new(),
        });
    }

    let crown_y = root.y + 248.0;
    let mut teeth = Vec::with_capacity(4);
    for (ti, (lx, llx)) in [
        (-24.0_f32, 0.0_f32),
        (-8.0, 16.0),
        (8.0, 32.0),
        (24.0, 48.0),
    ]
    .into_iter()
    .enumerate()
    {
        let sprite = commands
            .spawn((
                Sprite {
                    image: sprites.alien_heart_elevator.clone(),
                    rect: Some(rect_from_llp(llx, 224.0, 16.0, 28.0)),
                    custom_size: Some(Vec2::new(16.0, 28.0)),
                    ..default()
                },
                Transform::from_xyz(
                    cx + lx,
                    crown_y + 14.0,
                    Z_HEART_BASE + 0.70 + ti as f32 * 0.005,
                ),
            ))
            .id();
        teeth.push(CrownTooth {
            local_x: lx,
            hp: 15,
            hurt: 0.0,
            sprite,
        });
    }

    let heart_pos = Vec2::new(cx, crown_y) + HEART_LOCAL_POS + HEART_SPRITE_OFFSET;
    let heart_sprite = commands
        .spawn((
            Sprite {
                image: sprites.alien_heart_bottom.clone(),
                rect: Some(heart_frame_rect(0)),
                custom_size: Some(Vec2::new(128.0, 128.0)),
                ..default()
            },
            Transform::from_xyz(heart_pos.x, heart_pos.y, Z_HEART_BASE + 0.40),
        ))
        .id();

    let pipes_pos = Vec2::new(cx + 2.0 - 1.0, crown_y + 10.0 + 32.0);
    let pipes_sprite = commands
        .spawn((
            Sprite {
                image: sprites.alien_heart_pipes.clone(),
                rect: Some(Rect::new(0.0, 0.0, 128.0, 64.0)),
                custom_size: Some(Vec2::new(128.0, 64.0)),
                ..default()
            },
            Transform::from_xyz(pipes_pos.x, pipes_pos.y, Z_HEART_BASE + 0.60),
        ))
        .id();

    commands.spawn((
        AlienHeartBoss {
            root,
            opened: false,
            think_timer: 0.0,
            stacks,
            crown_y,
            crown_vel_y: 0.0,
            teeth,
            heart_hp: HEART_MAX_HP,
            heart_max_hp: HEART_MAX_HP,
            heart_hurt: 0.0,
            dead: false,
            heart_sprite,
            pipes_sprite: Some(pipes_sprite),
            heart_frame: 0,
            heart_last_frame: None,
            heart_anim_timer: 0.0,
            heart_pause_timer: 0.0,
            hp_bar_spawned: false,
            death_timer: 0.0,
            explosion_timer: 0.0,
            rng: 0xA11E_4EA7,
            leg_clock: 0.0,
            cells: Vec::new(),
        },
        Transform::from_xyz(root.x, root.y, Z_HEART_BASE),
    ));
}

pub(super) fn spawn_stack_rubble(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    stack: &mut SpineStack,
    cx: f32,
) {
    let spec = &STACK_SPECS[stack.spec_idx];
    let z_base = Z_HEART_BASE + stack.spec_idx as f32 * 0.02;
    let mut seq = 0u32;
    for row in 0..spec.rubble_rows {
        let local_y = spec.rubble_base_y + 8.0 + row as f32 * 16.0;
        let lly = spec.rubble_lly_top + 16.0 - row as f32 * 16.0;
        for col in 0..4 {
            let local_x = -24.0 + col as f32 * 16.0;
            let llx = col as f32 * 16.0;
            let sprite = commands
                .spawn((
                    Sprite {
                        image: sprites.alien_heart_elevator_damaged.clone(),
                        rect: Some(rect_from_llp(llx, lly.clamp(16.0, 512.0), 16.0, 16.0)),
                        custom_size: Some(Vec2::splat(16.0)),
                        ..default()
                    },
                    Transform::from_xyz(
                        cx + local_x,
                        stack.y + stack.open_offset + local_y,
                        z_base + seq as f32 * 0.001,
                    ),
                ))
                .id();
            seq += 1;
            stack.rubble.push(RubbleBlock {
                local_pos: Vec2::new(local_x, local_y),
                hp: 5,
                hurt: 0.0,
                sprite,
            });
        }
    }
}
