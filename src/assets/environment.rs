use bevy::prelude::*;

use crate::assets::sprites::Canvas;

/// Neighbor bitmask flags for 4-way tile auto-tiling.
pub const MASK_N: u8 = 1;
pub const MASK_E: u8 = 2;
pub const MASK_S: u8 = 4;
pub const MASK_W: u8 = 8;

/// Procedurally generated Stage 1 environment art:
/// 16-mask auto-tiled terrain, dark interior backwalls, and tropical outpost decor.
#[derive(Clone)]
pub struct EnvironmentSprites {
    pub grass_tiles: [Handle<Image>; 16],
    pub dirt_tiles: [Handle<Image>; 16],
    pub dirt_inner: [Handle<Image>; 4],
    pub stone_tiles: [Handle<Image>; 16],
    pub wood_bridge: Handle<Image>,
    pub wood_crate: Handle<Image>,
    pub dirt_cracked: Handle<Image>,
    pub stone_cracked: Handle<Image>,
    pub wood_cracked: Handle<Image>,
    pub bedrock: Handle<Image>,
    pub ladder: Handle<Image>,

    // Recessed backwalls behind rooms, towers, and hillsides
    pub backwall_earth: [Handle<Image>; 2],
    pub backwall_bunker: [Handle<Image>; 2],
    pub backwall_window: Handle<Image>,

    // Tropical jungle & fortress decorative props
    pub palm_tall: Handle<Image>,
    pub palm_short: Handle<Image>,
    pub bush: Handle<Image>,
    pub vine_short: Handle<Image>,
    pub vine_long: Handle<Image>,
    pub bg_drums: Handle<Image>,
    pub bg_crate: Handle<Image>,
    pub outpost_banner: Handle<Image>,
}

pub fn generate_environment_sprites(images: &mut Assets<Image>) -> EnvironmentSprites {
    let grass_tiles = std::array::from_fn(|m| images.add(make_earth_autotile(m as u8, true, 0)));
    let dirt_tiles = std::array::from_fn(|m| images.add(make_earth_autotile(m as u8, false, 0)));
    let dirt_inner = std::array::from_fn(|v| images.add(make_earth_autotile(15, false, v + 1)));
    let stone_tiles = std::array::from_fn(|m| images.add(make_stone_autotile(m as u8)));

    EnvironmentSprites {
        grass_tiles,
        dirt_tiles,
        dirt_inner,
        stone_tiles,
        wood_bridge: images.add(make_wood_bridge()),
        wood_crate: images.add(make_wood_crate(false)),
        dirt_cracked: images.add(make_dirt_cracked()),
        stone_cracked: images.add(make_stone_cracked()),
        wood_cracked: images.add(make_wood_crate(true)),
        bedrock: images.add(make_bedrock()),
        ladder: images.add(make_bunker_ladder()),

        backwall_earth: [
            images.add(make_backwall_earth(0)),
            images.add(make_backwall_earth(1)),
        ],
        backwall_bunker: [
            images.add(make_backwall_bunker(0)),
            images.add(make_backwall_bunker(1)),
        ],
        backwall_window: images.add(make_backwall_window()),

        palm_tall: images.add(make_palm_tree(true)),
        palm_short: images.add(make_palm_tree(false)),
        bush: images.add(make_bush()),
        vine_short: images.add(make_hanging_vine(false)),
        vine_long: images.add(make_hanging_vine(true)),
        bg_drums: images.add(make_bg_drums()),
        bg_crate: images.add(make_bg_crate()),
        outpost_banner: images.add(make_outpost_banner()),
    }
}

// ---------------------------------------------------------------------------
// Auto-tiled Earth & Grass (Broforce dark olive-charcoal ground + lush turf)
// ---------------------------------------------------------------------------

const EARTH_BASE: [u8; 4] = [42, 44, 30, 255];
const EARTH_DARK: [u8; 4] = [32, 34, 23, 255];
const EARTH_DEEP: [u8; 4] = [22, 24, 16, 255];
const EARTH_MID: [u8; 4] = [54, 56, 39, 255];
const EARTH_PEBBLE: [u8; 4] = [74, 70, 48, 255];
const EARTH_RIM: [u8; 4] = [84, 78, 54, 255];

const GRASS_SUN: [u8; 4] = [174, 232, 54, 255];
const GRASS_BRIGHT: [u8; 4] = [118, 198, 44, 255];
const GRASS_MID: [u8; 4] = [68, 142, 38, 255];
const GRASS_DARK: [u8; 4] = [36, 86, 28, 255];

