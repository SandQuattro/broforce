//! What hangs on chains: `ChainAnchor`, `DoodadChainLink` and `Bouncy`.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;

use crate::assets::hanging_prefabs::{CHAIN_BIT_FORCE, CHAIN_BITS, Piece};
use crate::audio::{Sfx, emit_sfx};
use crate::doodads::Z_DOODAD;
use crate::hanging::{cell_of, chance};
use crate::player::Player;
use crate::terrain::TerrainGrid;
use crate::vfx::DebrisParticle;

const LINK_STEP: f32 = 6.0;
const LINK_HALF: Vec2 = Vec2::new(1.5, 2.0);
/// `CollapseDelayed` of the next link.
const LINK_DELAY: f32 = 0.05;
const STEP_INTERVAL: f32 = 0.3;
const Z_PIECE: f32 = Z_DOODAD + 0.25;

/// A link of a chain (`DoodadChainLink`).
#[derive(Component)]
pub struct ChainLink;

struct Link {
    entity: Entity,
    y: f32,
    fuse: Option<f32>,
    gone: bool,
}

/// `ChainAnchor`.
#[derive(Default)]
pub struct Chain {
    x: f32,
    /// The block that holds it.
    block: Option<(i32, i32)>,
    /// From the lowest one upwards.
    links: Vec<Link>,
    weak: usize,
}

impl Chain {
    /// `ChainAnchor.Start`: from `foot` up to the next block. The lower row of the
    /// sheet lies in front of the upper one.
    pub fn hang(
        commands: &mut Commands,
        sheet: &Handle<Image>,
        grid: &TerrainGrid,
        foot: Vec2,
        [front, back]: [f32; 2],
    ) -> Self {
        let mut links: Vec<Link> = Vec::new();
        let mut block = None;
        let mut y = foot.y;
        while block.is_none() && y < grid.world_size().y {
            let (top, z) = if links.len().is_multiple_of(2) {
                (8.0, front)
            } else {
                (0.0, back)
            };
            let sprite = Sprite {
                image: sheet.clone(),
                rect: Some(Rect::new(0.0, top, 8.0, top + 8.0)),
                ..default()
            };
            let entity = commands
                .spawn((ChainLink, sprite, Transform::from_xyz(foot.x, y, z)))
                .id();
            links.push(Link {
                entity,
                y,
                fuse: None,
                gone: false,
            });
            let above = (cell_of(foot.x), cell_of(y + 4.0));
            block = (grid.raw(above.0, above.1) != 0).then_some(above);
            y += LINK_STEP;
        }
        // One of the upper row, 5 to 11 links up or the last but one.
        let far = 2 * (2 + (chance(foot.x + 7.0 * foot.y) * 4.0) as usize) + 1;
        let weak = far.min(links.len().saturating_sub(1));
        let weak = if weak > 0 && weak.is_multiple_of(2) {
            weak - 1
        } else {
            weak
        };
        Self {
            x: foot.x,
            block,
            links,
            weak,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.links.is_empty()
    }

    pub fn is_gone(&self) -> bool {
        self.links.iter().all(|link| link.gone)
    }

    /// `ChainAnchor.Collapse`.
    pub fn let_go(&mut self) {
        if let Some(link) = self.links.first_mut() {
            link.fuse.get_or_insert(0.0);
        }
    }

    /// Breaks the links that `is_near` finds by their middles and half sizes.
    pub fn strike(&mut self, is_near: impl Fn(Vec2, Vec2) -> bool) {
        for link in &mut self.links {
            if !link.gone && is_near(Vec2::new(self.x, link.y), LINK_HALF) {
                link.fuse.get_or_insert(0.0);
            }
        }
    }

    /// `StrainChain` for the `steps`-th time.
    fn strain(&mut self, steps: u32, links: &mut Query<&mut Sprite, With<ChainLink>>) {
        let Some(weak) = self.links.get_mut(self.weak) else {
            return;
        };
        if steps == 2
            && let Ok(mut sprite) = links.get_mut(weak.entity)
        {
            let row = sprite.rect.map_or(0.0, |r| r.min.y);
            sprite.rect = Some(Rect::new(8.0, row, 16.0, row + 8.0));
        } else if steps == 3 {
            weak.fuse.get_or_insert(0.0);
        }
    }

    /// Moves the links with what hangs on them, and lets those fall that have lost
    /// their hold (`Doodad.CollapseDelayed`). True when the lowest one goes.
    pub fn update(
        &mut self,
        commands: &mut Commands,
        sheet: &Handle<Image>,
        grid: &TerrainGrid,
        links: &mut Query<&mut Transform, (With<ChainLink>, Without<Player>)>,
        lift: f32,
        dt: f32,
    ) -> bool {
        if let (Some((col, row)), Some(top)) = (self.block, self.links.last_mut())
            && grid.raw(col, row) == 0
        {
            top.fuse.get_or_insert(0.0);
        }
        let count = self.links.len();
        let holds = self.links.first().is_some_and(|link| !link.gone);
        for i in (0..count).rev() {
            let link = &mut self.links[i];
            if link.gone {
                continue;
            }
            if holds && let Ok(mut tf) = links.get_mut(link.entity) {
                tf.translation.y = link.y + lift * (count - i) as f32 / count as f32;
            }
            let Some(fuse) = &mut link.fuse else {
                continue;
            };
            *fuse -= dt;
            if *fuse > 0.0 {
                continue;
            }
            link.gone = true;
            commands.entity(link.entity).try_despawn();
            if i % 2 == 1 {
                let at = Vec2::new(self.x, link.y);
                for bit in &CHAIN_BITS {
                    let force = CHAIN_BIT_FORCE * (0.7 + 0.5 * chance(at.y + bit.at[0]));
                    let vel = Vec2::from(bit.at) * force;
                    throw(commands, sheet, bit, at, vel, 1.0);
                }
            }
            if let Some(below) = i.checked_sub(1) {
                self.links[below].fuse.get_or_insert(LINK_DELAY);
            }
        }
        holds && self.links[0].gone
    }
}

/// `Bouncy`.
#[derive(Default)]
pub struct Bouncy {
    /// `strainCount` of the chains.
    steps: u32,
    wait: f32,
    phase: f32,
    speed: f32,
    height: f32,
}

impl Bouncy {
    /// `StepOn`: at most once in [`STEP_INTERVAL`], and only on what hangs on the first
    /// of its chains.
    pub fn step(
        &mut self,
        chains: &mut [Chain],
        links: &mut Query<&mut Sprite, With<ChainLink>>,
        sfx: &mut Option<ResMut<Messages<Sfx>>>,
    ) {
        if chains.first().is_none_or(Chain::is_empty) || self.wait > 0.0 {
            return;
        }
        self.wait = STEP_INTERVAL;
        (self.phase, self.speed, self.height) = (FRAC_PI_2, 20.0, 1.0);
        self.steps += 1;
        emit_sfx(sfx, Sfx::ChainJangle);
        if matches!(self.steps, 2 | 3) {
            emit_sfx(sfx, Sfx::ChainSnap);
        }
        for chain in chains {
            chain.strain(self.steps, links);
        }
    }

