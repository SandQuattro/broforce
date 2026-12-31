//! Spawners for city/America villagers, paratrooping villagers, crucified/tied
//! captives, interaction switches, and reaction bubbles.

use bevy::prelude::*;

use crate::doodads::{DoodadSprites, MOOK_CANOPY, canopy_sprite, frame_rect};
use crate::hanging::chance;
use crate::idle::Idle;
use crate::level::{BiomeTheme, Doodad};
use crate::player::SPRITE_OFFSET_Y;
use crate::terrain::TerrainGrid;

use super::types::{Bond, Bubble, Captive, Course, GUN, Head, Switch, Villager};
use super::*;

/// Doodads of the type 42.
pub fn place_villager(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    doodad: &Doodad,
    feet: Vec2,
    theme: BiomeTheme,
) -> Entity {
    if theme == BiomeTheme::America {
        let (person, armed_guard, health, killable, high_five) = match doodad.variation {
            0..=7 => (
                AMERICA_CITIZEN_0 + doodad.variation as usize,
                false,
                1,
                false,
                false,
            ),
            8 => (AMERICA_PRESIDENT, false, 1, true, true),
            9 => (AMERICA_AGENT, true, 4, true, false),
            _ => (
                AMERICA_CITIZEN_0 + doodad.variant_index(8),
                false,
                1,
                false,
                false,
            ),
        };
        return spawn_america_citizen(
            commands,
            sprites,
            person,
            feet,
            armed_guard,
            health,
            killable,
            high_five,
        );
    }
    let is_city = theme == BiomeTheme::City;
    let person = match doodad.variation {
        v if v < 0 && !is_city => MAN + doodad.variant_index(2),
        v if v < 0 => doodad.variant_index(MAN),
        0 => MAN,
        1 => WOMAN,
        v => usize::try_from(v - 2).unwrap_or_default() % MAN,
    };
    spawn_villager(commands, sprites, person, feet, false)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn spawn_america_citizen(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    person: usize,
    feet: Vec2,
    armed_guard: bool,
    health: i32,
    killable_by_hero: bool,
    run_right_after_high_five: bool,
) -> Entity {
    let z = Z_VILLAGER + 2.0 * chance(feet.x + feet.y * 0.37);
    let sprite = |image: Handle<Image>| Sprite {
        image,
        rect: Some(frame_rect(0, 0, CELL)),
        custom_size: Some(Vec2::splat(CELL)),
        ..default()
    };
    let gun = commands
        .spawn((
            sprite(sprites.villagers.gun(person, false).clone()),
            Transform::from_xyz(0.0, 0.0, 0.004),
            if armed_guard {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            },
        ))
        .id();
    let mut villager = Villager::new(person, feet, gun);
    villager.look.armed = armed_guard;
    villager.health = health;
    villager.killable_by_hero = killable_by_hero;
    villager.run_right_after_high_five = run_right_after_high_five;
    commands
        .spawn((
            sprite(sprites.villagers.body(villager.look).clone()),
            Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, z),
            villager,
            Idle::default(),
        ))
        .add_child(gun)
        .id()
}

/// `MapController.SpawnVillager_Networked` with a parachute. `roll` says which of
/// `villager1` of the theme.
pub fn drop_villager(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    feet: Vec2,
    is_city: bool,
    roll: f32,
) {
    let (first, people) = if is_city { (0, DENIZEN) } else { (MAN, 2) };
    let person = first + ((roll * people as f32) as usize).min(people - 1);
    let villager = spawn_villager(commands, sprites, person, feet, false);
    let at = Transform::from_xyz(0.0, MOOK_CANOPY - SPRITE_OFFSET_Y, -0.002);
    let chute = commands.spawn((canopy_sprite(sprites), at)).id();
    commands
        .entity(villager)
        .add_child(chute)
        .entry::<Villager>()
        .and_modify(move |mut villager| villager.chute = Some(chute));
}

/// `SmallCageBlock.ActuallyCollapse`.
pub fn free_prisoners(
    mut commands: Commands,
    mut grid: ResMut<TerrainGrid>,
    sprites: Option<Res<DoodadSprites>>,
) {
    if grid.freed.is_empty() {
        return;
    }
    for at in std::mem::take(&mut grid.freed) {
        let Some(sprites) = sprites.as_deref() else {
            continue;
        };
        let prisoner = spawn_villager(&mut commands, sprites, DENIZEN, at, false);
        commands
            .entity(prisoner)
            .entry::<Villager>()
            .and_modify(|mut villager| villager.state.vel.y = 40.0);
    }
}