fn fill_earth_body(c: &mut Canvas, variant: usize) {
    c.rect(0, 0, 16, 16, EARTH_BASE);
    // Subtle organic soil clumps — deliberately low-contrast so the terrain reads
    // as one solid dark silhouette behind bright heroes, bullets, and explosions.
    for y in 0..16 {
        for x in 0..16 {
            let h = (x * 31 + y * 17 + variant * 53 + x * y * 7) % 37;
            if h == 0 || h == 11 {
                c.set(x, y, EARTH_DARK);
            } else if h == 5 {
                c.set(x, y, EARTH_MID);
            } else if h == 23 && y > 3 && y < 14 {
                c.set(x, y, EARTH_PEBBLE);
                if x + 1 < 16 {
                    c.set(x + 1, y, EARTH_DARK);
                }
            }
        }
    }
    // Occasional tiny root / rock speckle per interior variant
    match variant % 4 {
        1 => {
            c.rect(4, 6, 3, 2, EARTH_DARK);
            c.set(5, 6, EARTH_PEBBLE);
            c.rect(11, 11, 2, 1, EARTH_MID);
        }
        2 => {
            c.rect(9, 4, 3, 2, EARTH_DARK);
            c.rect(2, 11, 2, 2, EARTH_DEEP);
            c.set(3, 11, EARTH_MID);
        }
        3 => {
            c.rect(6, 9, 2, 2, EARTH_DEEP);
            c.set(7, 8, EARTH_PEBBLE);
            c.rect(12, 3, 2, 1, EARTH_DARK);
        }
        _ => {}
    }
}

fn make_earth_autotile(mask: u8, grass_top: bool, variant: usize) -> Image {
    let mut c = Canvas::new(16, 16);
    fill_earth_body(&mut c, variant);

    let has_n = mask & MASK_N != 0;
    let has_e = mask & MASK_E != 0;
    let has_s = mask & MASK_S != 0;
    let has_w = mask & MASK_W != 0;

    // Jagged open cliff sides (left / right)
    if !has_w {
        for y in 0..16 {
            let indent = if y % 5 == 0 || y % 7 == 2 { 1 } else { 0 };
            if indent == 1 {
                c.set(0, y, [0, 0, 0, 0]);
                c.set(1, y, EARTH_DEEP);
                c.set(2, y, EARTH_RIM);
            } else {
                c.set(0, y, EARTH_DEEP);
                c.set(1, y, EARTH_MID);
            }
        }
    }
    if !has_e {
        for y in 0..16 {
            let indent = if (y + 2) % 5 == 0 || (y + 3) % 7 == 1 {
                1
            } else {
                0
            };
            if indent == 1 {
                c.set(15, y, [0, 0, 0, 0]);
                c.set(14, y, EARTH_DEEP);
                c.set(13, y, EARTH_MID);
            } else {
                c.set(15, y, EARTH_DEEP);
                c.set(14, y, EARTH_DARK);
            }
        }
    }

    // Jagged rocky overhang underside
    if !has_s {
        for x in 0..16 {
            let notch = (x * 7 + 3) % 5 == 0;
            if notch {
                c.set(x, 15, [0, 0, 0, 0]);
                c.set(x, 14, EARTH_DEEP);
                c.set(x, 13, EARTH_DARK);
            } else {
                c.set(x, 15, EARTH_DEEP);
                c.set(x, 14, EARTH_DARK);
            }
        }
    }

    // Top surface: lush layered Broforce jungle turf overhanging dark soil
    if !has_n {
        if grass_top {
            let overhang = [3, 6, 4, 3, 7, 5, 3, 4, 6, 7, 4, 3, 5, 6, 3, 4];
            for (x, &len) in overhang.iter().enumerate() {
                // Respect cliff corner rounding
                if (!has_w && x == 0) || (!has_e && x == 15) {
                    c.set(x, 0, [0, 0, 0, 0]);
                    c.set(x, 1, GRASS_BRIGHT);
                    c.set(x, 2, GRASS_MID);
                    c.set(x, 3, GRASS_DARK);
                    continue;
                }
                c.set(x, 0, if x % 3 != 1 { GRASS_SUN } else { GRASS_BRIGHT });
                c.set(x, 1, if x % 4 == 0 { GRASS_SUN } else { GRASS_BRIGHT });
                c.set(x, 2, GRASS_MID);
                for dy in 3..len {
                    c.set(x, dy, if dy + 1 == len { GRASS_DARK } else { GRASS_MID });
                }
                if len < 15 {
                    c.set(x, len, EARTH_DEEP);
                }
            }
        } else {
            // Raw blast-crater earthen rim (no grass sprouting inside freshly dug craters!)
            for x in 0..16 {
                let dip = (x * 5 + 1) % 6 == 0;
                if dip {
                    c.set(x, 0, [0, 0, 0, 0]);
                    c.set(x, 1, EARTH_RIM);
                    c.set(x, 2, EARTH_MID);
                } else {
                    c.set(x, 0, EARTH_RIM);
                    c.set(x, 1, EARTH_MID);
                    c.set(x, 2, EARTH_DARK);
                }
            }
        }
    } else if grass_top {
        // GrassDirt tile that somehow got covered above still gets subtle mossy specks
        for x in (1..15).step_by(4) {
            c.set(x, 0, GRASS_DARK);
        }
    }

    c.into_image()
}

