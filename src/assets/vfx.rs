use bevy::prelude::*;

use crate::assets::sprites::Canvas;

/// Procedurally generated Stage 2 combat VFX, comic reaction bubbles, and battlefield decals
/// modeled directly on original Broforce footage.
#[derive(Clone)]
pub struct VfxSprites {
    pub smoke_cloud: [Handle<Image>; 2],
    pub fire_ball: [Handle<Image>; 2],
    pub blast_ring: Handle<Image>,
    pub debris_plank: Handle<Image>,
    pub debris_chunk: Handle<Image>,
    pub blood_splatter: [Handle<Image>; 3],
    pub scorch_mark: Handle<Image>,
    pub bubble_alert: Handle<Image>,
    pub bubble_question: Handle<Image>,
}

pub fn generate_vfx_sprites(images: &mut Assets<Image>) -> VfxSprites {
    VfxSprites {
        smoke_cloud: [
            images.add(make_smoke_cloud(0)),
            images.add(make_smoke_cloud(1)),
        ],
        fire_ball: [images.add(make_fire_ball(0)), images.add(make_fire_ball(1))],
        blast_ring: images.add(make_blast_ring()),
        debris_plank: images.add(make_debris_plank()),
        debris_chunk: images.add(make_debris_chunk()),
        blood_splatter: [
            images.add(make_blood_splatter(0)),
            images.add(make_blood_splatter(1)),
            images.add(make_blood_splatter(2)),
        ],
        scorch_mark: images.add(make_scorch_mark()),
        bubble_alert: images.add(make_comic_bubble(true)),
        bubble_question: images.add(make_comic_bubble(false)),
    }
}

/// Chunky, dark-outlined Broforce smoke puff (16x16) with bright sunlit top and cool grey underside.
fn make_smoke_cloud(variant: usize) -> Image {
    let mut c = Canvas::new(16, 16);
    let outline = [46, 48, 56, 235];
    let dark = [84, 88, 98, 240];
    let mid = [132, 138, 148, 245];
    let hi = [184, 190, 200, 245];

    let lobes: &[(f32, f32, f32)] = if variant == 0 {
        &[
            (7.5, 8.0, 5.4),
            (4.8, 9.2, 3.6),
            (10.8, 8.6, 3.8),
            (8.2, 5.2, 3.4),
        ]
    } else {
        &[
            (8.0, 8.2, 5.2),
            (5.2, 6.2, 3.6),
            (11.0, 9.6, 3.5),
            (6.4, 10.6, 3.2),
        ]
    };

    for y in 0..16 {
        for x in 0..16 {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let inside = lobes
                .iter()
                .any(|&(cx, cy, r)| (fx - cx).hypot(fy - cy) <= r);
            if !inside {
                continue;
            }
            let near_edge = lobes
                .iter()
                .all(|&(cx, cy, r)| (fx - cx).hypot(fy - cy) > r - 1.15);
            let col = if near_edge {
                outline
            } else if fy < 6.8 && fx < 10.5 {
                hi
            } else if fy > 10.6 {
                dark
            } else {
                mid
            };
            c.set(x, y, col);
        }
    }
    c.into_image()
}

/// Fiery layered pixel blast puff (16x16): white-hot core, golden flame, orange body, red rim.
fn make_fire_ball(variant: usize) -> Image {
    let mut c = Canvas::new(16, 16);
    let red = [232, 52, 18, 240];
    let orange = [255, 142, 22, 250];
    let yellow = [255, 226, 62, 255];
    let white = [255, 255, 228, 255];

    let lobes: &[(f32, f32, f32)] = if variant == 0 {
        &[
            (8.0, 8.0, 5.8),
            (4.8, 6.8, 3.4),
            (11.2, 9.4, 3.3),
            (8.4, 4.4, 2.8),
        ]
    } else {
        &[
            (7.8, 8.2, 5.6),
            (11.2, 6.4, 3.4),
            (5.2, 10.2, 3.2),
            (7.6, 11.4, 2.6),
        ]
    };

    for y in 0..16 {
        for x in 0..16 {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let best = lobes
                .iter()
                .map(|&(cx, cy, r)| (fx - cx).hypot(fy - cy) / r)
                .fold(f32::INFINITY, f32::min);
            if best <= 1.0 {
                let col = if best < 0.34 {
                    white
                } else if best < 0.62 {
                    yellow
                } else if best < 0.84 {
                    orange
                } else {
                    red
                };
                c.set(x, y, col);
            }
        }
    }
    c.into_image()
}

