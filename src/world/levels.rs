use bevy::math::Vec2;

use crate::world::tilemap::{TileKind, TileMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemySpawnKind {
    Grunt,
    Bomber,
    Heavy,
    Grenadier,
    Spotter,
    Turret,
}

#[derive(Debug, Clone)]
pub struct LevelSpawnData {
    pub name: &'static str,
    pub map: TileMap,
    pub player_spawn: Vec2,
    pub checkpoint: Option<Vec2>,
    pub helicopter: Vec2,
    pub boss_spawn: Option<Vec2>,
    pub cages: Vec<Vec2>,
    pub barrels: Vec<Vec2>,
    pub enemies: Vec<(Vec2, EnemySpawnKind)>,
}

/// Legend for ASCII level maps:
/// `.` = Empty air
/// `#` = Dirt (automatically becomes GrassDirt if empty directly above)
/// `S` = Stone / Concrete (resists small arms, breaks from explosions)
/// `=` = Bedrock (indestructible boundary floor/wall)
/// `W` = Wood platform/crate (soft destructible)
/// `H` = Ladder
/// `^` = Spikes (deadly hazard)
/// `P` = Player spawn
/// `B` = Red explosive barrel
/// `C` = Bro Cage (rescue for +1 life & random bro switch)
/// `F` = Checkpoint Flag
/// `X` = Helicopter extraction LZ (helipad)
/// `g` = Enemy Grunt (rifleman)
/// `d` = Enemy Bomber (dynamite runner)
/// `k` = Enemy Heavy (armored burst gunner)
/// `r` = Enemy Grenadier (arcing frag grenade thrower)
/// `s` = Enemy Spotter (calls one bounded reinforcement wave with flare)
/// `t` = Enemy Turret (sector-locked machine-gun nest with overheat cooldown)
/// `V` = Armored Vehicle Boss ("IRON RHINO" two-phase APC)
pub fn build_level(index: usize) -> LevelSpawnData {
    match index {
        0 => parse_level("JUNGLE OUTPOST", LEVEL_1_ASCII),
        _ => parse_level("IRON FORTRESS", LEVEL_2_ASCII),
    }
}

pub fn level_count() -> usize {
    2
}

pub fn parse_level(name: &'static str, ascii: &str) -> LevelSpawnData {
    let rows: Vec<&str> = ascii
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.is_empty())
        .collect();

    let height = rows.len();
    let width = rows.iter().map(|r| r.len()).max().unwrap_or(1);

    let mut map = TileMap::new(width, height);
    let mut player_spawn = TileMap::tile_to_world(3, 5);
    let mut checkpoint = None;
    let mut helicopter = TileMap::tile_to_world(width.saturating_sub(5), 6);
    let mut boss_spawn = None;
    let mut cages = Vec::new();
    let mut barrels = Vec::new();
    let mut enemies = Vec::new();

    // ASCII row 0 is top of level => map y = height - 1
    for (row_idx, line) in rows.iter().enumerate() {
        let y = height - 1 - row_idx;
        for (x, ch) in line.chars().enumerate() {
            let world_pos = TileMap::tile_to_world(x, y);
            match ch {
                '#' => map.set(x, y, TileKind::Dirt),
                'S' => map.set(x, y, TileKind::Stone),
                '=' => map.set(x, y, TileKind::Bedrock),
                'W' => map.set(x, y, TileKind::Wood),
                'H' => map.set(x, y, TileKind::Ladder),
                '^' => map.set(x, y, TileKind::Spikes),
                'P' => player_spawn = world_pos,
                'B' => barrels.push(world_pos),
                'C' => cages.push(world_pos),
                'F' => checkpoint = Some(world_pos),
                'X' => helicopter = world_pos,
                'V' => boss_spawn = Some(world_pos),
                'g' => enemies.push((world_pos, EnemySpawnKind::Grunt)),
                'd' => enemies.push((world_pos, EnemySpawnKind::Bomber)),
                'k' => enemies.push((world_pos, EnemySpawnKind::Heavy)),
                'r' => enemies.push((world_pos, EnemySpawnKind::Grenadier)),
                's' => enemies.push((world_pos, EnemySpawnKind::Spotter)),
                't' => enemies.push((world_pos, EnemySpawnKind::Turret)),
                _ => {}
            }
        }
    }

    // Upgrade exposed top dirt tiles to GrassDirt for crisp jungle look
    for y in 0..height {
        for x in 0..width {
            if map.get_kind(x as i32, y as i32) == TileKind::Dirt {
                let above = map.get_kind(x as i32, y as i32 + 1);
                if !above.is_solid() {
                    map.set(x, y, TileKind::GrassDirt);
                }
            }
        }
    }
    // Clear initial dirty queue since level spawn will instantiate all tiles fresh
    let _ = map.take_dirty_tiles();

    LevelSpawnData {
        name,
        map,
        player_spawn,
        checkpoint,
        helicopter,
        boss_spawn,
        cages,
        barrels,
        enemies,
    }
}

