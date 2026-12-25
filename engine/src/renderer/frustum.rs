//! Culling hors champ : test des boîtes englobantes des chunks contre le frustum de la caméra.

use glam::{Mat4, Vec3, Vec4};

/// Frustum de la caméra : six plans (normale + distance) extraits de la matrice vue-projection.
#[derive(Debug, Clone, Copy)]
pub struct Frustum {
    planes: [Vec4; 6],
}

impl Frustum {
    /// Extrait les plans d'une matrice vue-projection (profondeur NDC de 0 à 1, convention wgpu).
    ///
    /// Un point `p` est dans le frustum si `plan · (p, 1) >= 0` pour les six plans.
    pub fn from_view_projection(view_proj: Mat4) -> Self {
        let row0 = row(&view_proj, 0);
        let row1 = row(&view_proj, 1);
        let row2 = row(&view_proj, 2);
        let row3 = row(&view_proj, 3);
        Self {
            planes: [
                row3 + row0, // gauche : x >= -w
                row3 - row0, // droite : x <= w
                row3 + row1, // bas : y >= -w
                row3 - row1, // haut : y <= w
                row2,        // proche : z >= 0
                row3 - row2, // loin : z <= w
            ],
        }
    }

    /// Vrai si la boîte `[min, max]` est au moins partiellement visible (test conservatif :
    /// aucune boîte visible n'est rejetée).
    pub fn intersects_aabb(&self, min: Vec3, max: Vec3) -> bool {
        for plane in self.planes {
            // Coin de la boîte le plus avancé dans la direction de la normale du plan.
            let farthest = Vec3::new(
                if plane.x >= 0.0 { max.x } else { min.x },
                if plane.y >= 0.0 { max.y } else { min.y },
                if plane.z >= 0.0 { max.z } else { min.z },
            );
            if plane.x * farthest.x + plane.y * farthest.y + plane.z * farthest.z + plane.w < 0.0 {
                return false;
            }
        }
        true
    }
}

/// Ligne `index` d'une matrice colonne par colonne.
fn row(matrix: &Mat4, index: usize) -> Vec4 {
    Vec4::new(
        matrix.x_axis[index],
        matrix.y_axis[index],
        matrix.z_axis[index],
        matrix.w_axis[index],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Camera;

    /// Caméra à (8, 30, 24) regardant vers -Z avec la projection réelle du jeu.
    fn camera_frustum() -> Frustum {
        let camera = Camera::new(16.0 / 9.0, 70.0);
        let view_proj =
            camera.view_projection(Vec3::new(8.0, 30.0, 24.0), Vec3::new(8.0, 30.0, 8.0));
        Frustum::from_view_projection(view_proj)
    }

    #[test]
    fn chunk_in_front_is_visible_and_chunk_behind_is_culled() {
        let frustum = camera_frustum();
        // Chunk droit devant, à quelques blocs de distance.
        assert!(frustum.intersects_aabb(Vec3::new(0.0, 16.0, 8.0), Vec3::new(16.0, 32.0, 24.0)));
        assert!(frustum.intersects_aabb(Vec3::new(0.0, 22.0, 0.0), Vec3::new(16.0, 38.0, 16.0)));
        // Chunk derrière la caméra (z > 24).
        assert!(!frustum.intersects_aabb(Vec3::new(0.0, 16.0, 30.0), Vec3::new(16.0, 32.0, 46.0)));
        // Chunk très à droite, hors du champ latéral.
        assert!(
            !frustum.intersects_aabb(Vec3::new(200.0, 16.0, 0.0), Vec3::new(216.0, 32.0, 16.0))
        );
    }

    #[test]
    fn chunk_beyond_far_plane_is_culled_and_near_one_is_kept() {
        let frustum = camera_frustum();
        // La caméra est à z = 24 et le plan lointain est à 400 blocs (z = -376).
        assert!(
            frustum.intersects_aabb(Vec3::new(0.0, 16.0, -370.0), Vec3::new(16.0, 32.0, -354.0))
        );
        assert!(
            !frustum.intersects_aabb(Vec3::new(0.0, 16.0, -420.0), Vec3::new(16.0, 32.0, -404.0))
        );
    }

    #[test]
    fn chunk_containing_the_camera_is_never_culled() {
        let frustum = camera_frustum();
        // Chunk qui contient l'œil (8, 30, 24) : les six plans le gardent.
        assert!(frustum.intersects_aabb(Vec3::new(0.0, 16.0, 16.0), Vec3::new(16.0, 32.0, 32.0)));
    }
}
