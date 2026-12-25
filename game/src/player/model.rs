//! Modèle voxel animé du personnage (assemblage de boîtes texturées).
//!
//! Animations : respiration et regard au repos, marche et course, saut et chute, nage,
//! attaque, atterrissage, blessure et inclinaison de la tête.

use glam::{Mat4, Vec3};

use astral_engine::renderer::mesh::MeshData;
use astral_engine::voxel::block::tile;

use crate::player::Player;

/// Rotation d'un membre autour d'un pivot (dans l'espace du modèle).
fn rotate_about(base: Mat4, pivot: Vec3, rotation: Mat4) -> Mat4 {
    base * Mat4::from_translation(pivot) * rotation * Mat4::from_translation(-pivot)
}

/// Rotation autour de l'axe X passant par `pivot`.
fn rot_x(base: Mat4, pivot: Vec3, angle: f32) -> Mat4 {
    rotate_about(base, pivot, Mat4::from_rotation_x(angle))
}

/// Construit le maillage du joueur : veilleur de l'aube (tunique bleue, écharpe orangée, cheveux bruns).
pub fn build_player_mesh(mesh: &mut MeshData, player: &Player, time: f32) {
    let speed = player.move_amount.clamp(0.0, 1.4);
    let swimming = player.in_water;
    let airborne = !player.on_ground && !swimming;
    let sprinting = speed > 1.02 && player.on_ground && !swimming;
    let attack = player.attack_anim.clamp(0.0, 1.0);
    let hurt = (player.hurt_flash / 0.4).clamp(0.0, 1.0);
    let land = player.land_anim.clamp(0.0, 1.0);
    let swing = player.walk_phase.sin() * (0.72 + 0.22 * speed) * speed;

    // Racine : position et orientation (le personnage regarde vers -Z quand yaw = 0).
    let mut base = Mat4::from_translation(player.position) * Mat4::from_rotation_y(-player.yaw);
    if swimming {
        // En nage, le corps bascule à l'horizontale autour des hanches.
        base = rot_x(base, Vec3::new(0.0, 0.75, 0.0), -1.0);
        base *= Mat4::from_translation(Vec3::new(0.0, 0.30, 0.0));
    }

    // Respiration au repos, rebond de marche et écrasement à l'atterrissage.
    let idle = (1.0 - speed.min(1.0)).clamp(0.0, 1.0);
    let breath = (time * 1.7).sin() * 0.014 * idle;
    let bob = if airborne || swimming {
        0.0
    } else {
        (player.walk_phase * 2.0).sin().abs() * (0.035 + 0.03 * speed) * speed
    };
    let ground = base * Mat4::from_translation(Vec3::new(0.0, bob - 0.09 * land, 0.0));

    // Le haut du corps s'incline en avant en courant et en arrière quand on est blessé.
    let hips = Vec3::new(0.0, 0.72, 0.0);
    let lean = if sprinting { 0.12 } else { 0.0 } - hurt * 0.22;
    let twist = (attack * std::f32::consts::PI).sin() * 0.30;
    let upper = ground
        * Mat4::from_translation(Vec3::new(0.0, breath - 0.10 * land, 0.0))
        * Mat4::from_translation(hips)
        * Mat4::from_rotation_y(twist * 0.5)
        * Mat4::from_rotation_x(-lean)
        * Mat4::from_translation(-hips);

    // --- Jambes ---
    let (left_leg_angle, right_leg_angle) = if swimming {
        let kick = (time * 7.5).sin() * 0.55;
        (0.25 + kick, 0.25 - kick)
    } else if airborne {
        if player.velocity.y > 0.0 {
            (0.50, -0.35)
        } else {
            (-0.25, 0.40)
        }
    } else {
        (swing, -swing)
    };
    let left_leg = rot_x(ground, Vec3::new(-0.13, 0.72, 0.0), left_leg_angle);
    let right_leg = rot_x(ground, Vec3::new(0.13, 0.72, 0.0), right_leg_angle);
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
    let flutter = (time * 3.0 + player.walk_phase).sin()
        * (0.03 * speed + 0.03 * hurt + if swimming { 0.05 } else { 0.0 });
    mesh.push_box(
        upper,
        Vec3::new(-0.11, 0.98, 0.13 + flutter * 0.5),
        Vec3::new(0.07, 1.30, 0.19 + flutter),
        tile::SCARF,
    );

    // --- Tête : inclinaison de la caméra, regard au repos, recul si blessé ---
    let head_pitch = player.head_pitch.clamp(-1.2, 1.2);
    let glance = (time * 0.5 + 1.3).sin() * 0.08 * idle;
    let head = upper
        * Mat4::from_translation(Vec3::new(0.0, 1.39, 0.0))
        * Mat4::from_rotation_y(glance)
        * Mat4::from_rotation_x(head_pitch * 0.65 - hurt * 0.12)
        * Mat4::from_translation(Vec3::new(0.0, -1.39, 0.0));
    mesh.push_box(
        head,
        Vec3::new(-0.21, 1.39, -0.21),
        Vec3::new(0.21, 1.81, 0.21),
        tile::SKIN,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.23, 1.79, -0.23),
        Vec3::new(0.23, 1.91, 0.23),
        tile::HAIR,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.23, 1.44, 0.15),
        Vec3::new(0.23, 1.84, 0.24),
        tile::HAIR,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.235, 1.58, -0.08),
        Vec3::new(-0.205, 1.84, 0.22),
        tile::HAIR,
    );
    mesh.push_box(
        head,
        Vec3::new(0.205, 1.58, -0.08),
        Vec3::new(0.235, 1.84, 0.22),
        tile::HAIR,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.15, 1.60, -0.225),
        Vec3::new(-0.06, 1.68, -0.205),
        tile::EYE_DARK,
    );
    mesh.push_box(
        head,
        Vec3::new(0.06, 1.60, -0.225),
        Vec3::new(0.15, 1.68, -0.205),
        tile::EYE_DARK,
    );

    // --- Bras : balancement, nage, saut, attaque et repos ---
    let attack_swing = (attack * std::f32::consts::PI).sin();
    let idle_sway = (time * 1.7).sin() * 0.04 * idle;
    let (left_arm_angle, right_arm_angle) = if swimming {
        let stroke = (time * 5.0).sin() * 0.9;
        (1.1 + stroke, 1.1 - stroke)
    } else if airborne {
        let raised = if player.velocity.y < -2.0 { 1.1 } else { 0.5 };
        (raised * 0.8, raised)
    } else {
        (
            -swing * 0.9 - attack_swing * 0.5 + idle_sway + hurt * 0.35,
            swing * 0.9 + attack_swing * 2.1 - idle_sway + hurt * 0.35,
        )
    };
    let left_arm = rot_x(upper, Vec3::new(-0.30, 1.30, 0.0), left_arm_angle);
    let right_arm = rot_x(upper, Vec3::new(0.30, 1.30, 0.0), right_arm_angle);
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

    fn differs(a: &MeshData, b: &MeshData) -> bool {
        a.vertices.len() != b.vertices.len()
            || a.vertices
                .iter()
                .zip(&b.vertices)
                .any(|(left, right)| left.position != right.position)
    }

    fn mesh_for(player: &Player, time: f32) -> MeshData {
        let mut mesh = MeshData::default();
        build_player_mesh(&mut mesh, player, time);
        mesh
    }

    #[test]
    fn player_mesh_has_geometry_and_animation_changes_it() {
        let mut idle = Player::new(Vec3::new(0.0, 40.0, 0.0));
        idle.on_ground = true;
        let mesh_idle = mesh_for(&idle, 0.0);
        assert!(!mesh_idle.is_empty());
        assert_eq!(
            mesh_idle.vertices.len() % 24,
            0,
            "les boîtes font 24 sommets"
        );

        let mut walking = idle.clone();
        walking.move_amount = 1.0;
        walking.walk_phase = 1.2;
        let mesh_walk = mesh_for(&walking, 0.0);
        assert_ne!(
            mesh_idle.vertices[0].position,
            mesh_walk.vertices[0].position
        );
    }

    #[test]
    fn idle_breathing_and_every_action_pose_change_the_mesh() {
        let mut idle = Player::new(Vec3::new(0.0, 40.0, 0.0));
        idle.on_ground = true;
        let reference = mesh_for(&idle, 0.0);

        // Respiration et regard au repos : le maillage change avec le temps.
        assert!(
            differs(&reference, &mesh_for(&idle, 1.4)),
            "l'animation de repos doit évoluer"
        );

        let mut attack = idle.clone();
        attack.attack_anim = 0.6;
        assert!(differs(&reference, &mesh_for(&attack, 0.0)), "attaque");

        let mut swimming = idle.clone();
        swimming.in_water = true;
        assert!(differs(&reference, &mesh_for(&swimming, 0.0)), "nage");

        let mut jumping = idle.clone();
        jumping.on_ground = false;
        jumping.velocity.y = 6.0;
        assert!(differs(&reference, &mesh_for(&jumping, 0.0)), "saut");

        let mut falling = jumping.clone();
        falling.velocity.y = -8.0;
        assert!(
            differs(&mesh_for(&jumping, 0.0), &mesh_for(&falling, 0.0)),
            "chute"
        );

        let mut hurt = idle.clone();
        hurt.hurt_flash = 0.4;
        assert!(differs(&reference, &mesh_for(&hurt, 0.0)), "blessure");

        let mut landing = idle.clone();
        landing.land_anim = 1.0;
        assert!(
            differs(&reference, &mesh_for(&landing, 0.0)),
            "atterrissage"
        );

        let mut looking_up = idle.clone();
        looking_up.head_pitch = 0.8;
        assert!(
            differs(&reference, &mesh_for(&looking_up, 0.0)),
            "inclinaison de la tête"
        );
    }
}
