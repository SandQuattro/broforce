use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

use crate::assets::animation::{AnimationBank, build_character_frames};
use crate::assets::environment::{
    EnvironmentSprites, generate_environment_sprites, make_tropical_jungle_trees,
    make_tropical_mountains, make_tropical_sky,
};
use crate::assets::vfx::{
    VfxSprites, generate_vfx_sprites, make_glowing_bullet, make_juicy_muzzle_flash,
};

/// Handle bank for all procedurally generated pixel-art textures.
#[derive(Resource, Clone)]
pub struct GameSprites {
    // Stage 1 auto-tiled terrain, backwalls, and jungle/outpost decor
    pub env: EnvironmentSprites,
    // Stage 2 layered explosions, shockwave rings, smoke, decals, and comic bubbles
    pub vfx: VfxSprites,
    // Stage 3 5-frame procedural character animations (48 bros + 3 enemies)
    pub anim: AnimationBank,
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

    // Enemies & Boss
    pub enemy_grunt: Handle<Image>,
    pub enemy_bomber: Handle<Image>,
    pub enemy_heavy: Handle<Image>,
    pub enemy_grenadier: Handle<Image>,
    pub enemy_spotter: Handle<Image>,
    pub enemy_turret: Handle<Image>,
    pub boss_apc_armored: Handle<Image>,
    pub boss_apc_exposed: Handle<Image>,
    pub boss_sky_armored: Handle<Image>,
    pub boss_sky_exposed: Handle<Image>,
    pub boss_telegraph: Handle<Image>,
    pub enemy_grenade: Handle<Image>,

    // Props
    pub barrel: Handle<Image>,
    pub barrel_lit: Handle<Image>,
    pub generator_active: Handle<Image>,
    pub generator_broken: Handle<Image>,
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
    let env = generate_environment_sprites(images);
    let vfx = generate_vfx_sprites(images);

    // Synthesize 5-frame pixel animations for all 48 bros in BroType::ALL slot order
    let bros = [
        build_character_frames(make_rifle(), images),
        build_character_frames(make_launcher(), images),
        build_character_frames(make_flamethrower(), images),
        build_character_frames(make_shotgun(), images),
        build_character_frames(make_smg(), images),
        build_character_frames(make_macbrover(), images),
        build_character_frames(make_katana(), images),
        build_character_frames(make_dredd(), images),
        build_character_frames(make_bib(), images),
        build_character_frames(make_snake(), images),
        build_character_frames(make_brominator(), images),
        build_character_frames(make_robocop(), images),
        build_character_frames(make_indy(), images),
        build_character_frames(make_ash(), images),
        build_character_frames(make_anderbro(), images),
        build_character_frames(make_boondock(), images),
        build_character_frames(make_brochete(), images),
        build_character_frames(make_bronan(), images),
        build_character_frames(make_ripbro(), images),
        build_character_frames(make_timebro(), images),
        build_character_frames(make_broniversal(), images),
        build_character_frames(make_broddock(), images),
        build_character_frames(make_cherry(), images),
        build_character_frames(make_bromax(), images),
        build_character_frames(make_brode(), images),
        build_character_frames(make_dbs7(), images),
        build_character_frames(make_brodator(), images),
        build_character_frames(make_brocketeer(), images),
        build_character_frames(make_broheart(), images),
        build_character_frames(make_brofessional(), images),
        build_character_frames(make_broden2(), images),
        build_character_frames(make_brolander(), images),
        build_character_frames(make_dirtybrory(), images),
        build_character_frames(make_tankbro(), images),
        build_character_frames(make_brolee(), images),
        build_character_frames(make_xebro(), images),
        build_character_frames(make_demolitionbro(), images),
        build_character_frames(make_burtbrommer(), images),
        build_character_frames(make_sethbrondle(), images),
        build_character_frames(make_broffy(), images),
        build_character_frames(make_desperabro(), images),
        build_character_frames(make_broneyross(), images),
        build_character_frames(make_leebroxmas(), images),
        build_character_frames(make_bronnarjensen(), images),
        build_character_frames(make_brocaesar(), images),
        build_character_frames(make_broctordeath(), images),
        build_character_frames(make_tollbroad(), images),
        build_character_frames(make_trentbroser(), images),
    ];
    let enemy_grunt_frames = build_character_frames(make_enemy_grunt(), images);
    let enemy_bomber_frames = build_character_frames(make_enemy_bomber(), images);
    let enemy_heavy_frames = build_character_frames(make_enemy_heavy(), images);
    let enemy_grenadier_frames = build_character_frames(make_enemy_grenadier(), images);
    let enemy_spotter_frames = build_character_frames(make_enemy_spotter(), images);
    let enemy_turret_frames = build_character_frames(make_enemy_turret(), images);

