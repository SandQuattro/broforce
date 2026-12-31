//! The turret of Hell (`WallOfGuns` with a `BossBlockSoulLauncher`): it rises
//! out of its pit before the hero and spits lost souls to the left.

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::blows::{Blows, Shell};
use crate::doodads::{
    DoodadSprites, Mook, MookExtra, MookKind, Z_DOODAD, feet_of, spawn_mook_with_vel,
};
use crate::flame_worm::enemy_step;
use crate::hanging::cell_of;
use crate::level::Doodad;
use crate::lost_soul::LostSoul;
use crate::parallax::{ParallaxCamera, TILE};
use crate::player::{
    Player, PlayerFeedback, PlayerIntro, PlayerLife, SPRITE_OFFSET_Y, raycast_solid_terrain,
};
use crate::terrain::TerrainGrid;
use crate::triggers::view_half;
use crate::vfx::{VfxEvent, emit_vfx};

const Z_TURRET: f32 = Z_DOODAD + 0.35;
/// `localWallX`.
const AXIS: f32 = 8.0;
/// The size of the pit in cells.
const PIT: (i32, i32) = (2, 4);
/// The highest row of the skull above the root, when it leaps.
const REACH: i32 = 8;

const THINK_TIME: f32 = 1.0;
/// `lookForPlayer…`: the middle and the reach of its sight to the left.
const LOOK_FROM: Vec2 = Vec2::new(0.0, 80.0);
const LOOK_REACH: Vec2 = Vec2::new(160.0, 64.0);
const SHAKE_TIME: f32 = 0.3;
/// `openSpeed` and `openYOffset`.
const RISE_SPEED: f32 = 200.0;
const TOP: f32 = 32.0;
const FALL_ACCEL: f32 = 1000.0;
const MAX_FALL: f32 = 800.0;

/// `thinkRate` of the launcher, and its pause between two looks for the prey.
const GUN_THINK_TIME: f32 = 0.5;
const GUN_LOOK_TIME: f32 = 0.25;
const FIRE_DELAY: f32 = 3.0;
const FRAME_TIME: f32 = 0.045;
const HIDDEN_FRAME: usize = 4;
const REST_FRAME: usize = 5;
const FIRE_FRAME: usize = 8;
const LAST_FRAME: usize = 15;
/// `fireOffset` from the middle of the launcher, but clear of the skull: the box
/// of a mook is higher than the open mouth.
const MUZZLE: Vec2 = Vec2::new(-21.5, 0.0);
/// `fireOffset` with `sightXOffset`.
const EYE: Vec2 = Vec2::new(-36.0, 0.0);
const SIGHT: Vec2 = Vec2::new(220.0, 180.0);
const SOUL_VEL: Vec2 = Vec2::new(-100.0, 0.0);
const SOUL_FLIGHT: f32 = 0.8;
/// How far the skull opens, and how far the launcher follows it.
const OPEN: f32 = 16.0;
const GUN_LIFT: f32 = 7.0;

const HURT_TIME: f32 = 0.05;
/// `delayedDeathTime`.
const FUSE: f32 = 0.33;
const RUIN_HP: i32 = 15;
/// The damage to the skull when the launcher blows up.
const SKULL_DAMAGE: i32 = 100;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Piece {
    Motor,
    Launcher,
    /// The two batteries: the lower jaw and the skull.
    Bottom,
    Top,
}

/// A solid part. The places are relative to the foot of the axis.
struct Model {
    piece: Piece,
    is_ruin: bool,
    hp: i32,
    /// Left, top, width and height on the sheet.
    rect: [f32; 4],
    /// The middle of the sprite, and that of the collider with its half.
    at: Vec2,
    center: Vec2,
    half: Vec2,
    z: f32,
}

const fn whole(piece: Piece, hp: i32, left: f32, y: f32, z: f32, shell: [f32; 4]) -> Model {
    let [x, dy, w, h] = shell;
    Model {
        piece,
        is_ruin: false,
        hp,
        rect: [left, 0.0, 32.0, 32.0],
        at: Vec2::new(0.0, y),
        center: Vec2::new(x, y + dy),
        half: Vec2::new(w * 0.5, h * 0.5),
        z,
    }
}