/// Level 1: 96 x 20 — Jungle Outpost
/// Features:
/// - Starting cliff & dirt barrier to blast through
/// - Barrel chain reaction guardhouse + first Bro Cage
/// - Spike ravine with wooden bridge (you can drop enemies into spikes!) & ladder climb
/// - Concrete bunker (stone walls + barrels inside)
/// - Midway Checkpoint Flag
/// - Multi-story fortress tower with ladders, bombers, heavy gunner & second Bro Cage
/// - Final explosive barrel gauntlet leading to the Helipad Extraction Zone!
const LEVEL_1_ASCII: &str = r#"
................................................................................................
................................................................................................
................................................................................................
................................................................................................
.........................................................................g....B..g..............
........................................................................HSSSWWWWSSH.............
...................................................g...B..C.............H.........H.............
..................................................H#########H...........H..k...C..H.............
.....................g..B..C..............H.......H.........H...........HWWWWWWWWWH.............
....................HWWWWWWWH.............H..d..B.H....k....H...........H....B....H.............
..........g..B..g...H.......H......g..B...HSSSSSSSH.........H.....g..d..H...g..B..H.............
...P......#######...H...g...H.....######..H.......H..B...B..H....######.HSSSSSSSSSH........X....
########..#######...H..B..B.H..W..######..H...F...H..#####..H....######.H....g....H..WWWSSSSSSSS
########..#######...#########..W..######..#########..#####..H..B.######.###########..WWWSSSSSSSS
########..#######...#########WWWW#######..#########..#####..###########.###########.....SSSSSSSS
########..#######...#########WWWW#######..#########..#####..###########.###########.....SSSSSSSS
########..#######...#########....#######..#########..#####..###########.###########.....SSSSSSSS
########^^#######^^^#########^^^^#######^^#########^^#####^^###########^###########^^^^^SSSSSSSS
================================================================================================
================================================================================================
"#;

/// Level 2: 112 x 22 — Iron Fortress + Iron Rhino Boss Arena
/// Features:
/// - Steep stone ramparts, fortified turret nest (flank over top or drop its bridge!),
///   grenadiers, spotter with flare call, destructible tunnels, deep blast craters
/// - Two Bro Cages, midway Checkpoint, and a final courtyard Boss Arena with collapsible
///   overhead wooden catwalks above the Iron Rhino APC (`V`) right before the Helipad LZ (`X`)!
const LEVEL_2_ASCII: &str = r#"
................................................................................................................
................................................................................................................
................................................................................................................
................................................................................................................
................................................................................................................
...............................................................g..B..C..g.......................................
..............................................................HWWWWWWWWWWH......................................
.......................................r..B..k................H..........H......................................
......................................HSSSSSSSH...............H..d....B..H..........k...B..s....................
...................g..B..r............H.......H...............H..######..H.........HSSSSSSSSH....HWWWWWWWH......
..................H#######H...........H..C..B.H......g..B..d..H..........H.........H........H....H.......H......
..................H.......H...........HSSSSSSSH.....H#######H.H....t.....H.........H..C..B..H....H.......H......
.........g..B..d..H...t...H....s..B...H.......H.....H.......H.HSSSSSSSSSSH...g..B..HWWWWWWWWH....H.......H......
...P....WWWWWWWWW.H..B.B..H...######..H...F...H.....H..B.B..H.H..........H..######.H........H....H....V..H...X..
######..#########.#SSSSSSS#...######..#########..W..#########.#....g.....#..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#.......#...######..#########..W..#########.#..B....B..#..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#...g...#WWW######..#########WWW..#########.#..######..#..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#########WWW######..#########.....#########.############..######.##########..SSSSSSSSSSSSSSSSS
######..#########.#########...######..#########.....#########.############..######.##########..SSSSSSSSSSSSSSSSS
######^^#########^^^^^^^^^^...######^^#########^^^^^#########^############^^######^##########^^SSSSSSSSSSSSSSSSS
================================================================================================================
================================================================================================================
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_levels_parse_with_all_key_gameplay_elements() {
        for idx in 0..level_count() {
            let lvl = build_level(idx);
            assert!(lvl.map.width >= 80, "level {} too narrow", idx);
            assert!(lvl.map.height >= 18, "level {} too short", idx);
            assert!(lvl.checkpoint.is_some(), "level {} missing checkpoint", idx);
            assert!(lvl.cages.len() >= 2, "level {} needs >=2 bro cages", idx);
            assert!(
                lvl.barrels.len() >= 8,
                "level {} needs explosive barrels",
                idx
            );
            assert!(lvl.enemies.len() >= 8, "level {} needs enemies", idx);
        }
    }
}
