use bevy::prelude::*;

use crate::assets::{GameSprites, SoundBank};
use crate::constants::{
    COYOTE_TIME, GRAVITY, INVULN_DURATION, JUMP_BUFFER_TIME, LADDER_CLIMB_SPEED, MAX_FALL_SPEED,
    PLAYER_ACCEL_AIR, PLAYER_ACCEL_GROUND, PLAYER_HALF_H, PLAYER_HALF_W, PLAYER_JUMP_SPEED,
    PLAYER_RUN_SPEED, PLAYER_WALL_JUMP_X, PLAYER_WALL_JUMP_Y, WALL_CLIMB_SPEED, WALL_SLIDE_SPEED,
    Z_PLAYER,
};
use crate::entities::combat::{
    Projectile, ProjectileKind, fire_primary_weapon, fire_special_weapon, trigger_melee_slash,
};
use crate::game_state::{GameProgress, GameState, LevelEntity, TimeSlow};
use crate::juice::{Hitstop, ScreenShake, spawn_burst_particles, spawn_foot_dust};
use crate::world::LevelWorld;
use crate::world::physics::{
    find_safe_respawn_pos, move_and_collide, overlaps_hazard, overlaps_ladder,
};
use crate::world::tilemap::TileMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BroType {
    Rambro,
    Brommando,
    Broracus,
    Brodell,
    BroHard,
    MacBrover,
    Brade,
    BroDredd,
    BroInBlack,
    Snake,
    Brominator,
    Brobocop,
    Indiana,
    Ash,
    Anderbro,
    Boondock,
    Brochete,
    Bronan,
    Ripbro,
    TimeBro,
    Broniversal,
    Broddock,
    Cherry,
    BroMax,
    Brode,
    Dbs7,
    Brodator,
    Brocketeer,
    Broheart,
    Brofessional,
    Broden,
    Brolander,
    DirtyBrory,
    TankBro,
    BroLee,
    Xebro,
    DemolitionBro,
    BurtBrommer,
    SethBrondle,
    Broffy,
    Desperabro,
    BroneyRoss,
    LeeBroxmas,
    BronnarJensen,
    BroCaesar,
    BroctorDeath,
    TollBroad,
    TrentBroser,
}

impl BroType {
    /// Full roster in slot order (matches the roadmap roster table).
    pub const ALL: [BroType; 48] = [
        BroType::Rambro,
        BroType::Brommando,
        BroType::Broracus,
        BroType::Brodell,
        BroType::BroHard,
        BroType::MacBrover,
        BroType::Brade,
        BroType::BroDredd,
        BroType::BroInBlack,
        BroType::Snake,
        BroType::Brominator,
        BroType::Brobocop,
        BroType::Indiana,
        BroType::Ash,
        BroType::Anderbro,
        BroType::Boondock,
        BroType::Brochete,
        BroType::Bronan,
        BroType::Ripbro,
        BroType::TimeBro,
        BroType::Broniversal,
        BroType::Broddock,
        BroType::Cherry,
        BroType::BroMax,
        BroType::Brode,
        BroType::Dbs7,
        BroType::Brodator,
        BroType::Brocketeer,
        BroType::Broheart,
        BroType::Brofessional,
        BroType::Broden,
        BroType::Brolander,
        BroType::DirtyBrory,
        BroType::TankBro,
        BroType::BroLee,
        BroType::Xebro,
        BroType::DemolitionBro,
        BroType::BurtBrommer,
        BroType::SethBrondle,
        BroType::Broffy,
        BroType::Desperabro,
        BroType::BroneyRoss,
        BroType::LeeBroxmas,
        BroType::BronnarJensen,
        BroType::BroCaesar,
        BroType::BroctorDeath,
        BroType::TollBroad,
        BroType::TrentBroser,
    ];

