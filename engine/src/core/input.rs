//! État des entrées clavier et souris pour une trame.

use std::collections::HashSet;

use glam::Vec2;
use winit::event::MouseButton;
use winit::keyboard::KeyCode;

/// Nombre de boutons souris suivis : gauche, droite, milieu.
pub const MOUSE_BUTTON_COUNT: usize = 3;

pub const MOUSE_LEFT: usize = 0;
pub const MOUSE_RIGHT: usize = 1;
pub const MOUSE_MIDDLE: usize = 2;

/// Convertit un bouton winit en indice interne (0 = gauche, 1 = droite, 2 = milieu).
pub fn mouse_button_index(button: MouseButton) -> Option<usize> {
    match button {
        MouseButton::Left => Some(MOUSE_LEFT),
        MouseButton::Right => Some(MOUSE_RIGHT),
        MouseButton::Middle => Some(MOUSE_MIDDLE),
        _ => None,
    }
}

/// Entrées accumulées pendant la trame courante.
#[derive(Debug, Default)]
pub struct InputState {
    keys_down: HashSet<KeyCode>,
    keys_pressed: HashSet<KeyCode>,
    keys_released: HashSet<KeyCode>,
    mouse_down: [bool; MOUSE_BUTTON_COUNT],
    mouse_pressed: [bool; MOUSE_BUTTON_COUNT],
    mouse_released: [bool; MOUSE_BUTTON_COUNT],
    mouse_delta: Vec2,
    scroll: f32,
}

impl InputState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_key(&mut self, code: KeyCode, pressed: bool) {
        if pressed {
            if self.keys_down.insert(code) {
                self.keys_pressed.insert(code);
            }
        } else if self.keys_down.remove(&code) {
            self.keys_released.insert(code);
        }
    }

    pub fn set_mouse_button(&mut self, button: MouseButton, pressed: bool) {
        let Some(index) = mouse_button_index(button) else {
            return;
        };
        if pressed {
            if !self.mouse_down[index] {
                self.mouse_down[index] = true;
                self.mouse_pressed[index] = true;
            }
        } else if self.mouse_down[index] {
            self.mouse_down[index] = false;
            self.mouse_released[index] = true;
        }
    }

    pub fn add_mouse_delta(&mut self, dx: f32, dy: f32) {
        self.mouse_delta += Vec2::new(dx, dy);
    }

    pub fn add_scroll(&mut self, amount: f32) {
        self.scroll += amount;
    }

    pub fn is_key_down(&self, code: KeyCode) -> bool {
        self.keys_down.contains(&code)
    }

    pub fn was_key_pressed(&self, code: KeyCode) -> bool {
        self.keys_pressed.contains(&code)
    }

    pub fn was_key_released(&self, code: KeyCode) -> bool {
        self.keys_released.contains(&code)
    }

    pub fn is_mouse_down(&self, index: usize) -> bool {
        self.mouse_down.get(index).copied().unwrap_or(false)
    }

    pub fn was_mouse_pressed(&self, index: usize) -> bool {
        self.mouse_pressed.get(index).copied().unwrap_or(false)
    }

    pub fn was_mouse_released(&self, index: usize) -> bool {
        self.mouse_released.get(index).copied().unwrap_or(false)
    }

    /// Déplacement souris cumulé sur la trame (pixels).
    pub fn mouse_delta(&self) -> Vec2 {
        self.mouse_delta
    }

    /// Molette cumulée sur la trame (positif = vers le haut).
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Axes de déplacement : `x` = gauche/droite (A/D), `y` = avant/arrière (W/S).
    pub fn movement_axes(&self) -> Vec2 {
        let mut move_x = 0.0;
        let mut move_y = 0.0;
        if self.is_key_down(KeyCode::KeyW) || self.is_key_down(KeyCode::ArrowUp) {
            move_y += 1.0;
        }
        if self.is_key_down(KeyCode::KeyS) || self.is_key_down(KeyCode::ArrowDown) {
            move_y -= 1.0;
        }
        if self.is_key_down(KeyCode::KeyD) || self.is_key_down(KeyCode::ArrowRight) {
            move_x += 1.0;
        }
        if self.is_key_down(KeyCode::KeyA) || self.is_key_down(KeyCode::ArrowLeft) {
            move_x -= 1.0;
        }
        Vec2::new(move_x, move_y)
    }

    /// Efface les événements ponctuels en fin de trame (les touches maintenues restent).
    pub fn end_frame(&mut self) {
        self.keys_pressed.clear();
        self.keys_released.clear();
        self.mouse_pressed = [false; MOUSE_BUTTON_COUNT];
        self.mouse_released = [false; MOUSE_BUTTON_COUNT];
        self.mouse_delta = Vec2::ZERO;
        self.scroll = 0.0;
    }

    /// Efface tout (perte de focus, ouverture d'un menu).
    pub fn clear(&mut self) {
        self.keys_down.clear();
        self.keys_pressed.clear();
        self.keys_released.clear();
        self.mouse_down = [false; MOUSE_BUTTON_COUNT];
        self.mouse_pressed = [false; MOUSE_BUTTON_COUNT];
        self.mouse_released = [false; MOUSE_BUTTON_COUNT];
        self.mouse_delta = Vec2::ZERO;
        self.scroll = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_press_and_release_are_edge_triggered() {
        let mut input = InputState::new();
        input.set_key(KeyCode::KeyW, true);
        input.set_key(KeyCode::KeyW, true);
        assert!(input.is_key_down(KeyCode::KeyW));
        assert!(input.was_key_pressed(KeyCode::KeyW));

        input.end_frame();
        assert!(input.is_key_down(KeyCode::KeyW));
        assert!(!input.was_key_pressed(KeyCode::KeyW));

        input.set_key(KeyCode::KeyW, false);
        assert!(!input.is_key_down(KeyCode::KeyW));
        assert!(input.was_key_released(KeyCode::KeyW));
    }

    #[test]
    fn movement_axes_are_combined_relative_to_keys() {
        let mut input = InputState::new();
        input.set_key(KeyCode::KeyW, true);
        input.set_key(KeyCode::KeyD, true);
        assert_eq!(input.movement_axes(), Vec2::new(1.0, 1.0));
    }

    #[test]
    fn mouse_events_are_mapped() {
        let mut input = InputState::new();
        input.set_mouse_button(MouseButton::Left, true);
        input.set_mouse_button(MouseButton::Right, true);
        input.add_mouse_delta(3.0, -2.0);
        input.add_scroll(1.0);
        assert!(input.is_mouse_down(MOUSE_LEFT));
        assert!(input.was_mouse_pressed(MOUSE_RIGHT));
        assert_eq!(input.mouse_delta(), Vec2::new(3.0, -2.0));
        assert_eq!(input.scroll(), 1.0);
        input.end_frame();
        assert_eq!(input.mouse_delta(), Vec2::ZERO);
        assert!(!input.was_mouse_pressed(MOUSE_RIGHT));
    }
}
