use std::path::Path;

use bevy::prelude::*;

use crate::assets::sprites::{Canvas, read_rgba_file};
use crate::entities::bro::BroType;

pub const PORTRAIT_SIZE: usize = 26;
// Includes transparent padding. The painted face occupies ~11% of a 240px HUD.
pub(crate) const HUD_PORTRAIT_SIZE: usize = 30;

/// Extracted 26x26 RGBA Broforce HUD portraits (calm, gritting-teeth firing, and dead skull).
#[derive(Resource, Clone)]
pub struct PortraitBank {
    pub portraits: [Vec<u8>; 48],
    pub portraits_fire: [Vec<u8>; 48],
    pub skull: Vec<u8>,
}

fn load_portrait_file(root: &Path, rel: &str) -> Vec<u8> {
    match read_rgba_file(&root.join(rel)) {
        Ok((w, h, data)) if w == PORTRAIT_SIZE && h == PORTRAIT_SIZE => data,
        Ok((w, h, _)) => panic!(
            "Portrait {} has unexpected dimensions {}x{} (expected {}x{})",
            rel, w, h, PORTRAIT_SIZE, PORTRAIT_SIZE
        ),
        Err(e) => {
            #[cfg(test)]
            {
                let _ = e;
                vec![255u8; PORTRAIT_SIZE * PORTRAIT_SIZE * 4]
            }
            #[cfg(not(test))]
            {
                panic!(
                    "Missing extracted Broforce portrait at {}/{}: {}\nRun `make extract-assets` to extract textures from your local /Applications/Broforce.app.",
                    root.display(),
                    rel,
                    e
                );
            }
        }
    }
}

impl PortraitBank {
    pub fn load(root: &Path) -> Self {
        let portraits =
            std::array::from_fn(|i| load_portrait_file(root, &format!("portraits/{i}.rgba")));
        let portraits_fire =
            std::array::from_fn(|i| load_portrait_file(root, &format!("portraits/{i}_fire.rgba")));
        let skull = load_portrait_file(root, "portraits/skull.rgba");
        Self {
            portraits,
            portraits_fire,
            skull,
        }
    }

    pub fn pixels_state(&self, bro: BroType, firing: bool, dead: bool) -> &[u8] {
        if dead {
            &self.skull
        } else if firing {
            &self.portraits_fire[bro as usize]
        } else {
            &self.portraits[bro as usize]
        }
    }
}

/// Draws the active portrait at HUD scale, preserving pixel edges.
pub(crate) fn draw_bro_portrait_state(
    c: &mut Canvas,
    bank: &PortraitBank,
    bro: BroType,
    firing: bool,
    dead: bool,
    ox: usize,
    oy: usize,
) {
    let data = bank.pixels_state(bro, firing, dead);
    let source = |p: usize| (p * PORTRAIT_SIZE + PORTRAIT_SIZE / 2) / HUD_PORTRAIT_SIZE;
    for y in 0..HUD_PORTRAIT_SIZE {
        for x in 0..HUD_PORTRAIT_SIZE {
            let i = (source(y) * PORTRAIT_SIZE + source(x)) * 4;
            let px = [data[i], data[i + 1], data[i + 2], data[i + 3]];
            if px[3] > 16 {
                c.set(ox + x, oy + y, px);
            }
        }
    }
}

#[test]
fn hud_portrait_fills_30px_slot_in_all_states() {
    let solid = |red| [red, 0, 0, 255].repeat(PORTRAIT_SIZE * PORTRAIT_SIZE);
    let bank = PortraitBank {
        portraits: std::array::from_fn(|_| solid(1)),
        portraits_fire: std::array::from_fn(|_| solid(2)),
        skull: solid(3),
    };
    for (firing, dead, red) in [(false, false, 1), (true, false, 2), (true, true, 3)] {
        let mut canvas = Canvas::new(31, 31);
        draw_bro_portrait_state(&mut canvas, &bank, BroType::Rambro, firing, dead, 0, 0);
        let pixels = canvas.into_image().data.unwrap();
        assert_eq!(pixels[(29 * 31 + 29) * 4], red);
        assert_eq!(pixels[30 * 4 + 3], 0);
        assert_eq!(pixels[30 * 31 * 4 + 3], 0);
    }
}