    pub fn name(self) -> &'static str {
        match self {
            BroType::Rambro => "RAMBRO",
            BroType::Brommando => "BROMMANDO",
            BroType::Broracus => "B.A. BRORACUS",
            BroType::Brodell => "BRODELL WALKER",
            BroType::BroHard => "BRO HARD",
            BroType::MacBrover => "MACBROVER",
            BroType::Brade => "BRADE",
            BroType::BroDredd => "BRO DREDD",
            BroType::BroInBlack => "BRO IN BLACK",
            BroType::Snake => "SNAKE BROSKIN",
            BroType::Brominator => "BROMINATOR",
            BroType::Brobocop => "BROBOCOP",
            BroType::Indiana => "INDIANA BRONES",
            BroType::Ash => "ASH BROLLIAMS",
            BroType::Anderbro => "MR. ANDERBRO",
            BroType::Boondock => "THE BOONDOCK BROS",
            BroType::Brochete => "BROCHETE",
            BroType::Bronan => "BRONAN THE BROBARIAN",
            BroType::Ripbro => "ELLEN RIPBRO",
            BroType::TimeBro => "TIME BRO",
            BroType::Broniversal => "BRONIVERSAL SOLDIER",
            BroType::Broddock => "COL. JAMES BRODDOCK",
            BroType::Cherry => "CHERRY BROLING",
            BroType::BroMax => "BRO MAX",
            BroType::Brode => "THE BRODE",
            BroType::Dbs7 => "DOUBLE BRO SEVEN",
            BroType::Brodator => "THE BRODATOR",
            BroType::Brocketeer => "THE BROCKETEER",
            BroType::Broheart => "BROHEART",
            BroType::Brofessional => "THE BROFESSIONAL",
            BroType::Broden => "BRODEN",
            BroType::Brolander => "THE BROLANDER",
            BroType::DirtyBrory => "DIRTY BRORY",
            BroType::TankBro => "TANK BRO",
            BroType::BroLee => "BRO LEE",
            BroType::Xebro => "XEBRO",
            BroType::DemolitionBro => "DEMOLITION BRO",
            BroType::BurtBrommer => "BURT BROMMER",
            BroType::SethBrondle => "SETH BRONDLE",
            BroType::Broffy => "BROFFY",
            BroType::Desperabro => "DESPERABRO",
            BroType::BroneyRoss => "BRONEY ROSS",
            BroType::LeeBroxmas => "LEE BROXMAS",
            BroType::BronnarJensen => "BRONNAR JENSEN",
            BroType::BroCaesar => "BRO CAESAR",
            BroType::BroctorDeath => "BROCTOR DEATH",
            BroType::TollBroad => "TOLL BROAD",
            BroType::TrentBroser => "TRENT BROSER",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            BroType::Rambro => "M60 + INFANTRY GRENADE",
            BroType::Brommando => "M202 FLASH + ROCKET SALVO",
            BroType::Broracus => "FLAMETHROWER + FIRE GRENADE",
            BroType::Brodell => "SHOTGUN + AIR STRIKE",
            BroType::BroHard => "DUAL SMGS + FLASHBANG",
            BroType::MacBrover => "TNT + TURKEY BOMB",
            BroType::Brade => "KATANA + AIR DASH",
            BroType::BroDredd => "LAWGIVER + RC MISSILE",
            BroType::BroInBlack => "NOISY CRICKET + NEURALYZER",
            BroType::Snake => "MAC10S + HOLOGRAM",
            BroType::Brominator => "MINIGUN + ENDOSKELETON",
            BroType::Brobocop => "AUTO-9 + TARGETING",
            BroType::Indiana => "WHIP + PIERCING REVOLVER",
            BroType::Ash => "BOOMSTICK + CHAINSAW",
            BroType::Anderbro => "PUNCH + BULLET SHIELD",
            BroType::Boondock => "DUAL BERETTAS + BACKUP",
            BroType::Brochete => "DUAL MACHETES + FLURRY",
            BroType::Bronan => "ATLANTEAN SWORD + LUNGE",
            BroType::Ripbro => "PULSE RIFLE + FLAMETHROWER",
            BroType::TimeBro => "BRORETTA + TIME SLOW",
            BroType::Broniversal => "PROTECTOR + ADRENALINE",
            BroType::Broddock => "GRENADE LAUNCHER + CLUSTER",
            BroType::Cherry => "LEG MG + ROCKET JUMP",
            BroType::BroMax => "DRAGON BREATH + BROMERANG",
            BroType::Brode => "KATANA + EXPLODING HEART",
            BroType::Dbs7 => "PPK + FOUR GADGETS",
            BroType::Brodator => "SPEAR + THE HUNT",
            BroType::Brocketeer => "LUGER + ROCKET DIVE",
            BroType::Broheart => "CLAYMORE + FREEDOM RUSH",
            BroType::Brofessional => "BERETTA + TILDA WAVE",
            BroType::Broden => "LIGHTNING + TORPEDO LUNGE",
            BroType::Brolander => "LONG SWORD + QUICKENING",
            BroType::DirtyBrory => "MAGNUM + MOLOTOV",
            BroType::TankBro => "BAZOOKA + TANK SUMMON",
            BroType::BroLee => "KUNG FU + SLOW-MOTION",
            BroType::Xebro => "SWORD + CHAKRAM",
            BroType::DemolitionBro => "GRENADE + CRYO BOMB",
            BroType::BurtBrommer => "SNIPER + MAGIC BULLET",
            BroType::SethBrondle => "ACID + TELEPORT",
            BroType::Broffy => "STAKES + HOLY WATER",
            BroType::Desperabro => "DUAL SHOTGUNS + MARIACHI",
            BroType::BroneyRoss => "TWIN KIMBERS + STICKY BOMBS",
            BroType::LeeBroxmas => "THROWING KNIVES + KNIFE RAIN",
            BroType::BronnarJensen => "STICKY LAUNCHER + RC CAR",
            BroType::BroCaesar => "MINIGUN + GUN JUMP",
            BroType::BroctorDeath => "DIRECTED KNIFE + IMPALE DASH",
            BroType::TollBroad => "DRAGON BREATH + FIRE GRENADE",
            BroType::TrentBroser => "AA-12 + AIR STRIKE",
        }
    }

    pub fn primary_cooldown(self) -> f32 {
        match self {
            BroType::Rambro => 0.095,
            BroType::Brommando => 0.52,
            BroType::Broracus => 0.09,
            BroType::Brodell => 0.42,
            BroType::BroHard => 0.06,
            BroType::MacBrover => 0.32,
            BroType::Brade => 0.34,
            BroType::BroDredd => 0.33,
            BroType::BroInBlack => 0.34,
            BroType::Snake => 0.09,
            BroType::Brominator => 0.055,
            BroType::Brobocop => 0.12,
            BroType::Indiana => 0.3,
            BroType::Ash => 0.5,
            BroType::Anderbro => 0.22,
            BroType::Boondock => 0.18,
            BroType::Brochete => 0.24,
            BroType::Bronan => 0.4,
            BroType::Ripbro => 0.12,
            BroType::TimeBro => 0.22,
            BroType::Broniversal => 0.32,
            BroType::Broddock => 0.2,
            BroType::Cherry => 0.09,
            BroType::BroMax => 0.44,
            BroType::Brode => 0.2,
            BroType::Dbs7 => 0.3,
            BroType::Brodator => 0.5,
            BroType::Brocketeer => 0.15,
            BroType::Broheart => 0.3,
            BroType::Brofessional => 0.18,
            BroType::Broden => 0.09,
            BroType::Brolander => 0.32,
            BroType::DirtyBrory => 0.26,
            BroType::TankBro => 0.85,
            BroType::BroLee => 0.24,
            BroType::Xebro => 0.3,
            BroType::DemolitionBro => 0.6,
            BroType::BurtBrommer => 0.7,
            BroType::SethBrondle => 0.3,
            BroType::Broffy => 0.3,
            BroType::Desperabro => 0.75,
            BroType::BroneyRoss => 0.2,
            BroType::LeeBroxmas => 0.18,
            BroType::BronnarJensen => 0.48,
            BroType::BroCaesar => 0.055,
            BroType::BroctorDeath => 0.18,
            BroType::TollBroad => 0.42,
            BroType::TrentBroser => 0.24,
        }
    }

    pub fn max_specials(self) -> i32 {
        match self {
            // The endoskeleton is a one-shot panic button, like the original.
            BroType::Brominator => 1,
            _ => 3,
        }
    }
}

