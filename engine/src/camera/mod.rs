//! Caméra : projection perspective et caméra avec anti-collision.
//!
//! Trois modes sont disponibles (cyclés par F5 dans le jeu) : troisième personne derrière
//! le personnage, première personne à hauteur des yeux, et caméra inversée devant le
//! personnage qui le regarde.

use glam::{Mat4, Vec2, Vec3};

use crate::physics;
use crate::world::World;

/// Vecteur unitaire regardé pour un lacet et un tangage donnés.
/// Lacet 0 regarde vers -Z ; un lacet positif tourne vers la droite (+X).
pub fn look_direction(yaw: f32, pitch: f32) -> Vec3 {
    Vec3::new(
        yaw.sin() * pitch.cos(),
        pitch.sin(),
        -yaw.cos() * pitch.cos(),
    )
}

/// Direction horizontale vers l'avant pour un lacet donné.
pub fn flat_forward(yaw: f32) -> Vec3 {
    Vec3::new(yaw.sin(), 0.0, -yaw.cos())
}

/// Direction horizontale vers la droite pour un lacet donné.
pub fn flat_right(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0.0, yaw.sin())
}

/// Projection perspective (profondeur 0..1, convention wgpu).
#[derive(Debug, Clone)]
pub struct Camera {
    pub aspect: f32,
    pub fov_y: f32,
    pub near: f32,
    pub far: f32,
}

impl Camera {
    pub fn new(aspect: f32, fov_degrees: f32) -> Self {
        Self {
            aspect: aspect.max(0.1),
            fov_y: fov_degrees.to_radians(),
            near: 0.08,
            far: 400.0,
        }
    }

    pub fn projection(&self) -> Mat4 {
        // Convention DirectX/Vulkan : main droite, Y vers le haut, profondeur NDC dans [0, 1] (wgpu).
        glam::camera::rh::proj::directx::perspective(self.fov_y, self.aspect, self.near, self.far)
    }

    pub fn view(&self, eye: Vec3, target: Vec3) -> Mat4 {
        glam::camera::rh::view::look_at_mat4(eye, target, Vec3::Y)
    }

    pub fn view_projection(&self, eye: Vec3, target: Vec3) -> Mat4 {
        self.projection() * self.view(eye, target)
    }
}

/// Pose résolue de la caméra pour une trame.
#[derive(Debug, Clone, Copy)]
pub struct CameraPose {
    /// Position de l'œil.
    pub eye: Vec3,
    /// Point visé (ancre du joueur).
    pub target: Vec3,
    /// Direction de visée.
    pub forward: Vec3,
}

/// Mode de vue de la caméra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CameraMode {
    /// Derrière le personnage.
    ThirdPerson,
    /// À hauteur des yeux, sans modèle visible.
    FirstPerson,
    /// Devant le personnage, tournée vers lui (caméra inversée).
    FrontView,
}

impl CameraMode {
    /// Ordre de passage de la touche F5.
    pub const ALL: [CameraMode; 3] = [
        CameraMode::ThirdPerson,
        CameraMode::FirstPerson,
        CameraMode::FrontView,
    ];

    /// Mode suivant dans le cycle F5.
    pub const fn next(self) -> Self {
        match self {
            CameraMode::ThirdPerson => CameraMode::FirstPerson,
            CameraMode::FirstPerson => CameraMode::FrontView,
            CameraMode::FrontView => CameraMode::ThirdPerson,
        }
    }
}

/// Caméra orbitale de troisième personne.
#[derive(Debug, Clone)]
pub struct ThirdPersonCamera {
    pub yaw: f32,
    pub pitch: f32,
    /// Distance courante (lissée, réduite par les obstacles).
    pub distance: f32,
    /// Distance souhaitée par le joueur (molette).
    pub desired_distance: f32,
    pub min_distance: f32,
    pub max_distance: f32,
}

impl Default for ThirdPersonCamera {
    fn default() -> Self {
        Self::new()
    }
}

