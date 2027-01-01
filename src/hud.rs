//! Bottom-left player HUD from `PlayerHUDPrefab` on the original UI camera.
//!
//! The original HUD lives on a separate `UICamera` with orthographicSize 128
//! while the gameplay camera has orthographicSize ~130.052 (454 units across
//! at 1728x990). UI world coordinates therefore render ~1.6% larger than
//! gameplay world units; `K` converts the runtime layout into our camera-child
//! coordinates.

use std::f32::consts::FRAC_PI_4;

use bevy::prelude::*;
use bevy::text::FontSize;

use crate::assets::HudSprites;
use crate::coop::{CoopArt, PlayerSlot, corner_for_slot};
use crate::doodads::Rescue;
use crate::extraction::ExtractionState;
use crate::parallax::{ParallaxCamera, VIEW_HALF_WIDTH};
use crate::player::{Player, PlayerBubble, PlayerLife, PlayerLives, PlayerMelee, SPRITE_OFFSET_Y};
use crate::triggers::TriggerRuntime;

/// Marker for one player's corner HUD panel (`0..4`).
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct HudPanel(pub PlayerSlot);

#[derive(Component)]
pub struct HudAvatar;

/// A `GrenadeIcon1..6` pip slot; hidden when `idx >= special_ammo`.
#[derive(Component)]
pub struct HudGrenadePip(pub usize);

/// `Flex Power Icon` (`PlayerHUDPrefab`): displays the active Muscle Temple Flex Power.
#[derive(Component)]
pub struct HudFlexIcon;

#[derive(Component)]
pub struct HudLivesText;

/// `ArrowCamera.arrowPlayer1`: the "+1" that shows the way to a captive.
#[derive(Component)]
pub struct HudRescueIndicator;

/// The ring around it, whose corner points at him.
#[derive(Component)]
pub struct HudRescuePointer;

/// Parent of the whole HUD (`HeroController.DisableHud` hides it).
#[derive(Component)]
pub struct HudRoot;

/// Black bar of the `LetterBoxController`: 1 at the top, -1 at the bottom.
#[derive(Component)]
pub struct LetterBoxBar(f32);

/// `TopTextDisplay`: top-center continuous HUD banner (e.g. `"30 SECONDS LEFT"`).
#[derive(Component)]
pub struct HudTopText;

/// `fullLetterBoxWidth` over the 196 units its camera is high.
const LETTERBOX_SHARE: f32 = 40.0 / 196.0;
/// Above the HUD, below the cutscene overlays.
const Z_LETTERBOX: f32 = 560.0;

/// Gameplay half-height / original `UICamera` orthographicSize (128).
pub(crate) const K: f32 = 130.052_08 / 128.0;

