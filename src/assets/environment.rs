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

const EARTH_BASE: [u8; 4] = [44, 47, 34, 255];
const EARTH_DARK: [u8; 4] = [34, 37, 27, 255];
const EARTH_DEEP: [u8; 4] = [25, 28, 20, 255];
const EARTH_MID: [u8; 4] = [56, 59, 43, 255];
const EARTH_PEBBLE: [u8; 4] = [74, 72, 52, 255];
const EARTH_RIM: [u8; 4] = [84, 78, 56, 255];

const GRASS_SUN: [u8; 4] = [166, 224, 52, 255];
const GRASS_BRIGHT: [u8; 4] = [118, 194, 46, 255];
const GRASS_MID: [u8; 4] = [74, 148, 42, 255];
const GRASS_DARK: [u8; 4] = [42, 96, 34, 255];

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

    // Top surface: lush layered jungle turf for GrassDirt, or raw earthen rim for exposed Dirt
    if !has_n {
        if grass_top {
            let overhang = [2, 4, 3, 2, 5, 3, 2, 3, 4, 6, 3, 2, 3, 4, 2, 3];
            for (x, &len) in overhang.iter().enumerate() {
                // Respect cliff corner rounding
                if (!has_w && x == 0) || (!has_e && x == 15) {
                    c.set(x, 0, [0, 0, 0, 0]);
                    c.set(x, 1, GRASS_MID);
                    c.set(x, 2, GRASS_DARK);
                    continue;
                }
                c.set(x, 0, if x % 3 != 1 { GRASS_SUN } else { GRASS_BRIGHT });
                c.set(x, 1, GRASS_BRIGHT);
                for dy in 2..len {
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

const STONE_HI: [u8; 4] = [148, 148, 118, 255];
const STONE_MID: [u8; 4] = [108, 110, 88, 255];
const STONE_SHADE: [u8; 4] = [74, 77, 62, 255];
const STONE_DARK: [u8; 4] = [44, 46, 36, 255];
const STONE_LINE: [u8; 4] = [28, 30, 24, 255];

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
    let (w, h) = if tall { (32, 48) } else { (28, 36) };
    let mut c = Canvas::new(w, h);
    let outline = [24, 28, 20, 255];
    let trunk_dark = [76, 52, 32, 255];
    let trunk_mid = [118, 82, 46, 255];
    let trunk_hi = [152, 108, 62, 255];

    let base_x = w as f32 * 0.48;
    let top_y = 11usize;
    let trunk_h = h - top_y;
    let lean = if tall { 4.0_f32 } else { -3.0_f32 };

    // Curved segmented trunk
    let mut crown_x = base_x as i32;
    for i in 0..trunk_h {
        let t = i as f32 / trunk_h as f32; // 0 = top, 1 = bottom
        let curve = (1.0 - t) * (1.0 - t) * lean;
        let x = (base_x + curve).round() as i32;
        let y = top_y + i;
        if i == 0 {
            crown_x = x;
        }
        let half = if t > 0.78 { 2 } else { 1 };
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

    // Lush layered palm fronds radiating from crown (matches ref_max.jpg!)
    let fronds: &[(i32, i32, i32)] = &[
        (-13, -3, 7),
        (-11, -7, 4),
        (-7, -10, 2),
        (13, -3, 7),
        (11, -7, 4),
        (7, -10, 2),
        (-9, 2, 8),
        (9, 2, 8),
    ];
    for &(dx, peak_y, droop) in fronds {
        let steps = dx.abs().max(1);
        let dir = dx.signum();
        for s in 0..=steps {
            let frac = s as f32 / steps as f32;
            let px = crown_x + dir * s;
            let arc = (peak_y as f32) * (1.0 - (frac * 1.4 - 0.35).powi(2))
                + (droop as f32) * frac * frac;
            let py = top_y as i32 + arc.round() as i32;
            if px >= 1 && px < w as i32 - 1 && py >= 1 && py < h as i32 - 2 {
                let u = px as usize;
                let v = py as usize;
                c.rect(u, v.saturating_sub(1), 2, 4, outline);
                c.rect(
                    u,
                    v,
                    2,
                    1,
                    if frac < 0.55 { GRASS_SUN } else { GRASS_BRIGHT },
                );
                c.rect(u, v + 1, 2, 1, GRASS_MID);
                if s % 2 == 0 && v + 2 < h {
                    c.set(u, v + 2, GRASS_DARK);
                }
            }
        }
    }

    // Hanging liana vine under crown
    let vx = (crown_x - 3).max(2) as usize;
    for vy in (top_y + 3)..(top_y + 13).min(h - 2) {
        c.set(vx, vy, if vy % 2 == 0 { GRASS_MID } else { GRASS_DARK });
    }
    // Coconuts tucked under fronds
    let cx = crown_x.max(2) as usize;
    c.rect(cx.saturating_sub(2), top_y + 1, 2, 2, trunk_dark);
    c.rect(cx + 1, top_y + 1, 2, 2, trunk_dark);

    c.into_image()
}

fn make_bush() -> Image {
    let mut c = Canvas::new(16, 10);
    let outline = [22, 28, 18, 255];
    // Leafy fern fan
    c.rect(2, 5, 12, 5, outline);
    c.rect(4, 3, 8, 6, outline);
    c.rect(3, 6, 10, 4, GRASS_DARK);
    c.rect(4, 4, 8, 4, GRASS_MID);
    c.rect(5, 3, 6, 2, GRASS_BRIGHT);
    // Sunlit leaf tips
    c.set(2, 5, GRASS_BRIGHT);
    c.set(5, 2, GRASS_SUN);
    c.set(8, 2, GRASS_SUN);
    c.set(11, 3, GRASS_BRIGHT);
    c.set(13, 5, GRASS_BRIGHT);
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

pub fn make_tropical_sky() -> Image {
    let mut c = Canvas::new(512, 512);
    // Crisp sunlit tropical blue gradient (high contrast behind dark foreground earth!)
    let stops = [
        (0, [36, 152, 248]),
        (136, [66, 184, 255]),
        (248, [108, 210, 255]),
        (340, [154, 232, 255]),
        (512, [176, 238, 255]),
    ];
    for &[(a, from), (b, to)] in stops.array_windows() {
        for y in (a..b).step_by(4) {
            let ch = |i: usize| ((from[i] * (b - y) + to[i] * (y - a)) / (b - a)) as u8;
            c.rect(0, y, 512, 4, [ch(0), ch(1), ch(2), 255]);
        }
    }

    // Soft puffy pixel cumulus clouds
    let cloud_hi = [226, 248, 255, 255];
    let cloud_mid = [174, 228, 255, 255];
    let cloud_lo = [132, 206, 248, 255];
    for &(x, y, w) in &[
        (24, 178, 86),
        (172, 212, 118),
        (320, 166, 94),
        (418, 228, 82),
        (92, 254, 72),
    ] {
        c.rect(x + w / 4, y - 14, w / 3, 14, cloud_hi);
        c.rect(x + w / 8, y - 8, w * 2 / 3, 10, cloud_hi);
        c.rect(x, y, w, 6, cloud_mid);
        c.rect(x + w / 10, y + 6, w * 4 / 5, 4, cloud_lo);
    }

    // Tiny white seabirds high in the sky (just like ref_max.jpg!)
    let bird = [245, 252, 255, 255];
    for &(x, y) in &[(72, 148), (84, 144), (264, 134), (275, 138), (432, 152)] {
        c.rect(x, y, 2, 1, bird);
        c.rect(x + 2, y + 1, 2, 1, bird);
        c.rect(x + 4, y, 2, 1, bird);
    }
    c.into_image()
}

pub fn make_tropical_mountains() -> Image {
    let mut c = Canvas::new(512, 256);
    // Atmospheric sky-blue distant jungle cliffs & misty palm hills
    let far = [
        (0, 74),
        (48, 42),
        (92, 68),
        (134, 86),
        (184, 48),
        (232, 34),
        (288, 78),
        (338, 56),
        (388, 82),
        (434, 40),
        (476, 62),
        (512, 74),
    ];
    let mid = [
        (0, 104),
        (52, 84),
        (96, 64),
        (146, 98),
        (202, 118),
        (256, 86),
        (314, 72),
        (368, 104),
        (430, 82),
        (478, 96),
        (512, 104),
    ];

    for (peaks, body, lit) in [
        (&far[..], [96, 178, 228, 255], [122, 198, 240, 255]),
        (&mid[..], [68, 148, 202, 255], [88, 168, 218, 255]),
    ] {
        for edge in peaks.windows(2) {
            let (x0, y0) = edge[0];
            let (x1, y1) = edge[1];
            for x in x0..x1 {
                let top = (y0 * (x1 - x) + y1 * (x - x0)) / (x1 - x0) + (x * 5 / 7 + x / 9) % 3;
                c.rect(x, top, 1, 256 - top, body);
                if y0 > y1 {
                    c.rect(x, top, 1, 6 + (x % 4), lit);
                }
            }
        }
    }

    // Misty distant palm silhouettes crowning the mid cliffs
    let palm_col = [58, 134, 188, 255];
    for &(px, py) in &[(94, 52), (264, 74), (318, 60), (434, 70)] {
        c.rect(px, py, 2, 24, palm_col);
        c.rect(px - 8, py - 2, 18, 3, palm_col);
        c.rect(px - 6, py - 5, 14, 3, palm_col);
        c.rect(px - 10, py + 1, 4, 3, palm_col);
        c.rect(px + 8, py + 1, 4, 3, palm_col);
    }

    // Distant watchtower silhouette in atmospheric haze
    let tower = [56, 128, 180, 255];
    for &(tx, ty) in &[(168, 80), (392, 74)] {
        c.rect(tx, ty, 3, 96, tower);
        c.rect(tx + 9, ty, 3, 96, tower);
        c.rect(tx - 3, ty, 18, 3, tower);
        c.rect(tx - 1, ty - 7, 14, 7, tower);
        c.rect(tx + 5, ty - 16, 1, 9, tower);
    }
    c.into_image()
}

pub fn make_tropical_jungle_trees() -> Image {
    let mut c = Canvas::new(512, 192);
    // Cool teal-blue misty midground jungle (clearly behind dark olive foreground!)
    let mid = [52, 118, 158, 255];
    let dark = [38, 92, 128, 255];
    let deep = [30, 72, 102, 255];

    for x in 0..512 {
        let phase = std::f32::consts::TAU * x as f32 / 512.0;
        let top = (68.0 + 16.0 * (phase * 3.0).sin() + 9.0 * (phase * 7.0).sin()
            - 10.0 * (phase * 17.0).cos().abs()
            + 3.0 * (phase * 67.0).sin()) as usize;
        c.rect(x, top, 1, 192 - top, mid);
        c.rect(x, top + 14 + (x / 5) % 4, 1, 192, dark);
        c.rect(x, top + 42 + (x / 7) % 5, 1, 192, deep);
    }

    // Layered palm trees & fronds silhouetted in cool jungle blue
    for &(x, y) in &[
        (30, 44),
        (78, 28),
        (142, 46),
        (214, 22),
        (268, 40),
        (332, 26),
        (394, 42),
        (456, 30),
    ] {
        for i in 0..92 {
            c.rect(x - 1 + i * i / 680, y + i, 3 + i / 32, 1, dark);
        }
        for direction in [-1, 1] {
            for (len, rise) in [(24, 9), (16, 15), (18, 1), (11, -5)] {
                for i in 0..len {
                    let px = x as i32 + direction * i;
                    let py = y as i32 + i * (i - rise * 2) / len;
                    let width = if i < 2 || i + 2 >= len { 2 } else { 4 + i % 3 };
                    if (0..512).contains(&px) && (0..192).contains(&py) {
                        c.rect(px as usize, py as usize, 1, width as usize, dark);
                    }
                }
            }
        }
    }
    c.into_image()
}