    let anim = AnimationBank {
        bros,
        enemy_grunt: enemy_grunt_frames,
        enemy_bomber: enemy_bomber_frames,
        enemy_heavy: enemy_heavy_frames,
        enemy_grenadier: enemy_grenadier_frames,
        enemy_spotter: enemy_spotter_frames,
        enemy_turret: enemy_turret_frames,
    };

    GameSprites {
        rifle: anim.bros[0].idle.clone(),
        launcher: anim.bros[1].idle.clone(),
        flamethrower: anim.bros[2].idle.clone(),
        shotgun: anim.bros[3].idle.clone(),
        smg: anim.bros[4].idle.clone(),
        macbrover: anim.bros[5].idle.clone(),
        katana: anim.bros[6].idle.clone(),
        dredd: anim.bros[7].idle.clone(),
        bib: anim.bros[8].idle.clone(),
        snake: anim.bros[9].idle.clone(),
        brominator: anim.bros[10].idle.clone(),
        robocop: anim.bros[11].idle.clone(),
        indy: anim.bros[12].idle.clone(),
        ash: anim.bros[13].idle.clone(),
        anderbro: anim.bros[14].idle.clone(),
        boondock: anim.bros[15].idle.clone(),
        brochete: anim.bros[16].idle.clone(),
        bronan: anim.bros[17].idle.clone(),
        ripbro: anim.bros[18].idle.clone(),
        timebro: anim.bros[19].idle.clone(),
        broniversal: anim.bros[20].idle.clone(),
        broddock: anim.bros[21].idle.clone(),
        cherry: anim.bros[22].idle.clone(),
        bromax: anim.bros[23].idle.clone(),
        brode: anim.bros[24].idle.clone(),
        dbs7: anim.bros[25].idle.clone(),
        brodator: anim.bros[26].idle.clone(),
        brocketeer: anim.bros[27].idle.clone(),
        broheart: anim.bros[28].idle.clone(),
        brofessional: anim.bros[29].idle.clone(),
        broden2: anim.bros[30].idle.clone(),
        brolander: anim.bros[31].idle.clone(),
        dirtybrory: anim.bros[32].idle.clone(),
        tankbro: anim.bros[33].idle.clone(),
        brolee: anim.bros[34].idle.clone(),
        xebro: anim.bros[35].idle.clone(),
        demolitionbro: anim.bros[36].idle.clone(),
        burtbrommer: anim.bros[37].idle.clone(),
        sethbrondle: anim.bros[38].idle.clone(),
        broffy: anim.bros[39].idle.clone(),
        desperabro: anim.bros[40].idle.clone(),
        broneyross: anim.bros[41].idle.clone(),
        leebroxmas: anim.bros[42].idle.clone(),
        bronnarjensen: anim.bros[43].idle.clone(),
        brocaesar: anim.bros[44].idle.clone(),
        broctordeath: anim.bros[45].idle.clone(),
        tollbroad: anim.bros[46].idle.clone(),
        trentbroser: anim.bros[47].idle.clone(),

        enemy_grunt: anim.enemy_grunt.idle.clone(),
        enemy_bomber: anim.enemy_bomber.idle.clone(),
        enemy_heavy: anim.enemy_heavy.idle.clone(),
        enemy_grenadier: anim.enemy_grenadier.idle.clone(),
        enemy_spotter: anim.enemy_spotter.idle.clone(),
        enemy_turret: anim.enemy_turret.idle.clone(),
        boss_apc_armored: images.add(make_boss_apc(false)),
        boss_apc_exposed: images.add(make_boss_apc(true)),
        boss_sky_armored: images.add(make_boss_sky_fortress(false)),
        boss_sky_exposed: images.add(make_boss_sky_fortress(true)),
        boss_telegraph: images.add(make_boss_telegraph()),
        enemy_grenade: images.add(make_enemy_grenade()),

        env,
        vfx,
        anim,
        tile_spikes: images.add(make_spikes_tile()),

        rc_car: images.add(make_rc_car()),
        tile_ice: images.add(make_ice_tile()),
        chakram: images.add(make_chakram()),
        falling_tank: images.add(make_falling_tank()),

        barrel: images.add(make_barrel(false)),
        barrel_lit: images.add(make_barrel(true)),
        generator_active: images.add(make_generator(false)),
        generator_broken: images.add(make_generator(true)),
        cage_closed: images.add(make_cage(false)),
        cage_broken: images.add(make_cage(true)),
        flag_down: images.add(make_flag(false)),
        flag_up: images.add(make_flag(true)),
        helicopter: images.add(make_helicopter()),
        rotor: images.add(make_rotor()),
        rope_ladder: images.add(make_rope_ladder()),

        bullet: images.add(make_glowing_bullet(
            [255, 255, 242, 255],
            [255, 224, 62, 240],
            [255, 148, 22, 165],
        )),
        enemy_bullet: images.add(make_glowing_bullet(
            [255, 248, 232, 255],
            [255, 92, 62, 240],
            [212, 28, 28, 175],
        )),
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
        muzzle_flash: images.add(make_juicy_muzzle_flash()),
        explosion_core: images.add(make_explosion_core()),
        particle_square: images.add(make_particle_square()),

        bg_sky: images.add(make_tropical_sky()),
        bg_mountains: images.add(make_tropical_mountains()),
        bg_trees: images.add(make_tropical_jungle_trees()),
    }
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
            ('k', [18, 18, 24, 255]),
            ('h', [78, 48, 28, 255]),
            ('s', [255, 206, 147, 255]),
            ('d', [179, 96, 73, 255]),
            ('a', [206, 174, 122, 255]),
            ('n', [142, 114, 74, 255]),
            ('e', [78, 108, 52, 255]),
            ('u', [42, 46, 56, 255]),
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

/// Rambro: iconic dark brown hair, bright red bandana with trailing tails, muscular bare torso,
/// ammo bandolier, olive combat trousers, and heavy M60 machine gun!
fn make_rifle() -> Image {
    fighter([
        "....hhhhhh......",
        "...hhrrrrhh.....",
        "..rrrsssss#.....",
        ".r..#sssws#.....",
        "....#ssdds#.....",
        "...#ssuhss#.....",
        "..#sssushs###...",
        "..#dssuhs#mmmmu.",
        "..#sd#sss#uuuuuu",
        "...##eeee#u#suu.",
        "....#eeee###....",
        "...#ee##ee#.....",
        "...#ee..ee#.....",
        "..#uu#..#uu#....",
        "..####..####....",
    ])
}

/// Brommando: flat-top hair, muscular bare arms, dark camo tactical vest, green M202 quad rocket launcher!
fn make_launcher() -> Image {
    fighter([
        "....hhhhhh......",
        "...#hhhhhh#.....",
        "...#ssssss#.....",
        "...#sssws#......",
        "...#ssdds#......",
        "..##eeeeee#####.",
        ".#s#eeeyee#eeee#",
        ".#s#eeeees#eeeer",
        ".#d#eeen##e#eee#",
        "..##eeeeee####..",
        "...#ee##ee#.....",
        "...#ee..ee#.....",
        "...#ee..ee#.....",
        "..#uu#..#uu#....",
        "..####..####....",
    ])
}

/// Brodell Walker: tan Stetson cowboy hat, brown beard, blue denim shirt, silver buckle, wood shotgun!
fn make_shotgun() -> Image {
    fighter([
        "....aaaaaa......",
        "..aaaaaaaaaa....",
        "...#ssssss#.....",
        "...#sssws#......",
        "...#shhhhs#.....",
        "..##tttttt##....",
        ".#t#tttttt#h###.",
        ".#t#ttttts#hmmmu",
        ".#s#tttt#s#h####",
        "...#ttlltt#.....",
        "...#gg##gg#.....",
        "...#gg..gg#.....",
        "...#gg..gg#.....",
        "..#hh#..#hh#....",
        "..####..####....",
    ])
}

/// B. A. Broracus: iconic black mohawk, dark bearded face, gold neck chains, vest, heavy flamethrower!
fn make_flamethrower() -> Image {
    fighter([
        ".....kkkk.......",
        "....#kkkk#......",
        "...#dddddd#.....",
        "...#dddwd#......",
        "...#dkkkkd#.....",
        "..##dyyyyd###...",
        ".#d#guyyug#uu#r.",
        ".#d#guyyud#uuoor",
        ".#d#guu#d#u#u#r.",
        "...#gggggg####..",
        "...#gg##gg#.....",
        "...#gg..gg#.....",
        "...#gg..gg#.....",
        "..#kk#..#kk#....",
        "..####..####....",
    ])
}

/// Bro Hard: buzz-cut hair, iconic white tank top, dark slacks, dual SMGs!
fn make_smg() -> Image {
    fighter([
        "....hhhhhh......",
        "...#hsssss#.....",
        "...#sssws#......",
        "...#ssdds#......",
        "...#swwwws#.....",
        "..#s#wwww#s###..",
        "..#s#wwww#smmuu.",
        "..#d#wwww#suuuu.",
        "...##wwww###....",
        "...#gg##gg#.....",
        "...#gg..gg#.....",
        "...#gg..gg#.....",
        "...#gg..gg#.....",
        "..#uu#..#uu#....",
        "..####..####....",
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

/// MacBrover: golden blonde mullet, warm brown leather jacket, blue jeans, red TNT bundle!
fn make_macbrover() -> Image {
    fighter([
        "...yyyyyy.......",
        "..yyyyyyyy......",
        "..yy#sssss#.....",
        "..y.#sssws#.....",
        "..y.#ssdds#.....",
        "..##hhhhhh#y....",
        ".#h#hhsshh#r#...",
        ".#h#hhsshs#rw#..",
        ".#s#hhhh#s#r#...",
        "...#tttttt#.....",
        "...#tt##tt#.....",
        "...#tt..tt#.....",
        "...#tt..tt#.....",
        "..#hh#..#hh#....",
        "..####..####....",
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

/// Iconic Broforce Mook/Grunt: jet-black balaclava with tiny white eyes, khaki tunic, black rifle (ref_max.jpg!)
fn make_enemy_grunt() -> Image {
    fighter([
        ".....kkkkk......",
        "....kkkkkkk.....",
        "....kskwksk.....",
        "....kkkkkkk.....",
        ".....kkkkk......",
        "...#aaaaaaa#....",
        "..#naaaaaaan###.",
        "..#naa#u#aamuuu#",
        "..#ss#uu#u#uuuu.",
        "...##nnnnnn##...",
        "...#nn##nn#.....",
        "...#nn..nn#.....",
        "...#nn..nn#.....",
        "..#kk#..#kk#....",
        "..####..####....",
    ])
}

/// Iconic Broforce Suicide Bomber: jet-black balaclava + tan sleeves + bright RED TNT vest (ref_max.jpg!)
fn make_enemy_bomber() -> Image {
    fighter([
        "....y.o.........",
        ".....y.kkkkk....",
        "....#okkkkkkk...",
        "....#okskwksk...",
        ".....#kkkkkkk...",
        "...#a#rrrrr#a#..",
        "..#aa#ryryr#aa#.",
        "..#ss#rrrrr#ss#.",
        "...##nrrrrrn##..",
        "...#nn##nn#.....",
        "...#nn..nn#.....",
        "...#nn..nn#.....",
        "...#nn..nn#.....",
        "..#kk#..#kk#....",
        "..####..####....",
    ])
}

/// Armored Heavy Mook: dark olive helmet with red visor, broad khaki armor, heavy gun!
fn make_enemy_heavy() -> Image {
    fighter([
        "....kkkkkkk.....",
        "...#eeeeeee#....",
        "...#ekrrrkke#...",
        "...#kkkkkkk#....",
        "..#aaaaaaaaa#...",
        ".#eaaaaaaaaae#..",
        ".#eaaa#uu#mmmuu.",
        ".#saa#uuuuuuuuuu",
        "..##nnnnn#uuuuu.",
        "..#nnn##nnn#....",
        "..#nnn..nnn#....",
        "..#nnn..nnn#....",
        "..#kkk..kkk#....",
        ".#kkkk..kkkk#...",
        ".#####..#####...",
    ])
}

/// Grenadier Mook: black balaclava + orange headband, khaki coat with red frag grenades!
fn make_enemy_grenadier() -> Image {
    fighter([
        ".....kkkkk......",
        "....kkoookk.....",
        "....kskwksk.....",
        "....kkkkkkk.....",
        "...#aaaaaaa#....",
        "..#na#rrr#an#y..",
        "..#na#ror#as#r#.",
        "..#ss#rrr#as#r#.",
        "...##nnnnnn###..",
        "...#nn##nn#.....",
        "...#nn..nn#.....",
        "...#nn..nn#.....",
        "..#kk#..#kk#....",
        "..####..####....",
        "................",
    ])
}

/// Spotter Mook: red beret + black balaclava, radio antenna backpack, flare pistol!
fn make_enemy_spotter() -> Image {
    fighter([
        "..l..rrrrr......",
        "..l.rrrrrrr.....",
        "..l.kskwksk.....",
        "..l.kkkkkkk.....",
        "..##aaaaaaa#....",
        ".#u#naaaaan###..",
        ".#u#naaaaan#roy.",
        ".#u#naaaas#rro..",
        "..##nnnnnn###...",
        "...#nn##nn#.....",
        "...#nn..nn#.....",
        "...#nn..nn#.....",
        "..#kk#..#kk#....",
        "..####..####....",
        "................",
    ])
}

/// Fortified sandbag machine-gun turret with balaclava gunner behind steel gun shield!
fn make_enemy_turret() -> Image {
    fighter([
        ".....kkkkk......",
        "....kkkkkkk.....",
        "....kskwksk.....",
        "....kkkkkkk.....",
        "...#aaauuua#....",
        "..#au#uuuu#mm##.",
        ".#muu######uuuu#",
        ".#muu#mmmmuuuuuu",
        ".#muu#uuuu#mm##.",
        "#aaaa######aa#..",
        "#aann#uu#nnaa#..",
        "#aaaa#uu#aaaa#..",
        "#nnnn####nnnn#..",
        "##############..",
        "................",
    ])
}

fn make_boss_apc(exposed: bool) -> Image {
    let mut c = Canvas::new(48, 28);
    let outline = [18, 18, 24, 255];
    let hull_hi = [118, 124, 98, 255];
    let hull_mid = [76, 82, 64, 255];
    let hull_dark = [46, 50, 40, 255];
    let tread = [32, 34, 38, 255];
    let wheel = [86, 92, 98, 255];
    let crimson = [232, 42, 42, 255];
    let glow_orange = [255, 146, 28, 255];
    let glow_yellow = [255, 234, 82, 255];

    // Roof turret & heavy cannon facing left (approach direction)
    c.rect(14, 1, 18, 7, outline);
    c.rect(15, 2, 16, 5, hull_mid);
    c.rect(15, 2, 16, 2, hull_hi);
    // Cannon barrel extending left
    c.rect(1, 3, 14, 4, outline);
    c.rect(2, 4, 13, 2, hull_hi);
    c.rect(1, 3, 3, 4, crimson);
    // Glowing red targeting optic on turret
    c.rect(16, 4, 4, 2, crimson);
    c.set(17, 4, glow_yellow);

    // Main sloped armored chassis
    c.rect(4, 7, 40, 14, outline);
    c.rect(5, 8, 38, 12, hull_mid);
    c.rect(6, 8, 36, 2, hull_hi);
    c.rect(5, 17, 38, 3, hull_dark);

    // Heavy front ram plow on left edge
    c.rect(2, 11, 4, 10, outline);
    c.rect(3, 12, 2, 8, hull_hi);
    c.rect(2, 19, 5, 2, crimson);

    if !exposed {
        // Phase 1: bolted heavy steel side armor panels!
        for &px in &[10usize, 22, 34] {
            c.rect(px, 10, 10, 8, outline);
            c.rect(px + 1, 11, 8, 6, hull_hi);
            c.rect(px + 2, 12, 6, 4, hull_mid);
            // Corner rivets
            c.set(px + 1, 11, outline);
            c.set(px + 8, 11, outline);
            c.set(px + 1, 16, outline);
            c.set(px + 8, 16, outline);
        }
        // Red hazard stripe
        c.rect(7, 13, 2, 3, crimson);
    } else {
        // Phase 2: armor blasted off — glowing vulnerable molten engine core!
        c.rect(11, 9, 26, 10, outline);
        c.rect(12, 10, 24, 8, [34, 24, 22, 255]);
        // Glowing orange/yellow exposed engine block & pipes
        c.rect(14, 11, 20, 6, crimson);
        c.rect(16, 12, 16, 4, glow_orange);
        c.rect(19, 13, 10, 2, glow_yellow);
        // Dark cracked radiator ribs over engine
        for &rx in &[18usize, 22, 26, 30] {
            c.rect(rx, 11, 1, 6, outline);
        }
    }

    // Heavy armored treads & 4 road wheels
    c.rect(4, 20, 40, 8, outline);
    c.rect(5, 21, 38, 6, tread);
    for &wx in &[8usize, 17, 26, 35] {
        c.rect(wx, 22, 5, 4, wheel);
        c.rect(wx + 1, 23, 3, 2, hull_dark);
    }
    c.into_image()
}

fn make_boss_telegraph() -> Image {
    let mut c = Canvas::new(16, 8);
    let edge = [255, 58, 42, 160];
    let core = [255, 224, 68, 210];
    c.rect(0, 1, 16, 6, edge);
    c.rect(0, 3, 16, 2, core);
    c.into_image()
}

/// Heavy Airborne Cargo Gunship Boss ("SKY FORTRESS", 56x28) with twin rotors and belly reactor.
fn make_boss_sky_fortress(exposed: bool) -> Image {
    let mut c = Canvas::new(56, 28);
    let outline = [16, 18, 26, 255];
    let hull_hi = [122, 134, 146, 255];
    let hull_mid = [74, 84, 96, 255];
    let hull_dark = [44, 50, 62, 255];
    let rotor_blur = [208, 222, 236, 210];
    let crimson = [232, 42, 42, 255];
    let glass = [104, 214, 248, 255];
    let glow_orange = [255, 142, 28, 255];
    let glow_yellow = [255, 240, 92, 255];

    // Twin overhead rotor blades
    c.rect(4, 1, 18, 2, rotor_blur);
    c.rect(34, 1, 18, 2, rotor_blur);
    c.rect(11, 3, 4, 4, outline);
    c.rect(41, 3, 4, 4, outline);
    c.rect(12, 3, 2, 4, hull_hi);
    c.rect(42, 3, 2, 4, hull_hi);

    // Armored cargo fuselage
    c.rect(5, 6, 46, 14, outline);
    c.rect(6, 7, 44, 12, hull_mid);
    c.rect(7, 7, 42, 3, hull_hi);
    c.rect(6, 16, 44, 3, hull_dark);

    // Cockpit canopy on left (faces left by default)
    c.rect(7, 9, 8, 5, outline);
    c.rect(8, 10, 6, 3, glass);
    c.rect(8, 10, 4, 1, [224, 248, 255, 255]);

    // Nose chin autocannon
    c.rect(1, 15, 7, 4, outline);
    c.rect(2, 16, 5, 2, hull_hi);
    c.rect(1, 16, 2, 2, crimson);

    // Rear jet thruster pod
    c.rect(50, 9, 5, 8, outline);
    c.rect(51, 10, 3, 6, hull_dark);
    c.rect(53, 11, 2, 4, glow_orange);
    c.rect(54, 12, 1, 2, glow_yellow);

    // Red hazard stripes
    c.rect(18, 9, 3, 4, crimson);
    c.rect(36, 9, 3, 4, crimson);

    if !exposed {
        // Phase 1: bolted heavy cargo bay armor doors under the belly
        c.rect(14, 18, 28, 8, outline);
        c.rect(15, 19, 26, 6, hull_hi);
        c.rect(16, 20, 24, 4, hull_mid);
        c.rect(27, 19, 2, 6, outline);
        c.rect(18, 21, 6, 2, crimson);
        c.rect(32, 21, 6, 2, crimson);
    } else {
        // Phase 2: belly doors blown off — glowing exposed reactor core!
        c.rect(14, 18, 28, 9, outline);
        c.rect(15, 19, 26, 7, [30, 18, 20, 255]);
        c.rect(17, 20, 22, 5, crimson);
        c.rect(19, 21, 18, 3, glow_orange);
        c.rect(22, 22, 12, 2, glow_yellow);
        for &rx in &[20usize, 26, 32] {
            c.rect(rx, 19, 1, 7, outline);
        }
    }
    c.into_image()
}

/// Industrial electrical power generator (16x16) supplying nearby turrets.
fn make_generator(broken: bool) -> Image {
    let mut c = Canvas::new(16, 16);
    let outline = [18, 20, 28, 255];
    let steel = [78, 86, 98, 255];
    let hi = [126, 138, 152, 255];
    let dark = [38, 42, 50, 255];
    let hazard = [238, 194, 42, 255];
    let cyan = [68, 232, 255, 255];
    let white = [228, 252, 255, 255];

    // Base plinth with hazard stripe
    c.rect(1, 11, 14, 5, outline);
    c.rect(2, 12, 12, 3, dark);
    for &hx in &[3usize, 7, 11] {
        c.rect(hx, 13, 2, 2, hazard);
    }

    if !broken {
        // Twin steel pylons + glowing cyan tesla core
        c.rect(2, 2, 12, 10, outline);
        c.rect(3, 3, 10, 8, steel);
        c.rect(3, 3, 10, 2, hi);
        c.rect(5, 4, 6, 6, outline);
        c.rect(6, 5, 4, 4, cyan);
        c.rect(7, 6, 2, 2, white);
        // Top insulator spikes
        c.rect(4, 0, 2, 2, hi);
        c.rect(10, 0, 2, 2, hi);
    } else {
        // Shattered charred husk
        c.rect(2, 5, 12, 7, outline);
        c.rect(3, 6, 10, 5, dark);
        c.rect(5, 7, 5, 3, [22, 22, 26, 255]);
        c.set(6, 5, steel);
        c.set(10, 6, steel);
    }
    c.into_image()
}

fn make_enemy_grenade() -> Image {
    let mut c = Canvas::new(8, 8);
    let dark = [28, 24, 24, 255];
    let red = [232, 46, 36, 255];
    let hi = [255, 218, 64, 255];
    c.rect(2, 1, 4, 6, dark);
    c.rect(1, 2, 6, 4, dark);
    c.rect(2, 2, 4, 4, red);
    c.rect(3, 2, 2, 2, hi);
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