pub(super) fn spawn_villager(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    person: usize,
    feet: Vec2,
    is_armed: bool,
) -> Entity {
    // Of its own for everyone in the level.
    let z = Z_VILLAGER + 2.0 * chance(feet.x + feet.y * 0.37);
    let sprite = |image: Handle<Image>| Sprite {
        image,
        rect: Some(frame_rect(0, 0, CELL)),
        custom_size: Some(Vec2::splat(CELL)),
        ..default()
    };
    let gun = commands
        .spawn((
            sprite(sprites.villagers.gun(person, false).clone()),
            Transform::from_xyz(0.0, 0.0, 0.004),
            Visibility::Hidden,
        ))
        .id();
    let mut villager = Villager::new(person, feet, gun);
    if is_armed {
        villager.arm();
    }
    let switch = (!is_armed).then(|| {
        let at = Vec2::new(0.0, 6.0 - SPRITE_OFFSET_Y);
        // The bottom of the bubble hangs 5 px lower than its prefab.
        let bubble = Vec2::new(0.0, 15.0 - SPRITE_OFFSET_Y);
        spawn_switch(commands, sprites, at, bubble, z)
    });
    let children: Vec<Entity> = switch.iter().map(|s| s.bubble).chain([gun]).collect();
    let mut owner = commands.spawn((
        sprite(sprites.villagers.body(villager.look).clone()),
        Transform::from_xyz(feet.x, feet.y + SPRITE_OFFSET_Y, z),
        villager,
        Idle::default(),
    ));
    owner.add_children(&children);
    if let Some(switch) = switch {
        owner.insert(switch);
    }
    owner.id()
}

/// `bubble` is the bottom of it.
pub(super) fn spawn_switch(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    at: Vec2,
    bubble: Vec2,
    owner_z: f32,
) -> Switch {
    let image = sprites.villagers.bubble.clone();
    let place = bubble.extend(Z_BUBBLE - owner_z);
    let bubble = spawn_bubble(commands, image, &GUN, place);
    Switch {
        at,
        bubble,
        pressed: None,
    }
}

/// `bottom` is that of the bubble.
pub fn spawn_bubble(
    commands: &mut Commands,
    image: Handle<Image>,
    course: &'static Course,
    bottom: Vec3,
) -> Entity {
    let bubble = Bubble {
        course,
        cell: course.rises.then_some(0),
        // `delayOnFirstFrame`.
        clock: if course.rises { -0.1 } else { 0.0 },
    };
    let sprite = Sprite {
        image,
        rect: Some(frame_rect(0, 0, course.size)),
        custom_size: Some(Vec2::splat(course.size)),
        ..default()
    };
    let place = Transform::from_translation(bottom + Vec3::Y * course.size * 0.5);
    commands
        .spawn((bubble, sprite, place, Visibility::Hidden))
        .id()
}

/// Doodads of the type 57 with a `TorturedVillager`. False for the others.
pub fn place_captive(
    commands: &mut Commands,
    sprites: &DoodadSprites,
    doodad: &Doodad,
    pos: Vec2,
) -> bool {
    let sheets = &sprites.villagers;
    let hangs = doodad.variation == 4;
    let person = |x| (sheets.tied.clone(), Rect::new(x, 228.0, x + 16.0, 248.0));
    let (image, rect) = match doodad.variation {
        4 => (sheets.hanged.clone(), frame_rect(0, 0, CELL)),
        7 | 10 => person(128.0),
        8 | 11 => person(144.0),
        9 | 12 => person(160.0),
        _ => return false,
    };
    let cell = |image, rect: Rect| Sprite {
        image,
        rect: Some(rect),
        custom_size: Some(rect.size()),
        ..default()
    };
    // Where the picture, the switch and the bubble are, and where he will stand.
    let [offset, switch, bubble, lands] = if hangs {
        [-6.0, -26.493, -7.325, -32.0]
    } else {
        [1.0, 0.0, 18.0, 9.0]
    }
    .map(|y| Vec2::new(0.0, y));
    if hangs {
        // The rope stays.
        commands.spawn((
            cell(sheets.hanged.clone(), frame_rect(0, 1, CELL)),
            Transform::from_translation((pos + offset).extend(Z_CAPTIVE)),
        ));
    }
    let z = Z_CAPTIVE + 0.01 + pos.x.rem_euclid(100.0) * 1e-4;
    let switch = spawn_switch(commands, sprites, switch - offset, bubble - offset, z);
    let bubble = switch.bubble;
    let captive = Captive {
        lands: lands - offset,
        bond: if hangs { Bond::Rope(0.0) } else { Bond::Stake },
    };
    commands
        .spawn((
            cell(image, rect),
            Transform::from_translation((pos + offset).extend(z)),
            captive,
            switch,
        ))
        .add_child(bubble);
    true
}

