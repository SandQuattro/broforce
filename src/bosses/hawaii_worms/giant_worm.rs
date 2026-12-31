//! `AlienGiantSandWorm` (`DoodadType = 44`, `var 3` & `var 4`): indestructible
//! tunneling giant sandworm that arcs through terrain and crushes units.

use std::f32::consts::{FRAC_PI_2, PI};

use bevy::prelude::*;

use super::super::InteractiveSprites;
use super::*;
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, HeroPlace, Mook, MookExtra, frame_rect, unit_in_reach};
use crate::flame_worm::{CRUSH_DAMAGE, FRAME, enemy_step, strike_all};
use crate::parallax::ParallaxCamera;
use crate::player::{Bullet, EnemyExplosion, Player, PlayerFeedback, StrikeBox, end_shot};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;

// ===========================================================================
// 1. `AlienGiantSandWorm` (`DoodadType = 44`, `var 3` & `var 4`)
// ===========================================================================

/// `AlienGiantSandWorm`: giant indestructible tunneling sandworm that erupts
/// vertically, arcs over `curveRadius = 160`, and dives back underground, carving
/// tunnels and crushing anything in its path. Repositioned on demand by
/// `CallSandworm` triggers (`SandwormCallAction`).
#[derive(Component)]
pub struct AlienGiantSandWorm {
    /// Arc direction: `-1` for `var 3` (arcs right-to-left), `+1` for `var 4` (left-to-right).
    pub arc_direction: i32,
    pub activated: bool,
    pub worm_follow_counter: f32,
    pub arc_point_start: usize,
    pub arc_point_end: usize,
    pub worm_points: Vec<Vec2>,
    activation_point: Vec2,
    delay: f32,
    has_screamed: bool,
    chew_time: f32,
    damage_ground_counter: f32,
    leg_wiggle_counter: f32,
    head_pos: Vec2,
    z: f32,
    head: Entity,
    balls: Vec<Entity>,
    legs: Vec<WormLeg>,
}

impl AlienGiantSandWorm {
    /// Builds the exact `SetWormPoints(centerX, curveStartY, sandwormArcDirection)` polyline
    /// from `AlienGiantSandWorm.cs:297-327`.
    pub fn build_worm_points(
        center_x: f32,
        curve_start_y: f32,
        dir: i32,
    ) -> (Vec<Vec2>, usize, usize) {
        let mut pts = Vec::with_capacity(600);
        let dir_f = dir as f32;
        // 1) Vertical ascent tunnel from y = -80 up to curve_start_y - 1.
        let mut y = -80.0_f32;
        let x_up = center_x - GIANT_CURVE_RADIUS * dir_f;
        while y < curve_start_y - 1.0 {
            y += 1.0;
            pts.push(Vec2::new(x_up as i32 as f32, y as i32 as f32));
        }
        let arc_start = pts.len();
        // 2) Semicircular arc: angle from 2.5*PI down to 1.5*PI.
        // `Math.Point2OnCircle(angle, r) = (sin(angle) * r, cos(angle) * r)`.
        let mut angle = 7.853_982_f32;
        let step = 1.0 / (GIANT_CURVE_RADIUS * 0.7);
        while angle > 4.712_389_f32 {
            angle -= step;
            let (s, c) = angle.sin_cos();
            let px = (center_x - s * GIANT_CURVE_RADIUS * dir_f) as i32 as f32;
            let py = (curve_start_y + c * GIANT_CURVE_RADIUS) as i32 as f32;
            pts.push(Vec2::new(px, py));
        }
        let arc_end = pts.len();
        // 3) Vertical descent tunnel down to y = -64 (2 px per point).
        let mut y_down = curve_start_y;
        let x_down = center_x + GIANT_CURVE_RADIUS * dir_f;
        while y_down > -64.0 {
            y_down -= 2.0;
            pts.push(Vec2::new(x_down as i32 as f32, y_down as i32 as f32));
        }
        (pts, arc_start, arc_end)
    }

    pub fn get_worm_point(&self, index: f32) -> Vec2 {
        if self.worm_points.is_empty() {
            return self.head_pos;
        }
        if index <= 0.0 {
            return self.worm_points[0];
        }
        let last = self.worm_points.len() - 1;
        if index >= last as f32 {
            return self.worm_points[last];
        }
        self.worm_points[index as usize]
    }

    fn tangent_angle(&self, index: f32) -> f32 {
        let p0 = self.get_worm_point(index - 15.0);
        let p1 = self.get_worm_point(index + 15.0);
        let v = p1 - p0;
        if v.length_squared() > 1e-4 {
            v.y.atan2(v.x) - PI
        } else {
            -FRAC_PI_2
        }
    }

