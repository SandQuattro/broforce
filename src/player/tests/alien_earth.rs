//! Alien earth bleeds and flies apart in green slime (`Block.IsAlien`).

use super::barrels::{grid, wait_until};
use super::pipes::{hit, works};
use super::*;
use crate::alien_earth::ALIEN_EARTH;
use crate::assets::decor_prefabs::Bits;
use crate::terrain::{TerrainDirty, blast_ground};
use crate::vfx::SLIME;

const EARTH: u8 = 1;
/// Far from the hero in column 3.
const COL: usize = 10;

/// What came out of the blocks.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Shown {
    pub gushes: Vec<Vec2>,
    /// Of the gushes: the speed and the count.
    pub jets: Vec<(Vec2, u8)>,
    pub bits: Vec<(Bits, Vec2, f32)>,
    pub slime: Vec<(f32, u8)>,
    pub others: usize,
    pub sounds: Vec<Sfx>,
}

pub(super) fn shown(app: &mut App, blood: Color) -> Shown {
    let world = app.world_mut();
    let mut shown = Shown::default();
    for event in world.resource_mut::<Messages<VfxEvent>>().drain() {
        match event {
            VfxEvent::BloodGush {
                kind,
                vel,
                is_wound,
                ..
            } => {
                assert_eq!(kind.has_green_blood(), blood == SLIME);
                assert!(!is_wound);
                shown.gushes.push(vel);
            }
            VfxEvent::Bits {
                bits, pos, force, ..
            } => shown.bits.push((bits, pos, force)),
            VfxEvent::Dots {
                color,
                force,
                vel,
                count,
                ..
            } => {
                assert_eq!(color, blood);
                if force == 90.0 {
                    shown.jets.push((vel, count));
                } else {
                    shown.slime.push((force, count));
                }
            }
            VfxEvent::BlockDestroyed { .. } | VfxEvent::CeilingDebris { .. } => shown.others += 1,
            _ => {}
        }
    }
    let mut sounds = world.resource_mut::<Messages<Sfx>>();
    let is_break = |sound: &Sfx| {
        matches!(
            sound,
            Sfx::TileBreakDirt | Sfx::TileBreakStone | Sfx::TileBreakWood | Sfx::FleshBreak
        )
    };
    shown.sounds = sounds.drain().filter(is_break).collect();
    shown
}

/// `Block.Damage`: away from the side that a blow can come from, and the slime
/// flies back.
#[test]
fn alien_earth_bleeds_when_it_is_hit() {
    let mut app = works(&[(COL, 1, ALIEN_EARTH), (COL + 1, 1, ALIEN_EARTH)]);
    shown(&mut app, SLIME);
    for (col, way) in [(COL, 1.0), (COL + 1, -1.0)] {
        hit(&mut app, (col, 1), 1);
        run_for(&mut app, 0.02, PlayerInput::default());
        let Shown {
            gushes, jets, bits, ..
        } = shown(&mut app, SLIME);
        assert_eq!((gushes.len(), bits.len()), (1, 0));
        assert_eq!(gushes[0].x.signum(), way);
        assert_eq!(jets, [(Vec2::new(-30.0 * way, 64.0), 2)]);
    }
}

/// `Block.MakeAlienBlockCollapseEffects` and `SoundHolder Stone`.
#[test]
fn alien_earth_flies_apart_in_slime() {
    let mut app = works(&[(COL, 1, ALIEN_EARTH), (COL, 5, EARTH)]);
    shown(&mut app, SLIME);
    hit(&mut app, (COL, 1), 5);
    run_for(&mut app, 0.02, PlayerInput::default());
    assert!(app.world().resource::<TerrainDirty>().0);
    let burst = shown(&mut app, SLIME);
    let ways: Vec<_> = burst.gushes.iter().map(|vel| vel.x.signum()).collect();
    // The first one is of the blow.
    assert_eq!(ways, [1.0, -1.0, 1.0]);
    assert_eq!(burst.jets.len(), 3);
    let at = Vec2::new(COL as f32, 1.0) * TILE;
    assert_eq!(burst.bits, [(Bits::AlienDirt, at, 28.0)]);
    let slime = [(30.0, 2), (30.0, 2), (35.0, 2), (35.0, 2), (35.0, 2)];
    assert_eq!(burst.slime, slime);
    assert_eq!((burst.others, burst.sounds), (0, vec![Sfx::TileBreakStone]));

    // A blast has nothing to add, and the earth of the jungle has no slime.
    let world = app.world_mut();
    let cells = [(COL, 1), (COL, 2)];
    world.resource_scope(|world, mut health: Mut<TerrainHealth>| {
        let mut grid = world.resource_mut::<TerrainGrid>();
        for ((x, y), raw) in cells.into_iter().zip([ALIEN_EARTH, EARTH]) {
            grid.cells[y][x] = raw;
        }
        *health = TerrainHealth::from_grid(&grid);
        let at = Vec2::new(COL as f32, 1.5) * TILE;
        let destroyed = blast_ground(&mut grid, &mut health, at, 12.0, 12);
        assert_eq!(destroyed, [((COL, 2), EARTH)]);
    });
    run_for(&mut app, 0.02, PlayerInput::default());
    assert_eq!(shown(&mut app, SLIME).bits.len(), 1);
}

/// `Block.EffectsCollapse`.
#[test]
fn alien_earth_crumbles_in_slime_too() {
    let column: Vec<_> = (1..6).map(|y| (COL, y, ALIEN_EARTH)).collect();
    let mut app = works(&column);
    hit(&mut app, (COL, 1), 5);
    run_for(&mut app, 0.02, PlayerInput::default());
    shown(&mut app, SLIME);
    let left = |app: &App| {
        let is_left = |y: &usize| grid(app).cells[*y][COL] == ALIEN_EARTH;
        (2..6).filter(is_left).count()
    };
    let whole = left(&app);
    wait_until(&mut app, "the next one crumbles", |app| left(app) < whole);
    let next = shown(&mut app, SLIME);
    // Nobody has hit it.
    assert_eq!(next.gushes.len(), 2);
    assert_eq!((next.bits.len(), next.slime.len()), (1, 5));
    assert_eq!((next.others, next.sounds), (0, vec![Sfx::TileBreakStone]));
}