/// Bright golden-yellow hollow shockwave ring (24x24), straight from Broforce explosions.
fn make_blast_ring() -> Image {
    let mut c = Canvas::new(24, 24);
    let center = 11.5_f32;
    let bright = [255, 244, 72, 255];
    let gold = [255, 196, 26, 245];
    let edge = [236, 112, 18, 210];

    for y in 0..24 {
        for x in 0..24 {
            let d = (x as f32 - center).hypot(y as f32 - center);
            if (7.2..=11.0).contains(&d) {
                let col = if (8.3..=9.8).contains(&d) {
                    bright
                } else if (7.7..=10.4).contains(&d) {
                    gold
                } else {
                    edge
                };
                c.set(x, y, col);
            }
        }
    }
    c.into_image()
}

/// Elongated wooden/metal board splinter (8x3) that tumbles high into the sky during blasts.
fn make_debris_plank() -> Image {
    let mut c = Canvas::new(8, 3);
    let outline = [28, 24, 20, 255];
    let core = [235, 232, 224, 255]; // Tinted per tile material by Sprite::color
    let hi = [255, 255, 255, 255];
    c.rect(0, 0, 8, 3, outline);
    c.rect(1, 1, 6, 1, core);
    c.rect(2, 1, 3, 1, hi);
    c.into_image()
}

/// Chunky jagged terrain clod / stone fragment (5x5) tinted by tile kind.
fn make_debris_chunk() -> Image {
    let mut c = Canvas::new(5, 5);
    let outline = [26, 26, 22, 255];
    let mid = [225, 225, 220, 255];
    let hi = [255, 255, 255, 255];
    c.rect(1, 0, 3, 5, outline);
    c.rect(0, 1, 5, 3, outline);
    c.rect(1, 1, 3, 3, mid);
    c.rect(1, 1, 2, 1, hi);
    c.into_image()
}

/// Persistent pixel blood splatter decal (14x12) for walls, floors, and backwalls.
fn make_blood_splatter(variant: usize) -> Image {
    let mut c = Canvas::new(14, 12);
    let dark = [112, 12, 20, 225];
    let mid = [184, 20, 28, 235];
    let bright = [228, 36, 40, 235];

    let blobs: &[(usize, usize, usize, usize)] = match variant {
        0 => &[
            (4, 4, 5, 4),
            (2, 6, 3, 3),
            (8, 5, 4, 2),
            (6, 8, 2, 3),
            (11, 3, 2, 2),
        ],
        1 => &[
            (3, 3, 6, 3),
            (5, 6, 4, 3),
            (1, 5, 2, 2),
            (9, 7, 3, 2),
            (10, 2, 2, 2),
        ],
        _ => &[
            (5, 3, 4, 5),
            (2, 4, 3, 3),
            (8, 6, 4, 3),
            (4, 8, 2, 3),
            (11, 8, 2, 2),
        ],
    };
    for &(x, y, w, h) in blobs {
        c.rect(x, y, w, h, dark);
        if w > 2 && h > 2 {
            c.rect(x + 1, y, w - 1, h - 1, mid);
            c.set(x + 1, y + 1, bright);
        } else {
            c.set(x, y, mid);
        }
    }
    // Fine splatter droplets
    let drops: &[(usize, usize)] = match variant {
        0 => &[(1, 3), (12, 7), (3, 10), (9, 2)],
        1 => &[(0, 8), (12, 5), (7, 10), (2, 1)],
        _ => &[(1, 8), (12, 3), (6, 1), (10, 10)],
    };
    for &(x, y) in drops {
        c.set(x, y, dark);
    }
    c.into_image()
}