    pub fn is_resting(&self) -> bool {
        self.worm_follow_counter
            >= self.worm_points.len() as f32 + WORM_BALLS as f32 * GIANT_BALL_DIST
    }

    pub fn is_out_of_screen(&self, cam: Option<&Transform>) -> bool {
        if self.worm_follow_counter < self.worm_points.len() as f32 {
            return false;
        }
        let Some(cam) = cam else {
            return true;
        };
        let half = view_half(cam);
        let min_x = cam.translation.x - half.x;
        let max_x = cam.translation.x + half.x;
        if self.arc_direction > 0 && self.head_pos.x < min_x - 64.0 {
            return true;
        }
        if self.arc_direction < 0 && self.head_pos.x > max_x + 64.0 {
            return true;
        }
        false
    }

    /// `AlienSandWorm.CallToPosition` eligibility check (`IsResting || OutOfScreen || IsInactive`).
    pub fn is_available_for_call(&self, cam: Option<&Transform>) -> bool {
        !self.activated || self.is_resting() || self.is_out_of_screen(cam)
    }

    /// `AlienGiantSandWorm.RepositionAndRestartWorm(newX, newY, direction)`.
    pub fn reposition_and_restart(&mut self, new_x: f32, new_y: f32, direction: i32) {
        self.activated = true;
        self.worm_follow_counter = 0.0;
        if direction == 4 {
            // DirectionEnum.Left
            self.arc_direction = -1;
        } else if direction == 5 {
            // DirectionEnum.Right
            self.arc_direction = 1;
        }
        let snapped_x = (new_x / TILE).round() * TILE + 8.0;
        let start_curve_y = new_y - 144.0;
        let (pts, arc_start, arc_end) =
            Self::build_worm_points(snapped_x, start_curve_y, self.arc_direction);
        self.worm_points = pts;
        self.arc_point_start = arc_start;
        self.arc_point_end = arc_end;
        self.head_pos = self.get_worm_point(0.0);
        self.has_screamed = false;
        self.chew_time = 0.0;
    }
}

/// Spawns an `AlienGiantSandWorm` (`DoodadType = 44`, `var 3` -> `arc_direction = -1`,
/// `var 4` -> `arc_direction = +1`).
pub(in crate::bosses) fn spawn_giant_worm(
    commands: &mut Commands,
    sprites: &InteractiveSprites,
    pos: Vec2,
    variation: i32,
    z_offset: f32,
) -> Entity {
    let dir = if variation == 4 { 1 } else { -1 };
    let z = Z_HAWAII_WORM + z_offset;
    let start_curve_y = pos.y - 144.0;
    let (pts, arc_start, arc_end) =
        AlienGiantSandWorm::build_worm_points(pos.x, start_curve_y, dir);
    let initial_pos = pts.first().copied().unwrap_or(Vec2::new(pos.x, -128.0));
    let mut activation_point = Vec2::new(pos.x, pos.y - 96.0);
    if dir < 0 {
        activation_point.x = pos.x - GIANT_CURVE_RADIUS * (dir as f32);
    }

    let root = commands
        .spawn((Transform::default(), Visibility::Inherited))
        .id();
    let flip_y = dir > 0;

    let head = commands
        .spawn((
            HawaiiWormPart,
            Sprite {
                image: sprites.sandworm_face.clone(),
                rect: Some(frame_rect(0, 0, HEAD_CELL)),
                flip_x: true,
                flip_y,
                ..default()
            },
            Transform::from_xyz(initial_pos.x, initial_pos.y, z),
            ChildOf(root),
        ))
        .id();

    let mut balls = Vec::with_capacity(WORM_BALLS);
    for i in 0..WORM_BALLS {
        let is_bum = i == WORM_BALLS - 1;
        let is_ball = i % 2 == 0;
        let rect = if is_bum {
            BUM_RECT
        } else if is_ball {
            BALL_RECT
        } else {
            SHELL_RECT
        };
        // `SetupSandWorm`: balls sit behind shells, later segments sit behind earlier ones.
        let dz = 0.05 + 0.01 * (i as f32) + ((i + 1) % 2) as f32 * 0.1;
        let ent = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(rect),
                    flip_x: true,
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, z - dz),
                ChildOf(root),
            ))
            .id();
        balls.push(ent);
    }

    let mut legs = Vec::with_capacity(LEG_SHELL_INDICES.len());
    for (li, &shell_idx) in LEG_SHELL_INDICES.iter().enumerate() {
        let base_z = z - (0.04 + 0.01 * (shell_idx as f32)) + 0.002 * (li as f32);
        let seg1 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG1_RECT),
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, base_z),
                ChildOf(root),
            ))
            .id();
        let seg2 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG2_RECT),
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, base_z + 0.0005),
                ChildOf(root),
            ))
            .id();
        let seg3 = commands
            .spawn((
                HawaiiWormPart,
                Sprite {
                    image: sprites.sandworm_body.clone(),
                    rect: Some(LEG_SEG3_RECT),
                    flip_y,
                    ..default()
                },
                Transform::from_xyz(initial_pos.x, initial_pos.y, base_z + 0.001),
                ChildOf(root),
            ))
            .id();
        legs.push(WormLeg {
            shell_idx,
            seg1,
            seg2,
            seg3,
            angle: GIANT_LEG_REST_ANGLE,
            last_angle: GIANT_LEG_REST_ANGLE,
        });
    }

    commands.entity(root).insert(AlienGiantSandWorm {
        arc_direction: dir,
        activated: false,
        worm_follow_counter: 0.0,
        arc_point_start: arc_start,
        arc_point_end: arc_end,
        worm_points: pts,
        activation_point,
        delay: GIANT_DELAY,
        has_screamed: false,
        chew_time: 0.0,
        damage_ground_counter: 0.0,
        leg_wiggle_counter: 0.0,
        head_pos: initial_pos,
        z,
        head,
        balls,
        legs,
    });
    root
}