impl ThirdPersonCamera {
    pub fn new() -> Self {
        Self {
            yaw: 0.55,
            pitch: 0.22,
            distance: 5.2,
            desired_distance: 5.2,
            min_distance: 1.2,
            max_distance: 9.5,
        }
    }

    /// Applique un mouvement souris (pixels).
    pub fn handle_mouse(&mut self, delta: Vec2, sensitivity: f32) {
        self.yaw += delta.x * sensitivity;
        self.pitch = (self.pitch - delta.y * sensitivity).clamp(-1.25, 1.35);
        // Garde le lacet dans un intervalle raisonnable.
        if self.yaw > std::f32::consts::TAU {
            self.yaw -= std::f32::consts::TAU;
        } else if self.yaw < -std::f32::consts::TAU {
            self.yaw += std::f32::consts::TAU;
        }
    }

    /// Zoom : `scroll > 0` rapproche la caméra.
    pub fn zoom(&mut self, scroll: f32) {
        self.desired_distance =
            (self.desired_distance - scroll * 0.9).clamp(self.min_distance, self.max_distance);
    }

    /// Calcule la pose de la caméra pour le mode courant. `forward` reste toujours la
    /// direction de visée du joueur (lacet et tangage), même quand la caméra regarde vers lui.
    pub fn update_for(
        &mut self,
        mode: CameraMode,
        dt: f32,
        anchor: Vec3,
        world: &World,
    ) -> CameraPose {
        match mode {
            CameraMode::ThirdPerson => self.update(dt, anchor, world),
            CameraMode::FirstPerson => {
                let forward = look_direction(self.yaw, self.pitch);
                CameraPose {
                    eye: anchor + forward * 0.05,
                    target: anchor + forward * 2.0,
                    forward,
                }
            }
            CameraMode::FrontView => {
                let forward = look_direction(self.yaw, self.pitch);
                let target_distance = self.desired_distance;
                let blocked_distance =
                    physics::raycast(anchor, forward, target_distance + 0.2, |x, y, z| {
                        world.is_solid(x, y, z)
                    })
                    .map(|hit| (hit.distance - 0.25).max(0.35));
                let allowed = blocked_distance.map_or(target_distance, |d| d.min(target_distance));
                if allowed < self.distance {
                    self.distance = allowed;
                } else {
                    let blend = 1.0 - (-10.0 * dt.max(0.0)).exp();
                    self.distance += (allowed - self.distance) * blend;
                }
                self.distance = self.distance.clamp(0.35, self.max_distance);
                let eye = anchor + forward * self.distance;
                CameraPose {
                    eye,
                    target: anchor,
                    forward,
                }
            }
        }
    }

