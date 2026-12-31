mod combat;
mod debris;
mod puffs;

use bevy::prelude::*;

use super::{CameraShake, DebrisParticle, DistortionWaves, VfxEvent, VfxSprites};

pub(super) struct SpawnCtx<'a, 'w, 's> {
    pub commands: Commands<'w, 's>,
    pub sprites: &'a VfxSprites,
    pub shake: Option<ResMut<'w, CameraShake>>,
    pub distortion: Option<ResMut<'w, DistortionWaves>>,
    pub active_debris: usize,
    pub rng: &'a mut u32,
    pub seq: &'a mut u32,
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_vfx(
    commands: Commands,
    sprites: Option<Res<VfxSprites>>,
    shake: Option<ResMut<CameraShake>>,
    distortion: Option<ResMut<DistortionWaves>>,
    mut reader: MessageReader<VfxEvent>,
    debris_q: Query<(), With<DebrisParticle>>,
    mut rng: Local<u32>,
    mut seq: Local<u32>,
) {
    let Some(sprites) = sprites else {
        reader.clear();
        return;
    };
    let mut ctx = SpawnCtx {
        commands,
        sprites: &sprites,
        shake,
        distortion,
        active_debris: debris_q.iter().count(),
        rng: &mut rng,
        seq: &mut seq,
    };
    for &ev in reader.read() {
        match ev {
            // `gore::spawn_gore`.
            VfxEvent::Gibs { .. }
            | VfxEvent::Head { .. }
            | VfxEvent::Blood { .. }
            | VfxEvent::Sewage { .. }
            | VfxEvent::BloodGush { .. }
            | VfxEvent::BloodDrip { .. }
            | VfxEvent::WaterDrip { .. }
            | VfxEvent::DoodadGibs { .. }
            | VfxEvent::WormHead { .. } => {}
            // `weather::update_weather`.
            VfxEvent::HotFlash { .. } | VfxEvent::Lightning { .. } => {}
            // `stains::stain_blocks`.
            VfxEvent::StainBlock { .. } | VfxEvent::BloodBlast { .. } => {}
            // `skulls::crumble_skulls`.
            VfxEvent::HardLanding { .. } => {}
            _ => {
                if !puffs::handle(&mut ctx, ev) && !combat::handle(&mut ctx, ev) {
                    debris::handle(&mut ctx, ev);
                }
            }
        }
    }
}