fn make_dirt_cracked() -> Image {
    let mut c = Canvas::new(16, 16);
    fill_earth_body(&mut c, 2);
    draw_cracks(&mut c, [16, 18, 12, 255], [96, 86, 62, 255]);
    c.into_image()
}

// ---------------------------------------------------------------------------
// Auto-tiled Stone / Military Bunker Concrete (Broforce olive-taupe fortress)
// ---------------------------------------------------------------------------

const STONE_HI: [u8; 4] = [146, 142, 108, 255];
const STONE_MID: [u8; 4] = [104, 102, 76, 255];
const STONE_SHADE: [u8; 4] = [70, 68, 50, 255];
const STONE_DARK: [u8; 4] = [42, 42, 30, 255];
const STONE_LINE: [u8; 4] = [24, 26, 18, 255];

fn fill_stone_body(c: &mut Canvas) {
    c.rect(0, 0, 16, 16, STONE_MID);
    // Horizontal concrete panel courses with subtle weathering
    c.rect(0, 7, 16, 1, STONE_DARK);
    c.rect(0, 8, 16, 1, STONE_HI);
    c.rect(0, 15, 16, 1, STONE_DARK);
    // Vertical masonry seam + rivets
    c.rect(7, 0, 1, 7, STONE_DARK);
    c.rect(8, 0, 1, 7, STONE_HI);
    c.rect(15, 8, 1, 7, STONE_DARK);

    // Subtle concrete pitting & bolts
    for &(x, y) in &[(2, 2), (12, 3), (4, 11), (11, 12)] {
        c.set(x, y, STONE_SHADE);
        c.set(x + 1, y, STONE_HI);
    }
    for &(x, y) in &[(5, 4), (10, 5), (2, 13), (13, 10)] {
        c.set(x, y, STONE_SHADE);
    }
}

fn make_stone_autotile(mask: u8) -> Image {
    let mut c = Canvas::new(16, 16);
    fill_stone_body(&mut c);

    let has_n = mask & MASK_N != 0;
    let has_e = mask & MASK_E != 0;
    let has_s = mask & MASK_S != 0;
    let has_w = mask & MASK_W != 0;

    // Exposed outer concrete trim & bevels
    if !has_w {
        c.rect(0, 0, 1, 16, STONE_LINE);
        c.rect(1, 0, 1, 16, STONE_HI);
        c.rect(2, 0, 1, 16, STONE_SHADE);
    }
    if !has_e {
        c.rect(15, 0, 1, 16, STONE_LINE);
        c.rect(14, 0, 1, 16, STONE_DARK);
        c.rect(13, 0, 1, 16, STONE_SHADE);
    }
    if !has_s {
        // Heavy concrete underside lip with dark shadow brackets
        c.rect(0, 15, 16, 1, STONE_LINE);
        c.rect(0, 14, 16, 1, STONE_DARK);
        for x in (2..14).step_by(4) {
            c.rect(x, 13, 2, 1, STONE_DARK);
        }
    }
    if !has_n {
        // Beveled fortress cap + weathered jungle moss patches along the top!
        c.rect(0, 0, 16, 1, STONE_LINE);
        c.rect(1, 1, 14, 2, STONE_HI);
        c.rect(1, 3, 14, 1, STONE_SHADE);
        // Moss clinging to concrete parapet (just like ref_max.jpg!)
        for &(x, len) in &[(2, 2), (3, 3), (4, 2), (9, 2), (10, 3), (11, 2), (12, 1)] {
            c.set(x, 0, GRASS_BRIGHT);
            for dy in 1..=len {
                c.set(x, dy, if dy == len { GRASS_DARK } else { GRASS_MID });
            }
        }
    }

    c.into_image()
}

fn make_stone_cracked() -> Image {
    let mut c = Canvas::new(16, 16);
    fill_stone_body(&mut c);
    draw_cracks(&mut c, STONE_LINE, STONE_HI);
    c.into_image()
}

// ---------------------------------------------------------------------------
// Wood: Suspension Bridge (!S) vs Supply Crate (S)
// ---------------------------------------------------------------------------