/// Spawns one player's corner HUD panel (`PlayerHUD.SetPosition`):
/// - P1 (`0`): bottom-left, blue, grows rightward
/// - P2 (`1`): bottom-right, red, mirrored leftward
/// - P3 (`2`): top-left, orange, grows rightward
/// - P4 (`3`): top-right, purple, mirrored leftward
pub fn spawn_player_hud(
    commands: &mut Commands,
    camera: Entity,
    sprites: &HudSprites,
    slot: PlayerSlot,
    color: Color,
    special_ammo: usize,
    lives: usize,
) -> Entity {
    let (corner, dir) = corner_for_slot(slot.0);
    let sx = -corner.x_sign(); // +1 on left corners, -1 on right corners
    let is_top = corner.y_sign() > 0.0;
    let flip_x = dir < 0.0;
    let z_off = slot.0 as f32 * 0.02;
    let (avatar_y, frame_y, back_y, pip_y, flex_y, lives_y) = if is_top {
        (
            96.0 * K,
            114.5 * K,
            114.3 * K,
            118.4 * K,
            119.5 * K,
            106.2 * K,
        )
    } else {
        (
            -96.0 * K,
            -116.0 * K,
            -116.2 * K,
            -112.1 * K,
            -110.5 * K,
            -124.35,
        )
    };
    let digit = lives.min(9);
    let lives_img = sprites
        .lives
        .get(digit)
        .unwrap_or(&sprites.lives[1])
        .clone();

    let panel = commands
        .spawn((
            HudRoot,
            HudPanel(slot),
            slot,
            Transform::default(),
            Visibility::default(),
            ChildOf(camera),
        ))
        .id();
    commands.entity(panel).with_children(|parent| {
        parent.spawn((
            Sprite {
                image: sprites.avatar.clone(),
                flip_x,
                custom_size: Some(Vec2::new(32.1, 64.1) * K),
                ..default()
            },
            Transform::from_xyz(-207.42 * sx * K, avatar_y, 506.0 + z_off),
            HudAvatar,
            slot,
        ));
        parent.spawn((
            Sprite {
                image: sprites.white.clone(),
                color,
                custom_size: Some(Vec2::new(129.0, 27.0) * K),
                ..default()
            },
            Transform::from_xyz(-168.42 * sx * K, frame_y, 501.0 + z_off),
        ));
        parent.spawn((
            Sprite {
                image: sprites.white.clone(),
                color: Color::srgb(0.0, 0.0, 0.0),
                custom_size: Some(Vec2::new(126.0, 24.4) * K),
                ..default()
            },
            Transform::from_xyz(-168.42 * sx * K, back_y, 502.0 + z_off),
        ));
        for i in 0..6 {
            parent.spawn((
                Sprite {
                    image: sprites.grenade.clone(),
                    custom_size: Some(Vec2::splat(16.0 * K)),
                    ..default()
                },
                Transform::from_xyz(
                    (-189.4 + i as f32 * 10.0) * sx * K,
                    pip_y,
                    503.0 + z_off + i as f32 * 0.1,
                ),
                HudGrenadePip(i),
                slot,
                if i < special_ammo.min(6) {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                },
            ));
        }
        parent.spawn((
            Sprite {
                image: sprites.white.clone(),
                custom_size: Some(Vec2::splat(24.0 * K)),
                ..default()
            },
            Transform::from_xyz(-106.0 * sx * K, flex_y, 505.0 + z_off),
            HudFlexIcon,
            slot,
            Visibility::Hidden,
        ));
        parent.spawn((
            Sprite {
                image: lives_img,
                custom_size: Some(Vec2::new(40.0, 5.0) * K),
                ..default()
            },
            Transform::from_xyz(-175.5 * sx, lives_y, 504.0 + z_off),
            HudLivesText,
            slot,
        ));
    });
    panel
}

pub fn spawn_hud(
    commands: &mut Commands,
    camera: Entity,
    sprites: &HudSprites,
    special_ammo: usize,
    lives: usize,
) {
    let root = spawn_player_hud(
        commands,
        camera,
        sprites,
        PlayerSlot::P1,
        Color::srgba(0.0, 0.5, 1.0, 1.0),
        special_ammo,
        lives,
    );
    commands.entity(root).with_children(|parent| {
        let picture = |image: &Handle<Image>| Sprite {
            image: image.clone(),
            custom_size: Some(Vec2::splat(16.0 * K)),
            ..default()
        };
        parent.spawn((
            HudRescueIndicator,
            picture(&sprites.rescue_plus1),
            Transform::from_xyz(0.0, 0.0, 508.0),
            Visibility::Hidden,
            children![(
                HudRescuePointer,
                picture(&sprites.rescue_circle),
                Transform::from_xyz(0.0, 0.0, -0.5),
            )],
        ));
    });
}

/// Keeps the six HUD ammo pips in sync with the active hero's remaining
/// `SpecialAmmo` (`PlayerHUD.SetGrenades`).
/// Shows the black bars of the scripted camera and hides the HUD behind them.
pub fn update_letterbox(
    mut commands: Commands,
    triggers: Res<TriggerRuntime>,
    camera: Query<(Entity, &Projection), With<ParallaxCamera>>,
    mut bars: Query<(Entity, &LetterBoxBar, &mut Transform, &mut Sprite)>,
    mut hud: Query<&mut Visibility, With<HudRoot>>,
) {
    let shown = if triggers.hud_hidden {
        Visibility::Hidden
    } else {
        Visibility::Inherited
    };
    for mut vis in &mut hud {
        vis.set_if_neq(shown);
    }
    let amount = triggers.letterbox.amount();
    if amount <= 0.0 {
        for (bar, ..) in &bars {
            commands.entity(bar).despawn();
        }
        return;
    }
    let Ok((camera, Projection::Orthographic(view))) = camera.single() else {
        return;
    };
    if bars.is_empty() {
        for side in [1.0, -1.0] {
            commands.spawn((
                LetterBoxBar(side),
                Sprite::from_color(Color::BLACK, Vec2::ZERO),
                Transform::from_xyz(0.0, 0.0, Z_LETTERBOX),
                ChildOf(camera),
            ));
        }
    }
    let height = view.area.height() * LETTERBOX_SHARE * amount;
    for (_, bar, mut tf, mut sprite) in &mut bars {
        sprite.custom_size = Some(Vec2::new(view.area.width(), height));
        tf.translation.y = bar.0 * (view.area.height() - height) * 0.5;
    }
}