/// `CrucifiedDenizen` of a cross at `pos`.
pub fn crucify(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) -> Entity {
    const BODY_AT: Vec2 = Vec2::new(0.0, 14.5);
    const HEAD_AT: Vec2 = Vec2::new(0.0, 5.0);
    const LANDS: Vec2 = Vec2::new(0.0, 16.0);
    const BUBBLE: Vec2 = Vec2::new(0.0, 31.0);
    let sheets = &sprites.villagers;
    let part = |image: &Handle<Image>, side: f32| Sprite {
        image: image.clone(),
        rect: Some(frame_rect(0, 0, side)),
        custom_size: Some(Vec2::splat(side)),
        ..default()
    };
    let z = Z_CAPTIVE + 0.01 + pos.x.rem_euclid(100.0) * 1e-4;
    let switch = spawn_switch(commands, sprites, -BODY_AT, BUBBLE - BODY_AT, z);
    let bubble = switch.bubble;
    let head = Transform::from_translation(HEAD_AT.extend(0.005));
    let captive = Captive {
        lands: LANDS - BODY_AT,
        bond: Bond::Cross,
    };
    commands
        .spawn((
            part(&sheets.crucified, 24.0),
            Transform::from_translation((pos + BODY_AT).extend(z)),
            captive,
            switch,
        ))
        .add_child(bubble)
        .with_child((Head(0), part(&sheets.heads, HEAD), head))
        .id()
}

/// `Torture DoodadCrucifix` villager (`DoodadType.VillagerCaptured` var 0) at `pos`.
pub fn crucify_villager(commands: &mut Commands, sprites: &DoodadSprites, pos: Vec2) -> Entity {
    // Prefab: `CrucifiedMook` at `(1, 10)` + `SpriteSM.offset (0, 8)` = `(1, 18)`.
    const BODY_AT: Vec2 = Vec2::new(1.0, 18.0);
    // `Female head` / `Male head` at `(-1, 14)` relative to `CrucifiedMook` (`(1, 10)`),
    // i.e. `(-1, 6)` relative to the sprite centre `(1, 18)`.
    const HEAD_AT: Vec2 = Vec2::new(-1.0, 6.0);
    const LANDS: Vec2 = Vec2::new(0.0, 16.0);
    const BUBBLE: Vec2 = Vec2::new(0.0, 31.0);
    let sheets = &sprites.villagers;
    let (person, head_row) = if chance(pos.x) < 0.5 {
        (MAN, 0)
    } else {
        (WOMAN, 1)
    };
    let z = Z_CAPTIVE + 0.01 + pos.x.rem_euclid(100.0) * 1e-4;
    let switch = spawn_switch(commands, sprites, -BODY_AT, BUBBLE - BODY_AT, z);
    let bubble = switch.bubble;
    let head = Transform::from_translation(HEAD_AT.extend(0.005));
    let captive = Captive {
        lands: LANDS - BODY_AT,
        bond: Bond::Crucifix(person),
    };
    commands
        .spawn((
            Sprite {
                image: sheets.villager_crucified.clone(),
                rect: Some(frame_rect(0, 0, CELL)),
                custom_size: Some(Vec2::splat(CELL)),
                ..default()
            },
            Transform::from_translation((pos + BODY_AT).extend(z)),
            captive,
            switch,
        ))
        .add_child(bubble)
        .with_child((
            Head(head_row),
            Sprite {
                image: sheets.villager_heads.clone(),
                rect: Some(frame_rect(0, head_row, HEAD)),
                custom_size: Some(Vec2::splat(HEAD)),
                ..default()
            },
            head,
        ))
        .id()
}