#[derive(Component)]
pub struct Player {
    pub vel: Vec2,
    pub facing: f32, // 1.0 = right, -1.0 = left
    pub on_ground: bool,
    pub on_ladder: bool,
    pub wall_dir: i32, // -1 left wall, 1 right wall, 0 none
    pub coyote_timer: f32,
    pub jump_buffer: f32,
    pub fire_cooldown: f32,
    pub special_cooldown: f32,
    pub melee_cooldown: f32,
    pub invuln_timer: f32,
    /// Seconds the trigger has been held (Brominator spin-up, Brobocop charge).
    pub fire_spinup: f32,
    /// Seconds of bullet-shield left (Mr. Anderbro); 0 = shield down.
    pub shield_timer: f32,
    /// Seconds of adrenaline left (Broniversal); 0 = normal pace.
    pub adrenaline_timer: f32,
    /// Double Bro Seven's gadget cycle position.
    pub gadget_index: u8,
    /// Dirty Brory's cylinder: shots fired since the last reload.
    pub primary_shots: u8,
    /// Demolition Bro: the next trigger pull sets off the live grenade.
    pub detonator: bool,
    pub anim_time: f32,
    /// Brief weapon-recoil pose timer for snappy visual kickback on fire.
    pub fire_kick: f32,
    pub dust_timer: f32,
    /// Seconds to display the floating `P1` speech bubble over the hero at mission start.
    pub p1_timer: f32,
    pub climbing_rope: bool,
}

#[derive(Resource, Debug, Default, Clone, Copy)]
pub struct ActionInput {
    pub move_x: f32,
    pub move_y: f32,
    pub jump_held: bool,
    pub jump_just_pressed: bool,
    pub shoot_held: bool,
    pub shoot_just_pressed: bool,
    pub special_just_pressed: bool,
    pub melee_just_pressed: bool,
    pub restart_just_pressed: bool,
    pub confirm_just_pressed: bool,
}

pub fn read_action_input(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    gamepads: &Query<&Gamepad>,
) -> ActionInput {
    let mut inp = ActionInput::default();

    if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) {
        inp.move_x -= 1.0;
    }
    if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) {
        inp.move_x += 1.0;
    }
    if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) {
        inp.move_y += 1.0;
    }
    if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) {
        inp.move_y -= 1.0;
    }

    inp.jump_held =
        keys.pressed(KeyCode::Space) || keys.pressed(KeyCode::KeyZ) || keys.pressed(KeyCode::KeyK);
    inp.jump_just_pressed = keys.just_pressed(KeyCode::Space)
        || keys.just_pressed(KeyCode::KeyZ)
        || keys.just_pressed(KeyCode::KeyK);

    inp.shoot_held = keys.pressed(KeyCode::KeyJ)
        || keys.pressed(KeyCode::KeyX)
        || mouse.pressed(MouseButton::Left);
    inp.shoot_just_pressed = keys.just_pressed(KeyCode::KeyJ)
        || keys.just_pressed(KeyCode::KeyX)
        || mouse.just_pressed(MouseButton::Left);

    inp.special_just_pressed = keys.just_pressed(KeyCode::KeyL)
        || keys.just_pressed(KeyCode::KeyC)
        || mouse.just_pressed(MouseButton::Right);

    inp.melee_just_pressed = keys.just_pressed(KeyCode::KeyE)
        || keys.just_pressed(KeyCode::KeyV)
        || keys.just_pressed(KeyCode::ShiftLeft)
        || keys.just_pressed(KeyCode::ShiftRight);

    inp.restart_just_pressed = keys.just_pressed(KeyCode::KeyR);
    inp.confirm_just_pressed =
        keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space);

    // Merge connected gamepads (Bevy gilrs)
    for pad in gamepads.iter() {
        let sx = pad.get(GamepadAxis::LeftStickX).unwrap_or(0.0);
        let sy = pad.get(GamepadAxis::LeftStickY).unwrap_or(0.0);
        if sx.abs() > 0.2 {
            inp.move_x = (inp.move_x + sx).clamp(-1.0, 1.0);
        }
        if sy.abs() > 0.2 {
            inp.move_y = (inp.move_y + sy).clamp(-1.0, 1.0);
        }
        if pad.pressed(GamepadButton::DPadLeft) {
            inp.move_x = -1.0;
        }
        if pad.pressed(GamepadButton::DPadRight) {
            inp.move_x = 1.0;
        }
        if pad.pressed(GamepadButton::DPadUp) {
            inp.move_y = 1.0;
        }
        if pad.pressed(GamepadButton::DPadDown) {
            inp.move_y = -1.0;
        }

        if pad.pressed(GamepadButton::South) {
            inp.jump_held = true;
        }
        if pad.just_pressed(GamepadButton::South) {
            inp.jump_just_pressed = true;
            inp.confirm_just_pressed = true;
        }
        if pad.pressed(GamepadButton::West) || pad.pressed(GamepadButton::RightTrigger2) {
            inp.shoot_held = true;
        }
        if pad.just_pressed(GamepadButton::West) || pad.just_pressed(GamepadButton::RightTrigger2) {
            inp.shoot_just_pressed = true;
        }
        if pad.just_pressed(GamepadButton::North) || pad.just_pressed(GamepadButton::LeftTrigger2) {
            inp.special_just_pressed = true;
        }
        if pad.just_pressed(GamepadButton::East) || pad.just_pressed(GamepadButton::RightTrigger) {
            inp.melee_just_pressed = true;
        }
        if pad.just_pressed(GamepadButton::Select) {
            inp.restart_just_pressed = true;
        }
        if pad.just_pressed(GamepadButton::Start) {
            inp.confirm_just_pressed = true;
        }
    }

    inp.move_x = inp.move_x.clamp(-1.0, 1.0);
    inp.move_y = inp.move_y.clamp(-1.0, 1.0);
    inp
}

