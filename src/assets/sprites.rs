use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Handle bank for all procedurally generated pixel-art textures.
#[derive(Resource, Clone)]
pub struct GameSprites {
    // Tiles
    pub tile_grass_dirt: Handle<Image>,
    pub tile_dirt: Handle<Image>,
    pub tile_dirt_cracked: Handle<Image>,
    pub tile_stone: Handle<Image>,
    pub tile_stone_cracked: Handle<Image>,
    pub tile_bedrock: Handle<Image>,
    pub tile_wood: Handle<Image>,
    pub tile_wood_cracked: Handle<Image>,
    pub tile_ladder: Handle<Image>,
    pub tile_spikes: Handle<Image>,

    // Crew
    pub rifle: Handle<Image>,
    pub launcher: Handle<Image>,
    pub shotgun: Handle<Image>,
    pub flamethrower: Handle<Image>,
    pub smg: Handle<Image>,
    pub flashbang: Handle<Image>,
    pub macbrover: Handle<Image>,
    pub katana: Handle<Image>,
    pub dredd: Handle<Image>,
    pub bib: Handle<Image>,
    pub snake: Handle<Image>,
    pub brominator: Handle<Image>,
    pub robocop: Handle<Image>,
    pub indy: Handle<Image>,
    pub ash: Handle<Image>,
    pub anderbro: Handle<Image>,
    pub boondock: Handle<Image>,
    pub brochete: Handle<Image>,
    pub bronan: Handle<Image>,
    pub brode: Handle<Image>,
    pub dbs7: Handle<Image>,
    pub brodator: Handle<Image>,
    pub brocketeer: Handle<Image>,
    pub broheart: Handle<Image>,
    pub brofessional: Handle<Image>,
    pub broden2: Handle<Image>,
    pub brolander: Handle<Image>,
    pub dirtybrory: Handle<Image>,
    pub tankbro: Handle<Image>,
    pub brolee: Handle<Image>,
    pub xebro: Handle<Image>,
    pub demolitionbro: Handle<Image>,
    pub burtbrommer: Handle<Image>,
    pub sethbrondle: Handle<Image>,
    pub broffy: Handle<Image>,
    pub desperabro: Handle<Image>,
    pub broneyross: Handle<Image>,
    pub leebroxmas: Handle<Image>,
    pub bronnarjensen: Handle<Image>,
    pub brocaesar: Handle<Image>,
    pub broctordeath: Handle<Image>,
    pub tollbroad: Handle<Image>,
    pub trentbroser: Handle<Image>,
    pub rc_car: Handle<Image>,
    pub tile_ice: Handle<Image>,
    pub chakram: Handle<Image>,
    pub falling_tank: Handle<Image>,
    pub ripbro: Handle<Image>,
    pub timebro: Handle<Image>,
    pub broniversal: Handle<Image>,
    pub broddock: Handle<Image>,
    pub cherry: Handle<Image>,
    pub bromax: Handle<Image>,
    pub beacon: Handle<Image>,

    // Enemies
    pub enemy_grunt: Handle<Image>,
    pub enemy_bomber: Handle<Image>,
    pub enemy_heavy: Handle<Image>,
    pub alert_icon: Handle<Image>,

    // Props
    pub barrel: Handle<Image>,
    pub barrel_lit: Handle<Image>,
    pub cage_closed: Handle<Image>,
    pub cage_broken: Handle<Image>,
    pub flag_down: Handle<Image>,
    pub flag_up: Handle<Image>,
    pub helicopter: Handle<Image>,
    pub rotor: Handle<Image>,
    pub rope_ladder: Handle<Image>,

    // Projectiles & FX
    pub bullet: Handle<Image>,
    pub enemy_bullet: Handle<Image>,
    pub rocket: Handle<Image>,
    pub grenade: Handle<Image>,
    pub fire_grenade: Handle<Image>,
    pub flame: Handle<Image>,
    pub tnt: Handle<Image>,
    pub turkey: Handle<Image>,
    pub knife: Handle<Image>,
    pub machete: Handle<Image>,
    pub bomerang: Handle<Image>,
    pub shockwave: Handle<Image>,
    pub slash: Handle<Image>,
    pub muzzle_flash: Handle<Image>,
    pub explosion_core: Handle<Image>,
    pub particle_square: Handle<Image>,

    // Parallax backdrops
    pub bg_sky: Handle<Image>,
    pub bg_mountains: Handle<Image>,
    pub bg_trees: Handle<Image>,
}

/// Tiny RGBA pixel canvas builder for crisp retro pixel art.
pub(crate) struct Canvas {
    w: usize,
    h: usize,
    pixels: Vec<u8>,
}

impl Canvas {
    pub(crate) fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            pixels: vec![0; w * h * 4],
        }
    }

    pub(crate) fn set(&mut self, x: usize, y: usize, rgba: [u8; 4]) {
        if x < self.w && y < self.h {
            let idx = (y * self.w + x) * 4;
            self.pixels[idx..idx + 4].copy_from_slice(&rgba);
        }
    }

    pub(crate) fn rect(&mut self, x: usize, y: usize, w: usize, h: usize, rgba: [u8; 4]) {
        for py in y..(y + h).min(self.h) {
            for px in x..(x + w).min(self.w) {
                self.set(px, py, rgba);
            }
        }
    }

    fn draw_ascii(&mut self, rows: &[&str], palette: &[(char, [u8; 4])]) {
        for (y, row) in rows.iter().enumerate() {
            if y >= self.h {
                break;
            }
            for (x, ch) in row.chars().enumerate() {
                if x >= self.w || ch == '.' || ch == ' ' {
                    continue;
                }
                if let Some(&(_, rgba)) = palette.iter().find(|&&(c, _)| c == ch) {
                    self.set(x, y, rgba);
                }
            }
        }
    }

    pub(crate) fn into_image(self) -> Image {
        let mut img = Image::new(
            Extent3d {
                width: self.w as u32,
                height: self.h as u32,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            self.pixels,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::RENDER_WORLD,
        );
        img.sampler = ImageSampler::nearest();
        img
    }
}

