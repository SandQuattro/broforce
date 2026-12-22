//! Pixel art for rescue points, drawn once at startup at world-pixel resolution.
use super::sprites::Canvas;
use bevy::prelude::Image;

const INK: [u8; 4] = [23, 18, 24, 255];
const SHADOW: [u8; 4] = [50, 50, 59, 255];
const STEEL: [u8; 4] = [106, 115, 121, 255];
const LIGHT: [u8; 4] = [198, 211, 206, 255];
const GOLD: [u8; 4] = [255, 190, 43, 255];
const SKIN: [u8; 4] = [244, 162, 97, 255];
const RUST: [u8; 4] = [161, 67, 42, 255];

pub(crate) const FLAG_WIDTH: usize = 28;
pub(crate) const FLAG_HEIGHT: usize = 40;
pub(crate) const POLE_X: usize = 4;

pub(super) fn flag(raised: bool, frame: usize) -> Image {
    let mut c = Canvas::new(FLAG_WIDTH, FLAG_HEIGHT);
    c.rect(2, 2, 4, 38, SHADOW);
    c.rect(3, 2, 2, 37, STEEL);
    c.rect(3, 3, 1, 33, LIGHT);
    c.rect(1, 1, 6, 3, INK);
    c.rect(2, 0, 4, 3, GOLD);
    c.rect(2, 0, 2, 1, [255, 246, 180, 255]);
    c.rect(0, 37, 8, 3, SHADOW);
    c.rect(1, 36, 6, 2, STEEL);
    c.rect(1, 36, 4, 1, LIGHT);

    // Keep the hoist fixed while the folds travel towards the fly.
    let white = [255, 241, 209, 255];
    let red = [233, 43, 42, 255];
    let blue = [31, 76, 158, 255];
    let star_half_width = [0, 1, 1, 5, 4, 3, 2, 3, 3];
    for x in 0usize..21 {
        let fold = if x < 4 {
            1
        } else {
            [0, 1, 2, 1][(x / 4 + 4 - frame) % 4]
        };
        let top = if raised { 4 } else { 10 } + fold;
        c.rect(6 + x, top - 1, 1, 15, [88, 27, 38, 255]);
        for y in 0..13 {
            let canton = x < 9 && y < 7;
            let mut color = match raised {
                true if canton && y % 2 == 1 && x % 4 == y % 4 => white,
                true if canton => blue,
                true if (y / 2) % 2 == 1 => white,
                false
                    if (2..11).contains(&y)
                        && x.abs_diff(10) <= star_half_width[y - 2]
                        && !(y >= 9 && (9..=11).contains(&x)) =>
                {
                    white
                }
                _ => red,
            };
            if fold == 2 {
                for channel in &mut color[..3] {
                    *channel = (*channel as u16 * 3 / 4) as u8;
                }
            }
            c.set(6 + x, top + y, color);
        }
    }
    c.into_image()
}

pub(super) fn cage(broken: bool) -> Image {
    let mut c = Canvas::new(32, 32);
    if !broken {
        c.rect(1, 2, 30, 28, [30, 28, 35, 255]);
        for x in (4..30).step_by(5) {
            c.rect(x, 4, 2, 24, SHADOW);
        }
        // The face sits in the gap between the two bars held by the prisoner.
        for (y, row) in [
            "     ##  ###    ",
            "    #########   ",
            "   ###xx######  ",
            "   ###########  ",
            "  BBBBBBBBBBBB  ",
            " bbbBbbbbbBbBb  ",
            "bb #xsssssssx#  ",
            " b xs##sss##sx  ",
            "   xs#w#s#w#sx  ",
            "   xxssshsssx#  ",
            "    #xsssssxx   ",
            "   #x##www###   ",
            "  xssx######sx  ",
            " xsswwxxxxwwssx ",
            " xsxwwwwwwwwxsx ",
            " xx#wwwwwwgg#xx ",
            "   #gggggggg#   ",
            "   ##########   ",
            "   bbbbbbbbbb   ",
            "   bbbb##bbbb   ",
            "  #####  #####  ",
        ]
        .iter()
        .enumerate()
        {
            for (x, pixel) in row.bytes().enumerate() {
                let color = match pixel {
                    b'#' => INK,
                    b'x' => RUST,
                    b's' => SKIN,
                    b'h' => [255, 207, 135, 255],
                    b'B' => [52, 164, 210, 255],
                    b'b' => [34, 76, 119, 255],
                    b'w' => [255, 241, 197, 255],
                    b'g' => [126, 145, 137, 255],
                    _ => continue,
                };
                c.set(x + 8, y + 7, color);
            }
        }
    }

    for x in [0, 5, 10, 20, 25, 30] {
        let edge = x == 0 || x == 30;
        for y in 3..29 {
            let bend = if broken && !edge {
                if (9..24).contains(&y) {
                    continue;
                }
                (y.min(31 - y) - 3) / 2
            } else {
                0
            };
            let px = if x < 16 { x - bend } else { x + bend };
            c.set(px, y, if edge || y % 9 == 5 { LIGHT } else { STEEL });
            c.set(px + 1, y, SHADOW);
        }
    }
    for y in [0, 28] {
        c.rect(0, y, 32, 4, INK);
        c.rect(1, y, 30, 1, LIGHT);
        c.rect(0, y + 1, 32, 2, STEEL);
        for x in [1, 9, 21, 29] {
            c.rect(x, y + 1, 2, 2, SHADOW);
            c.set(x, y + 1, LIGHT);
        }
    }
    if !broken {
        for x in [9, 19] {
            c.rect(x, 18, 4, 5, INK);
            c.rect(x, 18, 3, 4, RUST);
            c.rect(x, 18, 3, 1, SKIN);
            c.rect(x, 20, 3, 1, SKIN);
        }
        // Brass lock on the right, clear of the face.
        c.rect(24, 13, 5, 5, LIGHT);
        c.rect(25, 14, 3, 4, SHADOW);
        c.rect(22, 16, 9, 8, INK);
        c.rect(23, 17, 7, 6, [196, 103, 23, 255]);
        c.rect(23, 17, 7, 4, GOLD);
        c.rect(25, 18, 3, 2, INK);
        c.rect(26, 20, 1, 2, INK);
    }
    c.into_image()
}
