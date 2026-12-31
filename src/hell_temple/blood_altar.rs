//! `Blood Altar` (`DoodadType.Switch = 24`, `variation = 1`, `AltarBase.cs`).

use bevy::prelude::*;

use crate::audio::{Sfx, emit_sfx};
use crate::doodads::{DoodadSprites, EnemyClock};
use crate::hanging::is_frozen;
use crate::terrain::TerrainGrid;
use crate::vfx::{VfxEvent, emit_vfx, next_unit};

use super::*;

/// `Blood Altar` (`AltarBase.cs`): 2×2 Hell altar with a `32×64` skull monument above it.
/// Collecting `30` blood splatters fills the skull ritual progress, animates the base
/// (`0 -> 27`), shakes the camera, and fires its attached `TriggerKind::Altar` event.
#[derive(Component, Debug)]
pub struct BloodAltar {
    pub cell: (i32, i32),
    pub pos: Vec2,
    pub hp: i32,
    pub blood_amount: u32,
    pub required: u32,
    pub skull_progress: Entity,
    pub base_frame: usize,
    pub head_frame: usize,
    pub anim_delay: f32,
    pub ping: bool,
    pub triggered: bool,
    /// Queued `(anim_entity, progress_after_anim)` matching `AltarBase.bloodAnimations`.
    pub pending_anims: Vec<(Entity, f32)>,
}

/// `AltarBloodAnimation` (`AnimatedTextureRandomRow.cs`): `32×64`, 32 frames at `0.05 s`.
#[derive(Component, Debug)]
pub struct AltarBloodAnim {
    row: usize,
    frame: usize,
    counter: f32,
    done: bool,
}

impl BloodAltar {
    pub fn progress(&self) -> f32 {
        self.blood_amount as f32 / self.required.max(1) as f32
    }

    pub fn center(&self) -> Vec2 {
        self.pos + Vec2::splat(8.0)
    }

    pub fn skull_pos(&self) -> Vec2 {
        self.pos + Vec2::new(8.0, 56.0)
    }

    pub fn cells(&self) -> [(i32, i32); 4] {
        let (c, r) = self.cell;
        [(c, r), (c + 1, r), (c, r + 1), (c + 1, r + 1)]
    }

    /// `AltarBase.Bloody`: records one blood splatter and queues its skull animation.
    pub fn feed_blood(
        &mut self,
        commands: &mut Commands,
        sprites: Option<&DoodadSprites>,
        rng: &mut u32,
    ) {
        if self.blood_amount >= self.required {
            return;
        }
        self.blood_amount += 1;
        let row = (next_unit(rng) * 4.0).floor() as usize % 4;
        let anim_entity = commands
            .spawn((
                AltarBloodAnim {
                    row,
                    frame: 0,
                    counter: 0.0,
                    done: false,
                },
                Sprite {
                    image: sprites
                        .map(|s| s.blood_altar_anim.clone())
                        .unwrap_or_default(),
                    rect: Some(Rect::new(
                        0.0,
                        row as f32 * 64.0,
                        32.0,
                        (row + 1) as f32 * 64.0,
                    )),
                    ..default()
                },
                Transform::from_translation(
                    self.skull_pos()
                        .extend(Z_ALTAR + 0.04 + (self.blood_amount as f32) * 1e-4),
                ),
            ))
            .id();
        self.pending_anims.push((anim_entity, self.progress()));
    }
}

