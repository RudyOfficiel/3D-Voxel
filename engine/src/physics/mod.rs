//! Physique voxel : boîtes englobantes, collisions, déplacement et raycast DDA.

use glam::{IVec3, Vec3};

/// Marge utilisée pour considérer qu'un contact est un appui (et non un chevauchement).
pub const SKIN: f32 = 0.001;
/// Longueur maximale d'un sous-pas de déplacement (blocs).
const MAX_SUBSTEP: f32 = 0.25;

/// Boîte englobante alignée sur les axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    /// Boîte d'un personnage dont les pieds sont à `feet`.
    pub fn from_feet(feet: Vec3, half_width: f32, height: f32) -> Self {
        Self {
            min: Vec3::new(feet.x - half_width, feet.y, feet.z - half_width),
            max: Vec3::new(feet.x + half_width, feet.y + height, feet.z + half_width),
        }
    }

    pub fn translated(self, delta: Vec3) -> Self {
        Self {
            min: self.min + delta,
            max: self.max + delta,
        }
    }

    /// Chevauchement strict (le contact sur une face ne compte pas).
    pub fn intersects(&self, other: &Aabb) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
            && self.min.z < other.max.z
            && self.max.z > other.min.z
    }

    pub fn center(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }
}

/// Vrai si la boîte recouvre au moins un bloc solide.
pub fn collides<F: Fn(i32, i32, i32) -> bool>(aabb: &Aabb, solid: &F) -> bool {
    let min_x = aabb.min.x.floor() as i32;
    let max_x = (aabb.max.x - SKIN).floor() as i32;
    let min_y = aabb.min.y.floor() as i32;
    let max_y = (aabb.max.y - SKIN).floor() as i32;
    let min_z = aabb.min.z.floor() as i32;
    let max_z = (aabb.max.z - SKIN).floor() as i32;
    for y in min_y..=max_y {
        for z in min_z..=max_z {
            for x in min_x..=max_x {
                if solid(x, y, z) {
                    return true;
                }
            }
        }
    }
    false
}

/// Résultat d'un déplacement avec collisions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoveResult {
    /// Nouvelles coordonnées des pieds.
    pub feet: Vec3,
    /// Vitesse après résolution des collisions.
    pub velocity: Vec3,
    /// Vrai si le corps repose sur un sol.
    pub on_ground: bool,
    /// Vrai si un mur a arrêté un déplacement horizontal.
    pub hit_wall: bool,
    /// Vrai si un plafond a arrêté un déplacement vers le haut.
    pub hit_ceiling: bool,
}

/// Déplace un corps (boîte aux pieds `feet`) de `velocity * dt` avec collisions voxel.
///
/// Le déplacement est découpé en sous-pas d'au plus 0,25 bloc, puis résolu axe par axe
/// (Y, X, Z) pour permettre de glisser le long des murs et des sols.
pub fn move_body<F: Fn(i32, i32, i32) -> bool>(
    feet: Vec3,
    velocity: Vec3,
    dt: f32,
    half_width: f32,
    height: f32,
    solid: &F,
) -> MoveResult {
    let mut pos = feet;
    let mut vel = velocity;
    let mut on_ground = false;
    let mut hit_wall = false;
    let mut hit_ceiling = false;

    let displacement = velocity * dt.max(0.0);
    let longest = displacement
        .x
        .abs()
        .max(displacement.y.abs())
        .max(displacement.z.abs());
    let steps = ((longest / MAX_SUBSTEP).ceil() as usize).clamp(1, 128);
    let step = displacement / steps as f32;

    for _ in 0..steps {
        // Axe Y : sol et plafond.
        if step.y != 0.0 {
            let moved = pos + Vec3::new(0.0, step.y, 0.0);
            let aabb = Aabb::from_feet(moved, half_width, height);
            if collides(&aabb, solid) {
                if step.y < 0.0 {
                    pos.y = (pos.y + step.y).floor() + 1.0;
                    on_ground = true;
                } else {
                    let head_top = pos.y + height + step.y;
                    pos.y = head_top.floor() - height - SKIN;
                    hit_ceiling = true;
                }
                vel.y = 0.0;
            } else {
                pos.y = moved.y;
            }
        }

        // Axe X.
        if step.x != 0.0 {
            let moved = pos + Vec3::new(step.x, 0.0, 0.0);
            let aabb = Aabb::from_feet(moved, half_width, height);
            if collides(&aabb, solid) {
                if step.x > 0.0 {
                    pos.x = (pos.x + half_width + step.x).floor() - half_width - SKIN;
                } else {
                    pos.x = (pos.x - half_width + step.x).floor() + 1.0 + half_width + SKIN;
                }
                vel.x = 0.0;
                hit_wall = true;
            } else {
                pos.x = moved.x;
            }
        }

        // Axe Z.
        if step.z != 0.0 {
            let moved = pos + Vec3::new(0.0, 0.0, step.z);
            let aabb = Aabb::from_feet(moved, half_width, height);
            if collides(&aabb, solid) {
                if step.z > 0.0 {
                    pos.z = (pos.z + half_width + step.z).floor() - half_width - SKIN;
                } else {
                    pos.z = (pos.z - half_width + step.z).floor() + 1.0 + half_width + SKIN;
                }
                vel.z = 0.0;
                hit_wall = true;
            } else {
                pos.z = moved.z;
            }
        }
    }

    // Un corps immobile sur le sol doit rester marqué au sol.
    if !on_ground && vel.y <= 0.0 {
        let probe = Aabb::from_feet(pos + Vec3::new(0.0, -0.01, 0.0), half_width, height);
        if collides(&probe, solid) {
            on_ground = true;
        }
    }

    MoveResult {
        feet: pos,
        velocity: vel,
        on_ground,
        hit_wall,
        hit_ceiling,
    }
}