const fn ruin(piece: Piece, left: f32, top: f32, w: f32, at: Vec2) -> Model {
    Model {
        piece,
        is_ruin: true,
        hp: RUIN_HP,
        rect: [left, top, w, 16.0],
        at,
        center: at,
        half: Vec2::new(w * 0.5, 8.0),
        z: match piece {
            Piece::Launcher => -0.01,
            _ => 0.0,
        },
    }
}

const WHOLE: [Model; 4] = [
    whole(Piece::Motor, 25, 0.0, 8.0, 0.0, [0.0, 0.0, 32.0, 32.0]),
    whole(
        Piece::Launcher,
        35,
        128.0,
        40.0,
        -0.01,
        [4.0, 0.0, 24.0, 32.0],
    ),
    whole(Piece::Bottom, 25, 16.0, 40.0, 0.0, [0.0, -8.0, 32.0, 16.0]),
    whole(Piece::Top, 25, 64.0, 40.0, 0.01, [0.0, 8.0, 32.0, 16.0]),
];

/// `brokenState` of every piece.
const RUINS: [Model; 11] = [
    ruin(Piece::Motor, 1312.0, 16.0, 16.0, Vec2::new(-8.0, 0.0)),
    ruin(Piece::Motor, 1312.0, 0.0, 16.0, Vec2::new(-8.0, 16.0)),
    ruin(Piece::Motor, 1328.0, 0.0, 16.0, Vec2::new(8.0, 16.0)),
    ruin(Piece::Motor, 1328.0, 16.0, 16.0, Vec2::new(8.0, 0.0)),
    ruin(Piece::Launcher, 651.0, 0.0, 20.0, Vec2::new(6.0, 48.0)),
    ruin(Piece::Launcher, 651.0, 16.0, 20.0, Vec2::new(6.0, 32.0)),
    ruin(Piece::Bottom, 608.0, 16.0, 16.0, Vec2::new(-8.0, 32.0)),
    ruin(Piece::Bottom, 624.0, 0.0, 16.0, Vec2::new(8.0, 48.0)),
    ruin(Piece::Bottom, 624.0, 16.0, 16.0, Vec2::new(8.0, 32.0)),
    ruin(Piece::Top, 576.0, 0.0, 16.0, Vec2::new(-8.0, 48.0)),
    ruin(Piece::Top, 592.0, 0.0, 16.0, Vec2::new(8.0, 48.0)),
];

struct Part {
    model: &'static Model,
    hp: i32,
    sprite: Entity,
    hurt: f32,
    /// `DelayedDestroy`.
    fuse: Option<f32>,
}

#[derive(Component)]
pub struct SoulTurret {
    root: Vec2,
    lift: Lift,
    speed: f32,
    /// `wallY`.
    pub height: f32,
    /// How far the mouth is open.
    pub skull: f32,
    gun: Gun,
    parts: Vec<Part>,
    /// Those that it covers now.
    cells: Vec<(i32, i32)>,
}

enum Lift {
    Waits(f32),
    Shakes(f32),
    Rises,
    Stands,
}

/// `BossBlockWeapon`.
struct Gun {
    is_on: bool,
    is_open: bool,
    fires: bool,
    think: f32,
    frame: usize,
    clock: f32,
}

/// The cells of a hidden one.
pub fn pit_cells(d: &Doodad) -> impl Iterator<Item = (i32, i32)> + use<> {
    let (x, y) = (d.x, d.y);
    let is_turret = d.dtype == 84 && d.variation == 0;
    let rows = 0..if is_turret { PIT.1 } else { 0 };
    rows.flat_map(move |row| (0..PIT.0).map(move |col| (x + col, y + row)))
}

