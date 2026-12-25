//! Modèles voxel animés des créatures.
//!
//! Chaque espèce a ses propres animations : le Sylvain respire, broute, remue la queue et
//! les oreilles, galope quand il fuit et recule quand il est blessé ; le Roncier respire,
//! balaie la tête, ouvre la mâchoire, projette ses bras griffus en attaque et titubera quand
//! il est blessé.

use glam::{Mat4, Vec3};

use astral_engine::renderer::mesh::MeshData;
use astral_engine::voxel::block::tile;

use crate::gameplay::creature::{Creature, CreatureKind};
use crate::gameplay::drops::{DROP_HEIGHT, ItemDrop};

/// Rotation d'un membre autour d'un pivot (dans l'espace du modèle).
fn rotate_about(base: Mat4, pivot: Vec3, rotation: Mat4) -> Mat4 {
    base * Mat4::from_translation(pivot) * rotation * Mat4::from_translation(-pivot)
}

/// Rotation autour de l'axe X passant par `pivot`.
fn rot_x(base: Mat4, pivot: Vec3, angle: f32) -> Mat4 {
    rotate_about(base, pivot, Mat4::from_rotation_x(angle))
}

/// Construit le maillage d'une créature (Sylvain ou Roncier).
pub fn build_creature_mesh(mesh: &mut MeshData, creature: &Creature, time: f32) {
    match creature.kind {
        CreatureKind::Sylvain => build_sylvain(mesh, creature, time),
        CreatureKind::Roncier => build_roncier(mesh, creature, time),
    }
}