fn make_wood_bridge() -> Image {
    let mut c = Canvas::new(16, 16);
    let outline = [34, 22, 16, 255];
    let wood_hi = [194, 136, 72, 255];
    let wood_mid = [146, 94, 48, 255];
    let wood_dark = [92, 56, 28, 255];
    let rope = [198, 174, 118, 255];

    // Top deck planks
    c.rect(0, 0, 16, 1, outline);
    c.rect(0, 1, 16, 2, wood_hi);
    c.rect(0, 3, 16, 2, wood_mid);
    c.rect(0, 5, 16, 1, outline);
    // Plank gaps
    for &gx in &[4, 8, 12] {
        c.rect(gx, 1, 1, 4, wood_dark);
    }

    // Lower bridge rail & truss
    c.rect(0, 12, 16, 1, outline);
    c.rect(0, 13, 16, 2, wood_dark);
    c.rect(0, 15, 16, 1, outline);

    // Side vertical posts & X-cross bracing
    c.rect(1, 5, 2, 8, wood_mid);
    c.rect(13, 5, 2, 8, wood_mid);
    for i in 0..7 {
        c.set(3 + i, 6 + i, rope);
        c.set(4 + i, 6 + i, wood_dark);
        c.set(12 - i, 6 + i, rope);
        c.set(11 - i, 6 + i, wood_dark);
    }
    // Little moss tuft on bridge edge
    c.rect(6, 0, 3, 1, GRASS_MID);
    c.set(7, 1, GRASS_DARK);
    c.into_image()
}

fn make_wood_crate(cracked: bool) -> Image {
    let mut c = Canvas::new(16, 16);
    let outline = [36, 22, 16, 255];
    let hi = [188, 128, 66, 255];
    let mid = [142, 88, 44, 255];
    let dark = [94, 56, 28, 255];
    let nail = [48, 52, 60, 255];

    c.rect(0, 0, 16, 16, outline);
    c.rect(1, 1, 14, 14, mid);
    // Outer wooden frame
    c.rect(1, 1, 14, 2, hi);
    c.rect(1, 13, 14, 2, dark);
    c.rect(1, 1, 2, 14, hi);
    c.rect(13, 1, 2, 14, dark);
    // Inner recessed planks
    c.rect(3, 3, 10, 10, dark);
    c.rect(3, 4, 10, 2, mid);
    c.rect(3, 7, 10, 2, mid);
    c.rect(3, 10, 10, 2, mid);
    // Diagonal brace
    for i in 3..13 {
        c.rect(i, 15 - i, 2, 1, hi);
        c.set(i, 16 - i, dark);
    }
    // Corner nails
    for &(x, y) in &[(2, 2), (13, 2), (2, 13), (13, 13)] {
        c.set(x, y, nail);
    }
    if cracked {
        draw_cracks(&mut c, outline, hi);
    }
    c.into_image()
}

fn make_bedrock() -> Image {
    let mut c = Canvas::new(16, 16);
    c.rect(0, 0, 16, 16, [24, 27, 20, 255]);
    for y in 0..16 {
        for x in 0..16 {
            let h = (x * 19 + y * 29) % 17;
            if h == 0 || h == 6 {
                c.set(x, y, [34, 38, 29, 255]);
            } else if h == 11 {
                c.set(x, y, [16, 18, 14, 255]);
            }
        }
    }
    c.rect(0, 0, 16, 1, [42, 46, 35, 255]);
    c.into_image()
}

fn make_bunker_ladder() -> Image {
    let mut c = Canvas::new(16, 16);
    let outline = [26, 18, 14, 255];
    let rail_hi = [184, 128, 68, 255];
    let rail = [132, 84, 42, 255];
    let rung_hi = [168, 114, 58, 255];
    let rung_lo = [84, 50, 26, 255];

    // Dark-outlined vertical wooden rails
    c.rect(1, 0, 4, 16, outline);
    c.rect(2, 0, 1, 16, rail_hi);
    c.rect(3, 0, 1, 16, rail);

    c.rect(11, 0, 4, 16, outline);
    c.rect(12, 0, 1, 16, rail_hi);
    c.rect(13, 0, 1, 16, rail);

    // 4 crisp rungs with shadow
    for &ry in &[1, 5, 9, 13] {
        c.rect(4, ry, 8, 3, outline);
        c.rect(4, ry, 8, 1, rung_hi);
        c.rect(4, ry + 1, 8, 1, rung_lo);
    }
    // Tiny moss fleck on one rung (Broforce detail)
    c.rect(5, 5, 2, 1, GRASS_MID);
    c.into_image()
}

fn draw_cracks(c: &mut Canvas, dark: [u8; 4], rim: [u8; 4]) {
    let pts = [
        (3, 2),
        (4, 3),
        (5, 4),
        (5, 5),
        (6, 6),
        (7, 7),
        (8, 8),
        (9, 8),
        (10, 9),
        (11, 10),
        (6, 7),
        (5, 8),
        (4, 9),
        (4, 10),
        (9, 7),
        (10, 6),
        (11, 5),
        (12, 5),
    ];
    for &(x, y) in &pts {
        c.set(x, y, dark);
        if x + 1 < 16 {
            c.set(x + 1, y, rim);
        }
    }
}

// ---------------------------------------------------------------------------
// Recessed Interior Backwalls (caverns & dark bunker rooms)
// ---------------------------------------------------------------------------

