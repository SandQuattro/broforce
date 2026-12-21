use bevy::math::Vec2;

/// Computes damage dealt to an actor at `target_pos` by an explosion at `center`.
/// Returns `0` if outside `radius`.
pub fn explosion_actor_damage(center: Vec2, target_pos: Vec2, radius: f32, max_damage: i32) -> i32 {
    let dist = center.distance(target_pos);
    if dist > radius || radius <= 0.0 {
        return 0;
    }
    let factor = 1.0 - 0.6 * (dist / radius);
    ((max_damage as f32) * factor).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explosion_actor_damage_falls_off_with_distance() {
        let center = Vec2::new(100.0, 100.0);
        let close = explosion_actor_damage(center, Vec2::new(100.0, 100.0), 40.0, 100);
        let mid = explosion_actor_damage(center, Vec2::new(120.0, 100.0), 40.0, 100);
        let outside = explosion_actor_damage(center, Vec2::new(150.0, 100.0), 40.0, 100);

        assert_eq!(close, 100);
        assert!(mid > 0 && mid < close);
        assert_eq!(outside, 0);
        assert_eq!(explosion_actor_damage(center, center, 0.0, 100), 0);
    }
}