pub fn generate_all_sprites(images: &mut Assets<Image>) -> GameSprites {
    GameSprites {
        tile_grass_dirt: images.add(make_dirt_tile(true, false)),
        tile_dirt: images.add(make_dirt_tile(false, false)),
        tile_dirt_cracked: images.add(make_dirt_tile(false, true)),
        tile_stone: images.add(make_stone_tile(false)),
        tile_stone_cracked: images.add(make_stone_tile(true)),
        tile_bedrock: images.add(make_bedrock_tile()),
        tile_wood: images.add(make_wood_tile(false)),
        tile_wood_cracked: images.add(make_wood_tile(true)),
        tile_ladder: images.add(make_ladder_tile()),
        tile_spikes: images.add(make_spikes_tile()),

        rifle: images.add(make_rifle()),
        launcher: images.add(make_launcher()),
        shotgun: images.add(make_shotgun()),
        flamethrower: images.add(make_flamethrower()),
        smg: images.add(make_smg()),
        macbrover: images.add(make_macbrover()),
        katana: images.add(make_katana()),
        dredd: images.add(make_dredd()),
        bib: images.add(make_bib()),
        snake: images.add(make_snake()),
        brominator: images.add(make_brominator()),
        robocop: images.add(make_robocop()),
        indy: images.add(make_indy()),
        ash: images.add(make_ash()),
        anderbro: images.add(make_anderbro()),
        boondock: images.add(make_boondock()),
        brochete: images.add(make_brochete()),
        bronan: images.add(make_bronan()),
        brode: images.add(make_brode()),
        dbs7: images.add(make_dbs7()),
        brodator: images.add(make_brodator()),
        brocketeer: images.add(make_brocketeer()),
        broheart: images.add(make_broheart()),
        brofessional: images.add(make_brofessional()),
        broden2: images.add(make_broden2()),
        brolander: images.add(make_brolander()),
        dirtybrory: images.add(make_dirtybrory()),
        tankbro: images.add(make_tankbro()),
        brolee: images.add(make_brolee()),
        xebro: images.add(make_xebro()),
        demolitionbro: images.add(make_demolitionbro()),
        burtbrommer: images.add(make_burtbrommer()),
        sethbrondle: images.add(make_sethbrondle()),
        broffy: images.add(make_broffy()),
        desperabro: images.add(make_desperabro()),
        broneyross: images.add(make_broneyross()),
        leebroxmas: images.add(make_leebroxmas()),
        bronnarjensen: images.add(make_bronnarjensen()),
        brocaesar: images.add(make_brocaesar()),
        broctordeath: images.add(make_broctordeath()),
        tollbroad: images.add(make_tollbroad()),
        trentbroser: images.add(make_trentbroser()),
        rc_car: images.add(make_rc_car()),
        tile_ice: images.add(make_ice_tile()),
        chakram: images.add(make_chakram()),
        falling_tank: images.add(make_falling_tank()),
        ripbro: images.add(make_ripbro()),
        timebro: images.add(make_timebro()),
        broniversal: images.add(make_broniversal()),
        broddock: images.add(make_broddock()),
        cherry: images.add(make_cherry()),
        bromax: images.add(make_bromax()),

        enemy_grunt: images.add(make_enemy_grunt()),
        enemy_bomber: images.add(make_enemy_bomber()),
        enemy_heavy: images.add(make_enemy_heavy()),
        alert_icon: images.add(make_alert_icon()),

        barrel: images.add(make_barrel(false)),
        barrel_lit: images.add(make_barrel(true)),
        cage_closed: images.add(make_cage(false)),
        cage_broken: images.add(make_cage(true)),
        flag_down: images.add(make_flag(false)),
        flag_up: images.add(make_flag(true)),
        helicopter: images.add(make_helicopter()),
        rotor: images.add(make_rotor()),
        rope_ladder: images.add(make_rope_ladder()),

        bullet: images.add(make_bullet([255, 238, 120, 255], [255, 165, 35, 255])),
        enemy_bullet: images.add(make_bullet([255, 110, 90, 255], [220, 35, 35, 255])),
        rocket: images.add(make_rocket()),
        grenade: images.add(make_grenade()),
        fire_grenade: images.add(make_fire_grenade()),
        flame: images.add(make_flame()),
        flashbang: images.add(make_flashbang()),
        tnt: images.add(make_tnt()),
        turkey: images.add(make_turkey()),
        knife: images.add(make_knife()),
        machete: images.add(make_machete()),
        bomerang: images.add(make_bomerang()),
        shockwave: images.add(make_shockwave()),
        beacon: images.add(make_beacon()),
        slash: images.add(make_slash()),
        muzzle_flash: images.add(make_muzzle_flash()),
        explosion_core: images.add(make_explosion_core()),
        particle_square: images.add(make_particle_square()),

        bg_sky: images.add(make_bg_sky()),
        bg_mountains: images.add(make_bg_mountains()),
        bg_trees: images.add(make_bg_trees()),
    }
}

fn make_dirt_tile(grass_top: bool, cracked: bool) -> Image {
    let mut c = Canvas::new(16, 16);
    let base = [115, 59, 57, 255];
    let shadow = [82, 44, 54, 255];
    let lit = [151, 78, 60, 255];
    c.rect(0, 0, 16, 16, base);
    for (x, y, w) in [
        (0, 2, 4),
        (7, 1, 6),
        (4, 6, 4),
        (12, 7, 3),
        (0, 10, 3),
        (7, 12, 5),
    ] {
        c.rect(x, y, w, 2, shadow);
        c.rect(x + 1, y + 2, w - 2, 1, shadow);
        c.rect(x + 1, y - 1, w - 1, 1, lit);
    }
    c.rect(8, 6, 2, 1, [199, 115, 75, 255]);
    c.set(4, 12, [199, 115, 75, 255]);
    c.rect(0, 15, 16, 1, [62, 35, 50, 255]);
    if grass_top {
        let leaf = [82, 159, 69, 255];
        let moss = [36, 97, 72, 255];
        c.rect(0, 0, 16, 3, leaf);
        c.rect(0, 0, 16, 1, [207, 238, 92, 255]);
        for (x, length) in [1, 2, 3, 2, 1, 1, 2, 4, 3, 2, 1, 2, 1, 2, 3, 2]
            .into_iter()
            .enumerate()
        {
            c.rect(x, 2, 1, length + 2, shadow);
            c.rect(x, 2, 1, length + 1, moss);
            c.rect(x, 1, 1, length, leaf);
            if length > 1 {
                c.set(x, 1, [149, 204, 67, 255]);
            }
        }
    }

    if cracked {
        draw_cracks(&mut c, [35, 18, 12, 255]);
    }
    c.into_image()
}

fn make_stone_tile(cracked: bool) -> Image {
    let mut c = Canvas::new(16, 16);
    let mid = [112, 122, 134, 255];
    let hi = [148, 158, 170, 255];
    let lo = [76, 84, 96, 255];
    let mortar = [52, 58, 68, 255];

    c.rect(0, 0, 16, 16, mid);
    // Brick / concrete block lines
    c.rect(0, 0, 16, 1, hi);
    c.rect(0, 7, 16, 1, mortar);
    c.rect(0, 15, 16, 1, mortar);
    c.rect(7, 0, 1, 8, mortar);
    c.rect(15, 8, 1, 8, mortar);
    c.rect(0, 8, 16, 1, hi);
    // Rivets & surface wear
    c.set(2, 2, lo);
    c.set(12, 3, lo);
    c.set(4, 11, lo);
    c.set(10, 12, lo);
    c.set(9, 2, hi);
    c.set(1, 10, hi);

    if cracked {
        draw_cracks(&mut c, [28, 32, 38, 255]);
    }
    c.into_image()
}

fn make_bedrock_tile() -> Image {
    let mut c = Canvas::new(16, 16);
    c.rect(0, 0, 16, 16, [38, 42, 52, 255]);
    for y in 0..16 {
        for x in 0..16 {
            if (x + y) % 4 == 0 {
                c.set(x, y, [56, 62, 76, 255]);
            } else if (x * 3 + y * 5) % 7 == 0 {
                c.set(x, y, [24, 26, 34, 255]);
            }
        }
    }
    c.rect(0, 0, 16, 1, [74, 82, 98, 255]);
    c.into_image()
}

fn make_wood_tile(cracked: bool) -> Image {
    let mut c = Canvas::new(16, 16);
    let base = [164, 106, 52, 255];
    let hi = [196, 134, 72, 255];
    let dark = [110, 66, 30, 255];
    let nail = [60, 64, 72, 255];

    c.rect(0, 0, 16, 16, base);
    c.rect(0, 0, 16, 2, hi);
    c.rect(0, 5, 16, 1, dark);
    c.rect(0, 10, 16, 1, dark);
    c.rect(0, 15, 16, 1, dark);
    // Cross brace & nails
    for i in 1..15 {
        c.rect(i, 14 - i, 1, 3, dark);
        c.rect(i, 14 - i, 1, 2, hi);
    }
    c.rect(0, 0, 1, 16, dark);
    c.rect(15, 0, 1, 16, dark);
    c.set(2, 2, nail);
    c.set(13, 2, nail);
    c.set(2, 12, nail);
    c.set(13, 12, nail);

    if cracked {
        draw_cracks(&mut c, [54, 28, 12, 255]);
    }
    c.into_image()
}

