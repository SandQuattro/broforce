use crate::assets::sprites::Canvas;
use crate::entities::bro::BroType;

type Ink = [u8; 4];

const OUTLINE: Ink = [18, 16, 26, 255];
const WHITE: Ink = [248, 248, 240, 255];
const RED: Ink = [228, 38, 42, 255];
const GOLD: Ink = [252, 206, 52, 255];
const CYAN: Ink = [96, 232, 246, 255];

const SKIN_LIGHT: Ink = [244, 194, 146, 255];
const SKIN_LIGHT_SH: Ink = [198, 138, 96, 255];
const SKIN_TAN: Ink = [218, 158, 108, 255];
const SKIN_TAN_SH: Ink = [166, 106, 68, 255];
const SKIN_DARK: Ink = [132, 82, 52, 255];
const SKIN_DARK_SH: Ink = [88, 52, 34, 255];
const SKIN_STEEL: Ink = [156, 168, 182, 255];
const SKIN_STEEL_SH: Ink = [96, 106, 122, 255];
const SKIN_GREEN: Ink = [108, 156, 78, 255];
const SKIN_GREEN_SH: Ink = [66, 104, 48, 255];

#[derive(Clone, Copy)]
enum Headgear {
    Hair,
    Bandana(Ink),
    Helmet(Ink),
    Hat(Ink),
    Mohawk,
    Beret(Ink),
    Beanie(Ink),
    StrawHat,
    Hood(Ink),
    Tiara,
    Dreads,
    Goggles,
    Bald,
}

#[derive(Clone, Copy)]
enum Eyewear {
    Normal,
    Shades,
    Visor(Ink),
    Eyepatch,
    Glowing(Ink),
    FlyEyes,
    Warpaint,
}

#[derive(Clone, Copy)]
enum Facial {
    Clean,
    Stubble,
    Mustache,
    Beard,
    Cigar,
    Mandibles,
}

#[derive(Clone, Copy)]
struct PortraitProfile {
    bg: Ink,
    skin: Ink,
    skin_shade: Ink,
    hair: Ink,
    collar: Ink,
    headgear: Headgear,
    eyewear: Eyewear,
    facial: Facial,
}