/// Dedicated weapon overlay child entity playing each Bro's original `*_gun_anim`
/// (idle held weapon -> 3-frame firing recoil / muzzle flash / sword slash arc).
#[derive(Component)]
pub struct PlayerGunVisual;

/// Iconic floating white/blue `P1` speech bubble above the hero on mission start.
#[derive(Component)]
pub struct PlayerP1Bubble;

/// Duration (seconds) of each bro's original 3-frame `*_gun_anim` firing/slash animation.
const GUN_FIRE_ANIM_DURATION: f32 = 0.14;

pub fn spawn_player(
    commands: &mut Commands,
    sprites: &GameSprites,
    pos: Vec2,
    bro: BroType,
) -> Entity {
    let frames = sprites.anim.bro_frames(bro);
    commands
        .spawn((
            LevelEntity,
            Player {
                vel: Vec2::ZERO,
                facing: 1.0,
                on_ground: false,
                on_ladder: false,
                wall_dir: 0,
                coyote_timer: 0.0,
                jump_buffer: 0.0,
                fire_cooldown: 0.0,
                special_cooldown: 0.0,
                melee_cooldown: 0.0,
                invuln_timer: INVULN_DURATION,
                fire_spinup: 0.0,
                shield_timer: 0.0,
                adrenaline_timer: 0.0,
                gadget_index: 0,
                primary_shots: 0,
                detonator: false,
                anim_time: 0.0,
                fire_kick: 0.0,
                dust_timer: 0.0,
                p1_timer: 4.5,
                climbing_rope: false,
            },
            Sprite {
                image: frames.idle.clone(),
                custom_size: Some(Vec2::splat(32.0)),
                ..default()
            },
            Transform::from_xyz(pos.x, pos.y, Z_PLAYER),
        ))
        .with_children(|parent| {
            parent.spawn((
                PlayerGunVisual,
                Sprite {
                    image: frames.gun_idle.clone(),
                    custom_size: Some(Vec2::splat(32.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 0.0, 0.15),
            ));
            parent.spawn((
                PlayerP1Bubble,
                Sprite {
                    image: sprites.vfx.bubble_p1.clone(),
                    custom_size: Some(Vec2::splat(18.0)),
                    ..default()
                },
                Transform::from_xyz(0.0, 22.0, 0.25),
            ));
        })
        .id()
}

/// Core player movement, coyote time, jump buffer, wall-slide/wall-climb, ladders, and combat triggers.
#[allow(clippy::too_many_arguments)]
pub fn update_player(
    mut commands: Commands,
    time: Res<Time>,
    inp: Res<ActionInput>,
    hitstop: Res<Hitstop>,
    level_world: Res<LevelWorld>,
    mut progress: ResMut<GameProgress>,
    slow_field: Option<ResMut<TimeSlow>>,
    mut shake: ResMut<ScreenShake>,
    mut next_state: ResMut<NextState<GameState>>,
    sprites: Res<GameSprites>,
    sounds: Res<SoundBank>,
    mut player_q: Query<(&mut Player, &mut Transform, &mut Sprite)>,
    proj_q: Query<&Projectile>,
) {
    if hitstop.is_active() {
        return;
    }

    let dt = time.delta_secs().min(0.05);

    let Ok((mut player, mut tf, mut sprite)) = player_q.single_mut() else {
        return;
    };

    if player.climbing_rope {
        return;
    }

    let half = Vec2::new(PLAYER_HALF_W, PLAYER_HALF_H);

    // Tick timers
    player.fire_cooldown = (player.fire_cooldown - dt).max(0.0);
    player.special_cooldown = (player.special_cooldown - dt).max(0.0);
    player.melee_cooldown = (player.melee_cooldown - dt).max(0.0);
    player.invuln_timer = (player.invuln_timer - dt).max(0.0);
    player.shield_timer = (player.shield_timer - dt).max(0.0);
    player.adrenaline_timer = (player.adrenaline_timer - dt).max(0.0);
    player.fire_kick = (player.fire_kick - dt).max(0.0);
    player.dust_timer = (player.dust_timer - dt).max(0.0);

    if inp.move_x.abs() > 0.1 {
        player.facing = inp.move_x.signum();
    }

    let bro = progress.current_bro;
    let adrenaline = player.adrenaline_timer > 0.0;
    let run_speed = if adrenaline {
        PLAYER_RUN_SPEED * 1.45
    } else {
        PLAYER_RUN_SPEED
    };
    let slow_active = slow_field
        .as_deref()
        .map(|s| s.timer > 0.0)
        .unwrap_or(false);
    if slow_active && let Some(mut slow) = slow_field {
        slow.timer = (slow.timer - dt).max(0.0);
        if slow.timer <= 0.0 {
            commands.remove_resource::<TimeSlow>();
        }
    } else if slow_field.as_deref().is_some_and(|s| s.timer <= 0.0) {
        commands.remove_resource::<TimeSlow>();
    }
    // Coyote time & jump buffer
    if player.on_ground {
        player.coyote_timer = COYOTE_TIME;
    } else {
        player.coyote_timer = (player.coyote_timer - dt).max(0.0);
    }

    if inp.jump_just_pressed {
        player.jump_buffer = JUMP_BUFFER_TIME;
    } else {
        player.jump_buffer = (player.jump_buffer - dt).max(0.0);
    }

    // Ladder engagement
    let touching_ladder = overlaps_ladder(&level_world.map, tf.translation.truncate(), half);
    if touching_ladder && inp.move_y.abs() > 0.25 {
        player.on_ladder = true;
    } else if !touching_ladder {
        player.on_ladder = false;
    }

    if player.on_ladder {
        player.vel.x = inp.move_x * PLAYER_RUN_SPEED * 0.65;
        player.vel.y = inp.move_y * LADDER_CLIMB_SPEED;
        if player.jump_buffer > 0.0 {
            player.on_ladder = false;
            player.jump_buffer = 0.0;
            player.vel.y = PLAYER_JUMP_SPEED;
            sounds.play(&mut commands, sounds.jump.clone(), 0.35);
        }
    } else {
        // Horizontal movement with snappy ground/air acceleration
        let target_vx = inp.move_x * run_speed;
        let accel = if player.on_ground {
            PLAYER_ACCEL_GROUND
        } else {
            PLAYER_ACCEL_AIR
        };
        let delta_vx = target_vx - player.vel.x;
        let max_step = accel * dt;
        if delta_vx.abs() <= max_step {
            player.vel.x = target_vx;
        } else {
            player.vel.x += delta_vx.signum() * max_step;
        }

        // Wall-climb & wall-slide (essential for climbing out of blast craters!)
        let against_wall = !player.on_ground && player.wall_dir != 0;
        let pressing_into_wall = against_wall && (inp.move_x * player.wall_dir as f32 > 0.15);

        if player.wall_dir != 0 && inp.move_y > 0.25 && player.vel.y <= WALL_CLIMB_SPEED {
            // Active wall-climbing upward!
            player.vel.y = WALL_CLIMB_SPEED;
            if player.dust_timer <= 0.0 {
                player.dust_timer = 0.14;
                let dust_pos = tf.translation.truncate()
                    + Vec2::new(player.wall_dir as f32 * PLAYER_HALF_W, -2.0);
                spawn_burst_particles(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    dust_pos,
                    2,
                    Color::srgb(0.75, 0.7, 0.6),
                    35.0,
                    0.22,
                );
            }
        } else {
            // Apply gravity
            if bro == BroType::SethBrondle && inp.jump_held && player.vel.y < 150.0 {
                // The fly's wings: hover-thrust while jump is held.
                player.vel.y = (player.vel.y + GRAVITY * 1.15 * dt).min(160.0);
            }
            player.vel.y = (player.vel.y - GRAVITY * dt).max(-MAX_FALL_SPEED);

            // Wall slide slow descent
            if pressing_into_wall && player.vel.y < -WALL_SLIDE_SPEED {
                player.vel.y = -WALL_SLIDE_SPEED;
                if player.dust_timer <= 0.0 {
                    player.dust_timer = 0.12;
                    let dust_pos = tf.translation.truncate()
                        + Vec2::new(player.wall_dir as f32 * PLAYER_HALF_W, 2.0);
                    spawn_burst_particles(
                        &mut commands,
                        &sprites,
                        &mut progress,
                        dust_pos,
                        2,
                        Color::srgb(0.78, 0.74, 0.64),
                        28.0,
                        0.2,
                    );
                }
            }
        }

        // Jump execution (ground/coyote jump OR wall jump)
        if player.jump_buffer > 0.0 {
            if player.coyote_timer > 0.0 {
                player.vel.y = PLAYER_JUMP_SPEED;
                player.on_ground = false;
                player.coyote_timer = 0.0;
                player.jump_buffer = 0.0;
                sounds.play(&mut commands, sounds.jump.clone(), 0.35);
                spawn_burst_particles(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    tf.translation.truncate() - Vec2::new(0.0, PLAYER_HALF_H),
                    5,
                    Color::srgb(0.85, 0.78, 0.65),
                    55.0,
                    0.24,
                );
            } else if against_wall {
                // Crisp wall-jump kick off the wall
                player.vel.y = PLAYER_WALL_JUMP_Y;
                player.vel.x = -(player.wall_dir as f32) * PLAYER_WALL_JUMP_X;
                player.facing = -(player.wall_dir as f32);
                player.jump_buffer = 0.0;
                sounds.play(&mut commands, sounds.jump.clone(), 0.38);
                spawn_burst_particles(
                    &mut commands,
                    &sprites,
                    &mut progress,
                    tf.translation.truncate()
                        + Vec2::new(player.wall_dir as f32 * PLAYER_HALF_W, 0.0),
                    6,
                    Color::srgb(0.9, 0.85, 0.72),
                    65.0,
                    0.26,
                );
            }
        }

        // Variable jump height cut when releasing button mid-ascent
        if !inp.jump_held && player.vel.y > 140.0 {
            player.vel.y *= 0.65;
        }

        // Cherry's machine-gun leg: holding fire mid-air nearly halts her fall.
        if bro == BroType::Cherry && inp.shoot_held && !player.on_ground {
            player.vel.y = player.vel.y.max(-60.0);
        }
    }

    // Resolve tilemap collision
    let was_on_ground = player.on_ground;
    let prev_vy = player.vel.y;
    let res = move_and_collide(
        &level_world.map,
        tf.translation.truncate(),
        player.vel,
        half,
        dt,
    );
    tf.translation.x = res.pos.x;
    tf.translation.y = res.pos.y;
    player.vel = res.vel;
    player.on_ground = res.on_ground;
    // Foot dust on hard landings, jump takeoffs, and running sprints!
    if !was_on_ground && res.on_ground && prev_vy < -140.0 {
        spawn_foot_dust(
            &mut commands,
            &sprites,
            &mut progress,
            res.pos,
            player.facing,
            true,
        );
    } else if was_on_ground && !res.on_ground && player.vel.y > 120.0 {
        spawn_foot_dust(
            &mut commands,
            &sprites,
            &mut progress,
            res.pos,
            player.facing,
            false,
        );
    } else if res.on_ground && player.vel.x.abs() > 70.0 {
        player.dust_timer -= dt;
        if player.dust_timer <= 0.0 {
            player.dust_timer = 0.14;
            spawn_foot_dust(
                &mut commands,
                &sprites,
                &mut progress,
                res.pos,
                player.facing,
                false,
            );
        }
    }
    player.wall_dir = if res.hit_wall_right {
        1
    } else if res.hit_wall_left {
        -1
    } else {
        0
    };

    // Sprite facing, 5-frame pixel animation (idle/run/jump/climb) + weapon kickback
    let frames = sprites.anim.bro_frames(bro);
    sprite.flip_x = player.facing < 0.0;
    let climbing = player.on_ladder || (!player.on_ground && player.wall_dir != 0);
    if climbing {
        if player.vel.y.abs() > 12.0 {
            player.anim_time += dt * 10.0;
        }
        sprite.image = if (player.anim_time as usize).is_multiple_of(2) {
            frames.climb.clone()
        } else {
            frames.idle.clone()
        };
    } else if !player.on_ground {
        sprite.image = frames.jump.clone();
    } else if player.vel.x.abs() > 16.0 {
        let rate = if adrenaline { 16.0 } else { 12.0 };
        player.anim_time += dt * rate;
        sprite.image = frames.run_frame(player.anim_time as usize);
    } else {
        player.anim_time = 0.0;
        sprite.image = frames.idle.clone();
    }

    // Original 2-layer Broforce animation: body stays crisp upright (NO legacy squash/tilt!)
    // while `PlayerGunVisual` plays each bro's original `*_gun_anim` firing/muzzle-flash/slash frames!
    tf.rotation = Quat::IDENTITY;
    tf.scale = Vec3::ONE;

    if player.invuln_timer > 0.0 {
        let blink = ((player.invuln_timer * 18.0) as i32) % 2 == 0;
        sprite.color = if blink {
            Color::srgba(1.0, 1.0, 1.0, 0.45)
        } else {
            Color::WHITE
        };
    } else {
        sprite.color = Color::WHITE;
    }

    // Weapons: Primary, Special, Melee
    let fire_pos = tf.translation.truncate() + Vec2::new(player.facing * 8.0, 0.5);
    let wants_shoot = inp.shoot_held || inp.shoot_just_pressed;
    let was_charging = player.fire_spinup;
    if inp.shoot_held {
        player.fire_spinup = (player.fire_spinup + dt).min(1.0);
    } else {
        // Forgive the spin-up on release: decay fast instead of resetting, so
        // burst-firing keeps the minigun warm.
        player.fire_spinup = (player.fire_spinup - 4.0 * dt).max(0.0);
    }
    // Demolition Bro: a live grenade turns the next trigger pull into the
    // detonator instead of throwing another one.
    player.detonator = bro == BroType::DemolitionBro
        && inp.shoot_just_pressed
        && proj_q.iter().any(|p| p.kind == ProjectileKind::DemoGrenade);

    if bro == BroType::Brobocop {
        // Auto-9: hold to charge the burst, release to fire it.
        if !inp.shoot_held && was_charging > 0.0 {
            let charged = was_charging >= 0.5;
            if player.fire_cooldown <= 0.0 {
                player.fire_cooldown = if adrenaline {
                    bro.primary_cooldown() * 0.5
                } else {
                    bro.primary_cooldown()
                };
                let recoil = fire_primary_weapon(
                    &mut commands,
                    &sprites,
                    &sounds,
                    &mut progress,
                    &mut shake,
                    bro,
                    fire_pos,
                    player.facing,
                    charged,
                );
                player.vel.x -= player.facing * recoil;
                player.fire_kick = GUN_FIRE_ANIM_DURATION;
                shake.add_kick(Vec2::new(
                    -player.facing * (recoil * 0.055).clamp(1.2, 4.5),
                    0.35,
                ));
            }
        }
    } else {
        // Brominator's minigun needs its spin-up before the first round flies.
        let spinup_ready = bro != BroType::Brominator || player.fire_spinup >= 0.35;
        if wants_shoot && player.fire_cooldown <= 0.0 && spinup_ready && !player.detonator {
            player.fire_cooldown = if adrenaline {
                bro.primary_cooldown() * 0.5
            } else {
                bro.primary_cooldown()
            };
            let recoil = fire_primary_weapon(
                &mut commands,
                &sprites,
                &sounds,
                &mut progress,
                &mut shake,
                bro,
                fire_pos,
                player.facing,
                false,
            );
            player.vel.x -= player.facing * recoil;
            player.fire_kick = GUN_FIRE_ANIM_DURATION;
            shake.add_kick(Vec2::new(
                -player.facing * (recoil * 0.055).clamp(1.0, 4.5),
                0.35,
            ));
            if bro == BroType::DirtyBrory {
                // Six shots, then the cylinder runs dry: slow reload.
                player.primary_shots += 1;
                if player.primary_shots >= 6 {
                    player.primary_shots = 0;
                    player.fire_cooldown = player.fire_cooldown.max(1.2);
                }
            }
        }
    }

    if inp.special_just_pressed && player.special_cooldown <= 0.0 && progress.special_charges > 0 {
        progress.special_charges -= 1;
        player.special_cooldown = 0.45;
        let gadget_index = player.gadget_index;
        let recoil = fire_special_weapon(
            &mut commands,
            &sprites,
            &sounds,
            &mut progress,
            &mut shake,
            bro,
            fire_pos,
            player.facing,
            gadget_index,
        );
        if bro == BroType::Dbs7 {
            player.gadget_index = gadget_index.wrapping_add(1);
        }
        player.vel.x -= player.facing * recoil;
        player.fire_kick = GUN_FIRE_ANIM_DURATION;
        shake.add_kick(Vec2::new(
            -player.facing * (recoil * 0.065).clamp(1.8, 6.0),
            0.6,
        ));
        match bro {
            BroType::Brade => {
                // Air Dash: brief untouchable flight along the ground.
                player.invuln_timer = player.invuln_timer.max(0.35);
                player.vel.y = player.vel.y.min(0.0);
            }
            BroType::Brominator => {
                // Endoskeleton: shed the flesh, shrug off everything for 5.5s.
                player.invuln_timer = player.invuln_timer.max(5.5);
            }
            BroType::Anderbro => {
                // Bullet Shield: catch and return fire for a couple seconds.
                player.shield_timer = player.shield_timer.max(2.5);
            }
            BroType::Broheart => {
                // Freedom Rush: FREEEEDOOMM sprint for the duration.
                player.adrenaline_timer = player.adrenaline_timer.max(7.0);
            }
            BroType::Broden => {
                // Torpedo Lunge: launch flat and untouchable.
                player.invuln_timer = player.invuln_timer.max(0.6);
                player.vel.y = player.vel.y.min(0.0);
            }
            BroType::Brolander => {
                // The Quickening: immortal while the lightning rages.
                player.invuln_timer = player.invuln_timer.max(1.5);
            }
            BroType::SethBrondle => {
                // Teleport: blink through the wall ahead.
                let start = tf.translation.truncate();
                let mut best = start;
                for step in 1..=14 {
                    let probe = start + Vec2::new(player.facing * step as f32 * 8.0, 0.0);
                    let (tx, ty) = TileMap::world_to_tile(probe);
                    if level_world.map.is_solid(tx, ty) {
                        break;
                    }
                    best = probe;
                }
                if best != start {
                    tf.translation.x = best.x;
                    player.invuln_timer = player.invuln_timer.max(0.35);
                }
                player.vel = Vec2::ZERO;
            }
            BroType::Broffy => {
                // Holy blessing: a moment of grace after the purge.
                player.invuln_timer = player.invuln_timer.max(2.0);
            }
            BroType::TimeBro => {
                // Time Slow: the world crawls for eight seconds.
                commands.insert_resource(TimeSlow { timer: 8.0 });
            }
            BroType::Broniversal => {
                // Adrenaline: sprint faster, fire quicker for four seconds.
                player.adrenaline_timer = player.adrenaline_timer.max(4.0);
            }
            BroType::Cherry => {
                // Rocket Jump: the blast kicks Cherry into the air.
                player.vel.y = player.vel.y.max(380.0);
            }
            BroType::Dbs7 if gadget_index % 4 == 1 => {
                // Jetpack: a rocket boost straight up.
                player.vel.y = player.vel.y.max(300.0);
            }
            BroType::Brocketeer => {
                // Rocket Dive: drop like a rock.
                player.vel.y = player.vel.y.min(-380.0);
            }
            BroType::BroCaesar => {
                // Minigun Jump: recoil blast launches Caesar skyward.
                player.vel.y = player.vel.y.max(360.0);
                player.invuln_timer = player.invuln_timer.max(0.35);
            }
            BroType::BroctorDeath => {
                // Impale Dash: surge flat and untouchable straight through targets.
                player.invuln_timer = player.invuln_timer.max(0.4);
                player.vel.y = player.vel.y.min(0.0);
            }
            _ => {}
        }
    }

    if inp.melee_just_pressed && player.melee_cooldown <= 0.0 {
        player.melee_cooldown = 0.28;
        player.fire_kick = GUN_FIRE_ANIM_DURATION;
        trigger_melee_slash(
            &mut commands,
            &sprites,
            &sounds,
            bro,
            tf.translation.truncate(),
            player.facing,
        );
    }

    // Hazard checks: Spikes or bottomless pit
    let pos = tf.translation.truncate();
    if pos.y < -24.0 || overlaps_hazard(&level_world.map, pos, half) {
        kill_or_respawn_player(
            &mut commands,
            &mut player,
            &mut tf,
            &level_world.map,
            &mut progress,
            &mut shake,
            &mut next_state,
            &sprites,
            &sounds,
        );
    }
}

/// Handles player lethal hit: decrements lives, respawns at checkpoint (or nearest safe ledge)
/// as a random bro, or triggers Game Over.
#[allow(clippy::too_many_arguments)]
pub fn kill_or_respawn_player(
    commands: &mut Commands,
    player: &mut Player,
    tf: &mut Transform,
    map: &TileMap,
    progress: &mut GameProgress,
    shake: &mut ScreenShake,
    next_state: &mut NextState<GameState>,
    sprites: &GameSprites,
    sounds: &SoundBank,
) {
    if player.invuln_timer > 0.0 || player.climbing_rope || progress.lives == 0 {
        return;
    }

    let death_pos = tf.translation.truncate();
    spawn_burst_particles(
        commands,
        sprites,
        progress,
        death_pos,
        18,
        Color::srgb(0.92, 0.16, 0.16),
        140.0,
        0.48,
    );
    sounds.play(commands, sounds.hurt.clone(), 0.6);
    shake.add_trauma(0.55);

    progress.lives -= 1;
    if progress.lives <= 0 {
        progress.lives = 0;
        next_state.set(GameState::GameOver);
        return;
    }

    // Respawn at checkpoint as another random bro!
    let new_bro = progress.switch_bro();
    progress.show_banner(
        new_bro.name(),
        new_bro.subtitle(),
        Color::srgb(1.0, 0.85, 0.25),
    );

    player.vel = Vec2::ZERO;
    player.on_ladder = false;
    player.on_ground = false;
    player.jump_buffer = 0.0;
    player.wall_dir = 0;
    player.coyote_timer = 0.0;
    player.fire_cooldown = 0.0;
    player.primary_shots = 0;
    player.invuln_timer = INVULN_DURATION;
    let safe_pos = find_safe_respawn_pos(map, progress.checkpoint_pos, progress.spawn_pos);
    tf.translation.x = safe_pos.x;
    tf.translation.y = safe_pos.y + 4.0;
}

type PlayerBodyFilter = (Without<PlayerGunVisual>, Without<PlayerP1Bubble>);
type PlayerGunFilter = (With<PlayerGunVisual>, Without<PlayerP1Bubble>);

pub fn sync_crew_sprite(
    time: Res<Time>,
    progress: Res<GameProgress>,
    sprites: Res<GameSprites>,
    mut player_q: Query<(&mut Player, &mut Sprite), PlayerBodyFilter>,
    mut gun_q: Query<(&mut Sprite, &mut Visibility), PlayerGunFilter>,
    mut p1_q: Query<(&mut Transform, &mut Visibility), With<PlayerP1Bubble>>,
) {
    let Ok((mut player, mut body_sprite)) = player_q.single_mut() else {
        return;
    };
    let dt = time.delta_secs();
    if player.p1_timer > 0.0 {
        let rate = if player.vel.x.abs() > 12.0 || player.fire_kick > 0.0 {
            6.5
        } else {
            1.0
        };
        player.p1_timer = (player.p1_timer - dt * rate).max(0.0);
    }
    let frames = sprites.anim.bro_frames(progress.current_bro);
    if progress.is_changed() {
        body_sprite.image = frames.idle.clone();
    }
    let climbing =
        player.on_ladder || (!player.on_ground && player.wall_dir != 0) || player.climbing_rope;
    for (mut gun_sprite, mut vis) in &mut gun_q {
        if climbing {
            *vis = Visibility::Hidden;
        } else {
            *vis = Visibility::Inherited;
            gun_sprite.flip_x = player.facing < 0.0;
            gun_sprite.color = body_sprite.color;
            gun_sprite.image = frames.gun_frame(player.fire_kick, GUN_FIRE_ANIM_DURATION);
        }
    }
    for (mut p1_tf, mut vis) in &mut p1_q {
        if player.p1_timer > 0.0 {
            *vis = Visibility::Inherited;
            p1_tf.translation.y = 22.0 + (time.elapsed_secs() * 5.0).sin() * 1.5;
        } else {
            *vis = Visibility::Hidden;
        }
    }
}
