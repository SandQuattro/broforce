use std::path::Path;

use bevy::prelude::*;

use crate::assets::sprites::{Canvas, read_rgba_file};
use crate::entities::bro::BroType;

pub const PORTRAIT_SIZE: usize = 26;

/// Extracted 26x26 RGBA Broforce HUD portraits for all 48 playable bros (`assets/local/portraits/`).
#[derive(Resource, Clone)]
pub struct PortraitBank {
    pub portraits: [Vec<u8>; 48],
}

impl PortraitBank {
    pub fn load(root: &Path) -> Self {
        let portraits = std::array::from_fn(|i| {
            let rel = format!("portraits/{i}.rgba");
            match read_rgba_file(&root.join(&rel)) {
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
        });
        Self { portraits }
    }

    pub fn pixels(&self, bro: BroType) -> &[u8] {
        &self.portraits[bro as usize]
    }
}

/// Blits the real 26x26 Broforce HUD portrait onto `c` at `(ox, oy)`.
pub(crate) fn draw_bro_portrait(
    c: &mut Canvas,
    bank: &PortraitBank,
    bro: BroType,
    ox: usize,
    oy: usize,
) {
    let data = bank.pixels(bro);
    for y in 0..PORTRAIT_SIZE {
        for x in 0..PORTRAIT_SIZE {
            let i = (y * PORTRAIT_SIZE + x) * 4;
            let px = [data[i], data[i + 1], data[i + 2], data[i + 3]];
            if px[3] > 0 {
                c.set(ox + x, oy + y, px);
            }
        }
    }
}