/// Impact d'un rayon sur un bloc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    /// Bloc touché.
    pub block: IVec3,
    /// Normale de la face touchée (pointe vers l'origine du rayon). Nulle si l'origine est dans le bloc.
    pub normal: IVec3,
    /// Distance parcourue jusqu'à l'impact.
    pub distance: f32,
    /// Case vide adjacente où poser un bloc (`block + normal`).
    pub place_at: IVec3,
}

/// Lance un rayon dans la grille voxel (algorithme DDA d'Amanatides & Woo).
pub fn raycast<F: Fn(i32, i32, i32) -> bool>(
    origin: Vec3,
    direction: Vec3,
    max_distance: f32,
    solid: F,
) -> Option<RayHit> {
    let dir = direction.normalize_or_zero();
    if dir == Vec3::ZERO || max_distance <= 0.0 {
        return None;
    }

    let mut cell = [
        origin.x.floor() as i32,
        origin.y.floor() as i32,
        origin.z.floor() as i32,
    ];
    if solid(cell[0], cell[1], cell[2]) {
        let block = IVec3::from_array(cell);
        return Some(RayHit {
            block,
            normal: IVec3::ZERO,
            distance: 0.0,
            place_at: block,
        });
    }

    let origin_arr = [origin.x, origin.y, origin.z];
    let dir_arr = [dir.x, dir.y, dir.z];
    let mut step = [0i32; 3];
    let mut t_max = [f32::INFINITY; 3];
    let mut t_delta = [f32::INFINITY; 3];

    for axis in 0..3 {
        if dir_arr[axis] > 0.0 {
            step[axis] = 1;
        } else if dir_arr[axis] < 0.0 {
            step[axis] = -1;
        } else {
            continue;
        }
        let boundary = if step[axis] > 0 {
            (cell[axis] + 1) as f32
        } else {
            cell[axis] as f32
        };
        t_max[axis] = (boundary - origin_arr[axis]) / dir_arr[axis];
        t_delta[axis] = (step[axis] as f32 / dir_arr[axis]).abs();
    }

    for _ in 0..1024 {
        let axis = if t_max[0] <= t_max[1] && t_max[0] <= t_max[2] {
            0
        } else if t_max[1] <= t_max[2] {
            1
        } else {
            2
        };
        let distance = t_max[axis];
        if distance > max_distance {
            return None;
        }
        cell[axis] += step[axis];
        t_max[axis] += t_delta[axis];

        if solid(cell[0], cell[1], cell[2]) {
            let block_arr = cell;
            let mut normal = [0i32; 3];
            normal[axis] = -step[axis];
            return Some(RayHit {
                block: IVec3::from_array(block_arr),
                normal: IVec3::from_array(normal),
                distance,
                place_at: IVec3::new(
                    block_arr[0] + normal[0],
                    block_arr[1] + normal[1],
                    block_arr[2] + normal[2],
                ),
            });
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const HALF_WIDTH: f32 = 0.3;
    const HEIGHT: f32 = 1.8;

    fn ground(x: i32, y: i32, _z: i32) -> bool {
        let _ = x;
        y <= 0
    }

    #[test]
    fn body_falls_and_lands_on_ground() {
        let mut feet = Vec3::new(0.5, 3.0, 0.5);
        let mut velocity = Vec3::ZERO;
        let mut landed = false;
        for _ in 0..120 {
            velocity.y -= 24.0 * (1.0 / 60.0);
            let result = move_body(feet, velocity, 1.0 / 60.0, HALF_WIDTH, HEIGHT, &ground);
            feet = result.feet;
            velocity = result.velocity;
            if result.on_ground {
                landed = true;
                break;
            }
        }
        assert!(landed, "le corps aurait dû atterrir");
        assert!((feet.y - 1.0).abs() < 1e-3, "pieds à y={}", feet.y);
    }

    #[test]
    fn wall_stops_horizontal_motion() {
        // Mur en x = 2, de y = 1 à 3.
        let solid = |x: i32, y: i32, _z: i32| y <= 0 || (x == 2 && (1..=3).contains(&y));
        let start = Vec3::new(0.5, 1.0, 0.5);
        let result = move_body(
            start,
            Vec3::new(15.0, 0.0, 0.0),
            0.1,
            HALF_WIDTH,
            HEIGHT,
            &solid,
        );
        assert!(result.hit_wall);
        assert!(
            result.feet.x + HALF_WIDTH <= 2.0 + 1e-4,
            "x = {}",
            result.feet.x
        );
        assert!(
            result.feet.x + HALF_WIDTH > 1.99,
            "devrait coller au mur : {}",
            result.feet.x
        );
        assert_eq!(result.velocity.x, 0.0);
    }

    #[test]
    fn body_slides_along_wall() {
        let solid = |x: i32, y: i32, _z: i32| y <= 0 || (x == 2 && (1..=3).contains(&y));
        let start = Vec3::new(0.5, 1.0, 0.5);
        // Diagonale vers +X et +Z : X est bloqué, Z continue.
        let result = move_body(
            start,
            Vec3::new(16.0, 0.0, 6.0),
            0.1,
            HALF_WIDTH,
            HEIGHT,
            &solid,
        );
        assert!(result.hit_wall);
        assert!(result.feet.x + HALF_WIDTH <= 2.0 + 1e-4);
        assert!(result.feet.z > 0.8, "z = {}", result.feet.z);
    }

    #[test]
    fn ceiling_stops_upward_motion() {
        // Plafond en y = 3 (bloc plein de y=3 à 4), sol en y=0.
        let solid = |_x: i32, y: i32, _z: i32| y <= 0 || y == 3;
        let start = Vec3::new(0.5, 1.0, 0.5);
        let result = move_body(
            start,
            Vec3::new(0.0, 20.0, 0.0),
            0.1,
            HALF_WIDTH,
            HEIGHT,
            &solid,
        );
        assert!(result.hit_ceiling);
        assert!(
            result.feet.y + HEIGHT <= 3.0 + 1e-4,
            "tête à {}",
            result.feet.y + HEIGHT
        );
        assert_eq!(result.velocity.y, 0.0);
    }

    #[test]
    fn fast_fall_does_not_tunnel_through_floor() {
        let start = Vec3::new(0.5, 8.0, 0.5);
        let result = move_body(
            start,
            Vec3::new(0.0, -100.0, 0.0),
            0.1,
            HALF_WIDTH,
            HEIGHT,
            &ground,
        );
        assert!(result.on_ground);
        assert!((result.feet.y - 1.0).abs() < 1e-3);
    }

    #[test]
    fn raycast_hits_ground_and_reports_placement_cell() {
        let solid = |_x: i32, y: i32, _z: i32| y <= 0;
        let hit = raycast(
            Vec3::new(0.5, 3.5, 0.5),
            Vec3::new(0.0, -1.0, 0.0),
            10.0,
            solid,
        )
        .unwrap();
        assert_eq!(hit.block, IVec3::new(0, 0, 0));
        assert_eq!(hit.normal, IVec3::new(0, 1, 0));
        assert!((hit.distance - 2.5).abs() < 1e-4);
        assert_eq!(hit.place_at, IVec3::new(0, 1, 0));
    }

    #[test]
    fn raycast_hits_side_face_with_correct_normal() {
        let solid = |x: i32, _y: i32, _z: i32| x == 3;
        let hit = raycast(
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(1.0, 0.0, 0.0),
            10.0,
            solid,
        )
        .unwrap();
        assert_eq!(hit.block, IVec3::new(3, 0, 0));
        assert_eq!(hit.normal, IVec3::new(-1, 0, 0));
        assert!((hit.distance - 2.5).abs() < 1e-4);
        assert_eq!(hit.place_at, IVec3::new(2, 0, 0));
    }

    #[test]
    fn raycast_respects_max_distance() {
        let solid = |x: i32, _y: i32, _z: i32| x == 10;
        assert!(
            raycast(
                Vec3::new(0.5, 0.5, 0.5),
                Vec3::new(1.0, 0.0, 0.0),
                5.0,
                solid
            )
            .is_none()
        );
        assert!(
            raycast(
                Vec3::new(0.5, 0.5, 0.5),
                Vec3::new(1.0, 0.0, 0.0),
                12.0,
                solid
            )
            .is_some()
        );
    }

    #[test]
    fn raycast_diagonal_hits_a_block() {
        let solid = |x: i32, y: i32, _z: i32| x == 2 && y == 2;
        let hit = raycast(
            Vec3::new(0.5, 0.5, 0.5),
            Vec3::new(1.0, 1.0, 0.0),
            10.0,
            solid,
        );
        assert!(hit.is_some());
    }

    #[test]
    fn aabb_intersection_is_strict() {
        let a = Aabb::new(Vec3::ZERO, Vec3::ONE);
        let touching = Aabb::new(Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 1.0, 1.0));
        let overlapping = Aabb::new(Vec3::new(0.5, 0.0, 0.0), Vec3::new(2.0, 1.0, 1.0));
        assert!(!a.intersects(&touching));
        assert!(a.intersects(&overlapping));
    }
}