    /// How far it is above its place.
    pub fn lift(&mut self, dt: f32) -> f32 {
        self.wait -= dt;
        self.phase = (self.phase + dt * self.speed) % TAU;
        self.speed -= self.speed * 1.2 * dt;
        self.height -= self.height * 1.2 * dt;
        if self.height < 0.001 {
            self.height = 0.0;
        }
        self.phase.sin() * self.height
    }
}

pub fn piece_sprite(image: &Handle<Image>, piece: &Piece) -> Sprite {
    let [left, top, w, h] = piece.rect;
    Sprite {
        image: image.clone(),
        rect: Some(Rect::new(left, top, left + w, top + h)),
        ..default()
    }
}

/// `Gib.Launch`.
pub fn throw(
    commands: &mut Commands,
    image: &Handle<Image>,
    piece: &Piece,
    center: Vec2,
    vel: Vec2,
    life: f32,
) {
    let at = center + Vec2::from(piece.at);
    // Pieces of one burst never share a depth.
    let z = Z_PIECE + 1e-3 * (piece.rect[0] + piece.rect[1] * 0.1);
    let size = Vec2::new(piece.rect[2], piece.rect[3]);
    commands.spawn((
        piece_sprite(image, piece),
        Transform::from_translation(at.extend(z)),
        DebrisParticle {
            vel,
            spin: 8.0 * chance(at.x + vel.x) - 4.0,
            life,
            max_life: life,
            half: size * 0.5,
            bounce: 0.4,
        },
    ));
}