fn profile_for(bro: BroType) -> PortraitProfile {
    use Eyewear::*;
    use Facial::*;
    use Headgear::*;
    let p = |bg, skin, skin_shade, hair, collar, headgear, eyewear, facial| PortraitProfile {
        bg,
        skin,
        skin_shade,
        hair,
        collar,
        headgear,
        eyewear,
        facial,
    };

    match bro {
        BroType::Rambro => p(
            [142, 34, 34, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [38, 28, 24, 255],
            [68, 92, 52, 255],
            Bandana(RED),
            Normal,
            Stubble,
        ),
        BroType::Brommando => p(
            [62, 92, 54, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [58, 42, 30, 255],
            [54, 78, 44, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::Broracus => p(
            [168, 92, 28, 255],
            SKIN_DARK,
            SKIN_DARK_SH,
            [24, 22, 26, 255],
            GOLD,
            Mohawk,
            Normal,
            Beard,
        ),
        BroType::Brodell => p(
            [148, 96, 48, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [142, 74, 38, 255],
            [52, 82, 134, 255],
            Hat([186, 154, 108, 255]),
            Normal,
            Beard,
        ),
        BroType::BroHard => p(
            [66, 78, 108, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [86, 62, 46, 255],
            [218, 214, 206, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::MacBrover => p(
            [48, 106, 132, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [154, 114, 58, 255],
            [116, 76, 44, 255],
            Hair,
            Normal,
            Clean,
        ),
        BroType::Brade => p(
            [92, 24, 42, 255],
            SKIN_DARK,
            SKIN_DARK_SH,
            [24, 24, 30, 255],
            [36, 36, 44, 255],
            Hair,
            Shades,
            Stubble,
        ),
        BroType::BroDredd => p(
            [42, 54, 96, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [36, 38, 48, 255],
            [42, 52, 86, 255],
            Helmet([36, 44, 72, 255]),
            Visor(RED),
            Stubble,
        ),
        BroType::BroInBlack => p(
            [38, 44, 62, 255],
            SKIN_DARK,
            SKIN_DARK_SH,
            [24, 24, 28, 255],
            [28, 30, 38, 255],
            Hair,
            Shades,
            Clean,
        ),
        BroType::Snake => p(
            [54, 44, 86, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [74, 48, 32, 255],
            [42, 44, 54, 255],
            Hair,
            Eyepatch,
            Stubble,
        ),
        BroType::Brominator => p(
            [118, 28, 34, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [48, 40, 36, 255],
            [32, 34, 42, 255],
            Hair,
            Shades,
            Clean,
        ),
        BroType::Brobocop => p(
            [46, 78, 128, 255],
            SKIN_STEEL,
            SKIN_STEEL_SH,
            [116, 128, 146, 255],
            [76, 86, 102, 255],
            Helmet([124, 138, 158, 255]),
            Visor([24, 26, 34, 255]),
            Clean,
        ),
        BroType::Indiana => p(
            [132, 84, 42, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [74, 48, 32, 255],
            [112, 72, 40, 255],
            Hat([102, 68, 38, 255]),
            Normal,
            Stubble,
        ),
        BroType::Ash => p(
            [102, 36, 32, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [52, 36, 28, 255],
            [56, 104, 152, 255],
            Hair,
            Normal,
            Clean,
        ),
        BroType::Anderbro => p(
            [24, 92, 54, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [26, 26, 32, 255],
            [28, 30, 36, 255],
            Hair,
            Shades,
            Clean,
        ),
        BroType::Boondock => p(
            [42, 108, 62, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [68, 48, 34, 255],
            [34, 38, 44, 255],
            Beanie([38, 42, 48, 255]),
            Normal,
            Stubble,
        ),
        BroType::Brochete => p(
            [156, 76, 28, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [28, 24, 26, 255],
            [66, 48, 36, 255],
            Hair,
            Normal,
            Mustache,
        ),
        BroType::Bronan => p(
            [128, 68, 36, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [52, 34, 24, 255],
            [134, 92, 48, 255],
            Bandana([136, 94, 44, 255]),
            Normal,
            Stubble,
        ),
        BroType::Ripbro => p(
            [36, 98, 92, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [62, 40, 30, 255],
            [188, 196, 192, 255],
            Hair,
            Normal,
            Clean,
        ),
        BroType::TimeBro => p(
            [46, 68, 134, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [76, 52, 36, 255],
            [44, 52, 74, 255],
            Hair,
            Normal,
            Clean,
        ),
        BroType::Broniversal => p(
            [48, 88, 96, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [64, 46, 34, 255],
            [56, 86, 54, 255],
            Helmet([58, 76, 52, 255]),
            Visor(CYAN),
            Clean,
        ),
        BroType::Broddock => p(
            [74, 98, 48, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [126, 68, 36, 255],
            [64, 88, 46, 255],
            Bandana([64, 98, 48, 255]),
            Normal,
            Beard,
        ),
        BroType::Cherry => p(
            [148, 42, 78, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [68, 36, 28, 255],
            [196, 54, 72, 255],
            Hair,
            Normal,
            Clean,
        ),
        BroType::BroMax => p(
            [156, 102, 44, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [56, 40, 30, 255],
            [44, 42, 46, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::Brode => p(
            [198, 152, 28, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [244, 212, 82, 255],
            GOLD,
            Hair,
            Normal,
            Clean,
        ),
        BroType::Dbs7 => p(
            [42, 54, 78, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [54, 42, 34, 255],
            [26, 28, 36, 255],
            Hair,
            Normal,
            Clean,
        ),
        BroType::Brodator => p(
            [48, 84, 52, 255],
            SKIN_GREEN,
            SKIN_GREEN_SH,
            [36, 38, 32, 255],
            [112, 118, 102, 255],
            Dreads,
            Glowing(GOLD),
            Mandibles,
        ),
        BroType::Brocketeer => p(
            [138, 66, 38, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [198, 144, 56, 255],
            [122, 68, 36, 255],
            Helmet([204, 152, 58, 255]),
            Visor([32, 36, 44, 255]),
            Clean,
        ),
        BroType::Broheart => p(
            [42, 76, 146, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [74, 48, 32, 255],
            [62, 88, 138, 255],
            Hair,
            Warpaint,
            Stubble,
        ),
        BroType::Brofessional => p(
            [56, 62, 74, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [36, 34, 38, 255],
            [68, 66, 60, 255],
            Beanie([42, 44, 52, 255]),
            Shades,
            Stubble,
        ),
        BroType::Broden => p(
            [38, 76, 152, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [228, 206, 136, 255],
            [224, 232, 242, 255],
            StrawHat,
            Glowing(CYAN),
            Clean,
        ),
        BroType::Brolander => p(
            [54, 46, 104, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [36, 32, 38, 255],
            [126, 76, 46, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::DirtyBrory => p(
            [92, 62, 48, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [86, 66, 52, 255],
            [118, 92, 66, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::TankBro => p(
            [132, 66, 98, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [236, 214, 96, 255],
            [74, 96, 56, 255],
            Goggles,
            Normal,
            Clean,
        ),
        BroType::BroLee => p(
            [196, 146, 28, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [22, 22, 28, 255],
            GOLD,
            Hair,
            Normal,
            Clean,
        ),
        BroType::Xebro => p(
            [68, 48, 108, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [26, 24, 34, 255],
            [118, 72, 42, 255],
            Tiara,
            Normal,
            Clean,
        ),
        BroType::DemolitionBro => p(
            [46, 98, 148, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [236, 202, 74, 255],
            [48, 62, 104, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::BurtBrommer => p(
            [142, 108, 62, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [96, 76, 56, 255],
            [92, 104, 68, 255],
            Hat([68, 86, 54, 255]),
            Shades,
            Mustache,
        ),
        BroType::SethBrondle => p(
            [52, 118, 54, 255],
            SKIN_GREEN,
            SKIN_GREEN_SH,
            [42, 54, 36, 255],
            [72, 82, 68, 255],
            Hair,
            FlyEyes,
            Clean,
        ),
        BroType::Broffy => p(
            [118, 42, 92, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [246, 214, 92, 255],
            [128, 38, 62, 255],
            Hair,
            Normal,
            Clean,
        ),
        BroType::Desperabro => p(
            [148, 78, 32, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [24, 22, 26, 255],
            [36, 32, 36, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::BroneyRoss => p(
            [86, 46, 44, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [34, 30, 32, 255],
            [38, 40, 46, 255],
            Beret([34, 36, 44, 255]),
            Normal,
            Cigar,
        ),
        BroType::LeeBroxmas => p(
            [52, 64, 78, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [54, 52, 56, 255],
            [38, 42, 52, 255],
            Beret([48, 52, 62, 255]),
            Normal,
            Stubble,
        ),
        BroType::BronnarJensen => p(
            [138, 56, 36, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [242, 206, 78, 255],
            [184, 44, 42, 255],
            Hair,
            Normal,
            Stubble,
        ),
        BroType::BroCaesar => p(
            [124, 42, 38, 255],
            SKIN_DARK,
            SKIN_DARK_SH,
            [24, 22, 24, 255],
            [168, 44, 42, 255],
            Bald,
            Normal,
            Beard,
        ),
        BroType::BroctorDeath => p(
            [78, 26, 42, 255],
            SKIN_LIGHT,
            SKIN_LIGHT_SH,
            [34, 32, 38, 255],
            [44, 46, 56, 255],
            Hood([42, 38, 48, 255]),
            Shades,
            Beard,
        ),
        BroType::TollBroad => p(
            [52, 92, 82, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [62, 54, 48, 255],
            [46, 98, 96, 255],
            Bald,
            Normal,
            Stubble,
        ),
        BroType::TrentBroser => p(
            [76, 52, 96, 255],
            SKIN_TAN,
            SKIN_TAN_SH,
            [64, 50, 42, 255],
            [72, 56, 92, 255],
            Hair,
            Shades,
            Cigar,
        ),
    }
}

/// Draws a chunky 26x26 80s action-hero pixel portrait directly onto the HUD canvas
/// at `(ox, oy)`, modeled on the bottom-left Broforce HUD portrait box.
pub fn draw_bro_portrait(c: &mut Canvas, bro: BroType, ox: usize, oy: usize) {
    let p = profile_for(bro);

    // 1. Portrait backdrop with subtle diagonal highlight stripes
    c.rect(ox, oy, 26, 26, p.bg);
    let bg_hi = [
        p.bg[0].saturating_add(24),
        p.bg[1].saturating_add(24),
        p.bg[2].saturating_add(24),
        255,
    ];
    for i in 0..26 {
        c.rect(ox + i, oy + (25 - i) / 3, 1, 2, bg_hi);
    }

    // 2. Broad shoulders & collar at bottom of portrait
    c.rect(ox + 2, oy + 20, 22, 6, OUTLINE);
    c.rect(ox + 3, oy + 21, 20, 5, p.collar);
    c.rect(ox + 9, oy + 20, 8, 5, p.skin_shade);
    c.rect(ox + 10, oy + 20, 6, 3, p.skin);

    // 3. Jaw & head silhouette (chunky Broforce action-hero head!)
    c.rect(ox + 6, oy + 4, 14, 17, OUTLINE);
    c.rect(ox + 5, oy + 7, 16, 11, OUTLINE);
    c.rect(ox + 7, oy + 5, 12, 15, p.skin);
    c.rect(ox + 6, oy + 8, 14, 9, p.skin);
    // Cheekbone & jaw shading
    c.rect(ox + 15, oy + 8, 4, 10, p.skin_shade);
    c.rect(ox + 7, oy + 18, 12, 2, p.skin_shade);
    // Ears
    c.rect(ox + 5, oy + 11, 2, 3, p.skin_shade);
    c.rect(ox + 19, oy + 11, 2, 3, p.skin_shade);

    // 4. Nose & fierce action grimace
    c.rect(ox + 12, oy + 12, 2, 3, p.skin_shade);
    c.rect(ox + 9, oy + 16, 8, 2, OUTLINE);
    c.rect(ox + 10, oy + 16, 6, 1, WHITE); // Gritted teeth!

    // 5. Facial hair / cigar / mandibles
    match p.facial {
        Facial::Clean => {}
        Facial::Stubble => {
            for x in (7..19).step_by(2) {
                c.set(ox + x, oy + 18, p.skin_shade);
                c.set(ox + x + 1, oy + 17, p.skin_shade);
            }
        }
        Facial::Mustache => {
            c.rect(ox + 8, oy + 15, 10, 2, p.hair);
        }
        Facial::Beard => {
            c.rect(ox + 6, oy + 15, 14, 5, p.hair);
            c.rect(ox + 10, oy + 16, 6, 1, WHITE);
        }
        Facial::Cigar => {
            c.rect(ox + 8, oy + 15, 10, 1, p.hair);
            c.rect(ox + 15, oy + 16, 6, 2, [132, 82, 42, 255]);
            c.rect(ox + 21, oy + 16, 2, 2, [255, 120, 32, 255]);
            c.set(ox + 22, oy + 14, [210, 214, 222, 210]);
        }
        Facial::Mandibles => {
            c.rect(ox + 7, oy + 15, 3, 4, OUTLINE);
            c.rect(ox + 16, oy + 15, 3, 4, OUTLINE);
            c.set(ox + 9, oy + 16, WHITE);
            c.set(ox + 16, oy + 16, WHITE);
        }
    }

    // 6. Eyes & Eyewear
    match p.eyewear {
        Eyewear::Normal => {
            // Fierce angled brows + sharp pixel eyes
            c.rect(ox + 8, oy + 9, 4, 1, OUTLINE);
            c.rect(ox + 14, oy + 9, 4, 1, OUTLINE);
            c.rect(ox + 8, oy + 10, 3, 2, WHITE);
            c.rect(ox + 10, oy + 10, 1, 2, OUTLINE);
            c.rect(ox + 14, oy + 10, 3, 2, WHITE);
            c.rect(ox + 16, oy + 10, 1, 2, OUTLINE);
        }
        Eyewear::Shades => {
            c.rect(ox + 6, oy + 9, 14, 4, OUTLINE);
            c.rect(ox + 8, oy + 10, 2, 1, CYAN);
            c.rect(ox + 14, oy + 10, 2, 1, CYAN);
        }
        Eyewear::Visor(col) => {
            c.rect(ox + 6, oy + 9, 14, 4, OUTLINE);
            c.rect(ox + 7, oy + 10, 12, 2, col);
            c.rect(ox + 8, oy + 10, 4, 1, WHITE);
        }
        Eyewear::Eyepatch => {
            c.rect(ox + 8, oy + 9, 4, 3, OUTLINE);
            c.rect(ox + 12, oy + 8, 6, 1, OUTLINE);
            c.rect(ox + 14, oy + 10, 3, 2, WHITE);
            c.rect(ox + 16, oy + 10, 1, 2, OUTLINE);
        }
        Eyewear::Glowing(col) => {
            c.rect(ox + 7, oy + 9, 12, 3, OUTLINE);
            c.rect(ox + 8, oy + 10, 3, 2, col);
            c.rect(ox + 15, oy + 10, 3, 2, col);
        }
        Eyewear::FlyEyes => {
            c.rect(ox + 6, oy + 8, 6, 5, OUTLINE);
            c.rect(ox + 14, oy + 8, 6, 5, OUTLINE);
            c.rect(ox + 7, oy + 9, 4, 3, [186, 244, 62, 255]);
            c.rect(ox + 15, oy + 9, 4, 3, [186, 244, 62, 255]);
            c.set(ox + 8, oy + 9, WHITE);
            c.set(ox + 16, oy + 9, WHITE);
        }
        Eyewear::Warpaint => {
            // Iconic Braveheart blue half-face warpaint!
            c.rect(ox + 6, oy + 8, 7, 10, [48, 106, 212, 255]);
            c.rect(ox + 8, oy + 10, 3, 2, WHITE);
            c.rect(ox + 10, oy + 10, 1, 2, OUTLINE);
            c.rect(ox + 14, oy + 10, 3, 2, WHITE);
            c.rect(ox + 16, oy + 10, 1, 2, OUTLINE);
        }
    }

    // 7. Hair & Headgear (drawn on top of brow!)
    match p.headgear {
        Headgear::Hair => {
            c.rect(ox + 5, oy + 2, 16, 5, OUTLINE);
            c.rect(ox + 6, oy + 3, 14, 4, p.hair);
            c.rect(ox + 5, oy + 6, 2, 4, p.hair);
            c.rect(ox + 19, oy + 6, 2, 4, p.hair);
        }
        Headgear::Bandana(col) => {
            c.rect(ox + 5, oy + 2, 16, 4, p.hair);
            c.rect(ox + 5, oy + 6, 16, 3, OUTLINE);
            c.rect(ox + 6, oy + 6, 14, 2, col);
            // Trailing bandana knot on left
            c.rect(ox + 2, oy + 7, 3, 2, col);
            c.rect(ox + 1, oy + 9, 3, 2, col);
        }
        Headgear::Helmet(col) => {
            c.rect(ox + 4, oy + 2, 18, 7, OUTLINE);
            c.rect(ox + 5, oy + 3, 16, 5, col);
            c.rect(ox + 7, oy + 4, 10, 1, WHITE);
        }
        Headgear::Hat(col) => {
            c.rect(ox + 6, oy + 1, 14, 6, OUTLINE);
            c.rect(ox + 7, oy + 2, 12, 5, col);
            c.rect(ox + 2, oy + 6, 22, 2, OUTLINE);
            c.rect(ox + 3, oy + 6, 20, 1, col);
        }
        Headgear::Mohawk => {
            c.rect(ox + 10, oy + 1, 6, 6, OUTLINE);
            c.rect(ox + 11, oy + 1, 4, 6, p.hair);
        }
        Headgear::Beret(col) => {
            c.rect(ox + 4, oy + 2, 17, 5, OUTLINE);
            c.rect(ox + 5, oy + 3, 15, 4, col);
            c.rect(ox + 14, oy + 4, 3, 2, GOLD); // Beret badge
        }
        Headgear::Beanie(col) => {
            c.rect(ox + 5, oy + 2, 16, 6, OUTLINE);
            c.rect(ox + 6, oy + 3, 14, 5, col);
            c.rect(ox + 6, oy + 6, 14, 1, OUTLINE);
        }
        Headgear::StrawHat => {
            c.rect(ox + 1, oy + 5, 24, 3, OUTLINE);
            c.rect(ox + 2, oy + 6, 22, 1, [236, 212, 132, 255]);
            c.rect(ox + 5, oy + 3, 16, 3, [218, 188, 102, 255]);
            c.rect(ox + 9, oy + 1, 8, 2, [236, 212, 132, 255]);
        }
        Headgear::Hood(col) => {
            c.rect(ox + 3, oy + 2, 20, 16, OUTLINE);
            c.rect(ox + 4, oy + 3, 18, 4, col);
            c.rect(ox + 4, oy + 6, 2, 12, col);
            c.rect(ox + 20, oy + 6, 2, 12, col);
        }
        Headgear::Tiara => {
            c.rect(ox + 5, oy + 2, 16, 5, p.hair);
            c.rect(ox + 7, oy + 6, 12, 2, GOLD);
            c.rect(ox + 12, oy + 5, 2, 2, CYAN);
        }
        Headgear::Dreads => {
            c.rect(ox + 4, oy + 2, 18, 5, p.hair);
            for &dx in &[3usize, 5, 19, 21] {
                c.rect(ox + dx, oy + 6, 2, 12, p.hair);
            }
        }
        Headgear::Goggles => {
            c.rect(ox + 6, oy + 2, 14, 4, p.hair);
            c.rect(ox + 6, oy + 5, 6, 3, OUTLINE);
            c.rect(ox + 14, oy + 5, 6, 3, OUTLINE);
            c.rect(ox + 7, oy + 6, 4, 1, CYAN);
            c.rect(ox + 15, oy + 6, 4, 1, CYAN);
        }
        Headgear::Bald => {
            c.rect(ox + 9, oy + 6, 4, 1, WHITE);
        }
    }
}