/// Updates all `AlienGiantSandWorm` entities (activation, tunnel/arc follow, chew animation,
/// terrain carving, unit crushing, articulated legs, and bullet absorption).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_giant_sandworms(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    mut enemy_booms: Option<ResMut<Messages<EnemyExplosion>>>,
    sprites: Option<Res<DoodadSprites>>,
    hero: HeroPlace,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<HawaiiWormPart>)>,
    mut worms: Query<&mut AlienGiantSandWorm>,
    mut parts: Query<
        (&mut Transform, &mut Sprite),
        (
            With<HawaiiWormPart>,
            Without<ParallaxCamera>,
            Without<Player>,
            Without<Mook>,
            Without<Bullet>,
        ),
    >,
    mut mooks: Query<(Entity, &mut Mook, &mut MookExtra, &Transform)>,
    shots: Query<(Entity, &Bullet, &Transform), Without<StrikeBox>>,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let cam = cameras.single().ok();
    let hero_feet = hero.feet();
    let mut active_centers: Vec<Vec2> = Vec::new();

    for mut worm in &mut worms {
        if !worm.activated {
            let visible = cam.is_none_or(|c| {
                let away = (worm.activation_point - c.translation.truncate()).abs();
                away.cmple(view_half(c) + Vec2::splat(GIANT_ACTIVATION_OFFSET))
                    .all()
            });
            if visible {
                worm.delay -= dt;
                if worm.delay <= 0.0 {
                    worm.activated = true;
                    emit_sfx(&mut fb.sfx, Sfx::WormGreet);
                }
            }
            continue;
        }

        if worm.is_resting() {
            continue;
        }

        // Advance chew animation (6 frames at 0.0334s).
        worm.chew_time += dt;
        let chew_frame = ((worm.chew_time / FRAME) as usize) % 6;

        // `RunWormActivated`: tunnel speed gets a chewing burst per frame, arc speed is constant.
        if worm.worm_follow_counter < worm.arc_point_start as f32
            || worm.worm_follow_counter > worm.arc_point_end as f32
        {
            let bonus = match chew_frame {
                0 => 0.8,
                1 => 1.2,
                2 => 1.6,
                _ => 0.0,
            } * GIANT_TUNNEL_SPEED;
            worm.worm_follow_counter += (GIANT_TUNNEL_SPEED + bonus) * dt;
        } else {
            worm.worm_follow_counter += GIANT_CURVE_SPEED * dt;
        }

        let counter = worm.worm_follow_counter;
        let head_pt = worm.get_worm_point(counter);
        worm.head_pos = head_pt;

        // `CheckScream`
        if !worm.has_screamed {
            if counter > worm.arc_point_start as f32 * 0.2 {
                worm.has_screamed = true;
                emit_sfx(&mut fb.sfx, Sfx::WormGreet);
            }
        } else if counter < worm.arc_point_end as f32 * 1.6
            && let Some(shake) = fb.shake.as_deref_mut()
        {
            shake.trauma = shake.trauma.max(GIANT_SHAKE);
        }

        // Pose head sprite (`SpriteSM.offset = (-20, 0)`).
        let flip_y = worm.arc_direction > 0;
        let head_angle = worm.tangent_angle(counter);
        let head_offset = Vec2::from_angle(head_angle).rotate(Vec2::new(-20.0, 0.0));
        if let Ok((mut tf, mut sp)) = parts.get_mut(worm.head) {
            tf.translation = (head_pt + head_offset).extend(worm.z);
            tf.rotation = Quat::from_rotation_z(head_angle);
            sp.flip_y = flip_y;
            sp.rect = Some(frame_rect(chew_frame, 0, HEAD_CELL));
        }
        active_centers.push(head_pt);

        // Pose 33 body segments (`wormBalls`).
        let mut shell_poses: [(Vec2, f32); WORM_BALLS] = [(head_pt, head_angle); WORM_BALLS];
        for i in 0..WORM_BALLS {
            let idx = (counter - GIANT_BALL_DIST * (1 + i) as f32).max(0.0);
            let pt = worm.get_worm_point(idx);
            let ang = worm.tangent_angle(idx);
            shell_poses[i] = (pt, ang);
            let dz = 0.05 + 0.01 * (i as f32) + ((i + 1) % 2) as f32 * 0.1;
            if let Ok((mut tf, mut sp)) = parts.get_mut(worm.balls[i]) {
                tf.translation = pt.extend(worm.z - dz);
                tf.rotation = Quat::from_rotation_z(ang);
                sp.flip_y = flip_y;
            }
            if i % 2 == 0 {
                active_centers.push(pt);
            }
        }

        // `RunLegs`: wiggle and pose 5 articulated 3-segment legs.
        worm.leg_wiggle_counter += GIANT_LEG_WIGGLE_SPEED * dt;
        let wiggle_c = worm.leg_wiggle_counter;
        let (local_attach, flipped_m) = if worm.arc_direction < 0 {
            (Vec2::new(8.0, -20.0), 1.0)
        } else {
            (Vec2::new(8.0, 20.0), -1.0)
        };
        let leg_flip_y = worm.arc_direction > 0;
        let z_base = worm.z;
        for (li, leg) in worm.legs.iter_mut().enumerate() {
            leg.last_angle = leg.angle;
            leg.angle = GIANT_LEG_REST_ANGLE
                + (wiggle_c + li as f32 * GIANT_LEG_SIN_OFFSET).sin() * GIANT_LEG_WIGGLE_AMOUNT;
            let (sp, sa) = shell_poses[leg.shell_idx];
            let segs = leg.poses(sp, sa, local_attach, flipped_m, GIANT_LEG_ANGLE_OFFSET);
            let seg_z = z_base - (0.04 + 0.01 * (leg.shell_idx as f32)) + 0.002 * (li as f32);
            let seg_offsets = [10.0_f32, 6.0, 6.0];
            let seg_ents = [leg.seg1, leg.seg2, leg.seg3];
            for k in 0..3 {
                if let Ok((mut tf, mut spr)) = parts.get_mut(seg_ents[k]) {
                    let off = Vec2::from_angle(segs[k].1).rotate(Vec2::new(seg_offsets[k], 0.0));
                    tf.translation = (segs[k].0 + off).extend(seg_z + k as f32 * 0.0005);
                    tf.rotation = Quat::from_rotation_z(segs[k].1);
                    spr.flip_y = !leg_flip_y;
                }
            }
        }

        // `RunDamageTerrain`: every 0.0334s carve terrain and crush units ahead of the head.
        worm.damage_ground_counter += dt;
        if worm.damage_ground_counter > 0.033 {
            worm.damage_ground_counter -= FRAME;
            let p1 = worm.get_worm_point(counter + 40.0);
            let p2 = worm.get_worm_point(counter + 50.0);
            let p3 = worm.get_worm_point(counter + 60.0);
            let force = (p3 - p1) * 3.0;
            carve_ground(&mut grid, &mut fb, p1, GIANT_DAMAGE_RADIUS, 10);
            strike_all(
                &mut commands,
                &mut fb,
                &mut enemy_booms,
                sprites.as_deref(),
                &mut mooks,
                hero_feet,
                (CRUSH_DAMAGE, force),
                |kind, feet| {
                    unit_in_reach(p2, Vec2::splat(GIANT_CRUSH_REACH), feet, kind.unit_size())
                },
            );
        }
    }

    // Indestructible worm absorbs bullets hitting its body.
    if !active_centers.is_empty() {
        for (shot, bullet, tf) in &shots {
            let pos = tf.translation.truncate();
            if active_centers
                .iter()
                .any(|c| c.distance_squared(pos) < GIANT_BODY_HIT_RADIUS * GIANT_BODY_HIT_RADIUS)
            {
                end_shot(&mut commands, &mut fb.sfx, &mut fb.vfx, shot, bullet, pos);
            }
        }
    }
}