/// Sylvain : cervidé paisible au pelage crème, au dos roux et aux bois clairs.
fn build_sylvain(mesh: &mut MeshData, creature: &Creature, time: f32) {
    let seed = creature.id as f32;
    let speed = creature.move_amount.clamp(0.0, 1.4);
    let idle = (1.0 - speed.min(1.0)).clamp(0.0, 1.0);
    let hurt = (creature.hurt_flash / 0.35).clamp(0.0, 1.0);
    let gallop = ((speed - 1.0).clamp(0.0, 0.4)) / 0.4;
    let swing = creature.walk_phase.sin() * (0.65 + 0.15 * gallop) * speed;
    let airborne = !creature.on_ground;
    let bob = (creature.walk_phase * 2.0).sin().abs() * (0.035 + 0.03 * gallop) * speed;

    let root = Mat4::from_translation(creature.position)
        * Mat4::from_rotation_y(-creature.yaw)
        * Mat4::from_scale(Vec3::splat(creature.size_scale()));
    // Recueillement sur ses pattes quand il est blessé.
    let base = rot_x(
        root * Mat4::from_translation(Vec3::new(0.0, bob, 0.0)),
        Vec3::new(0.0, 0.55, 0.0),
        hurt * 0.14,
    );
    // Respiration au repos.
    let breath = (time * 1.7 + seed * 0.9).sin() * 0.012 * idle;
    let body = base * Mat4::from_translation(Vec3::new(0.0, breath, 0.0));

    // Pattes (paires diagonales), plus amples au galop.
    let leg_a = if airborne { 0.4 } else { swing };
    let leg_b = if airborne { -0.4 } else { -swing };
    let legs = [
        (-0.16f32, -0.30f32, leg_a),
        (0.16, -0.30, leg_b),
        (-0.16, 0.30, leg_b),
        (0.16, 0.30, leg_a),
    ];
    for (lx, lz, angle) in legs {
        let model = rot_x(base, Vec3::new(lx, 0.54, lz), angle);
        mesh.push_box(
            model,
            Vec3::new(lx - 0.055, 0.12, lz - 0.055),
            Vec3::new(lx + 0.055, 0.56, lz + 0.055),
            tile::FUR_RUSSET,
        );
        mesh.push_box(
            model,
            Vec3::new(lx - 0.065, 0.0, lz - 0.065),
            Vec3::new(lx + 0.065, 0.12, lz + 0.065),
            tile::HOOF,
        );
    }

    // Corps, dos roux. La toison crème disparaît quelques instants après la tonte.
    let has_wool = creature.wool_timer <= 0.0;
    let body_tile = if has_wool {
        tile::FUR_CREAM
    } else {
        tile::FUR_RUSSET
    };
    mesh.push_box(
        body,
        Vec3::new(-0.24, 0.50, -0.42),
        Vec3::new(0.24, 0.98, 0.42),
        body_tile,
    );
    if has_wool {
        mesh.push_box(
            body,
            Vec3::new(-0.28, 0.58, -0.32),
            Vec3::new(0.28, 0.92, 0.32),
            tile::FUR_CREAM,
        );
    }
    mesh.push_box(
        body,
        Vec3::new(-0.20, 0.98, -0.28),
        Vec3::new(0.20, 1.035, 0.30),
        tile::FUR_RUSSET,
    );

    // Queue : balancement latéral et petit lever au repos.
    let swish = (time * 2.4 + seed * 1.3).sin() * (0.22 + 0.15 * speed);
    let lift = (time * 1.9 + seed).sin() * 0.12 * idle;
    let tail = rotate_about(
        body,
        Vec3::new(0.0, 0.90, 0.42),
        Mat4::from_rotation_y(swish) * Mat4::from_rotation_x(lift),
    );
    mesh.push_box(
        tail,
        Vec3::new(-0.07, 0.82, 0.42),
        Vec3::new(0.07, 0.98, 0.56),
        tile::FUR_CREAM,
    );
    mesh.push_box(
        tail,
        Vec3::new(-0.06, 0.88, 0.52),
        Vec3::new(0.06, 0.99, 0.60),
        tile::FUR_RUSSET,
    );

    // Cou et tête : broutage au repos, hochement en marche, tête qui recule si blessé.
    let graze =
        (idle * ((time * 0.5 + seed * 1.7).sin() * 0.5 + 0.5).powi(2) * 0.85).clamp(0.0, 0.85);
    let walk_nod = (creature.walk_phase * 2.0).sin() * 0.04 * speed;
    let scan = (time * 0.8 + seed).sin() * 0.14 * idle;
    let neck_pivot = Vec3::new(0.0, 0.96, -0.40);
    let head = rotate_about(
        body,
        neck_pivot,
        Mat4::from_rotation_y(scan) * Mat4::from_rotation_x(-graze * 0.75 + walk_nod + hurt * 0.18),
    );
    mesh.push_box(
        head,
        Vec3::new(-0.13, 0.90, -0.62),
        Vec3::new(0.13, 1.26, -0.38),
        tile::FUR_CREAM,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.17, 1.16, -0.82),
        Vec3::new(0.17, 1.46, -0.52),
        tile::FUR_CREAM,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.09, 1.18, -0.95),
        Vec3::new(0.09, 1.31, -0.80),
        tile::FUR_RUSSET,
    );
    // Oreilles : petit frémissement périodique.
    let twitch = (time * 4.6 + seed * 2.3).sin().max(0.0).powi(6) * 0.35;
    let ear_left = rotate_about(
        head,
        Vec3::new(-0.12, 1.46, -0.67),
        Mat4::from_rotation_z(twitch),
    );
    let ear_right = rotate_about(
        head,
        Vec3::new(0.12, 1.46, -0.67),
        Mat4::from_rotation_z(-twitch),
    );
    mesh.push_box(
        ear_left,
        Vec3::new(-0.16, 1.46, -0.72),
        Vec3::new(-0.08, 1.60, -0.62),
        tile::FUR_RUSSET,
    );
    mesh.push_box(
        ear_right,
        Vec3::new(0.08, 1.46, -0.72),
        Vec3::new(0.16, 1.60, -0.62),
        tile::FUR_RUSSET,
    );
    // Bois.
    mesh.push_box(
        head,
        Vec3::new(-0.24, 1.55, -0.70),
        Vec3::new(-0.19, 1.90, -0.65),
        tile::ANTLER,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.34, 1.72, -0.70),
        Vec3::new(-0.22, 1.78, -0.65),
        tile::ANTLER,
    );
    mesh.push_box(
        head,
        Vec3::new(0.19, 1.55, -0.70),
        Vec3::new(0.24, 1.90, -0.65),
        tile::ANTLER,
    );
    mesh.push_box(
        head,
        Vec3::new(0.22, 1.72, -0.70),
        Vec3::new(0.34, 1.78, -0.65),
        tile::ANTLER,
    );
    // Yeux sur les côtés de la tête.
    mesh.push_box(
        head,
        Vec3::new(-0.182, 1.30, -0.74),
        Vec3::new(-0.168, 1.38, -0.66),
        tile::EYE_DARK,
    );
    mesh.push_box(
        head,
        Vec3::new(0.168, 1.30, -0.74),
        Vec3::new(0.182, 1.38, -0.66),
        tile::EYE_DARK,
    );
}