fn make_backwall_earth(variant: usize) -> Image {
    let mut c = Canvas::new(16, 16);
    let base = [24, 27, 20, 255];
    let dark = [18, 20, 15, 255];
    let ridge = [32, 35, 26, 255];
    c.rect(0, 0, 16, 16, base);
    for y in 0..16 {
        for x in 0..16 {
            let h = (x * 23 + y * 41 + variant * 19) % 29;
            if h == 0 || h == 9 {
                c.set(x, y, dark);
            } else if h == 4 {
                c.set(x, y, ridge);
            }
        }
    }
    if variant == 1 {
        c.rect(3, 6, 4, 2, dark);
        c.rect(10, 11, 3, 2, ridge);
    }
    c.into_image()
}

fn make_backwall_bunker(variant: usize) -> Image {
    let mut c = Canvas::new(16, 16);
    let base = [32, 35, 27, 255];
    let dark = [22, 24, 19, 255];
    let hi = [44, 48, 37, 255];
    let beam = [56, 46, 34, 255];

    c.rect(0, 0, 16, 16, base);
    // Recessed concrete panel seams
    c.rect(0, 7, 16, 1, dark);
    c.rect(0, 8, 16, 1, hi);
    c.rect(0, 15, 16, 1, dark);
    c.rect(7, 0, 1, 7, dark);
    c.rect(15, 8, 1, 7, dark);

    if variant == 1 {
        // Subtle vertical timber/steel interior support post
        c.rect(2, 0, 3, 16, dark);
        c.rect(3, 0, 1, 16, beam);
    }
    c.into_image()
}

fn make_backwall_window() -> Image {
    let mut c = Canvas::new(16, 16);
    let base = [32, 35, 27, 255];
    let dark = [20, 22, 17, 255];
    let hi = [46, 50, 39, 255];
    let slit = [54, 96, 122, 255]; // Faint distant sky peeking through bunker slit!

    c.rect(0, 0, 16, 16, base);
    c.rect(0, 15, 16, 1, dark);
    // Framed horizontal bunker slit window with iron bars
    c.rect(2, 4, 12, 7, dark);
    c.rect(3, 5, 10, 5, slit);
    c.rect(2, 3, 12, 1, hi);
    c.rect(2, 11, 12, 1, hi);
    // Vertical window bars
    c.rect(6, 5, 1, 5, dark);
    c.rect(9, 5, 1, 5, dark);
    c.into_image()
}

// ---------------------------------------------------------------------------
// Tropical Jungle & Outpost Decor Props
// ---------------------------------------------------------------------------

fn make_palm_tree(tall: bool) -> Image {
    let (w, h) = if tall { (42, 54) } else { (34, 40) };
    let mut c = Canvas::new(w, h);
    let outline = [20, 28, 18, 255];
    let trunk_dark = [74, 52, 30, 255];
    let trunk_mid = [116, 84, 48, 255];
    let trunk_hi = [152, 114, 66, 255];

    let base_x = w as f32 * 0.5;
    let top_y = 14usize;
    let trunk_h = h - top_y;
    let lean = if tall { 4.5_f32 } else { -3.5_f32 };

    // Curved segmented tropical palm trunk
    let mut crown_x = base_x as i32;
    for i in 0..trunk_h {
        let t = i as f32 / trunk_h as f32;
        let curve = (1.0 - t) * (1.0 - t) * lean;
        let x = (base_x + curve).round() as i32;
        let y = top_y + i;
        if i == 0 {
            crown_x = x;
        }
        let half = if t > 0.72 { 2 } else { 1 };
        let x0 = (x - half - 1).max(0) as usize;
        let span = (half * 2 + 3) as usize;
        c.rect(x0, y, span, 1, outline);
        let col = if i % 4 == 0 {
            trunk_dark
        } else if i % 4 == 1 {
            trunk_hi
        } else {
            trunk_mid
        };
        c.rect(
            (x - half).max(0) as usize,
            y,
            (half * 2 + 1) as usize,
            1,
            col,
        );
    }

    // Lush thick layered Broforce palm fronds radiating from crown (matches ref_max.jpg!)
    let fronds: &[(i32, i32, i32)] = &[
        (-17, -4, 11),
        (-15, -9, 6),
        (-10, -12, 3),
        (17, -4, 11),
        (15, -9, 6),
        (10, -12, 3),
        (-12, 2, 11),
        (12, 2, 11),
        (-4, -12, 2),
        (4, -12, 2),
    ];
    for &(dx, peak_y, droop) in fronds {
        let steps = dx.abs().max(1);
        let dir = dx.signum();
        for s in 0..=steps {
            let frac = s as f32 / steps as f32;
            let px = crown_x + dir * s;
            let arc = (peak_y as f32) * (1.0 - (frac * 1.42 - 0.36).powi(2))
                + (droop as f32) * frac * frac;
            let py = top_y as i32 + arc.round() as i32;
            if px >= 1 && px < w as i32 - 2 && py >= 1 && py < h as i32 - 3 {
                let u = px as usize;
                let v = py as usize;
                let blade_len = if frac > 0.25 && frac < 0.85 { 3 } else { 2 };
                c.rect(
                    u,
                    v,
                    2,
                    1,
                    if frac < 0.6 { GRASS_SUN } else { GRASS_BRIGHT },
                );
                c.rect(u, v + 1, 2, 1, GRASS_MID);
                if blade_len == 3 && v + 2 < h {
                    c.rect(u, v + 2, 2, 1, GRASS_DARK);
                }
                // Drooping leaflet teeth underneath
                if s % 3 == 1 && v + 3 < h {
                    c.set(u, v + 3, GRASS_DARK);
                }
            }
        }
    }

    // Hanging jungle lianas draping from fronds (iconic Broforce look!)
    for &(ox, len) in &[(-6i32, 14usize), (5, 11), (-2, 9)] {
        let vx = (crown_x + ox).clamp(2, w as i32 - 3) as usize;
        for vy in (top_y + 2)..(top_y + 2 + len).min(h - 2) {
            c.set(vx, vy, if vy % 2 == 0 { GRASS_MID } else { GRASS_DARK });
        }
    }
    // Coconuts tucked under crown
    let cx = crown_x.max(2) as usize;
    c.rect(cx.saturating_sub(2), top_y + 1, 2, 2, trunk_dark);
    c.rect(cx + 1, top_y + 1, 2, 2, trunk_dark);

    c.into_image()
}