pub fn sink_soul_turret(commands: &mut Commands, sprites: &DoodadSprites, d: &Doodad) {
    let root = Vec2::new(d.x as f32, d.y as f32) * TILE;
    for (y, top) in [(8.0, 64.0), (40.0, 0.0)] {
        let sprite = Sprite {
            image: sprites.soul_turret_wall.clone(),
            rect: Some(Rect::new(0.0, top, 32.0, top + 32.0)),
            ..default()
        };
        let at = (root + Vec2::new(AXIS, y)).extend(Z_TURRET - 0.02 - y * 1e-4);
        commands.spawn((sprite, Transform::from_translation(at)));
    }
    let mut turret = SoulTurret {
        root,
        lift: Lift::Waits(0.0),
        speed: RISE_SPEED,
        height: 0.0,
        skull: 0.0,
        gun: Gun {
            is_on: false,
            is_open: false,
            fires: false,
            think: GUN_THINK_TIME,
            frame: HIDDEN_FRAME,
            clock: 0.0,
        },
        parts: vec![],
        cells: pit_cells(d).collect(),
    };
    for (i, model) in WHOLE.iter().enumerate() {
        turret.add(commands, sprites, model, i);
    }
    commands.spawn((turret, Transform::from_translation(root.extend(Z_TURRET))));
}

impl SoulTurret {
    #[cfg(test)]
    pub fn count(&self, piece: Piece) -> (usize, usize) {
        let of = |is_ruin: bool| {
            let parts = self.parts.iter().map(|part| part.model);
            let same = |model: &&Model| model.piece == piece && model.is_ruin == is_ruin;
            parts.filter(same).count()
        };
        (of(false), of(true))
    }

    fn add(
        &mut self,
        commands: &mut Commands,
        sprites: &DoodadSprites,
        model: &'static Model,
        i: usize,
    ) {
        let [left, top, w, h] = model.rect;
        let image = if model.piece == Piece::Motor && !model.is_ruin {
            &sprites.soul_turret_motor
        } else {
            &sprites.soul_turret
        };
        let sprite = Sprite {
            image: image.clone(),
            rect: Some(Rect::new(left, top, left + w, top + h)),
            ..default()
        };
        let at = self.place(model, model.at);
        let z = Z_TURRET + model.z + i as f32 * 1e-4;
        let sprite = commands
            .spawn((sprite, Transform::from_translation(at.extend(z))))
            .id();
        self.parts.push(Part {
            model,
            hp: model.hp,
            sprite,
            hurt: 0.0,
            fuse: None,
        });
    }

    /// Where a point of a part lies in the level.
    fn place(&self, model: &Model, at: Vec2) -> Vec2 {
        let skull = if model.piece == Piece::Top {
            self.skull
        } else {
            0.0
        };
        self.root + Vec2::new(AXIS, self.height + skull) + at
    }

    fn shell(&self, model: &Model) -> Shell {
        Shell {
            center: self.place(model, model.center),
            half: model.half,
            round: 0.0,
        }
    }

    fn whole(&mut self, piece: Piece) -> Option<&mut Part> {
        let is_it = |part: &&mut Part| part.model.piece == piece && !part.model.is_ruin;
        self.parts.iter_mut().find(is_it)
    }

    /// `Death` of a part.
    fn wreck(
        &mut self,
        commands: &mut Commands,
        fb: &mut PlayerFeedback,
        sprites: Option<&DoodadSprites>,
        i: usize,
    ) {
        let part = self.parts.remove(i);
        commands.entity(part.sprite).try_despawn();
        let piece = part.model.piece;
        let pos = self.place(part.model, part.model.at);
        if part.model.is_ruin {
            emit_sfx(&mut fb.sfx, Sfx::TurretBreak);
            emit_vfx(&mut fb.vfx, VfxEvent::Scrap { pos });
            emit_vfx(&mut fb.vfx, VfxEvent::FlamePuff { pos });
            for other in &mut self.parts {
                if other.model.piece == piece {
                    other.fuse.get_or_insert(FUSE);
                }
            }
            return;
        }
        emit_sfx(&mut fb.sfx, Sfx::Explosion);
        emit_vfx(&mut fb.vfx, VfxEvent::Explosion { pos, radius: 8.0 });
        if let Some(sprites) = sprites {
            let ruins = RUINS.iter().enumerate();
            for (i, model) in ruins.filter(|(_, model)| model.piece == piece) {
                self.add(commands, sprites, model, i);
            }
        }
        if piece != Piece::Launcher {
            if let Some(gun) = self.whole(Piece::Launcher) {
                gun.fuse.get_or_insert(FUSE);
            }
            return;
        }
        let is_top = |part: &Part| part.model.piece == Piece::Top;
        if self.whole(Piece::Top).is_some()
            && let Some(top) = self.parts.iter().position(is_top)
        {
            self.wreck(commands, fb, sprites, top);
        }
        if let Some(top) = self.parts.iter_mut().find(|part| is_top(part)) {
            top.hp -= SKULL_DAMAGE;
        }
    }