    /// Calcule la pose de la caméra autour d'une ancre (hauteur des yeux du personnage).
    pub fn update(&mut self, dt: f32, anchor: Vec3, world: &World) -> CameraPose {
        let forward = look_direction(self.yaw, self.pitch);
        let backward = -forward;

        // Anti-collision : on cherche le premier bloc solide entre l'ancre et la caméra.
        let target_distance = self.desired_distance;
        let blocked_distance =
            physics::raycast(anchor, backward, target_distance + 0.2, |x, y, z| {
                world.is_solid(x, y, z)
            })
            .map(|hit| (hit.distance - 0.25).max(0.35));

        let allowed = blocked_distance.map_or(target_distance, |d| d.min(target_distance));

        // Rapprochement immédiat (jamais dans un mur), éloignement progressif.
        if allowed < self.distance {
            self.distance = allowed;
        } else {
            let blend = 1.0 - (-10.0 * dt.max(0.0)).exp();
            self.distance += (allowed - self.distance) * blend;
        }
        self.distance = self.distance.clamp(0.35, self.max_distance);

        let eye = anchor + backward * self.distance;
        CameraPose {
            eye,
            target: anchor,
            forward,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::voxel::block::Block;
    use glam::IVec3;

    #[test]
    fn look_direction_follows_angles() {
        let f = look_direction(0.0, 0.0);
        assert!((f - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);
        let right = look_direction(std::f32::consts::FRAC_PI_2, 0.0);
        assert!((right - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-5);
        let up = look_direction(0.0, std::f32::consts::FRAC_PI_2);
        assert!((up - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-5);
    }

    #[test]
    fn flat_vectors_are_orthonormal() {
        let yaw = 0.9;
        let f = flat_forward(yaw);
        let r = flat_right(yaw);
        assert!((f.length() - 1.0).abs() < 1e-5);
        assert!((r.length() - 1.0).abs() < 1e-5);
        assert!(f.dot(r).abs() < 1e-5);
        assert!(f.y.abs() < 1e-6 && r.y.abs() < 1e-6);
    }

    #[test]
    fn zoom_is_clamped() {
        let mut camera = ThirdPersonCamera::new();
        for _ in 0..100 {
            camera.zoom(5.0);
        }
        assert!((camera.desired_distance - camera.min_distance).abs() < 1e-5);
        for _ in 0..100 {
            camera.zoom(-5.0);
        }
        assert!((camera.desired_distance - camera.max_distance).abs() < 1e-5);
    }

    #[test]
    fn mouse_pitch_is_clamped() {
        let mut camera = ThirdPersonCamera::new();
        camera.handle_mouse(Vec2::new(0.0, -100_000.0), 0.01);
        assert!(camera.pitch <= 1.35 + 1e-5);
        camera.handle_mouse(Vec2::new(0.0, 100_000.0), 0.01);
        assert!(camera.pitch >= -1.25 - 1e-5);
    }

    #[test]
    fn camera_pulls_in_when_the_ground_blocks_the_view() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        world.update_streaming(
            IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32),
            usize::MAX,
        );

        let mut camera = ThirdPersonCamera::new();
        camera.pitch = 0.9; // regarde vers le haut : la caméra descend derrière et touche le sol
        camera.desired_distance = 9.0;
        camera.distance = 9.0;
        let anchor = Vec3::new(spawn.x, spawn.y + 1.0, spawn.z);
        let pose = camera.update(0.016, anchor, &world);
        assert!(
            camera.distance < 9.0,
            "la caméra devrait être rapprochée : {}",
            camera.distance
        );
        assert!(camera.distance >= 0.35);
        // L'œil reste au-dessus du sol.
        let ground_y = world
            .generator()
            .height_at(pose.eye.x.floor() as i32, pose.eye.z.floor() as i32);
        assert!(pose.eye.y > ground_y as f32, "l'œil est entré dans le sol");
    }

    #[test]
    fn camera_anti_collision_ignores_water() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        world.update_streaming(
            IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32),
            usize::MAX,
        );
        let x = spawn.x.floor() as i32;
        let z0 = spawn.z.floor() as i32;
        let ay = (spawn.y + 1.0).floor() as i32;
        // Dégage le couloir derrière le joueur puis y met de l'eau (caméra tournée vers -Z).
        for z in 1..=6 {
            for y in (ay - 1)..=(ay + 1) {
                let _ = world.set_block(x, y, z0 + z, Block::Air.id());
            }
        }
        for z in 2..=4 {
            for y in (ay - 1)..=(ay + 1) {
                assert!(world.set_block(x, y, z0 + z, Block::Water.id()));
            }
        }
        let mut camera = ThirdPersonCamera::new();
        camera.yaw = 0.0;
        camera.pitch = 0.0;
        camera.desired_distance = 5.2;
        camera.distance = 5.2;
        let anchor = Vec3::new(spawn.x, spawn.y + 1.0, spawn.z);
        camera.update(0.016, anchor, &world);
        assert!(
            (camera.distance - 5.2).abs() < 1e-3,
            "l'eau ne doit pas rapprocher la caméra : {}",
            camera.distance
        );

        // Un bloc solide derrière l'eau rapproche bien la caméra.
        assert!(world.set_block(x, ay, z0 + 4, Block::Stone.id()));
        camera.update(0.016, anchor, &world);
        assert!(
            camera.distance < 4.0,
            "le solide derrière l'eau doit bloquer la caméra : {}",
            camera.distance
        );
        assert!(camera.distance >= 0.35);
    }

    #[test]
    fn camera_modes_cycle_with_f5_order() {
        assert_eq!(CameraMode::ThirdPerson.next(), CameraMode::FirstPerson);
        assert_eq!(CameraMode::FirstPerson.next(), CameraMode::FrontView);
        assert_eq!(CameraMode::FrontView.next(), CameraMode::ThirdPerson);
        assert_eq!(CameraMode::ALL.len(), 3);
    }

    #[test]
    fn first_person_eye_is_at_the_anchor_and_looks_forward() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        world.update_streaming(
            IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32),
            usize::MAX,
        );
        let anchor = Vec3::new(spawn.x, spawn.y + 1.55, spawn.z);
        let mut camera = ThirdPersonCamera::new();
        camera.yaw = 0.0;
        camera.pitch = 0.0;
        let pose = camera.update_for(CameraMode::FirstPerson, 0.016, anchor, &world);
        assert!((pose.eye - anchor).length() < 0.1, "œil = {:?}", pose.eye);
        assert!((pose.forward - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);
        let view = (pose.target - pose.eye).normalize();
        assert!(
            (view - pose.forward).length() < 1e-5,
            "regarde vers l'avant"
        );
    }

