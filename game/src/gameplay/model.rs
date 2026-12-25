//! Modèles voxel animés des créatures.

use glam::{Mat4, Vec3};

use aube_engine::renderer::mesh::MeshData;
use aube_engine::voxel::block::tile;

use crate::gameplay::creature::{Creature, CreatureKind};
use crate::gameplay::drops::{DROP_HEIGHT, ItemDrop};

fn limb(base: Mat4, pivot: Vec3, angle: f32) -> Mat4 {
    base * Mat4::from_translation(pivot)
        * Mat4::from_rotation_x(angle)
        * Mat4::from_translation(-pivot)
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
    let base = Mat4::from_translation(creature.position)
        * Mat4::from_rotation_y(-creature.yaw)
        * Mat4::from_scale(Vec3::splat(creature.size_scale()));
    let speed = creature.move_amount.clamp(0.0, 1.3);
    let swing = creature.walk_phase.sin() * 0.65 * speed;
    let airborne = !creature.on_ground;
    let bob = (creature.walk_phase * 2.0).sin().abs() * 0.035 * speed;
    let body = base * Mat4::from_translation(Vec3::new(0.0, bob, 0.0));

    // Pattes (paires diagonales).
    let leg_a = if airborne { 0.4 } else { swing };
    let leg_b = if airborne { -0.4 } else { -swing };
    let legs = [
        (-0.16f32, -0.30f32, leg_a),
        (0.16, -0.30, leg_b),
        (-0.16, 0.30, leg_b),
        (0.16, 0.30, leg_a),
    ];
    for (lx, lz, angle) in legs {
        let model = limb(base, Vec3::new(lx, 0.54, lz), angle);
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

    // Corps, dos roux, queue. La toison crème disparaît quelques instants après la tonte.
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
    mesh.push_box(
        body,
        Vec3::new(-0.07, 0.82, 0.42),
        Vec3::new(0.07, 0.98, 0.56),
        tile::FUR_CREAM,
    );
    mesh.push_box(
        body,
        Vec3::new(-0.06, 0.88, 0.52),
        Vec3::new(0.06, 0.99, 0.60),
        tile::FUR_RUSSET,
    );

    // Cou et tête (léger balancement, toujours borné : la tête reste attachée au corps).
    let head_bob = (time * 2.1 + creature.id as f32).sin() * 0.012
        + (creature.walk_phase * 2.0).sin() * 0.03 * speed;
    let head = body * Mat4::from_translation(Vec3::new(0.0, head_bob, 0.0));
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
    // Oreilles.
    mesh.push_box(
        head,
        Vec3::new(-0.16, 1.46, -0.72),
        Vec3::new(-0.08, 1.60, -0.62),
        tile::FUR_RUSSET,
    );
    mesh.push_box(
        head,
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
    let speed = creature.move_amount.clamp(0.0, 1.3);
    let bob = (creature.walk_phase * 2.0).sin().abs() * 0.045 * speed;
    let root = Mat4::from_translation(creature.position)
        * Mat4::from_rotation_y(-creature.yaw)
        * Mat4::from_scale(Vec3::splat(creature.size_scale()));
    let base = root * Mat4::from_translation(Vec3::new(0.0, bob, 0.0));
    let swing = creature.walk_phase.sin() * 0.62 * speed;
    let airborne = !creature.on_ground;

    // Jambes courtes et griffues.
    let (left_leg, right_leg) = if airborne {
        (0.5, -0.4)
    } else {
        (swing, -swing)
    };
    for (lx, angle) in [(-0.20f32, left_leg), (0.20, right_leg)] {
        let model = limb(root, Vec3::new(lx, 0.50, 0.0), angle);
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
        base,
        Vec3::new(-0.34, 0.42, -0.25),
        Vec3::new(0.34, 1.06, 0.30),
        tile::THORN_DARK,
    );
    mesh.push_box(
        base,
        Vec3::new(-0.40, 0.56, -0.15),
        Vec3::new(-0.34, 1.00, 0.22),
        tile::THORN_RED,
    );
    mesh.push_box(
        base,
        Vec3::new(0.34, 0.56, -0.15),
        Vec3::new(0.40, 1.00, 0.22),
        tile::THORN_RED,
    );

    // Épines dorsales.
    for (z, height) in [(-0.18f32, 1.40f32), (0.0, 1.58), (0.18, 1.36)] {
        mesh.push_box(
            base,
            Vec3::new(-0.055, 1.04, z - 0.055),
            Vec3::new(0.055, height, z + 0.055),
            tile::THORN_RED,
        );
    }

    // Tête encastrée vers l'avant, sourcils épineux, yeux ardents, mâchoire.
    let head = base
        * Mat4::from_translation(Vec3::new(
            0.0,
            (time * 1.7 + creature.id as f32).sin() * 0.012,
            0.0,
        ));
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
    mesh.push_box(
        head,
        Vec3::new(-0.18, 0.98, -0.68),
        Vec3::new(0.18, 1.08, -0.55),
        tile::CLAW,
    );

    // Longs bras griffus, tendus vers l'avant quand la créature poursuit.
    let reach = if creature.kind.hostile() {
        0.35 * speed.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (left_arm, right_arm) = if airborne {
        (0.6, 0.6)
    } else {
        (-swing * 0.8 + reach, swing * 0.8 + reach)
    };
    for (side, angle) in [(-1.0f32, left_arm), (1.0, right_arm)] {
        let pivot = Vec3::new(side * 0.44, 1.0, 0.0);
        let model = limb(base, pivot, angle);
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
    use aube_engine::core::rng::Rng;

    #[test]
    fn both_creatures_build_non_empty_meshes() {
        let mut rng = Rng::new(3);
        for kind in [CreatureKind::Sylvain, CreatureKind::Roncier] {
            let creature = Creature::new(1, kind, Vec3::new(0.0, 40.0, 0.0), &mut rng);
            let mut mesh = MeshData::default();
            build_creature_mesh(&mut mesh, &creature, 0.0);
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
    fn sylvain_head_stays_attached_to_the_body_over_time() {
        let mut rng = Rng::new(3);
        let creature = Creature::new(
            1,
            CreatureKind::Sylvain,
            Vec3::new(0.0, 40.0, 0.0),
            &mut rng,
        );
        let top_at = |time: f32| {
            let mut mesh = MeshData::default();
            build_creature_mesh(&mut mesh, &creature, time);
            mesh.vertices
                .iter()
                .map(|vertex| vertex.position[1])
                .fold(f32::MIN, f32::max)
        };
        let start = top_at(0.0);
        // Les bois dépassent la tête : le sommet reste à moins de 2 blocs au-dessus des pieds.
        assert!(start < 42.0, "hauteur du Sylvain : {}", start - 40.0);
        // Le balancement est borné : aucune dérive de la tête, même après une longue partie.
        for time in [10.0, 60.0, 600.0, 3600.0] {
            let top = top_at(time);
            assert!(
                (top - start).abs() < 0.05,
                "la tête dérive à t = {time} s : {top} contre {start}"
            );
        }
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
            let mut mesh = MeshData::default();
            build_creature_mesh(&mut mesh, creature, 0.0);
            mesh.vertices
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