fn make_bush() -> Image {
    let mut c = Canvas::new(18, 12);
    // Broad tropical fern fronds (like the ferns in ref_max.jpg!)
    for &(dx, rise) in &[(-7i32, 4i32), (-4, 7), (0, 8), (4, 7), (7, 4)] {
        let steps = dx.abs().max(4);
        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let px = (9.0 + dx as f32 * t).round() as usize;
            let py =
                (11.0 - (rise as f32) * (1.0 - (t - 0.5).powi(2) * 2.4)).clamp(1.0, 11.0) as usize;
            if px < 17 {
                c.rect(
                    px,
                    py,
                    2,
                    1,
                    if t > 0.65 { GRASS_SUN } else { GRASS_BRIGHT },
                );
                if py + 1 < 12 {
                    c.rect(px, py + 1, 2, 1, GRASS_MID);
                }
                if py + 2 < 12 {
                    c.set(px, py + 2, GRASS_DARK);
                }
            }
        }
    }
    c.rect(6, 9, 6, 3, GRASS_DARK);
    c.into_image()
}

fn make_hanging_vine(long: bool) -> Image {
    let h = if long { 14 } else { 9 };
    let mut c = Canvas::new(16, h);
    let strands: &[(usize, usize)] = if long {
        &[(2, 9), (6, 13), (11, 7), (14, 11)]
    } else {
        &[(3, 6), (8, 8), (13, 5)]
    };
    for &(x, len) in strands {
        for y in 0..len.min(h) {
            let sway = if y > 4 && y % 3 == 0 { 1 } else { 0 };
            let px = (x + sway).min(15);
            c.set(px, y, if y < 2 { GRASS_MID } else { GRASS_DARK });
            if y == 1 && px > 0 {
                c.set(px - 1, y, GRASS_BRIGHT);
            }
        }
    }
    c.into_image()
}

/// Cool slate-grey stacked metal drums for background bunker atmosphere.
/// Intentionally grey-blue (never red) so explosive red barrels stay unmistakable.
fn make_bg_drums() -> Image {
    let mut c = Canvas::new(16, 16);
    let outline = [24, 28, 34, 255];
    let hi = [106, 118, 128, 255];
    let mid = [72, 82, 92, 255];
    let dark = [46, 52, 60, 255];

    // Two side-by-side grey steel drums
    for &bx in &[0usize, 8] {
        c.rect(bx, 3, 8, 13, outline);
        c.rect(bx + 1, 4, 6, 11, mid);
        c.rect(bx + 1, 4, 2, 11, hi);
        c.rect(bx + 5, 4, 2, 11, dark);
        // Horizontal ribs
        c.rect(bx + 1, 7, 6, 1, outline);
        c.rect(bx + 1, 11, 6, 1, outline);
    }
    c.into_image()
}

fn make_bg_crate() -> Image {
    let mut c = Canvas::new(16, 16);
    let outline = [22, 18, 14, 255];
    let hi = [92, 64, 38, 255];
    let mid = [68, 46, 28, 255];
    let dark = [46, 32, 20, 255];

    c.rect(1, 2, 14, 14, outline);
    c.rect(2, 3, 12, 12, mid);
    c.rect(2, 3, 12, 2, hi);
    c.rect(2, 13, 12, 2, dark);
    c.rect(4, 5, 8, 8, dark);
    for i in 4..12 {
        c.rect(i, 16 - i, 2, 1, hi);
    }
    c.into_image()
}