/// Construit le maillage d'un objet tombé au sol : petit cube flottant qui tourne lentement,
/// à la couleur de l'objet (tuile d'icône de l'atlas).
pub fn build_drop_mesh(mesh: &mut MeshData, drop: &ItemDrop, time: f32) {
    let bob = (time * 3.2 + drop.spin).sin() * 0.045;
    let angle = time * 1.9 + drop.spin;
    let center = drop.position + Vec3::new(0.0, DROP_HEIGHT * 0.5 + 0.10 + bob, 0.0);
    let model =
        Mat4::from_translation(center) * Mat4::from_rotation_y(angle) * Mat4::from_rotation_x(0.4);
    let half = 0.15;
    mesh.push_box(
        model,
        Vec3::splat(-half),
        Vec3::splat(half),
        drop.item.icon_tile(),
    );
}

/// Roncier : petit rôdeur voûté, sombre et épineux, aux yeux ardents.
fn build_roncier(mesh: &mut MeshData, creature: &Creature, time: f32) {
    let seed = creature.id as f32;
    let speed = creature.move_amount.clamp(0.0, 1.3);
    let idle = (1.0 - speed.min(1.0)).clamp(0.0, 1.0);
    let hurt = (creature.hurt_flash / 0.35).clamp(0.0, 1.0);
    let attack = creature.attack_anim.clamp(0.0, 1.0);
    let slash = (attack * std::f32::consts::PI).sin();
    let bob = (creature.walk_phase * 2.0).sin().abs() * 0.045 * speed * (1.0 + 0.3 * slash);
    let swing = creature.walk_phase.sin() * (0.62 + 0.2 * slash) * speed;
    let airborne = !creature.on_ground;

    let root = Mat4::from_translation(creature.position)
        * Mat4::from_rotation_y(-creature.yaw)
        * Mat4::from_scale(Vec3::splat(creature.size_scale()));
    // Élan vers l'avant pendant la frappe, recul quand il est blessé.
    let base = rot_x(
        root * Mat4::from_translation(Vec3::new(0.0, bob, -slash * 0.16)),
        Vec3::new(0.0, 0.50, 0.0),
        hurt * 0.16,
    );
    let breath = (time * 1.8 + seed).sin() * 0.018 * idle + slash * 0.02;
    let body = base * Mat4::from_translation(Vec3::new(0.0, breath, 0.0));

    // Jambes courtes et griffues.
    let (left_leg, right_leg) = if airborne {
        (0.5, -0.4)
    } else {
        (swing - slash * 0.25, -swing - slash * 0.25)
    };
    for (lx, angle) in [(-0.20f32, left_leg), (0.20, right_leg)] {
        let model = rot_x(base, Vec3::new(lx, 0.50, 0.0), angle);
        mesh.push_box(
            model,
            Vec3::new(lx - 0.09, 0.13, -0.10),
            Vec3::new(lx + 0.09, 0.52, 0.10),
            tile::THORN_DARK,
        );
        mesh.push_box(
            model,
            Vec3::new(lx - 0.11, 0.0, -0.13),
            Vec3::new(lx + 0.11, 0.13, 0.20),
            tile::CLAW,
        );
    }

    // Torse voûté et plaques latérales.
    mesh.push_box(
        body,
        Vec3::new(-0.34, 0.42, -0.25),
        Vec3::new(0.34, 1.06, 0.30),
        tile::THORN_DARK,
    );
    mesh.push_box(
        body,
        Vec3::new(-0.40, 0.56, -0.15),
        Vec3::new(-0.34, 1.00, 0.22),
        tile::THORN_RED,
    );
    mesh.push_box(
        body,
        Vec3::new(0.34, 0.56, -0.15),
        Vec3::new(0.40, 1.00, 0.22),
        tile::THORN_RED,
    );

    // Épines dorsales (elles se dressent légèrement pendant la frappe).
    let spines = body * Mat4::from_rotation_x(-slash * 0.12);
    for (z, height) in [(-0.18f32, 1.40f32), (0.0, 1.58), (0.18, 1.36)] {
        mesh.push_box(
            spines,
            Vec3::new(-0.055, 1.04, z - 0.055),
            Vec3::new(0.055, height, z + 0.055),
            tile::THORN_RED,
        );
    }

    // Tête encastrée vers l'avant : balayage au repos, tête baissée pendant la frappe.
    let scan =
        (time * 0.7 + seed).sin() * 0.16 * idle + (creature.walk_phase * 0.5).sin() * 0.05 * speed;
    let neck_pivot = Vec3::new(0.0, 1.15, -0.30);
    let head = rotate_about(
        body,
        neck_pivot,
        Mat4::from_rotation_y(scan) * Mat4::from_rotation_x(-slash * 0.35 + hurt * 0.15),
    );
    mesh.push_box(
        head,
        Vec3::new(-0.26, 0.98, -0.64),
        Vec3::new(0.26, 1.42, -0.22),
        tile::THORN_DARK,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.29, 1.38, -0.66),
        Vec3::new(0.29, 1.50, -0.26),
        tile::THORN_RED,
    );
    mesh.push_box(
        head,
        Vec3::new(-0.19, 1.20, -0.665),
        Vec3::new(-0.07, 1.31, -0.63),
        tile::EMBER,
    );
    mesh.push_box(
        head,
        Vec3::new(0.07, 1.20, -0.665),
        Vec3::new(0.19, 1.31, -0.63),
        tile::EMBER,
    );
    // Mâchoire : s'ouvre pour mordre pendant l'attaque.
    let jaw = rot_x(head, Vec3::new(0.0, 1.08, -0.55), -slash * 0.65);
    mesh.push_box(
        jaw,
        Vec3::new(-0.18, 0.98, -0.68),
        Vec3::new(0.18, 1.08, -0.55),
        tile::CLAW,
    );

    // Longs bras griffus : tendus vers l'avant en poursuite, projetés en attaque.
    let reach = if creature.kind.hostile() {
        0.35 * speed.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (left_arm, right_arm) = if airborne {
        (0.6 + slash * 0.8, 0.6 + slash * 0.8)
    } else {
        (
            -swing * 0.8 + reach + slash * 1.8,
            swing * 0.8 + reach + slash * 1.8,
        )
    };
    for (side, angle) in [(-1.0f32, left_arm), (1.0, right_arm)] {
        let pivot = Vec3::new(side * 0.44, 1.0, 0.0);
        let model = rot_x(body, pivot, angle);
        let model = rotate_about(
            model,
            pivot,
            Mat4::from_rotation_z(side * slash * 0.35 + side * hurt * 0.15),
        );
        let x0 = if side < 0.0 { side * 0.53 } else { side * 0.34 };
        let x1 = if side < 0.0 { side * 0.34 } else { side * 0.53 };
        mesh.push_box(
            model,
            Vec3::new(x0, 0.42, -0.10),
            Vec3::new(x1, 1.04, 0.10),
            tile::THORN_DARK,
        );
        mesh.push_box(
            model,
            Vec3::new(x0 - 0.02, 0.16, -0.14),
            Vec3::new(x1 + 0.02, 0.44, 0.14),
            tile::CLAW,
        );
        // Deux doigts griffus.
        mesh.push_box(
            model,
            Vec3::new(x0 + 0.02, 0.02, -0.15),
            Vec3::new(x1 - 0.02, 0.18, -0.07),
            tile::CLAW,
        );
        mesh.push_box(
            model,
            Vec3::new(x0 + 0.02, 0.02, 0.07),
            Vec3::new(x1 - 0.02, 0.18, 0.15),
            tile::CLAW,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_engine::core::rng::Rng;

    fn mesh_for(creature: &Creature, time: f32) -> MeshData {
        let mut mesh = MeshData::default();
        build_creature_mesh(&mut mesh, creature, time);
        mesh
    }

    fn differs(a: &MeshData, b: &MeshData) -> bool {
        a.vertices.len() != b.vertices.len()
            || a.vertices
                .iter()
                .zip(&b.vertices)
                .any(|(left, right)| left.position != right.position)
    }

    #[test]
    fn both_creatures_build_non_empty_meshes() {
        let mut rng = Rng::new(3);
        for kind in [CreatureKind::Sylvain, CreatureKind::Roncier] {
            let creature = Creature::new(1, kind, Vec3::new(0.0, 40.0, 0.0), &mut rng);
            let mesh = mesh_for(&creature, 0.0);
            assert!(!mesh.is_empty(), "{:?} sans géométrie", kind);
            assert_eq!(mesh.vertices.len() % 24, 0);
            assert!(
                mesh.indices
                    .iter()
                    .all(|&i| (i as usize) < mesh.vertices.len())
            );
        }
    }

    #[test]
    fn sylvain_animations_stay_bounded_and_move_the_mesh() {
        let mut rng = Rng::new(3);
        let mut creature = Creature::new(
            1,
            CreatureKind::Sylvain,
            Vec3::new(0.0, 40.0, 0.0),
            &mut rng,
        );
        creature.on_ground = true;
        let top_at = |time: f32| {
            mesh_for(&creature, time)
                .vertices
                .iter()
                .map(|vertex| vertex.position[1])
                .fold(f32::MIN, f32::max)
        };
        // La tête broute et oscille, mais reste toujours attachée au corps : le sommet des
        // bois reste dans une bande étroite au-dessus des pieds.
        let mut min_top = f32::INFINITY;
        let mut max_top = f32::MIN;
        for time in [0.0, 1.0, 2.5, 5.0, 10.0, 60.0, 600.0, 3600.0] {
            let top = top_at(time);
            assert!(
                top > 40.4 && top < 42.0,
                "tête détachée ou démesurée à t = {time} s : {}",
                top - 40.0
            );
            min_top = min_top.min(top);
            max_top = max_top.max(top);
        }
        assert!(
            max_top - min_top > 0.05,
            "l'animation de repos doit faire bouger la tête"
        );

        // Autres états : marche, blessure, fuite.
        let reference = mesh_for(&creature, 0.0);
        let mut walking = creature.clone();
        walking.move_amount = 1.0;
        walking.walk_phase = 1.1;
        assert!(differs(&reference, &mesh_for(&walking, 0.0)), "marche");
        let mut running = creature.clone();
        running.move_amount = 1.3;
        running.walk_phase = 0.8;
        assert!(
            differs(&mesh_for(&walking, 0.0), &mesh_for(&running, 0.0)),
            "galop"
        );
        let mut hurt = creature.clone();
        hurt.hurt_flash = 0.35;
        assert!(differs(&reference, &mesh_for(&hurt, 0.0)), "blessure");
        let mut airborne = creature.clone();
        airborne.on_ground = false;
        assert!(differs(&reference, &mesh_for(&airborne, 0.0)), "saut");
    }

    #[test]
    fn roncier_attack_idle_and_hurt_animations_change_the_mesh() {
        let mut rng = Rng::new(3);
        let creature = Creature::new(
            1,
            CreatureKind::Roncier,
            Vec3::new(0.0, 40.0, 0.0),
            &mut rng,
        );
        let reference = mesh_for(&creature, 0.0);
        assert!(
            differs(&reference, &mesh_for(&creature, 1.3)),
            "respiration et balayage de la tête au repos"
        );

        let mut attacking = creature.clone();
        attacking.attack_anim = 0.5;
        assert!(differs(&reference, &mesh_for(&attacking, 0.0)), "frappe");
        let mut hurt = creature.clone();
        hurt.hurt_flash = 0.35;
        assert!(differs(&reference, &mesh_for(&hurt, 0.0)), "blessure");
        let mut walking = creature.clone();
        walking.move_amount = 1.0;
        walking.walk_phase = 0.9;
        assert!(differs(&reference, &mesh_for(&walking, 0.0)), "marche");
    }

    #[test]
    fn young_sylvain_is_smaller_than_an_adult() {
        let mut rng = Rng::new(3);
        let adult = Creature::new(
            1,
            CreatureKind::Sylvain,
            Vec3::new(0.0, 40.0, 0.0),
            &mut rng,
        );
        let young = Creature::new_young(2, Vec3::new(0.0, 40.0, 0.0), &mut rng);
        let top = |creature: &Creature| {
            mesh_for(creature, 0.0)
                .vertices
                .iter()
                .map(|vertex| vertex.position[1])
                .fold(f32::MIN, f32::max)
        };
        let adult_top = top(&adult);
        let young_top = top(&young);
        assert!(
            young_top < adult_top - 0.5,
            "petit : {young_top}, adulte : {adult_top}"
        );
    }

    #[test]
    fn drop_mesh_is_a_small_cube_at_the_item_position() {
        let drop = ItemDrop {
            item: crate::inventory::ItemId::Planks,
            count: 4,
            position: Vec3::new(8.5, 30.0, 8.5),
            velocity: Vec3::ZERO,
            age: 0.0,
            spin: 0.4,
        };
        let mut mesh = MeshData::default();
        build_drop_mesh(&mut mesh, &drop, 1.5);
        assert!(!mesh.is_empty());
        assert_eq!(mesh.vertices.len(), 24);
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.vertices.len())
        );
        for vertex in &mesh.vertices {
            let p = Vec3::from_array(vertex.position);
            assert!((p.x - 8.5).abs() < 0.3 && (p.z - 8.5).abs() < 0.3);
            assert!(p.y > 30.0 && p.y < 30.7, "y = {}", p.y);
        }
    }
}