/// Charred soot & blast scorch decal (20x20) stamped onto surviving walls behind craters.
fn make_scorch_mark() -> Image {
    let mut c = Canvas::new(20, 20);
    let center = 9.5_f32;
    for y in 0..20 {
        for x in 0..20 {
            let d = (x as f32 - center).hypot(y as f32 - center);
            let jitter = ((x * 17 + y * 31) % 5) as f32 * 0.45;
            if d + jitter < 5.5 {
                c.set(x, y, [14, 14, 12, 185]);
            } else if d + jitter < 8.6 {
                c.set(x, y, [22, 20, 18, 125]);
            } else if d + jitter < 10.2 && (x + y) % 2 == 0 {
                c.set(x, y, [28, 24, 20, 75]);
            }
        }
    }
    c.into_image()
}

/// Iconic white Broforce comic speech bubble (14x16) with black pixel outline, tail,
/// and bold `!` (alert) or `?` (curious/confused) glyph inside.
fn make_comic_bubble(is_alert: bool) -> Image {
    let mut c = Canvas::new(14, 16);
    let black = [18, 18, 24, 255];
    let white = [252, 252, 248, 255];
    let shade = [212, 218, 226, 255];
    let red = [226, 36, 36, 255];

    // Rounded comic box body (rows 0..12)
    c.rect(2, 0, 10, 12, black);
    c.rect(1, 1, 12, 10, black);
    c.rect(0, 2, 14, 8, black);
    c.rect(2, 1, 10, 10, white);
    c.rect(1, 2, 12, 8, white);
    // Subtle lower-edge shading inside bubble
    c.rect(2, 10, 10, 1, shade);
    // Little pointer tail at bottom
    c.rect(5, 11, 4, 2, black);
    c.rect(6, 11, 2, 2, white);
    c.rect(5, 13, 3, 1, black);
    c.set(6, 13, shade);
    c.rect(5, 14, 2, 1, black);

    if is_alert {
        // Bold crimson-accented `!`
        c.rect(5, 2, 4, 6, black);
        c.rect(6, 2, 2, 5, red);
        c.rect(5, 8, 4, 2, black);
        c.rect(6, 8, 2, 2, red);
    } else {
        // Bold black `?` (matches ref_max.jpg!)
        c.rect(4, 2, 6, 2, black);
        c.rect(4, 3, 2, 2, black);
        c.rect(8, 3, 2, 3, black);
        c.rect(6, 5, 3, 2, black);
        c.rect(6, 6, 2, 2, black);
        c.rect(6, 9, 2, 2, black);
    }
    c.into_image()
}

/// Fat glowing Broforce tracer bullet (12x6): bright white-hot core + golden/red glowing halo.
pub fn make_glowing_bullet(core: [u8; 4], halo: [u8; 4], rim: [u8; 4]) -> Image {
    let mut c = Canvas::new(12, 6);
    c.rect(1, 1, 10, 4, rim);
    c.rect(2, 0, 8, 6, rim);
    c.rect(2, 1, 9, 4, halo);
    c.rect(3, 2, 7, 2, core);
    c.set(10, 2, core);
    c.set(10, 3, core);
    c.into_image()
}

/// Punchy multi-tone comic muzzle flash (16x14) matching the blazing gunshots in ref_max.jpg.
pub fn make_juicy_muzzle_flash() -> Image {
    let mut c = Canvas::new(16, 14);
    let orange = [255, 136, 24, 225];
    let yellow = [255, 226, 72, 245];
    let white = [255, 255, 236, 255];

    // Jagged star burst extending forward (+x)
    c.rect(1, 4, 14, 6, orange);
    c.rect(3, 2, 8, 10, orange);
    c.rect(5, 0, 3, 14, orange);
    c.rect(2, 4, 11, 6, yellow);
    c.rect(4, 2, 6, 10, yellow);
    c.rect(2, 5, 8, 4, white);
    c.rect(4, 4, 4, 6, white);
    c.into_image()
}