/// `TopTextDisplay`: displays `TriggerRuntime::top_text` at `(0, 82 * K)` in
/// bright Broforce crimson red (`0xFF1502EB` -> `(0.922, 0.016, 0.082)`).
pub fn update_top_text(
    mut commands: Commands,
    triggers: Res<TriggerRuntime>,
    camera: Query<Entity, With<ParallaxCamera>>,
    mut texts: Query<(Entity, &mut Text2d, &mut Visibility), With<HudTopText>>,
) {
    let Some(msg) = triggers.top_text.as_deref() else {
        for (_, _, mut vis) in &mut texts {
            vis.set_if_neq(Visibility::Hidden);
        }
        return;
    };
    if let Ok((_, mut text, mut vis)) = texts.single_mut() {
        if text.0 != msg {
            text.0 = msg.to_string();
        }
        vis.set_if_neq(Visibility::Inherited);
    } else if let Ok(camera) = camera.single() {
        commands.spawn((
            HudTopText,
            Text2d::new(msg),
            TextFont {
                font_size: FontSize::Px(22.0),
                ..default()
            },
            TextColor(Color::srgb(0.922, 0.016, 0.082)),
            Transform::from_xyz(0.0, 82.0 * K, 530.0).with_scale(Vec3::splat(0.6 * K)),
            Visibility::Inherited,
            ChildOf(camera),
        ));
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_hud_pips(
    hud: Option<Res<HudSprites>>,
    coop_art: Option<Res<CoopArt>>,
    supply: Option<Res<crate::ammo_box::SupplySprites>>,
    buffs: Option<Res<crate::player::ActiveSpecialBuffs>>,
    coop_buffs: Option<Res<crate::player::CoopBuffs>>,
    players: Query<(Option<&PlayerSlot>, &Player)>,
    mut pips: Query<
        (
            Option<&PlayerSlot>,
            &HudGrenadePip,
            &mut Visibility,
            &mut Sprite,
        ),
        Without<HudFlexIcon>,
    >,
    mut flex_icon: Query<
        (Option<&PlayerSlot>, &mut Visibility, &mut Sprite),
        (With<HudFlexIcon>, Without<HudGrenadePip>),
    >,
) {
    let mut ammo_by_slot: [Option<usize>; 4] = [None; 4];
    for (slot, player) in &players {
        let idx = slot.copied().unwrap_or(PlayerSlot::P1).index();
        ammo_by_slot[idx] = Some(player.special_ammo as usize);
    }
    for (slot, pip, mut vis, mut sprite) in &mut pips {
        let slot = slot.copied().unwrap_or(PlayerSlot::P1);
        let Some(ammo) = ammo_by_slot[slot.index()] else {
            continue;
        };
        let slot_hud = if slot.0 == 0 {
            hud.as_deref()
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.hud(slot.0))
                .or(hud.as_deref())
        };
        let pocketed = buffs.as_deref().and_then(|p1| {
            crate::player::CoopBuffs::get(slot.0, p1, coop_buffs.as_deref())
                .pocketed_specials
                .last()
                .copied()
        });
        if let Some(drop) = pocketed {
            *vis = if pip.0 == 0 {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if pip.0 == 0
                && let Some(icon) = supply.as_deref().and_then(|s| s.hud_icon(drop))
                && sprite.image != icon
            {
                sprite.image = icon;
            }
        } else {
            *vis = if pip.0 < ammo {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            };
            if let Some(h) = slot_hud
                && sprite.image != h.grenade
            {
                sprite.image = h.grenade.clone();
            }
        }
    }
    for (slot, mut vis, mut sprite) in &mut flex_icon {
        let slot = slot.copied().unwrap_or(PlayerSlot::P1);
        let flex_power = buffs.as_deref().and_then(|p1| {
            crate::player::CoopBuffs::get(slot.0, p1, coop_buffs.as_deref())
                .flex
                .power
        });
        if let Some(power) = flex_power {
            *vis = Visibility::Inherited;
            if let Some(s) = supply.as_deref()
                && sprite.image != s.flex_power_icon
            {
                sprite.image = s.flex_power_icon.clone();
            }
            let col = power.hud_frame() as f32;
            sprite.rect = Some(Rect::new(col * 32.0, 0.0, (col + 1.0) * 32.0, 32.0));
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

/// Reactive HUD portrait mimicry (`PlayerHUD.ShowFace`):
/// - dead -> skull (`dead_avatar`, handled by `update_player_life`)
/// - firing (`gun_frame >= 2`) -> muzzle-lit grimace (`fire_avatar_2`)
/// - recoil / melee / special throw -> gritting teeth (`fire_avatar_1`)
/// - calm -> default portrait (`avatar`)
///
/// It flashes with the bubble over the hero (`FlashAvatarCoroutine`).
#[allow(clippy::type_complexity)]
pub fn update_hud_avatar(
    hud: Res<HudSprites>,
    coop_art: Option<Res<CoopArt>>,
    buffs: Option<Res<crate::player::ActiveSpecialBuffs>>,
    coop_buffs: Option<Res<crate::player::CoopBuffs>>,
    players: Query<(
        Option<&PlayerSlot>,
        &Player,
        Option<&PlayerLife>,
        Option<&PlayerMelee>,
    )>,
    bubbles: Query<(Option<&PlayerSlot>, &PlayerBubble)>,
    mut avatar_q: Query<(Option<&PlayerSlot>, &mut Sprite), With<HudAvatar>>,
) {
    let mut flash_by_slot = [0.0f32; 4];
    for (slot, bubble) in &bubbles {
        let idx = slot.copied().unwrap_or(PlayerSlot::P1).index();
        flash_by_slot[idx] = bubble.flash;
    }
    for (slot, mut sprite) in &mut avatar_q {
        let slot = slot.copied().unwrap_or(PlayerSlot::P1);
        let flash = flash_by_slot[slot.index()];
        let phase = ((1.0 - flash) / 0.033).rem_euclid(4.0) as usize;
        let light = if flash > 0.0 {
            [0.66, 1.0, 1.4, 1.0][phase]
        } else {
            1.0
        };
        sprite.color = Color::srgb(light, light, light);

        let Some((_, player, life, melee)) = players
            .iter()
            .find(|(ps, ..)| ps.copied().unwrap_or(PlayerSlot::P1) == slot)
        else {
            continue;
        };
        let slot_hud = if slot.0 == 0 {
            &*hud
        } else {
            coop_art
                .as_deref()
                .and_then(|a| a.hud(slot.0))
                .unwrap_or(&*hud)
        };
        if life.is_some_and(|l| l.dead) {
            if sprite.image != slot_hud.dead_avatar {
                sprite.image = slot_hud.dead_avatar.clone();
            }
            continue;
        }
        let alt_active = buffs.as_deref().is_some_and(|p1| {
            let b = crate::player::CoopBuffs::get(slot.0, p1, coop_buffs.as_deref());
            b.metal_timer > 0.0 || b.rampage_timer > 0.0
        });
        let desired = if alt_active && let Some(alt) = slot_hud.alt_avatar.as_ref() {
            alt
        } else if player.gun_frame >= 2 {
            &slot_hud.fire_avatar_2
        } else if player.gun_frame > 0
            || player.using_special
            || melee.is_some_and(|m| m.timer > 0.0)
        {
            &slot_hud.fire_avatar_1
        } else {
            &slot_hud.avatar
        };
        if sprite.image != *desired {
            sprite.image = desired.clone();
        }
    }
}

/// From the edges of the screen to the arrow: 45 pixels of a screen 3456 wide.
const ARROW_INSET: f32 = 45.0 * 2.0 * VIEW_HALF_WIDTH / 3456.0;
/// How far a captive is outside of the screen when the arrow appears
/// (`SortOfFollow.IsItSortOfVisible`).
const NEARLY_SEEN: f32 = 28.0;
/// `timeSinceLevelLoad` from which a player with one life gets help.
const SLOW_PLAYER: f32 = 30.0;

/// `ArrowCamera.Update` and `ActuallyShowArrow`.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_hud_rescue_indicator(
    time: Res<Time>,
    lives: Res<PlayerLives>,
    level: Res<TriggerRuntime>,
    extraction: Option<Res<ExtractionState>>,
    camera: Query<&Transform, With<ParallaxCamera>>,
    captives: Query<(Entity, &Rescue, &Transform), Without<HudRescueIndicator>>,
    mut arrow: Query<
        (&mut Transform, &mut Visibility),
        (With<HudRescueIndicator>, Without<ParallaxCamera>),
    >,
    mut pointer: Query<
        &mut Transform,
        (
            With<HudRescuePointer>,
            Without<HudRescueIndicator>,
            Without<ParallaxCamera>,
            Without<Rescue>,
        ),
    >,
    mut target: Local<Option<Entity>>,
    mut patience: Local<f32>,
) {
    let (Ok(camera), Ok((mut place, mut vis))) = (camera.single(), arrow.single_mut()) else {
        return;
    };
    vis.set_if_neq(Visibility::Hidden);
    let is_over = extraction.is_some_and(|end| end.is_over());
    if is_over || lives.0 > 1 || level.elapsed <= SLOW_PLAYER {
        return;
    }
    let from_centre = |body: &Transform| {
        (body.translation - camera.translation).truncate() - Vec2::new(0.0, SPRITE_OFFSET_Y)
    };
    let waiting = captives.iter().filter(|(_, captive, _)| captive.state == 0);
    let nearest = waiting
        .map(|(captive, _, body)| (captive, from_centre(body)))
        .min_by(|(_, a), (_, b)| {
            let far = |at: &Vec2| at.x.abs() + (at.y + 6.0).abs();
            far(a).total_cmp(&far(b))
        });
    if let Some((captive, _)) = nearest {
        if *target == Some(captive) {
            *patience = 0.5;
        } else {
            *patience -= time.delta_secs();
            if *patience < 0.0 {
                *target = Some(captive);
            }
        }
    }
    let Some((_, captive, body)) = target.and_then(|target| captives.get(target).ok()) else {
        return;
    };
    let way = from_centre(body);
    let screen = Vec2::new(VIEW_HALF_WIDTH, 128.0 * K);
    let seen = way.abs().cmple(screen * camera.scale.x + NEARLY_SEEN).all();
    if seen || captive.state != 0 {
        return;
    }
    vis.set_if_neq(Visibility::Inherited);
    let spot = way * ((screen - ARROW_INSET) / way.abs()).min_element();
    place.translation = spot.extend(place.translation.z);
    for mut pointer in &mut pointer {
        pointer.rotation = Quat::from_rotation_z(way.to_angle() - FRAC_PI_4);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assets::local_assets_dir;
    use crate::player::Action;
    use std::time::Duration;

    #[test]
    fn hud_avatar_reacts_to_firing_melee_and_death() {
        let root = local_assets_dir();
        if !root.join("props/avatar_0_fire1.rgba").exists() {
            return;
        }
        let mut images = Assets::<Image>::default();
        let hud = HudSprites::load(&root, &mut images, &crate::assets::bro_defs::BROS[0]);
        let calm = hud.avatar.clone();
        let fire1 = hud.fire_avatar_1.clone();
        let fire2 = hud.fire_avatar_2.clone();
        let dead = hud.dead_avatar.clone();
        assert_ne!(calm, fire1);
        assert_ne!(fire1, fire2);

        let mut app = App::new();
        app.insert_resource(hud);
        let pe = app
            .world_mut()
            .spawn((
                Player {
                    spawn: Vec2::ZERO,
                    vel: Vec2::ZERO,
                    facing: 1.0,
                    grounded: true,
                    ducking: false,
                    on_ladder: false,
                    wall_dir: 0,
                    action: Action::Idle,
                    frame: 0,
                    frame_counter: 0.0,
                    frame_rate: 0.0667,
                    coyote: 0.0,
                    jump_buffer: 0.0,
                    jump_hold: 0.0,
                    fire_counter: 0.0,
                    was_fire: false,
                    gun_frame: 0,
                    gun_counter: 0.0,
                    knife_hand: 0,
                    last_knife_stab_y: 0.0,
                    special_ammo: 6,
                    using_special: false,
                    special_thrown: false,
                },
                PlayerLife::default(),
                PlayerMelee::default(),
            ))
            .id();
        let av = app
            .world_mut()
            .spawn((
                Sprite {
                    image: calm.clone(),
                    ..default()
                },
                HudAvatar,
            ))
            .id();
        app.add_systems(Update, update_hud_avatar);

        // Idle -> calm face.
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, calm);

        // Peak firing (`gun_frame = 3`) -> muzzle-lit grimace (`fire2`).
        app.world_mut().get_mut::<Player>(pe).unwrap().gun_frame = 3;
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, fire2);

        // Melee slash -> gritting teeth (`fire1`).
        app.world_mut().get_mut::<Player>(pe).unwrap().gun_frame = 0;
        app.world_mut().get_mut::<PlayerMelee>(pe).unwrap().timer = 0.15;
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, fire1);

        // Dead -> leaves skull avatar untouched.
        app.world_mut().get_mut::<PlayerLife>(pe).unwrap().dead = true;
        app.world_mut().get_mut::<Sprite>(av).unwrap().image = dead.clone();
        app.update();
        assert_eq!(app.world().get::<Sprite>(av).unwrap().image, dead);
    }

    /// The last life, 31 s after the start, and a captive with his feet at `at`; the camera looks
    /// at (200, 168).
    fn arrow_app(at: Vec2) -> (App, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.insert_resource(PlayerLives(1));
        let mut level = TriggerRuntime::default();
        level.elapsed = 31.0;
        app.insert_resource(level);
        let tick = |mut time: ResMut<Time>| time.advance_by(Duration::from_millis(100));
        app.add_systems(Update, (tick, update_hud_rescue_indicator).chain());
        app.world_mut()
            .spawn((ParallaxCamera, Transform::from_xyz(200.0, 168.0, 0.0)));
        app.world_mut().spawn((
            HudRescueIndicator,
            Transform::default(),
            Visibility::Hidden,
            children![(HudRescuePointer, Transform::default())],
        ));
        let captive = captive(&mut app, at);
        (app, captive)
    }

    fn captive(app: &mut App, at: Vec2) -> Entity {
        let rescue = Rescue {
            freed: false,
            vel_y: 0.0,
            state: 0,
            frame: 0,
            frame_counter: 0.0,
            timer: 0.0,
            done: false,
            rescuer: 0,
        };
        let place = Transform::from_xyz(at.x, at.y + SPRITE_OFFSET_Y, 0.0);
        app.world_mut().spawn((rescue, place)).id()
    }

    /// Where the arrow is, if there is one.
    fn arrow(app: &mut App) -> Option<Vec2> {
        app.update();
        let world = app.world_mut();
        let mut arrows =
            world.query_filtered::<(&Transform, &Visibility), With<HudRescueIndicator>>();
        let (place, vis) = arrows.single(world).unwrap();
        (*vis != Visibility::Hidden).then_some(place.translation.truncate())
    }

    #[test]
    fn the_arrow_shows_the_way_to_a_captive() {
        // Far to the right and a little above.
        let (mut app, _) = arrow_app(Vec2::new(1200.0, 268.0));
        let at = arrow(&mut app).unwrap();
        assert!((at.x - 221.1).abs() < 0.2, "at the right edge: {at}");
        assert!((at.y - 22.1).abs() < 0.2, "on the line to him: {at}");
        let world = app.world_mut();
        let mut pointers = world.query_filtered::<&Transform, With<HudRescuePointer>>();
        let turn = pointers
            .single(world)
            .unwrap()
            .rotation
            .to_euler(EulerRot::XYZ)
            .2;
        assert!((turn.to_degrees() - (5.7 - 45.0)).abs() < 0.2, "{turn}");
        // Steeply above.
        let (mut app, _) = arrow_app(Vec2::new(210.0, 900.0));
        let at = arrow(&mut app).unwrap();
        assert!((at.y - 124.1).abs() < 0.2, "at the top edge: {at}");
    }

    #[test]
    fn the_arrow_is_for_the_last_life_and_for_slow_players() {
        let at = Vec2::new(1200.0, 268.0);
        let (mut app, _) = arrow_app(at);
        app.insert_resource(PlayerLives(2));
        assert_eq!(arrow(&mut app), None);
        let (mut app, _) = arrow_app(at);
        app.world_mut().resource_mut::<TriggerRuntime>().elapsed = 29.0;
        assert_eq!(arrow(&mut app), None);
        // `IsItSortOfVisible`: up to 28 units outside of the screen.
        let (mut app, _) = arrow_app(Vec2::new(200.0 + 227.0 + 25.0, 168.0));
        assert_eq!(arrow(&mut app), None);
    }

    #[test]
    fn the_arrow_hesitates_before_the_next_captive() {
        let (mut app, first) = arrow_app(Vec2::new(1200.0, 168.0));
        captive(&mut app, Vec2::new(-1200.0, 168.0));
        assert!(arrow(&mut app).unwrap().x > 0.0);
        assert!(arrow(&mut app).unwrap().x > 0.0);
        app.world_mut().get_mut::<Rescue>(first).unwrap().state = 1;
        assert_eq!(arrow(&mut app), None);
        for _ in 0..6 {
            app.update();
        }
        assert!(arrow(&mut app).unwrap().x < 0.0);
    }

    /// `PlayerHUD.FlashAvatarCoroutine`.
    #[test]
    fn the_avatar_flashes_with_the_bubble() {
        let mut app = App::new();
        app.insert_resource(HudSprites::load(
            &local_assets_dir(),
            &mut Assets::<Image>::default(),
            &crate::assets::bro_defs::BROS[0],
        ));
        app.add_systems(Update, update_hud_avatar);
        let bubble = app.world_mut().spawn(PlayerBubble::default()).id();
        let avatar = app.world_mut().spawn((Sprite::default(), HudAvatar)).id();
        let mut colour = |flash: f32| {
            app.world_mut()
                .get_mut::<PlayerBubble>(bubble)
                .unwrap()
                .flash = flash;
            app.update();
            app.world()
                .get::<Sprite>(avatar)
                .unwrap()
                .color
                .to_srgba()
                .red
        };
        assert_eq!(colour(1.0), 0.66);
        assert_eq!(colour(0.95), 1.0);
        assert_eq!(colour(0.92), 1.4);
        assert_eq!(colour(0.0), 1.0);
    }

    #[test]
    fn letterbox_covers_the_edges_and_hides_the_hud() {
        use crate::triggers::LetterBox;
        let mut app = App::new();
        let mut triggers = TriggerRuntime::default();
        triggers.letterbox = LetterBox::at(0.5);
        triggers.hud_hidden = true;
        app.insert_resource(triggers);
        app.add_systems(Update, update_letterbox);
        let mut projection = OrthographicProjection::default_2d();
        projection.area = Rect::from_center_half_size(Vec2::ZERO, Vec2::new(227.0, 127.4));
        let camera = (ParallaxCamera, Projection::Orthographic(projection));
        app.world_mut().spawn(camera);
        let hud = app.world_mut().spawn((HudRoot, Visibility::Inherited)).id();
        app.update();
        app.update();
        let mut q = app
            .world_mut()
            .query_filtered::<(&Transform, &Sprite), With<LetterBoxBar>>();
        let mut edges: Vec<f32> = q
            .iter(app.world())
            .map(|(tf, sprite)| {
                let half = sprite.custom_size.unwrap().y * 0.5;
                tf.translation.y - half * tf.translation.y.signum()
            })
            .collect();
        edges.sort_by(f32::total_cmp);
        // Half of 40 of the 196 units of the `LetterBoxController` camera.
        assert_eq!(edges.len(), 2);
        assert!(
            (edges[1] - 127.4 * (1.0 - 40.0 / 196.0)).abs() < 0.01,
            "{edges:?}"
        );
        assert_eq!(edges[0], -edges[1]);
        assert_eq!(
            app.world().get::<Visibility>(hud),
            Some(&Visibility::Hidden)
        );

        *app.world_mut().resource_mut::<TriggerRuntime>() = TriggerRuntime::default();
        app.update();
        assert_eq!(q.iter(app.world()).count(), 0);
        assert_eq!(
            app.world().get::<Visibility>(hud),
            Some(&Visibility::Inherited)
        );
    }
}
