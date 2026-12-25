//! Modèle voxel animé du personnage (assemblage de boîtes texturées).

use glam::{Mat4, Vec3};

use aube_engine::renderer::mesh::MeshData;
use aube_engine::voxel::block::tile;

use crate::player::Player;

/// Transforme un membre en rotation autour de son pivot (dans l'espace du modèle).
fn limb_transform(base: Mat4, pivot: Vec3, angle: f32) -> Mat4 {
    base * Mat4::from_translation(pivot)
        * Mat4::from_rotation_x(angle)
        * Mat4::from_translation(-pivot)
}

/// Construit le maillage du joueur : veilleur de l'aube (tunique bleue, écharpe orangée, cheveux bruns).
pub fn build_player_mesh(mesh: &mut MeshData, player: &Player, time: f32) {
    // Le personnage regarde vers -Z quand yaw = 0.
    let base = Mat4::from_translation(player.position) * Mat4::from_rotation_y(-player.yaw);
    let speed = player.move_amount.clamp(0.0, 1.4);
    let swing = player.walk_phase.sin() * 0.72 * speed;
    let airborne = !player.on_ground;
    let lean = if speed > 1.02 && player.on_ground {
        0.09
    } else {
        0.0
    };

    // Le haut du corps s'incline légèrement vers l'avant en courant.
    let hips = Vec3::new(0.0, 0.72, 0.0);
    let upper = base
        * Mat4::from_translation(hips)
        * Mat4::from_rotation_x(-lean)
        * Mat4::from_translation(-hips);

    // --- Jambes ---
    let (left_leg_angle, right_leg_angle) = if airborne {
        (0.45, -0.35)
    } else {
        (swing, -swing)
    };
    let left_leg = limb_transform(base, Vec3::new(-0.13, 0.72, 0.0), left_leg_angle);
    let right_leg = limb_transform(base, Vec3::new(0.13, 0.72, 0.0), right_leg_angle);
    for (model, min_x, max_x) in [(left_leg, -0.23, -0.03), (right_leg, 0.03, 0.23)] {
        mesh.push_box(
            model,
            Vec3::new(min_x, 0.14, -0.11),
            Vec3::new(max_x, 0.72, 0.11),
            tile::TROUSERS,
        );
        mesh.push_box(
            model,
            Vec3::new(min_x - 0.01, 0.0, -0.13),
            Vec3::new(max_x + 0.01, 0.14, 0.13),
            tile::BOOTS,
        );
    }

    // --- Torse et écharpe ---
    mesh.push_box(
        upper,
        Vec3::new(-0.23, 0.72, -0.13),
        Vec3::new(0.23, 1.36, 0.13),
        tile::TUNIC,
    );
    mesh.push_box(
        upper,
        Vec3::new(-0.25, 1.28, -0.14),
        Vec3::new(0.25, 1.39, 0.20),
        tile::SCARF,
    );
    let flutter = (time * 3.0 + player.walk_phase).sin() * 0.03 * speed;
    mesh.push_box(
        upper,
        Vec3::new(-0.11, 0.98, 0.13 + flutter * 0.5),
        Vec3::new(0.07, 1.30, 0.19 + flutter),
        tile::SCARF,
    );

    // --- Tête, cheveux, yeux ---
    mesh.push_box(
        upper,
        Vec3::new(-0.21, 1.39, -0.21),
        Vec3::new(0.21, 1.81, 0.21),
        tile::SKIN,
    );
    mesh.push_box(
        upper,
        Vec3::new(-0.23, 1.79, -0.23),
        Vec3::new(0.23, 1.91, 0.23),
        tile::HAIR,
    );
    mesh.push_box(
        upper,
        Vec3::new(-0.23, 1.44, 0.15),
        Vec3::new(0.23, 1.84, 0.24),
        tile::HAIR,
    );
    mesh.push_box(
        upper,
        Vec3::new(-0.235, 1.58, -0.08),
        Vec3::new(-0.205, 1.84, 0.22),
        tile::HAIR,
    );
    mesh.push_box(
        upper,
        Vec3::new(0.205, 1.58, -0.08),
        Vec3::new(0.235, 1.84, 0.22),
        tile::HAIR,
    );
    mesh.push_box(
        upper,
        Vec3::new(-0.15, 1.60, -0.225),
        Vec3::new(-0.06, 1.68, -0.205),
        tile::EYE_DARK,
    );
    mesh.push_box(
        upper,
        Vec3::new(0.06, 1.60, -0.225),
        Vec3::new(0.15, 1.68, -0.205),
        tile::EYE_DARK,
    );

    // --- Bras (le bras droit se lève lors d'une attaque ou d'un minage) ---
    let attack = player.attack_anim.clamp(0.0, 1.0);
    let (left_arm_angle, right_arm_angle) = if airborne {
        (0.35, 0.55)
    } else {
        (-swing * 0.9, swing * 0.9 + attack * 1.9)
    };
    let left_arm = limb_transform(upper, Vec3::new(-0.30, 1.30, 0.0), left_arm_angle);
    let right_arm = limb_transform(upper, Vec3::new(0.30, 1.30, 0.0), right_arm_angle);
    for (model, min_x, max_x) in [(left_arm, -0.37, -0.23), (right_arm, 0.23, 0.37)] {
        mesh.push_box(
            model,
            Vec3::new(min_x, 0.92, -0.09),
            Vec3::new(max_x, 1.33, 0.09),
            tile::TUNIC,
        );
        mesh.push_box(
            model,
            Vec3::new(min_x + 0.015, 0.74, -0.08),
            Vec3::new(max_x - 0.015, 0.94, 0.08),
            tile::SKIN,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::Player;

    #[test]
    fn player_mesh_has_geometry_and_animation_changes_it() {
        let mut idle = Player::new(Vec3::new(0.0, 40.0, 0.0));
        idle.on_ground = true;
        let mut mesh_idle = MeshData::default();
        build_player_mesh(&mut mesh_idle, &idle, 0.0);
        assert!(!mesh_idle.is_empty());
        assert_eq!(
            mesh_idle.vertices.len() % 24,
            0,
            "les boîtes font 24 sommets"
        );

        let mut walking = idle.clone();
        walking.move_amount = 1.0;
        walking.walk_phase = 1.2;
        let mut mesh_walk = MeshData::default();
        build_player_mesh(&mut mesh_walk, &walking, 0.0);
        assert_ne!(
            mesh_idle.vertices[0].position,
            mesh_walk.vertices[0].position
        );
    }
}