fn make_outpost_banner() -> Image {
    let mut c = Canvas::new(12, 22);
    let pole = [58, 62, 54, 255];
    let dark = [24, 22, 24, 255];
    let red = [164, 38, 38, 255];
    let trim = [208, 174, 72, 255];

    c.rect(2, 1, 2, 21, dark);
    c.rect(2, 1, 1, 21, pole);
    c.rect(1, 0, 4, 2, trim);
    // Small hanging enemy outpost pennant
    c.rect(4, 3, 7, 9, dark);
    c.rect(4, 4, 6, 7, red);
    c.rect(5, 6, 4, 2, trim);
    c.set(10, 11, [0, 0, 0, 0]);
    c.into_image()
}

// ---------------------------------------------------------------------------
// Tropical Daylight Sky & Misty Blue-Teal Jungle Parallax (Broforce palette!)
// ---------------------------------------------------------------------------

fn draw_pixel_disc(c: &mut Canvas, cx: i32, cy: i32, r: i32, col: [u8; 4]) {
    let r2 = r * r;
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r2 {
                let x = cx + dx;
                let y = cy + dy;
                if x >= 0 && y >= 0 {
                    c.set(x as usize, y as usize, col);
                }
            }
        }
    }
}

pub fn make_tropical_sky() -> Image {
    let mut c = Canvas::new(512, 512);
    // Vibrant Broforce azure-cerulean sky gradient (matches ref_max.jpg & ref_1.jpg!)
    let stops = [
        (0, [44, 162, 254]),
        (160, [68, 186, 255]),
        (280, [104, 210, 255]),
        (380, [148, 232, 255]),
        (512, [176, 240, 255]),
    ];
    for &[(a, from), (b, to)] in stops.array_windows() {
        for y in (a..b).step_by(2) {
            let ch = |i: usize| ((from[i] * (b - y) + to[i] * (y - a)) / (b - a)) as u8;
            c.rect(0, y, 512, 2, [ch(0), ch(1), ch(2), 255]);
        }
    }

    // Soft billowing cumulus cloud banks along the lower horizon (organic rounded domes!)
    let cloud_lo = [132, 210, 252, 255];
    let cloud_mid = [174, 230, 255, 255];
    let cloud_hi = [220, 246, 255, 255];
    for &(bx, by, scale) in &[
        (48i32, 316i32, 18i32),
        (146, 304, 24),
        (246, 294, 28),
        (352, 312, 22),
        (454, 300, 25),
    ] {
        // Base shadow lobes
        draw_pixel_disc(&mut c, bx - scale, by + 6, scale * 3 / 4, cloud_lo);
        draw_pixel_disc(&mut c, bx, by + 2, scale, cloud_lo);
        draw_pixel_disc(&mut c, bx + scale, by + 5, scale * 4 / 5, cloud_lo);
        // Sunlit mid & upper cumulus puffs
        draw_pixel_disc(&mut c, bx - scale * 3 / 4, by, scale * 2 / 3, cloud_mid);
        draw_pixel_disc(&mut c, bx + 2, by - 6, scale * 5 / 6, cloud_mid);
        draw_pixel_disc(&mut c, bx + scale * 3 / 4, by - 1, scale * 2 / 3, cloud_mid);
        draw_pixel_disc(&mut c, bx - 4, by - 10, scale / 2, cloud_hi);
        draw_pixel_disc(&mut c, bx + scale / 2, by - 7, scale * 2 / 5, cloud_hi);
    }

    // Tiny white tropical seabirds high in the clear blue sky (just like ref_max.jpg!)
    let bird = [245, 252, 255, 255];
    for &(x, y) in &[(72, 212), (86, 206), (264, 198), (278, 202), (432, 216)] {
        c.rect(x, y, 2, 1, bird);
        c.rect(x + 2, y + 1, 2, 1, bird);
        c.rect(x + 4, y, 2, 1, bird);
    }
    c.into_image()
}