    #[test]
    fn front_view_camera_looks_back_at_the_player_and_respects_walls() {
        let mut world = World::new("test", 2026, 2);
        let spawn = world.spawn_point();
        world.update_streaming(
            IVec3::new(spawn.x as i32, spawn.y as i32, spawn.z as i32),
            usize::MAX,
        );
        let x = spawn.x.floor() as i32;
        let z0 = spawn.z.floor() as i32;
        let ay = (spawn.y + 1.0).floor() as i32;
        // Dégage le couloir devant le joueur (yaw 0 regarde vers -Z).
        for z in 1..=8 {
            for y in (ay - 1)..=(ay + 1) {
                let _ = world.set_block(x, y, z0 - z, Block::Air.id());
            }
        }
        let anchor = Vec3::new(spawn.x, spawn.y + 1.0, spawn.z);
        let mut camera = ThirdPersonCamera::new();
        camera.yaw = 0.0;
        camera.pitch = 0.0;
        camera.desired_distance = 5.0;
        camera.distance = 5.0;
        let pose = camera.update_for(CameraMode::FrontView, 0.016, anchor, &world);
        assert!(
            (pose.eye.z - (anchor.z - 5.0)).abs() < 0.05,
            "caméra devant le joueur : {:?}",
            pose.eye
        );
        let view = (pose.target - pose.eye).normalize();
        assert!(
            (view - Vec3::new(0.0, 0.0, 1.0)).length() < 1e-5,
            "la caméra regarde vers le joueur (+Z) : {view:?}"
        );
        assert!((pose.forward - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-5);

        // Un mur devant rapproche la caméra.
        assert!(world.set_block(x, ay, z0 - 2, Block::Stone.id()));
        let pose = camera.update_for(CameraMode::FrontView, 0.016, anchor, &world);
        assert!(
            pose.eye.z > anchor.z - 2.0,
            "le mur doit rapprocher la caméra : {:?}",
            pose.eye
        );
        assert!(camera.distance >= 0.35);
    }

    #[test]
    fn view_projection_maps_near_point_into_clip_range() {
        let camera = Camera::new(16.0 / 9.0, 70.0);
        let vp = camera.view_projection(Vec3::new(0.0, 2.0, 5.0), Vec3::ZERO);
        let clip = vp * glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
        let ndc = clip / clip.w;
        assert!(ndc.z > 0.0 && ndc.z < 1.0, "ndc.z = {}", ndc.z);
        assert!(ndc.x.abs() < 1e-4 && ndc.y.abs() < 1e-4);
    }
}