fn draw_cracks(c: &mut Canvas, col: [u8; 4]) {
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
        c.set(x, y, col);
    }
}

fn make_ladder_tile() -> Image {
    let mut c = Canvas::new(16, 16);
    let rail = [172, 103, 55, 255];
    let rail_hi = [250, 188, 90, 255];
    let rung = [241, 161, 67, 255];
    let shadow = [59, 38, 48, 255];

    // Left & right rails
    c.rect(2, 0, 2, 16, rail);
    c.rect(2, 0, 1, 16, rail_hi);
    c.rect(12, 0, 2, 16, rail);
    c.rect(12, 0, 1, 16, rail_hi);

    // 4 horizontal rungs
    for &ry in &[2, 6, 10, 14] {
        c.rect(4, ry, 8, 1, rung);
        c.rect(4, ry + 1, 8, 1, shadow);
    }
    c.into_image()
}

fn make_spikes_tile() -> Image {
    let mut c = Canvas::new(16, 16);
    let metal = [184, 194, 208, 255];
    let bright = [235, 242, 250, 255];
    let dark = [98, 108, 122, 255];
    let tip = [220, 48, 48, 255];

    // 3 sharp metallic spikes anchored at bottom
    for &cx in &[2usize, 8, 13] {
        for h in 0..10 {
            let y = 15 - h;
            let half_w = (9 - h) / 4;
            let x0 = cx.saturating_sub(half_w);
            let x1 = (cx + half_w).min(15);
            for x in x0..=x1 {
                let col = if h >= 8 {
                    tip
                } else if x == x0 {
                    bright
                } else if x == x1 {
                    dark
                } else {
                    metal
                };
                c.set(x, y, col);
            }
        }
    }
    c.rect(0, 14, 16, 2, dark);
    c.into_image()
}

// A one-pixel margin under the boots aligns each pose with its 14-pixel hitbox.
fn fighter(rows: [&str; 15]) -> Image {
    let mut c = Canvas::new(16, 16);
    c.draw_ascii(
        &rows,
        &[
            ('#', [22, 18, 38, 255]),
            ('s', [255, 206, 147, 255]),
            ('d', [179, 96, 73, 255]),
            ('g', [51, 53, 78, 255]),
            ('m', [105, 117, 145, 255]),
            ('l', [180, 203, 206, 255]),
            ('w', [255, 248, 212, 255]),
            ('y', [255, 211, 59, 255]),
            ('o', [255, 129, 36, 255]),
            ('r', [244, 48, 62, 255]),
            ('b', [141, 38, 66, 255]),
            ('c', [92, 250, 234, 255]),
            ('t', [22, 154, 174, 255]),
            ('p', [119, 75, 186, 255]),
            ('v', [197, 149, 255, 255]),
        ],
    );
    c.into_image()
}

