//! Core simulation constants and gameplay tuning parameters.

pub const TILE_SIZE: f32 = 16.0;
pub const PIXEL_SCALE: f32 = 3.0; // Camera zoom so 16x16 tiles render crisp at 48x48 screen px

// Physics
pub const GRAVITY: f32 = 980.0;
pub const MAX_FALL_SPEED: f32 = 420.0;
pub const WALL_SLIDE_SPEED: f32 = 75.0;
pub const WALL_CLIMB_SPEED: f32 = 115.0;
pub const LADDER_CLIMB_SPEED: f32 = 130.0;

// Player movement
pub const PLAYER_HALF_W: f32 = 5.0;
pub const PLAYER_HALF_H: f32 = 7.0;
pub const PLAYER_RUN_SPEED: f32 = 148.0;
pub const PLAYER_ACCEL_GROUND: f32 = 1400.0;
pub const PLAYER_ACCEL_AIR: f32 = 900.0;
pub const PLAYER_JUMP_SPEED: f32 = 315.0;
pub const PLAYER_WALL_JUMP_X: f32 = 175.0;
pub const PLAYER_WALL_JUMP_Y: f32 = 295.0;
pub const COYOTE_TIME: f32 = 0.11;
pub const JUMP_BUFFER_TIME: f32 = 0.12;
pub const INVULN_DURATION: f32 = 1.4;

// Enemy dimensions & speeds
pub const ENEMY_HALF_W: f32 = 5.5;
pub const ENEMY_HALF_H: f32 = 7.0;
pub const GRUNT_SPEED: f32 = 52.0;
pub const BOMBER_SPEED: f32 = 118.0;
pub const HEAVY_SPEED: f32 = 36.0;

// Barrel & Explosion tuning
pub const BARREL_HALF_W: f32 = 5.5;
pub const BARREL_HALF_H: f32 = 7.0;
pub const BARREL_BLAST_RADIUS: f32 = 44.0;
pub const BARREL_BLAST_DAMAGE: i32 = 95;
pub const BARREL_CHAIN_DELAY: f32 = 0.09;

// Tile HP values
pub const DIRT_HP: i32 = 24;
pub const STONE_HP: i32 = 85;
pub const WOOD_HP: i32 = 18;

// Z-layers (2D depth ordering)
pub const Z_BG_FAR: f32 = -50.0;
pub const Z_BG_MID: f32 = -40.0;
pub const Z_BG_NEAR: f32 = -30.0;
pub const Z_BACKWALL: f32 = -12.0;
pub const Z_DECOR_BG: f32 = -4.0;
pub const Z_TILES: f32 = 0.0;
pub const Z_OVERHANG: f32 = 2.0;
pub const Z_PROPS: f32 = 5.0;
pub const Z_ENEMIES: f32 = 10.0;
pub const Z_PLAYER: f32 = 12.0;
pub const Z_HELICOPTER: f32 = 14.0;
pub const Z_PROJECTILES: f32 = 16.0;
pub const Z_FX: f32 = 22.0;
pub const Z_ALERT: f32 = 25.0;

// Window defaults
pub const WINDOW_WIDTH: u32 = 1280;
pub const WINDOW_HEIGHT: u32 = 720;