/// Feeds blood splatters into `BloodAltar`, ticks its `AltarBloodAnim` progress overlays,
/// and runs its ritual animation & trigger activation (`AltarBase.cs`).
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
pub fn update_blood_altars(
    mut commands: Commands,
    time: Res<Time>,
    clock: EnemyClock,
    sprites: Option<Res<DoodadSprites>>,
    mut grid: ResMut<TerrainGrid>,
    mut booms: MessageReader<Explosion>,
    mut fb: TempleFeedback,
    mut rng: Local<u32>,
    mut altars: Query<(Entity, &mut BloodAltar, &mut Sprite)>,
    mut anims: Query<(&mut AltarBloodAnim, &mut Sprite), Without<BloodAltar>>,
    mut progress_sprites: Query<&mut Sprite, (Without<BloodAltar>, Without<AltarBloodAnim>)>,
) {
    if altars.is_empty() || is_frozen(&clock) {
        return;
    }
    let dt = time.delta_secs().clamp(0.0, 0.0334);

    // 1) Collect blood events and feed matching altars (`AltarBase.Bloody`).
    let events: Vec<VfxEvent> = fb.vfx.p0().read().copied().collect();
    let blasts: Vec<(Vec2, f32, i32)> = booms.read().map(|b| (b.pos, b.radius, b.damage)).collect();

    for (_, mut altar, _) in &mut altars {
        let center = altar.center();
        for &(pos, radius, damage) in &blasts {
            if (center - pos).abs().cmplt(Vec2::splat(16.0 + radius)).all() {
                altar.hp -= damage;
            }
        }
        if altar.blood_amount >= altar.required {
            continue;
        }
        let cells = altar.cells();
        let mut drops = 0u32;
        for &ev in &events {
            match ev {
                VfxEvent::StainBlock { cell, .. } if cells.contains(&cell) => {
                    drops += 1;
                }
                VfxEvent::Gibs { feet, .. } if feet.distance(center) <= 56.0 => {
                    drops += 2;
                }
                VfxEvent::BloodBlast { feet, .. } if feet.distance(center) <= 56.0 => {
                    drops += 6;
                }
                VfxEvent::Blood { pos, count, .. } if pos.distance(center) <= 56.0 => {
                    drops += ((count as f32 * 0.25).ceil() as u32).max(1);
                }
                _ => {}
            }
        }
        for _ in 0..drops {
            altar.feed_blood(&mut commands, sprites.as_deref(), &mut rng);
        }
    }

    // 2) Tick `AnimatedTextureRandomRow` blood ritual animations.
    for (mut anim, mut sprite) in &mut anims {
        if anim.done {
            continue;
        }
        anim.counter += dt;
        while anim.counter > ALTAR_BLOOD_FRAME_TIME {
            anim.counter -= ALTAR_BLOOD_FRAME_TIME;
            anim.frame += 1;
            if anim.frame < ALTAR_BLOOD_FRAMES {
                let x = anim.frame as f32 * 32.0;
                let y = anim.row as f32 * 64.0;
                sprite.rect = Some(Rect::new(x, y, x + 32.0, y + 64.0));
            } else {
                anim.done = true;
                break;
            }
        }
    }

    // 3) Advance altar progress, ritual trigger sequence, and destruction.
    for (entity, mut altar, mut base_sprite) in &mut altars {
        if altar.hp <= 0 {
            for cell in altar.cells() {
                grid.caged.remove(&cell);
            }
            for (ae, _) in altar.pending_anims.drain(..) {
                commands.entity(ae).try_despawn();
            }
            commands.entity(altar.skull_progress).try_despawn();
            emit_sfx(&mut fb.sfx, Sfx::TileBreakStone);
            emit_vfx(
                &mut fb.vfx.p1(),
                VfxEvent::CeilingDebris {
                    pos: altar.center(),
                    stone: true,
                },
            );
            commands.entity(entity).try_despawn();
            continue;
        }

        // Complete front queued blood animation (`AltarBase.Update:104-109`).
        while let Some(&(anim_ent, progress)) = altar.pending_anims.first() {
            let Ok((a, _)) = anims.get(anim_ent) else {
                // Newly spawned `AltarBloodAnim` entities materialize on the next sync point.
                break;
            };
            if !a.done {
                break;
            }
            commands.entity(anim_ent).try_despawn();
            altar.pending_anims.remove(0);
            if altar.blood_amount > 0 && progress < 1.0 {
                altar.head_frame = (progress * 13.0).clamp(1.0, 13.0) as usize;
            } else if progress >= 1.0 {
                altar.head_frame = 13;
            }
            if let Ok(mut skull) = progress_sprites.get_mut(altar.skull_progress) {
                let x = altar.head_frame as f32 * 32.0;
                skull.rect = Some(Rect::new(x, 0.0, x + 32.0, 64.0));
            }
        }

        // Ritual completion animation (`AltarBase.Update:57-102`).
        if altar.progress() >= 1.0 && altar.pending_anims.is_empty() {
            altar.anim_delay -= dt;
            if altar.anim_delay < 0.0 {
                altar.anim_delay += ALTAR_ANIM_STEP;
                altar.head_frame = altar.head_frame.saturating_sub(1);
                if let Ok(mut skull) = progress_sprites.get_mut(altar.skull_progress) {
                    let x = altar.head_frame as f32 * 32.0;
                    skull.rect = Some(Rect::new(x, 0.0, x + 32.0, 64.0));
                }
                if altar.base_frame < 27 {
                    if let Some(shake) = fb.shake.as_deref_mut() {
                        shake.add(0.1);
                    }
                    altar.base_frame += 1;
                    let row = usize::from(altar.base_frame > 15);
                    let col = altar.base_frame % 16;
                    let x = col as f32 * 32.0;
                    let y = row as f32 * 32.0;
                    base_sprite.rect = Some(Rect::new(x, y, x + 32.0, y + 32.0));
                } else {
                    if !altar.triggered {
                        altar.triggered = true;
                        if let Some(shake) = fb.shake.as_deref_mut() {
                            shake.add(0.7);
                        }
                    }
                    if altar.ping {
                        altar.base_frame += 1;
                        if altar.base_frame > 31 {
                            altar.base_frame = 31;
                            altar.ping = false;
                        }
                    } else {
                        altar.base_frame = altar.base_frame.saturating_sub(1);
                        if altar.base_frame < 28 {
                            altar.base_frame = 28;
                            altar.ping = true;
                        }
                    }
                    let col = altar.base_frame.saturating_sub(16);
                    let x = col as f32 * 32.0;
                    base_sprite.rect = Some(Rect::new(x, 32.0, x + 32.0, 64.0));
                }
            }
        }
    }
}