fn make_rifle() -> Image {
    fighter([
        ".....######.....",
        "....#wcccct#....",
        "...#ccttttt##...",
        "...#tt######c#..",
        "...#t#sds#w##...",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#mggggg#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_launcher() -> Image {
    fighter([
        "....######......",
        "...#wwwwlll#....",
        "..#wlpppplll#...",
        "..#lm##ccwc#....",
        "..#mp#ttccc#....",
        "##.##pp#######..",
        "#m###vl#llll#r#.",
        "#lggmggmgggy#or#",
        "#g###psd###o#r#.",
        "##.#pvdd#s####..",
        "..#mpplll#g#....",
        "...#pg###pp#....",
        "...#gg#.#gg#....",
        "..#ggm#.#ggm#...",
        "..#####.#####...",
    ])
}

fn make_shotgun() -> Image {
    fighter([
        "....##..##......",
        "..##yo##yo#.....",
        "...#yooooor#....",
        "..#oorrrrrr#....",
        "..#rr#ssss##....",
        "..#rb#ds#w#.....",
        "...##dddds##....",
        "..#yo####wwww##.",
        "..#or#bm#ggggg#.",
        "..#rsd##oooo##..",
        "...#d#oyo#ds#...",
        "...#m#####g#....",
        "..#gg#..#mg#....",
        "..#ggm#.#ggm#...",
        "..#####.#####...",
    ])
}

fn make_flamethrower() -> Image {
    fighter([
        "....######......",
        "...#oooyoo#.....",
        "..#oooyooo#.....",
        "..#ww##ccwc#....",
        "..#or#ssssw#....",
        "##.##dsddss##...",
        "#m#ooy#oooo##.#.",
        "#lggod#yyoywmmr#",
        "#g##pddd#oo#w#g#",
        "##.#pvdd#s####..",
        "..#mpplll#g#....",
        "...#pg###pp#....",
        "...#gg#.#gg#....",
        "..#ggm#.#ggm#...",
        "..#####.#####...",
    ])
}

fn make_smg() -> Image {
    fighter([
        "....######......",
        "...#wwcccct#....",
        "...#ccttttt##...",
        "...#tt######c#..",
        "...#t#sds#w##...",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#mgmmmm#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_flashbang() -> Image {
    let mut c = Canvas::new(8, 8);
    c.rect(2, 2, 4, 5, [148, 156, 168, 255]); // Steel body
    c.rect(2, 4, 4, 1, [64, 132, 220, 255]); // Blue band
    c.rect(3, 1, 2, 1, [220, 226, 234, 255]); // Spool cap
    c.rect(2, 6, 4, 1, [70, 76, 88, 255]);
    c.into_image()
}

fn make_macbrover() -> Image {
    fighter([
        "....######......",
        "...#ggoool#.....",
        "..#googggo#.....",
        "..#ww##ccwc#....",
        "..#ob#ssssw#....",
        "##.##dsddss##...",
        "#yy#oyyoo##...#.",
        "#oy##cc#llllmwm#",
        "..#ctsd#mggggg#.",
        "...#ttd##g#sd##.",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_tnt() -> Image {
    let mut c = Canvas::new(8, 10);
    c.rect(2, 3, 4, 6, [196, 52, 44, 255]); // Red stick
    c.rect(2, 5, 4, 1, [232, 214, 160, 255]); // Paper band
    c.rect(3, 1, 2, 2, [226, 214, 178, 255]); // Fuse
    c.set(3, 0, [255, 200, 80, 255]); // Spark tip
    c.into_image()
}

fn make_turkey() -> Image {
    let mut c = Canvas::new(12, 10);
    c.rect(2, 3, 8, 5, [236, 214, 178, 255]); // Body
    c.rect(3, 2, 4, 2, [214, 186, 148, 255]); // Head
    c.set(4, 2, [24, 24, 28, 255]); // Eye
    c.rect(8, 5, 2, 1, [226, 92, 70, 255]); // Snood
    c.rect(1, 6, 2, 2, [242, 120, 60, 255]); // Tail fan
    c.rect(4, 8, 1, 2, [255, 196, 50, 255]); // Legs
    c.rect(7, 8, 1, 2, [255, 196, 50, 255]);
    c.into_image()
}

fn make_katana() -> Image {
    fighter([
        "....######......",
        "...#wwcccct#....",
        "...#ccttttt##...",
        "...#tt######c#..",
        "...#t#sds#l##...",
        "..###ddssssl#...",
        ".#pp#oppoo##.#l.",
        "#po##cc#lllllml#",
        ".#.#ctsd#mggggg#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_bomerang() -> Image {
    let mut c = Canvas::new(10, 6);
    c.rect(2, 0, 6, 2, [255, 196, 50, 255]); // Top wing
    c.rect(2, 4, 6, 2, [216, 158, 40, 255]); // Bottom wing
    c.rect(4, 2, 2, 2, [160, 112, 34, 255]); // Joint
    c.set(2, 2, [216, 158, 40, 255]);
    c.set(7, 2, [216, 158, 40, 255]);
    c.into_image()
}

fn make_machete() -> Image {
    let mut c = Canvas::new(10, 4);
    c.rect(0, 1, 7, 2, [196, 202, 214, 255]); // Blade
    c.rect(2, 0, 5, 1, [170, 176, 190, 255]); // Top edge
    c.rect(7, 1, 3, 2, [70, 52, 36, 255]); // Grip
    c.into_image()
}

fn make_shockwave() -> Image {
    let mut c = Canvas::new(20, 12);
    c.rect(0, 4, 20, 4, [255, 190, 56, 235]); // Dust band
    c.rect(2, 2, 5, 8, [242, 92, 28, 220]); // Rising front
    c.rect(13, 2, 5, 8, [242, 92, 28, 220]);
    c.rect(0, 3, 20, 2, [255, 236, 120, 240]);
    c.into_image()
}

fn make_knife() -> Image {
    let mut c = Canvas::new(10, 4);
    c.rect(0, 1, 6, 2, [226, 230, 238, 255]); // Blade
    c.rect(6, 1, 3, 2, [60, 52, 40, 255]); // Grip
    c.set(9, 1, [140, 148, 160, 255]); // Pommel
    c.into_image()
}

fn make_dredd() -> Image {
    fighter([
        "....######......",
        "...#ggggggg#....",
        "..#ggggggggg#...",
        "..#gyy####yy#...",
        "..#gg#sds#w#....",
        "..###ddssss##...",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#mggggg#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_bib() -> Image {
    fighter([
        "....######......",
        "...#ww###ss#....",
        "...#ss#wwws#....",
        "...#ss#####c#...",
        "...#ss#sds#w#...",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m####w#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_snake() -> Image {
    fighter([
        "....######......",
        "...#wwsssdd#....",
        "...#dsssssdd#...",
        "...#dd#####c#...",
        "...#dd#sds#w#...",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#mmmm#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brominator() -> Image {
    fighter([
        "....######......",
        "...#ddddddd#....",
        "..#ddwwwwwdd#...",
        "..#dl##ccwc#....",
        "..#dd#sds#w#....",
        "##.##ddssss#....",
        "#m##dddddd###.#.",
        "#lggddgggggy#or#",
        "#g###dsd###o#r#.",
        "##.#pvdd#s####..",
        "..#mpplll#g#....",
        "...#pg###pp#....",
        "...#gg#.#gg#....",
        "..#ggm#.#ggm#...",
        "..#####.#####...",
    ])
}

fn make_robocop() -> Image {
    fighter([
        "....######......",
        "...#mmmmmmm#....",
        "..#mmwwwwwmm#...",
        "..#mw#mmmm#m#...",
        "..#mm#sds#w#....",
        "##.##mmmmmm##...",
        "#m##mmmmmm##.#m.",
        "#lmmmmgglmmmmmm#",
        "#g###msd###mmmm#",
        "##.#mvdd#s####..",
        "..#mpplll#g#....",
        "...#pg###pp#....",
        "...#gg#.#gg#....",
        "..#ggm#.#ggm#...",
        "..#####.#####...",
    ])
}

fn make_indy() -> Image {
    fighter([
        "....######......",
        "...#bbwwwbb#....",
        "...#bb###ss#....",
        "...#bbsds##.....",
        "...#b#dssw#.....",
        "..###ddssss#....",
        ".#oo#oyyoo###.#.",
        "#so##cl#llllm##.",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_ash() -> Image {
    fighter([
        "....######......",
        "...#wwdddww#....",
        "...#wd###ss#....",
        "...#ww#sds#.....",
        "...#ww#dssw#....",
        "..###ddssss#....",
        ".#ww#oyyoo###.#.",
        "#wo##cc#llllm##.",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_anderbro() -> Image {
    fighter([
        "....######......",
        "...#wwsssww#....",
        "...#ww#wwsw#....",
        "...#ww#####c#...",
        "...#ww#sds#.....",
        "..###ddssss#....",
        ".#ww#oyyoo###.#.",
        "#wo##cc#lllllm##",
        ".#.#ctsd#m#mmmm#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_boondock() -> Image {
    fighter([
        "....######......",
        "...#ww###ss#....",
        "...#ss#wwws#....",
        "...#ss#####c#...",
        "...#ss#sds#.....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#mmmm#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brochete() -> Image {
    fighter([
        "....######......",
        "...#rrwwwrr#....",
        "...#rr#wwsr#....",
        "...#rr#####c#...",
        "...#rr#sds#.....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#mggggg#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_ripbro() -> Image {
    fighter([
        "....######......",
        "...#wwdddww#....",
        "...#wd###ss#....",
        "...#ww#sds#.....",
        "...#ww#dssw#....",
        "..###ddssss#....",
        ".#ww#oyyoo###.#.",
        "#wo##cc#llllm##.",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_timebro() -> Image {
    fighter([
        "....######......",
        "...#llmmmml#....",
        "..#lm#www#ml#...",
        "..#lm#####c#....",
        "..#lm#sds#l#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_broniversal() -> Image {
    fighter([
        "....######......",
        "...#ddwwwwdd#...",
        "..#ddw###ssd#...",
        "..#dd#sds#w#....",
        "..#dd#dssw#.....",
        "..###ddssss#....",
        ".#mm#oyyoo###.#.",
        "#mo##cc#lllllm##",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_broddock() -> Image {
    fighter([
        "....######......",
        "...#ggwwwgg#....",
        "..#gg#ccc#gg#...",
        "..#gg#sds#gg#...",
        "..#gg#dssw#.....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_cherry() -> Image {
    fighter([
        "....######......",
        "...#rrwwwrr#....",
        "...#rr#wwsr#....",
        "...#rr#####c#...",
        "...#rr#sds#.....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllmm#",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggm#.#ggm#...",
        "..#####..#####..",
    ])
}

fn make_bromax() -> Image {
    fighter([
        "....######......",
        "...#wwsssdd#....",
        "..#wwdsssdd#....",
        "..#dd#####c#....",
        "..#dd#sds#w#....",
        "##.##ddssss#....",
        "#l##dddddd###.#.",
        "#lggddgggggy#or#",
        "#g###dsd###o#r#.",
        "##.#pvdd#s####..",
        "..#mpplll#g#....",
        "...#pg###pp#....",
        "...#gg#.#gg#....",
        "..#ggm#.#ggm#...",
        "..#####.#####...",
    ])
}

fn make_bronan() -> Image {
    fighter([
        "....######......",
        "...#wwsssdd#....",
        "..#wwdsssdd#....",
        "..#dd#####c#....",
        "..#dd#sds#w#....",
        "##.##ddssss#....",
        "#m##dddddd###.#.",
        "#lggddgggggy#or#",
        "#g###dsd###o#r#.",
        "##.#pvdd#s####..",
        "..#mpplll#g#....",
        "...#pg###pp#....",
        "...#gg#.#gg#....",
        "..#ggm#.#ggm#...",
        "..#####.#####...",
    ])
}

fn make_brode() -> Image {
    fighter([
        "....######......",
        "...#wwyyyww#....",
        "...#wy###sw#....",
        "...#ww#sds#.....",
        "...#ww#dssw#....",
        "..###ddssss#....",
        ".#ww#oyyoo###.#.",
        "#wo##cc#llllm##.",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_dbs7() -> Image {
    fighter([
        "....######......",
        "...#ddwwwss#....",
        "...#dd#wwws#....",
        "...#dd#####c#...",
        "...#dd#sds#.....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#mmmm#",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brodator() -> Image {
    fighter([
        "....######......",
        "...#mmmmmmm#....",
        "..#mm#www#mm#...",
        "..#mm#sds#m#....",
        "..#mm#dssw#.....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brocketeer() -> Image {
    fighter([
        "....######......",
        "...#bbwwwbb#....",
        "...#bb#wwwb#....",
        "...#bb#sds#.....",
        "...#bb#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllmm#",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggm#.#ggm#...",
        "..#####..#####..",
    ])
}

fn make_broheart() -> Image {
    fighter([
        "....######......",
        "...#wwsssww#....",
        "..#wwd###ssd#...",
        "..#ww#sds#w#....",
        "..#ww#dssw#.....",
        "..###ddssss#....",
        ".#ww#oyyoo###.#.",
        "#wo##cc#lllllm##",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brofessional() -> Image {
    fighter([
        "....######......",
        "...#bbwwwbb#....",
        "...#bb#wwws#....",
        "...#bb#sds#.....",
        "...#bb#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_broden2() -> Image {
    fighter([
        "....######......",
        "...#ccwwwcc#....",
        "...#cc#wwws#....",
        "...#cc#sds#.....",
        "...#cc#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##cc#lllllm##",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brolander() -> Image {
    fighter([
        "....######......",
        "...#yywwwyy#....",
        "...#yy#wwws#....",
        "...#yy#sds#.....",
        "...#yy#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##vv#lllllm##",
        ".#.#vtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#rryr#g##...",
        "...#tm####r#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_dirtybrory() -> Image {
    fighter([
        "....######......",
        "...#ddwwwdd#....",
        "...#dd#wwws#....",
        "...#dd#sds#.....",
        "...#dd#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##dd#lllllm##",
        ".#.#dtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_tankbro() -> Image {
    fighter([
        "....######......",
        "...#ggwwwgg#....",
        "...#gg#wwws#....",
        "...#gg#sds#.....",
        "...#gg#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##mm#lllllm##",
        ".#.#mtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyy#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brolee() -> Image {
    fighter([
        "....######......",
        "...#ggwwwgg#....",
        "...#gg#wwws#....",
        "...#gg#sds#.....",
        "...#gg#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##yy#lllllm##",
        ".#.#ytsd#m#gg##.",
        "...#yyd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#ty#..#yy#...",
        "..#yyy#..#yym#..",
        "..#####..#####..",
    ])
}

fn make_xebro() -> Image {
    fighter([
        "....######......",
        "...#ppwwwpp#....",
        "...#pp#wwws#....",
        "...#pp#sds#.....",
        "...#pp#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##vv#lllllm##",
        ".#.#vtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_chakram() -> Image {
    fighter([
        "................",
        "....######......",
        "..##mmmmmm##....",
        ".#mmwwmmwwmm#...",
        ".#m#......#m#...",
        "#mm#..yy..#mm#..",
        "#mw#..yy..#wm#..",
        "#mw#..yy..#wm#..",
        "#mm#..yy..#mm#..",
        ".#m#......#m#...",
        ".#mmwwmmwwmm#...",
        "..##mmmmmm##....",
        "....######......",
        "................",
        "................",
    ])
}

fn make_falling_tank() -> Image {
    fighter([
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
        "................",
        "....#######.....",
        "...#mmmmmml#....",
        "...#m#ggg#l#....",
        "..##mgggggm##...",
        ".#mmmmmmmmmmm#..",
        "#mllmllmllmllm#.",
        ".#############..",
        "................",
    ])
}

fn make_demolitionbro() -> Image {
    fighter([
        "....######......",
        "...#yywwwyy#....",
        "...#yy#wwws#....",
        "...#yy#sds#.....",
        "...#yy#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##rr#lllllm##",
        ".#.#rtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_burtbrommer() -> Image {
    fighter([
        "....######......",
        "...#ddwwwdd#....",
        "...#dd#wwws#....",
        "...#dd#sds#.....",
        "...#dd#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##gg#lllllm##",
        ".#.#gtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_sethbrondle() -> Image {
    fighter([
        "....######......",
        "...#ggwwwgg#....",
        "...#gg#wwws#....",
        "...#gg#sds#.....",
        "...#gg#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##tt#lllllm##",
        ".#.#ttsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_broffy() -> Image {
    fighter([
        "....######......",
        "...#yywwwyy#....",
        "...#yy#wwws#....",
        "...#yy#sds#.....",
        "...#yy#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##pp#lllllm##",
        ".#.#ptsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_desperabro() -> Image {
    fighter([
        "....######......",
        "...#ggwwwgg#....",
        "...#gg#wwws#....",
        "...#gg#sds#.....",
        "...#gg#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##gg#lllllm##",
        ".#.#gtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyy#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_broneyross() -> Image {
    fighter([
        "....######......",
        "...#ddwwwdd#....",
        "...#dd#wwws#....",
        "...#dd#sds#.....",
        "...#dd#dssw#....",
        "..###ddssss#....",
        ".#yy#oyyoo###.#.",
        "#yo##mm#lllllm##",
        ".#.#mtsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_leebroxmas() -> Image {
    fighter([
        "....######......",
        "...#ggggggg#....",
        "...#gg#sssd#....",
        "...#gg#sds#.....",
        "...#gg#dsss#....",
        "..###ddssss#....",
        ".#mm#ggggg###w#.",
        "#gg##ll#lllwww##",
        ".#.#glsd#m#ll##.",
        "...#ggd##g#sd###",
        "....#gglg#g##...",
        "...#gm####g#....",
        "...#gg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_bronnarjensen() -> Image {
    fighter([
        "...########.....",
        "..#yyyyyyyy#....",
        "...#yy#sssw#....",
        "...#yy#sds#.....",
        "...#rr#dsss#....",
        "..###rrssss#....",
        ".#oo#rrrrr###.#.",
        "#ro##gg#lllooy##",
        ".#.#grsd#m#gg##.",
        "...#ggd##g#sd###",
        "....#ggyg#g##...",
        "...#gm####g#....",
        "...#gg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_brocaesar() -> Image {
    fighter([
        "....######......",
        "...#ddddddd#....",
        "...#dd#dddd#....",
        "...#dd#dwd#.....",
        "...#dd#dddd#....",
        "..###rrdddd#....",
        ".#yy#rrrrr###m#.",
        "#ry##mm#llllll##",
        ".#.#mdsd#m#mm##.",
        "...#ggd##g#dd###",
        "....#ggyg#g##...",
        "...#gm####g#....",
        "...#gg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_broctordeath() -> Image {
    fighter([
        "....######......",
        "...#bbbbbbb#....",
        "...#bb#gwgw#....",
        "...#bb#sds#.....",
        "...#bb#dsss#....",
        "..###ggssss#....",
        ".#rr#ggggg###c#.",
        "#br##bb#lllccw##",
        ".#.#bgsd#m#ll##.",
        "...#bbd##g#sd###",
        "....#ggrg#g##...",
        "...#bm####b#....",
        "...#bg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_tollbroad() -> Image {
    fighter([
        "....######......",
        "...#dddddd#.....",
        "...#dd#sssd#....",
        "...#dd#sds#.....",
        "...#dd#dsss#....",
        "..###ttssss#....",
        ".#oo#ttttt###y#.",
        "#yo##tt#lllloo##",
        ".#.#ttsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggog#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_trentbroser() -> Image {
    fighter([
        "....######......",
        "...#ddddddd#....",
        "...#dd#gggg#....",
        "...#dd#sds#.....",
        "...#dd#dsss#....",
        "..###ppssss#....",
        ".#mm#ppppp###.#.",
        "#pm##gg#lllllm##",
        ".#.#gpsd#m#gg##.",
        "...#ppd##g#sd###",
        "....#ggmg#g##...",
        "...#pm####p#....",
        "...#pg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_rc_car() -> Image {
    let mut c = Canvas::new(12, 8);
    let dark = [22, 18, 38, 255];
    let body = [244, 48, 62, 255];
    let payload = [255, 211, 59, 255];
    let steel = [180, 203, 206, 255];
    // Whip antenna
    c.rect(2, 0, 1, 3, steel);
    c.set(2, 0, payload);
    // Explosive payload strapped to the roof
    c.rect(4, 1, 4, 2, payload);
    c.rect(5, 1, 2, 1, body);
    // Chassis
    c.rect(1, 3, 10, 3, body);
    c.rect(8, 3, 2, 1, steel);
    // Wheels
    c.rect(2, 5, 3, 3, dark);
    c.rect(7, 5, 3, 3, dark);
    c.set(3, 6, steel);
    c.set(8, 6, steel);
    c.into_image()
}

fn make_ice_tile() -> Image {
    let mut c = Canvas::new(16, 16);
    let base = [168, 214, 240, 255];
    let lit = [222, 242, 252, 255];
    let shade = [110, 165, 205, 255];
    let edge = [74, 124, 168, 255];
    c.rect(0, 0, 16, 16, base);
    c.rect(0, 0, 16, 2, lit);
    c.rect(0, 15, 16, 1, edge);
    for (x, y, w) in [(2, 4, 5), (9, 6, 4), (1, 10, 4), (8, 12, 5)] {
        c.rect(x, y, w, 1, shade);
    }
    c.set(12, 3, lit);
    c.set(5, 8, lit);
    c.into_image()
}

fn make_enemy_grunt() -> Image {
    fighter([
        "....######......",
        "...#wwdddww#....",
        "...#wd###ss#....",
        "...#ww#sds#.....",
        "...#ww#dssw#....",
        "..###ddssss#....",
        ".#ww#oyyoo###.#.",
        "#wo##cc#llllm##.",
        ".#.#ctsd#m#gg##.",
        "...#ttd##g#sd###",
        "....#ggyg#g##...",
        "...#tm####t#....",
        "...#tg#..#gg#...",
        "..#ggg#..#ggm#..",
        "..#####..#####..",
    ])
}

fn make_enemy_bomber() -> Image {
    fighter([
        "...o..y.........",
        "....yyo.........",
        "...o.#..####....",
        "...####ggggg#...",
        "..#rrr#gg####...",
        "..#ror#g#w#w#...",
        "..#rbr##gr##....",
        "..#ggg#mrbr##...",
        "..#ror#ggg#gm#..",
        "..#brb#ggg###...",
        "...###mgg#......",
        "..##gg##gg#.....",
        ".#ggg#..#gg#....",
        ".#gg#....#gm#...",
        ".####....####...",
    ])
}

fn make_enemy_heavy() -> Image {
    fighter([
        "....#######.....",
        "...#llmmmmm#....",
        "..#mmggggggg#...",
        "..#mg##rrrrr#...",
        ".#####gggm##....",
        "#lrrrm#ggmg##...",
        "#mrrbg#######.#.",
        "#gggg#mlmmmmml##",
        ".#mmg#ggggggggg#",
        ".#gg##gmmmmmml##",
        "..##yo#gg#######",
        "..#mgg####mg#...",
        "..#ggg#..#gg#...",
        ".#gmmm#..#gmm#..",
        ".######..#####..",
    ])
}

fn make_alert_icon() -> Image {
    let mut c = Canvas::new(8, 12);
    let yellow = [255, 232, 54, 255];
    let border = [180, 32, 24, 255];
    c.rect(2, 0, 4, 8, border);
    c.rect(3, 1, 2, 6, yellow);
    c.rect(2, 9, 4, 3, border);
    c.rect(3, 10, 2, 1, yellow);
    c.into_image()
}

fn make_barrel(lit: bool) -> Image {
    let mut c = Canvas::new(16, 16);
    let red = if lit {
        [255, 118, 48, 255]
    } else {
        [208, 36, 36, 255]
    };
    let red_hi = if lit {
        [255, 210, 96, 255]
    } else {
        [244, 72, 62, 255]
    };
    let red_lo = [138, 20, 24, 255];
    let rim = [31, 24, 44, 255];
    let yellow = [250, 212, 44, 255];

    c.rect(2, 0, 12, 15, rim);
    c.rect(3, 1, 10, 14, red);
    c.rect(4, 1, 2, 14, red_hi);
    c.rect(11, 1, 2, 14, red_lo);
    for y in [1, 12] {
        c.rect(2, y, 12, 2, rim);
        c.rect(3, y, 10, 1, [119, 105, 117, 255]);
        c.rect(4, y, 2, 1, [237, 205, 165, 255]);
    }
    for y in 4i32..=10 {
        let half = 3 - (7 - y).unsigned_abs() as usize;
        c.rect(7 - half, y as usize, 2 + half * 2, 1, yellow);
    }
    c.rect(7, 5, 2, 3, rim);
    c.rect(7, 9, 2, 1, rim);
    c.into_image()
}

fn make_cage(broken: bool) -> Image {
    let mut c = Canvas::new(18, 18);
    let iron = [126, 136, 150, 255];
    let iron_dark = [68, 76, 88, 255];
    let bro_skin = [236, 186, 142, 255];
    let bro_band = [80, 246, 218, 255];
    let bro_shirt = [20, 167, 174, 255];

    if broken {
        // Shattered base & bent bars
        c.rect(0, 15, 18, 3, iron_dark);
        c.rect(1, 11, 2, 4, iron);
        c.rect(15, 10, 2, 5, iron);
        c.rect(5, 13, 2, 2, iron);
        c.rect(11, 14, 3, 1, iron);
        return c.into_image();
    }

    c.rect(0, 0, 18, 18, [27, 24, 51, 218]);
    // Trapped Bro silhouette inside
    c.rect(6, 4, 6, 2, bro_band);
    c.rect(6, 6, 6, 4, bro_skin);
    c.set(7, 7, [24, 24, 28, 255]);
    c.set(10, 7, [24, 24, 28, 255]);
    c.rect(5, 10, 8, 5, bro_shirt);

    // Cage frame & vertical bars
    c.rect(0, 0, 18, 2, iron_dark);
    c.rect(1, 0, 16, 1, [247, 185, 73, 255]);
    c.rect(0, 16, 18, 2, iron_dark);
    c.rect(1, 16, 16, 1, [247, 185, 73, 255]);
    for &bx in &[0usize, 4, 8, 12, 16] {
        c.rect(bx, 1, 2, 15, iron);
        c.rect(bx + 1, 1, 1, 15, iron_dark);
    }
    c.rect(3, 9, 3, 2, bro_skin);
    c.rect(12, 9, 3, 2, bro_skin);
    c.into_image()
}

fn make_flag(raised: bool) -> Image {
    let mut c = Canvas::new(16, 24);
    let dark = [37, 27, 49, 255];
    let gold = [255, 202, 69, 255];
    c.rect(0, 21, 8, 3, dark);
    c.rect(1, 21, 6, 1, [140, 162, 162, 255]);
    c.rect(2, 1, 3, 21, dark);
    c.rect(3, 2, 1, 20, [227, 205, 178, 255]);
    c.rect(2, 0, 3, 3, gold);

    let top = if raised { 3 } else { 12 };
    let cloth = if raised {
        [24, 211, 191, 255]
    } else {
        [253, 120, 45, 255]
    };
    for y in 0i32..=8 {
        let w = 7 + (4 - y).unsigned_abs() as usize;
        c.rect(5, top + y as usize, w, 1, dark);
        if (1..8).contains(&y) {
            c.rect(5, top + y as usize, w - 1, 1, cloth);
        }
    }
    let mark = [255, 255, 213, 255];
    c.rect(8, top + 2, 1, 3, mark);
    c.set(8, top + 6, mark);
    if raised {
        c.rect(6, top + 4, 5, 1, mark);
        c.set(8, top + 5, mark);
    }
    c.into_image()
}

fn make_helicopter() -> Image {
    let mut c = Canvas::new(48, 24);
    let dark = [25, 23, 45, 255];
    let body = [35, 108, 121, 255];
    let shade = [40, 60, 82, 255];
    let highlight = [73, 193, 172, 255];
    let gold = [255, 193, 51, 255];
    let glass = [106, 224, 242, 255];
    let shine = [232, 255, 233, 255];

    // Tail boom and stabilizer.
    c.rect(2, 8, 23, 6, dark);
    c.rect(3, 9, 18, 3, body);
    c.rect(3, 9, 18, 1, highlight);
    c.rect(2, 3, 5, 10, dark);
    c.rect(3, 4, 3, 8, body);
    c.rect(3, 4, 3, 2, gold);
    c.rect(9, 9, 2, 4, gold);
    for i in 0..7 {
        c.set(i, 5 + i, shine);
        c.set(i, 11 - i, shine);
    }
    c.rect(2, 7, 3, 3, dark);

    // Fuselage and cockpit.
    c.rect(23, 0, 3, 6, dark);
    c.rect(18, 3, 16, 4, dark);
    c.rect(20, 4, 12, 1, shade);
    c.rect(15, 5, 24, 13, dark);
    c.rect(13, 7, 27, 9, dark);
    c.rect(16, 6, 22, 10, body);
    c.rect(16, 6, 22, 1, highlight);
    for i in 0..8 {
        c.rect(38 + i, 5 + i, 2, 13 - i, dark);
        c.rect(38 + i, 7 + i, 1, 10 - i, body);
        c.rect(38 + i, 6 + i, 1, 1, highlight);
    }
    c.rect(29, 7, 10, 7, dark);
    c.rect(30, 8, 4, 5, glass);
    c.rect(30, 8, 3, 2, shine);
    for i in 0..5 {
        c.rect(35, 8 + i, 4 + i, 1, glass);
        c.set(36 + i, 8 + i, shine);
    }
    c.rect(16, 16, 27, 2, shade);
    c.rect(17, 18, 25, 1, dark);
    c.rect(16, 14, 28, 1, gold);
    c.rect(44, 14, 2, 2, shine);
    c.rect(21, 8, 7, 9, dark);
    c.rect(22, 9, 5, 1, shade);
    c.rect(16, 10, 4, 1, shine);
    c.rect(17, 9, 2, 3, shine);

    // Landing skids.
    c.rect(18, 18, 2, 4, dark);
    c.rect(36, 18, 2, 4, dark);
    c.rect(14, 21, 28, 2, dark);
    c.rect(41, 20, 3, 2, dark);
    c.into_image()
}

fn make_rotor() -> Image {
    let mut c = Canvas::new(48, 4);
    c.rect(0, 1, 48, 2, [28, 31, 57, 245]);
    c.rect(0, 1, 3, 2, [255, 201, 88, 255]);
    c.rect(45, 1, 3, 2, [255, 201, 88, 255]);
    c.rect(20, 0, 8, 4, [52, 58, 66, 255]);
    c.into_image()
}

fn make_rope_ladder() -> Image {
    let mut c = Canvas::new(12, 48);
    let rope = [208, 174, 114, 255];
    let rung = [156, 104, 52, 255];
    c.rect(2, 0, 1, 48, rope);
    c.rect(9, 0, 1, 48, rope);
    for y in (4..46).step_by(7) {
        c.rect(2, y, 8, 2, rung);
    }
    c.into_image()
}

fn make_bullet(core: [u8; 4], glow: [u8; 4]) -> Image {
    let mut c = Canvas::new(8, 4);
    c.rect(0, 1, 7, 2, glow);
    c.rect(2, 1, 5, 2, core);
    c.into_image()
}

fn make_rocket() -> Image {
    let mut c = Canvas::new(12, 6);
    c.rect(0, 1, 3, 4, [255, 160, 40, 255]); // Flame tail
    c.rect(3, 1, 6, 4, [96, 112, 84, 255]); // Body
    c.rect(9, 2, 3, 2, [226, 44, 44, 255]); // Red warhead
    c.rect(3, 0, 2, 1, [60, 68, 76, 255]); // Fins
    c.rect(3, 5, 2, 1, [60, 68, 76, 255]);
    c.into_image()
}

fn make_grenade() -> Image {
    let mut c = Canvas::new(8, 8);
    c.rect(2, 2, 4, 5, [64, 112, 56, 255]);
    c.rect(3, 1, 2, 1, [160, 168, 178, 255]);
    c.set(5, 1, [242, 212, 64, 255]); // Pin
    c.into_image()
}

fn make_fire_grenade() -> Image {
    let mut c = Canvas::new(8, 8);
    c.rect(2, 1, 4, 6, [208, 36, 36, 255]); // Red fuel canister
    c.rect(3, 0, 2, 1, [160, 168, 178, 255]); // Valve
    c.rect(2, 3, 4, 1, [250, 212, 44, 255]); // Warning band
    c.rect(2, 6, 4, 1, [138, 20, 24, 255]);
    c.into_image()
}

fn make_flame() -> Image {
    let mut c = Canvas::new(8, 8);
    c.rect(3, 4, 2, 3, [255, 236, 120, 255]); // Hot core
    c.rect(2, 2, 4, 3, [255, 160, 40, 235]);
    c.rect(1, 1, 6, 2, [242, 92, 28, 200]);
    c.set(1, 4, [255, 190, 56, 220]);
    c.set(6, 4, [255, 190, 56, 220]);
    c.into_image()
}

fn make_beacon() -> Image {
    let mut c = Canvas::new(8, 6);
    c.rect(1, 2, 6, 3, [232, 178, 62, 255]); // Brass puck
    c.rect(1, 2, 6, 1, [255, 214, 96, 255]);
    c.rect(3, 0, 2, 2, [226, 44, 44, 255]); // Signal antenna
    c.into_image()
}

fn make_slash() -> Image {
    let mut c = Canvas::new(18, 18);
    let bright = [255, 255, 255, 240];
    let cyan = [180, 232, 255, 190];
    for y in 1..17 {
        let dy = (y as f32 - 8.5) / 7.5;
        let arc_x = (13.0 - dy * dy * 7.5) as usize;
        for dx in 0..4 {
            let px = arc_x.saturating_sub(dx);
            c.set(px, y, if dx <= 1 { bright } else { cyan });
        }
    }
    c.into_image()
}

fn make_muzzle_flash() -> Image {
    let mut c = Canvas::new(12, 12);
    c.rect(1, 4, 10, 4, [255, 190, 56, 235]);
    c.rect(3, 2, 5, 8, [255, 235, 120, 240]);
    c.rect(2, 5, 5, 2, [255, 255, 240, 255]);
    c.into_image()
}

fn make_explosion_core() -> Image {
    let mut c = Canvas::new(32, 32);
    let center = 15.5_f32;
    for y in 0..32 {
        for x in 0..32 {
            let dx = x as f32 - center;
            let dy = y as f32 - center;
            let d = (dx * dx + dy * dy).sqrt();
            if d < 6.0 {
                c.set(x, y, [255, 255, 230, 255]);
            } else if d < 10.5 {
                c.set(x, y, [255, 210, 62, 245]);
            } else if d < 14.0 {
                c.set(x, y, [242, 92, 28, 220]);
            } else if d < 15.8 {
                c.set(x, y, [120, 36, 24, 150]);
            }
        }
    }
    c.into_image()
}

fn make_particle_square() -> Image {
    let mut c = Canvas::new(4, 4);
    c.rect(0, 0, 4, 4, [255, 255, 255, 255]);
    c.into_image()
}

fn make_bg_sky() -> Image {
    let mut c = Canvas::new(512, 512);
    // Each band is four pixels high. The sun is at world y = 207.
    let stops = [
        (0, [27, 24, 66]),
        (128, [53, 47, 105]),
        (200, [150, 77, 146]),
        (242, [247, 118, 110]),
        (286, [255, 190, 101]),
        (324, [255, 220, 151]),
        (512, [255, 220, 151]),
    ];
    for &[(a, from), (b, to)] in stops.array_windows() {
        for y in (a..b).step_by(4) {
            let channel = |i: usize| ((from[i] * (b - y) + to[i] * (y - a)) / (b - a)) as u8;
            c.rect(0, y, 512, 4, [channel(0), channel(1), channel(2), 255]);
        }
    }

    for i in 0..100 {
        let x = (i * 193 + 61) % 512;
        let y = (i * 71 + i * i) % 205;
        c.set(x, y, [226, 167, 193, 255]);
    }

    // Concentric rings of amber around the disk and thin streaks of haze.
    for (radius, color) in [
        (36, [255, 161, 96, 255]),
        (30, [255, 185, 90, 255]),
        (26, [255, 211, 106, 255]),
        (23, [255, 246, 165, 255]),
    ] {
        for dy in -radius..=radius {
            let dx = ((radius * radius - dy * dy) as f32).sqrt() as usize;
            c.rect(111 - dx, (273 + dy) as usize, 2 * dx + 1, 1, color);
        }
    }
    for (y, w) in [(277, 36), (282, 46), (288, 33), (292, 24)] {
        c.rect(111 - w / 2, y, w, 2, [255, 199, 98, 255]);
    }

    for (x, y, w) in [
        (12, 208, 68),
        (165, 235, 107),
        (295, 182, 63),
        (346, 256, 91),
        (422, 219, 75),
        (20, 267, 55),
        (234, 280, 64),
    ] {
        let top = if y < 225 {
            [136, 74, 139, 255]
        } else {
            [226, 98, 110, 255]
        };
        let glow = if y < 225 {
            [231, 112, 145, 255]
        } else {
            [255, 176, 128, 255]
        };
        c.rect(x + w / 4, y - 6, w / 5, 6, top);
        c.rect(x + w / 8, y - 3, w / 2, 5, top);
        c.rect(x, y, w, 2, top);
        c.rect(x + w / 8, y + 2, w * 3 / 4, 1, glow);
        c.rect(x + w * 2 / 3, y + 5, w / 3, 1, glow);
    }
    for (x, y) in [(8, 253), (18, 248), (25, 255), (303, 227), (313, 224)] {
        let bird = [102, 63, 107, 255];
        c.rect(x, y, 2, 1, bird);
        c.rect(x + 2, y + 1, 2, 1, bird);
        c.rect(x + 4, y, 2, 1, bird);
    }
    c.into_image()
}

fn make_bg_mountains() -> Image {
    let mut c = Canvas::new(512, 256);
    // Each ridge ends at its initial height to join the next strip.
    let distant = [
        (0, 62),
        (42, 30),
        (82, 57),
        (96, 54),
        (130, 77),
        (161, 68),
        (173, 71),
        (218, 26),
        (276, 73),
        (320, 52),
        (354, 75),
        (374, 58),
        (411, 33),
        (443, 48),
        (466, 44),
        (512, 62),
    ];
    let near = [
        (0, 93),
        (45, 80),
        (70, 55),
        (94, 74),
        (127, 88),
        (136, 85),
        (182, 113),
        (225, 83),
        (270, 66),
        (311, 100),
        (359, 85),
        (426, 99),
        (465, 65),
        (489, 81),
        (512, 93),
    ];
    for (peaks, shade, sun) in [
        (&distant[..], [165, 83, 123, 255], [204, 100, 120, 255]),
        (&near[..], [92, 63, 109, 255], [124, 72, 119, 255]),
    ] {
        for edge in peaks.windows(2) {
            let (x0, y0) = edge[0];
            let (x1, y1) = edge[1];
            for x in x0..x1 {
                let top = (y0 * (x1 - x) + y1 * (x - x0)) / (x1 - x0) + (x * 7 / 9 + x / 7) % 3;
                c.rect(x, top, 1, 256 - top, shade);
                if y0 < y1 {
                    c.rect(x, top, 1, (x - x0) / 2 + (x / 3) % 4, sun);
                }
            }
        }
    }

    // A distant communications outpost.
    let silhouette = [73, 54, 95, 255];
    for (x, y) in [(20, 76), (232, 57), (395, 65)] {
        c.rect(x, y, 3, 150, silhouette);
        c.rect(x + 10, y, 3, 150, silhouette);
        for i in 0..150 {
            c.rect(x + 1 + i % 10, y + i, 2, 1, silhouette);
            c.rect(x + 10 - i % 10, y + i, 2, 1, silhouette);
        }
        c.rect(x - 4, y, 21, 3, silhouette);
        c.rect(x - 1, y - 8, 15, 8, silhouette);
        c.rect(x - 3, y - 10, 19, 2, silhouette);
        c.rect(x + 2, y - 6, 9, 2, [249, 149, 115, 255]);
        c.rect(x + 9, y - 23, 1, 15, silhouette);
        c.rect(x + 8, y - 23, 3, 2, [255, 91, 80, 255]);
    }
    c.into_image()
}

fn make_bg_trees() -> Image {
    let mut c = Canvas::new(512, 192);
    let dark = [30, 40, 62, 255];
    let mid = [46, 60, 82, 255];
    // All frequencies complete an integer number of cycles per 512px strip.
    for x in 0..512 {
        let phase = std::f32::consts::TAU * x as f32 / 512.0;
        let top = (61.0 + 14.0 * (phase * 3.0).sin() + 8.0 * (phase * 7.0).sin()
            - 9.0 * (phase * 19.0).cos().abs()
            + 3.0 * (phase * 89.0).sin()) as usize;
        c.rect(x, top, 1, 192 - top, mid);
        c.rect(x, top + 17 + (x / 5) % 3, 1, 192, dark);
    }

    // Curved trunks and drooping fronds. Their silhouette stays behind the platforms.
    for (x, y) in [
        (26, 43),
        (56, 23),
        (127, 45),
        (206, 16),
        (247, 36),
        (308, 25),
        (369, 38),
        (436, 22),
        (460, 45),
    ] {
        for i in 0..88 {
            c.rect(x - 1 + i * i / 640, y + i, 3 + i / 32, 1, dark);
        }
        for direction in [-1, 1] {
            for (len, rise) in [(22, 8), (14, 14), (17, 0), (10, -6)] {
                for i in 0..len {
                    let px = x as i32 + direction * i;
                    let py = y as i32 + i * (i - rise * 2) / len;
                    let width = if i < 2 || i + 2 >= len { 2 } else { 4 + i % 3 };
                    c.rect(px as usize, py as usize, 1, width as usize, dark);
                }
            }
        }
    }
    c.into_image()
}