pub fn make_tropical_mountains() -> Image {
    let mut c = Canvas::new(512, 256);
    // Smooth organic tropical karst mountains & misty jungle hills (NO sawtooth triangles!)
    let far_col = [94, 174, 226, 255];
    let far_lit = [114, 192, 240, 255];
    let mid_col = [66, 142, 198, 255];
    let mid_hi = [82, 158, 212, 255];

    // Far misty mountain ridge (rounded organic karst domes via layered harmonics)
    for x in 0..512 {
        let p = std::f32::consts::TAU * x as f32 / 512.0;
        let h = 92.0
            - 36.0 * (p * 2.0 + 0.4).sin().max(0.0).powf(0.75)
            - 24.0 * (p * 3.0 + 2.1).cos().max(0.0).powf(0.85)
            - 14.0 * (p * 5.0 - 0.7).sin().abs()
            + 3.0 * (p * 29.0).sin();
        let top = (h.round() as usize).clamp(18, 200);
        c.rect(x, top, 1, 256 - top, far_col);
        c.rect(x, top, 1, 4, far_lit);
    }

    // Mid-distance lush jungle hills with soft canopy texture
    for x in 0..512 {
        let p = std::f32::consts::TAU * x as f32 / 512.0;
        let h = 128.0
            - 28.0 * (p * 2.0 + 2.2).sin().max(0.0).powf(0.8)
            - 20.0 * (p * 4.0 + 0.6).cos().abs()
            - 8.0 * (p * 11.0).sin().abs()
            - 4.0 * (p * 37.0).cos().abs();
        let top = (h.round() as usize).clamp(48, 220);
        c.rect(x, top, 1, 256 - top, mid_col);
        if (x / 3) % 4 == 0 {
            c.rect(x, top, 2, 3, mid_hi);
        }
    }

    // Soft distant jungle tree crowns along mid ridges (organic rounded clusters, never T-sticks!)
    for &(cx, cy, r) in &[
        (36i32, 112i32, 12i32),
        (92, 92, 14),
        (164, 116, 13),
        (232, 94, 15),
        (312, 108, 12),
        (384, 88, 16),
        (458, 106, 14),
    ] {
        draw_pixel_disc(&mut c, cx, cy, r, mid_col);
        draw_pixel_disc(&mut c, cx - r / 2, cy + 3, r * 3 / 4, mid_col);
        draw_pixel_disc(&mut c, cx + r / 2, cy + 4, r * 3 / 4, mid_col);
        draw_pixel_disc(&mut c, cx - 2, cy - r / 3, r / 2, mid_hi);
    }
    c.into_image()
}

pub fn make_tropical_jungle_trees() -> Image {
    let mut c = Canvas::new(512, 192);
    // Soft atmospheric slate-blue midground jungle canopy (clearly recedes behind vibrant foreground!)
    let hi = [64, 130, 174, 255];
    let mid = [48, 108, 152, 255];
    let dark = [36, 86, 124, 255];
    let deep = [28, 68, 102, 255];

    // Dense rolling jungle canopy base
    let mut tops = [80usize; 512];
    for (x, top_slot) in tops.iter_mut().enumerate() {
        let phase = std::f32::consts::TAU * x as f32 / 512.0;
        let top = (78.0 + 18.0 * (phase * 3.0).sin() + 9.0 * (phase * 7.0).sin()
            - 10.0 * (phase * 15.0).cos().abs()
            + 2.0 * (phase * 47.0).sin())
        .clamp(32.0, 136.0) as usize;
        *top_slot = top;
        c.rect(x, top, 1, 192 - top, mid);
        c.rect(x, top, 1, 4, hi);
        c.rect(x, top + 18 + (x / 5) % 5, 1, 192, dark);
        c.rect(x, top + 48 + (x / 7) % 6, 1, 192, deep);
    }

    // Soft organic tree-crown domes anchored directly ON the canopy ridge (never floating!)
    for &(cx, r) in &[
        (26i32, 13i32),
        (118, 15),
        (194, 14),
        (292, 16),
        (372, 13),
        (468, 15),
    ] {
        let cy = tops[cx as usize] as i32 + 4;
        draw_pixel_disc(&mut c, cx, cy, r, mid);
        draw_pixel_disc(&mut c, cx - r / 2, cy + 5, r * 3 / 4, mid);
        draw_pixel_disc(&mut c, cx + r / 2, cy + 5, r * 3 / 4, mid);
        draw_pixel_disc(&mut c, cx - 2, cy - r / 3, r / 2, hi);
    }

    // Natural outward-fanning misty palm tree silhouettes in midground blue-teal
    for &(x, y, lean) in &[
        (54i32, 42i32, 1i32),
        (156, 36, -1),
        (246, 30, 1),
        (338, 38, -1),
        (428, 32, 1),
    ] {
        for i in 0..96 {
            let curve = lean * (i * i) / 700;
            let px = x + curve;
            if (2..508).contains(&px) && y + i < 192 {
                c.rect(
                    px as usize,
                    (y + i) as usize,
                    2 + (i as usize) / 48,
                    1,
                    dark,
                );
            }
        }
        // Outward-arching feathery palm fronds (natural fan, never hooked umbrella!)
        for direction in [-1, 1] {
            for &(len, lift, droop) in &[(20i32, 9i32, 4i32), (17, 13, 1), (18, 3, 7), (12, 15, -2)]
            {
                for s in 0..=len {
                    let frac = s as f32 / len as f32;
                    let px = x + direction * s;
                    let py = y - ((lift as f32) * (1.0 - frac * 0.45) * frac.sqrt()).round() as i32
                        + ((droop as f32) * frac * frac).round() as i32;
                    let thick = if s < 2 || s + 2 >= len { 2 } else { 3 };
                    if (0..512).contains(&px) && (0..188).contains(&py) {
                        c.rect(px as usize, py as usize, 1, thick, dark);
                    }
                }
            }
        }
    }
    c.into_image()
}
