//! `Animation`: the clips that move the parts of the figures on the globe.

use std::sync::Arc;

use bevy::prelude::*;

const RATE: f32 = 60.0;

/// The poses of the moving parts of a figure, sixty times in a second.
#[derive(Debug)]
pub struct Clip {
    pub parts: usize,
    poses: Vec<Transform>,
}

fn blend(a: Transform, b: Transform, share: f32) -> Transform {
    Transform {
        translation: a.translation.lerp(b.translation, share),
        rotation: a.rotation.lerp(b.rotation, share),
        ..default()
    }
}

impl Clip {
    /// The numbers of the parts and of the frames, then a place and a rotation
    /// for each frame and each part.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let words = bytes.as_chunks::<4>().0;
        let (head, body) = words.split_at_checked(2)?;
        let [parts, frames] = [head[0], head[1]].map(|n| u32::from_le_bytes(n) as usize);
        let numbers: Vec<f32> = body.iter().copied().map(f32::from_le_bytes).collect();
        let poses = numbers.as_chunks::<7>().0.iter();
        let poses: Vec<Transform> = poses
            .map(|&[x, y, z, a, b, c, d]| Transform {
                translation: Vec3::new(x, y, z),
                rotation: Quat::from_xyzw(a, b, c, d).normalize(),
                ..default()
            })
            .collect();
        (parts > 0 && frames > 0 && numbers.len() == parts * frames * 7)
            .then_some(Self { parts, poses })
    }

    pub fn still(parts: usize) -> Self {
        Self {
            parts,
            poses: vec![Transform::default(); parts],
        }
    }

    fn last_frame(&self) -> usize {
        self.poses.len() / self.parts - 1
    }

    fn pose(&self, part: usize, time: f32) -> Transform {
        let last = self.last_frame();
        let frame = (time * RATE).clamp(0.0, last as f32);
        let at = |frame: usize| self.poses[frame.min(last) * self.parts + part];
        blend(at(frame as usize), at(frame as usize + 1), frame.fract())
    }
}

/// How a figure plays one of its clips.
pub struct Take {
    clip: Arc<Clip>,
    pub time: f32,
    pub speed: f32,
    /// Otherwise it stays in the last pose.
    loops: bool,
}

impl Take {
    pub fn new(clip: Arc<Clip>, loops: bool) -> Self {
        Self {
            clip,
            time: 0.0,
            speed: 1.0,
            loops,
        }
    }

    fn pose(&self, part: usize) -> Transform {
        let length = self.clip.last_frame() as f32 / RATE;
        let time = match self.loops && length > 0.0 {
            true => self.time.rem_euclid(length),
            false => self.time,
        };
        self.clip.pose(part, time)
    }
}

/// Two clips of a figure, one of which takes the place of the other.
#[derive(Component)]
pub struct Dance {
    pub takes: [Take; 2],
    /// The weight of the second clip.
    share: f32,
}

impl Dance {
    pub fn new(first: Take, second: Take) -> Self {
        Self {
            takes: [first, second],
            share: 0.0,
        }
    }

    /// `CrossFade` to the first or to the second clip.
    pub fn step(&mut self, wants_second: bool, fade: f32, dt: f32) {
        let change = if wants_second { dt } else { -dt } / fade;
        self.share = (self.share + change).clamp(0.0, 1.0);
        let is_over = [self.share >= 1.0, self.share <= 0.0];
        for (take, is_over) in self.takes.iter_mut().zip(is_over) {
            // The next time it begins anew.
            take.time = match is_over {
                true => 0.0,
                false => take.time + take.speed * dt,
            };
        }
    }

    pub fn pose(&self, part: usize) -> Transform {
        let [first, second] = &self.takes;
        blend(first.pose(part), second.pose(part), self.share)
    }
}

/// A part of a figure that its clips move.
#[derive(Component)]
pub struct Limb(pub usize);

pub fn move_limbs(
    figures: Query<(Entity, &Dance)>,
    parts: Query<&Children>,
    mut limbs: Query<(&Limb, &mut Transform)>,
) {
    for (figure, dance) in &figures {
        let mut limbs = limbs.iter_many_mut(parts.iter_descendants(figure));
        while let Some(Ok((limb, mut place))) = limbs.fetch_next() {
            *place = dance.pose(limb.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One part that rises by a unit in each frame.
    fn rising(frames: u32) -> Arc<Clip> {
        let mut bytes = [1, frames].map(u32::to_le_bytes).concat();
        for frame in 0..frames {
            let pose = [0.0, frame as f32, 0.0, 0.0, 0.0, 0.0, 1.0];
            bytes.extend(pose.map(f32::to_le_bytes).concat());
        }
        assert!(Clip::read(&bytes[..bytes.len() - 4]).is_none());
        Arc::new(Clip::read(&bytes).unwrap())
    }

    fn height(take: &Take) -> f32 {
        take.pose(0).translation.y
    }

    #[test]
    fn a_clip_begins_anew_or_stays_in_its_last_pose() {
        let mut take = Take::new(rising(5), true);
        take.time = 2.5 / RATE;
        assert!((height(&take) - 2.5).abs() < 1e-3);
        take.time = 5.0 / RATE;
        assert!((height(&take) - 1.0).abs() < 1e-3);
        take.loops = false;
        assert_eq!(height(&take), 4.0);
    }

    #[test]
    fn one_clip_takes_the_place_of_the_other() {
        let still = Arc::new(Clip::still(1));
        let take = |clip: &Arc<Clip>| Take::new(clip.clone(), false);
        let mut dance = Dance::new(take(&still), take(&rising(61)));
        let mut height_after = |wants_second: bool, dt: f32| {
            dance.step(wants_second, 0.2, dt);
            dance.pose(0).translation.y
        };
        assert_eq!(height_after(false, 1.0), 0.0);
        // The second clip starts now; half of it is seen after half the time.
        assert!((height_after(true, 0.1) - 3.0).abs() < 1e-3);
        assert!((height_after(true, 0.1) - 12.0).abs() < 1e-3);
        assert!((height_after(false, 0.1) - 9.0).abs() < 1e-3);
        assert_eq!(height_after(false, 0.1), 0.0);
        assert!((height_after(true, 0.1) - 3.0).abs() < 1e-3);
        dance.takes[1].speed = 0.5;
        dance.step(true, 0.2, 0.2);
        assert!((dance.pose(0).translation.y - 12.0).abs() < 1e-3);
    }
}