    /// `WallOfGuns.Update`. Whether it starts or ends to rise.
    fn heave(&mut self, dt: f32, sees: bool) -> Option<Sfx> {
        let is_dead = self.whole(Piece::Motor).is_none();
        match &mut self.lift {
            _ if is_dead => {
                self.lift = Lift::Stands;
                if self.height > 0.0 {
                    self.speed = (self.speed - FALL_ACCEL * dt).max(-MAX_FALL);
                    self.height = (self.height + self.speed * dt).max(0.0);
                }
            }
            Lift::Waits(clock) => {
                *clock += dt;
                if *clock > THINK_TIME {
                    *clock -= THINK_TIME;
                    if sees {
                        self.lift = Lift::Shakes(SHAKE_TIME);
                        return Some(Sfx::TurretRise);
                    }
                }
            }
            Lift::Shakes(left) => {
                *left -= dt;
                if *left <= 0.0 {
                    self.lift = Lift::Rises;
                }
            }
            Lift::Rises => {
                self.speed += self.speed * dt;
                self.height += self.speed * dt;
                if self.height > TOP {
                    self.height = TOP;
                    self.lift = Lift::Stands;
                    self.gun.is_on = true;
                    return Some(Sfx::TurretStop);
                }
            }
            Lift::Stands => {}
        }
        None
    }

    fn sway(&self) -> f32 {
        match self.lift {
            Lift::Shakes(left) => (left * 80.0).sin() * left * 3.33,
            _ => 0.0,
        }
    }

    fn update_cells(&mut self, grid: &mut TerrainGrid) {
        let shells: Vec<Shell> = (self.parts.iter())
            .map(|part| self.shell(part.model))
            .collect();
        let (left, low) = (cell_of(self.root.x), cell_of(self.root.y));
        let all = (low..=low + REACH).flat_map(|row| (0..PIT.0).map(move |i| (left + i, row)));
        let is_covered = |&(col, row): &(i32, i32)| {
            let middle = Vec2::new(col as f32, row as f32) * TILE;
            let covers = |shell: &Shell| (middle - shell.center).abs().cmplt(shell.half).all();
            shells.iter().any(covers)
        };
        let cells: Vec<_> = all.filter(is_covered).collect();
        for cell in &self.cells {
            grid.caged.remove(cell);
        }
        grid.caged.extend(&cells);
        self.cells = cells;
    }
}

impl Gun {
    /// `BossBlockWeapon.Update`. True when it spits. `sees` is `None` when the
    /// turret is out of sight.
    fn run(&mut self, dt: f32, sees: Option<bool>) -> bool {
        if !self.is_open {
            self.think -= dt;
            if self.think <= 0.0 {
                self.think += GUN_THINK_TIME;
                self.is_open = sees == Some(true);
            }
        } else if self.frame == REST_FRAME && !self.fires {
            self.think -= dt;
            if self.think <= 0.0 {
                self.think += GUN_LOOK_TIME;
                self.fires = sees == Some(true);
                self.clock = 0.0;
                if sees.is_none() {
                    self.think += GUN_LOOK_TIME;
                }
            }
        } else {
            self.clock += dt;
            if self.clock >= FRAME_TIME {
                self.clock -= FRAME_TIME;
                self.frame += 1;
                if self.frame == LAST_FRAME {
                    self.frame = REST_FRAME;
                    self.fires = false;
                    self.think = FIRE_DELAY;
                }
                return self.frame == FIRE_FRAME;
            }
        }
        false
    }
}

/// The blows to the turrets.
pub fn strike_soul_turrets(mut blows: Blows, mut turrets: Query<&mut SoulTurret>) {
    let mut turrets: Vec<_> = turrets.iter_mut().collect();
    let mut parts = vec![];
    for turret in &mut turrets {
        let turret = &mut **turret;
        let shells: Vec<_> = (turret.parts.iter())
            .map(|part| turret.shell(part.model))
            .collect();
        parts.extend(turret.parts.iter_mut().zip(shells));
    }
    let shells: Vec<Shell> = parts.iter().map(|(_, shell)| *shell).collect();
    for (i, damage) in blows.at(&shells) {
        let part = &mut parts[i].0;
        part.hp -= damage;
        part.hurt = HURT_TIME;
    }
}

/// `WallOfGuns.Update`, `BossBlockPiece.Update` and `BossBlockSoulLauncher.Update`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn run_soul_turrets(
    mut commands: Commands,
    time: Res<Time>,
    mut grid: ResMut<TerrainGrid>,
    mut fb: PlayerFeedback,
    sprites: Option<Res<DoodadSprites>>,
    cameras: Query<&Transform, (With<ParallaxCamera>, Without<Player>, Without<Mook>)>,
    mut hero: Query<
        (
            &mut Player,
            &mut Transform,
            Option<&PlayerIntro>,
            Option<&PlayerLife>,
        ),
        Without<Mook>,
    >,
    mut mooks: Query<(&mut Mook, &MookExtra, &mut Transform)>,
    mut turrets: Query<&mut SoulTurret>,
    mut looks: Query<
        (&mut Transform, &mut Sprite),
        (Without<Mook>, Without<Player>, Without<ParallaxCamera>),
    >,
) {
    let Some(dt) = enemy_step(&fb, &time) else {
        return;
    };
    let sprites = sprites.as_deref();
    let hero_feet: Vec<Vec2> = hero
        .iter()
        .filter(|(_, _, intro, life)| {
            !intro.is_some_and(|intro| intro.pending) && !life.is_some_and(|life| life.dead)
        })
        .map(|(_, tf, ..)| feet_of(tf, SPRITE_OFFSET_Y))
        .collect();
    let view = cameras.single().ok();
    let is_visible = |at: Vec2, margin: Vec2| {
        view.is_none_or(|camera| {
            let away = (at - camera.translation.truncate()).abs();
            away.cmple(view_half(camera) + margin).all()
        })
    };
    for mut turret in &mut turrets {
        let turret = &mut *turret;
        for part in &mut turret.parts {
            part.hurt -= dt;
            if let Some(left) = &mut part.fuse {
                *left -= dt;
                if *left <= 0.0 {
                    part.hp = 0;
                }
            }
        }
        while let Some(i) = turret.parts.iter().position(|part| part.hp <= 0) {
            turret.wreck(&mut commands, &mut fb, sprites, i);
        }

        let last = turret.height + turret.skull;
        let top = turret.root + Vec2::new(0.0, TOP);
        let sees = hero_feet.iter().any(|&feet| {
            let way = feet - turret.root - LOOK_FROM;
            way.x < 0.0 && way.abs().cmple(LOOK_REACH).all()
        });
        let sees = sees && is_visible(top, Vec2::new(10.0, 20.0));
        if let Some(sfx) = turret.heave(dt, sees) {
            emit_sfx(&mut fb.sfx, sfx);
        }
        if turret.height == 0.0 && turret.speed < 0.0 {
            // The slam into the pit.
            let shake = match turret.speed {
                ..-300.0 => 0.5,
                ..-100.0 => 0.3,
                _ => 0.0,
            };
            if let Some(camera) = fb.shake.as_deref_mut() {
                camera.add(shake);
            }
            turret.speed = 0.0;
        }

        if turret.gun.is_on && turret.whole(Piece::Launcher).is_some() {
            let gun = turret.root + Vec2::new(AXIS, 40.0 + turret.height);
            let eye = gun + EYE;
            let is_seen = |feet: Vec2| {
                let way = feet - eye;
                let head = Vec2::new(0.0, 6.0);
                way.x < 5.0
                    && way.x > -SIGHT.x
                    && (way.y - 10.0).abs() <= SIGHT.y
                    && raycast_solid_terrain(&grid, eye + head, way, way.length() - 6.0).is_none()
            };
            let sees =
                is_visible(gun, Vec2::splat(32.0)).then(|| hero_feet.iter().copied().any(is_seen));
            if turret.gun.run(dt, sees) {
                emit_sfx(&mut fb.sfx, Sfx::TurretShot);
                if let Some(sprites) = sprites {
                    let kind = MookKind::LostSoul;
                    let at = gun + MUZZLE;
                    let soul = spawn_mook_with_vel(
                        &mut commands,
                        sprites,
                        at,
                        SOUL_VEL,
                        kind,
                        false,
                        true,
                    );
                    let flight = LostSoul::spat(kind.health(), SOUL_VEL, SOUL_FLIGHT);
                    commands.entity(soul).insert(flight);
                }
            }
            if turret.gun.is_open {
                turret.skull += (OPEN - turret.skull) * (dt * 4.0).min(1.0);
                if turret.skull > OPEN - 0.01 {
                    turret.skull = OPEN;
                }
            }
        }

        // It carries those who stand on it.
        let lift = turret.height + turret.skull - last;
        let tops = turret.parts.iter().map(|part| turret.shell(part.model));
        let tops: Vec<Shell> = tops.filter(|_| lift > 0.0).collect();
        let carry = |feet: Vec2| {
            let is_under = |shell: &&Shell| {
                let top = shell.center.y + shell.half.y;
                (feet.x - shell.center.x).abs() < shell.half.x + 4.0
                    && (feet.y..feet.y + lift + 2.0).contains(&top)
            };
            let below = tops.iter().find(is_under);
            below.map(|shell| shell.center.y + shell.half.y)
        };
        for (mut player, mut tf, intro, life) in &mut hero {
            if intro.is_some_and(|i| i.pending) || life.is_some_and(|l| l.dead) {
                continue;
            }
            if let Some(top) = carry(feet_of(&tf, SPRITE_OFFSET_Y)) {
                tf.translation.y = top + SPRITE_OFFSET_Y;
                player.vel.y = player.vel.y.max(0.0);
                player.grounded = true;
            }
        }
        for (mut mook, ex, mut tf) in &mut mooks {
            let offset = ex.kind.frame_dims().2;
            if let Some(top) = carry(feet_of(&tf, offset)) {
                tf.translation.y = top + offset;
                mook.vel.y = mook.vel.y.max(0.0);
                mook.grounded = true;
            }
        }

        turret.update_cells(&mut grid);
        for part in &turret.parts {
            let Ok((mut tf, mut sprite)) = looks.get_mut(part.sprite) else {
                continue;
            };
            let mut at = turret.place(part.model, part.model.at);
            at.x += turret.sway();
            if part.model.piece == Piece::Launcher && !part.model.is_ruin {
                at.y += turret.skull / OPEN * GUN_LIFT;
                let left = turret.gun.frame as f32 * 32.0;
                sprite.rect = Some(Rect::new(left, 0.0, left + 32.0, 32.0));
            }
            (tf.translation.x, tf.translation.y) = (at.x, at.y);
            // The hurt materials.
            sprite.color = match part.model.piece {
                _ if part.hurt <= 0.0 => Color::WHITE,
                Piece::Motor if !part.model.is_ruin => Color::srgb(0.502, 0.0, 0.0),
                _ => Color::srgb(0.804, 0.0, 0.0),
            };
        }
    }
}
