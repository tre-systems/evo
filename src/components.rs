use serde::{Deserialize, Serialize};

// Core ECS components
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Energy {
    pub current: f32,
    pub max: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Size {
    pub radius: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Velocity {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Color {
    pub fn from_hsv(h: f32, s: f32, v: f32) -> Self {
        let h = h * 6.0;
        let c = v * s;
        let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
        let m = v - c;

        let (r, g, b) = match h as i32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };

        Self {
            r: (r + m).clamp(0.0, 1.0),
            g: (g + m).clamp(0.0, 1.0),
            b: (b + m).clamp(0.0, 1.0),
        }
    }
}

// Movement style components
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MovementStyle {
    pub style: MovementType,
    pub flocking_strength: f32, // How strongly to flock (0.0 = no flocking, 1.0 = strong flocking)
    pub separation_distance: f32, // Preferred distance from other flock members
    pub alignment_strength: f32, // How much to align with flock direction
    pub cohesion_strength: f32, // How much to move toward flock center
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum MovementType {
    Random,    // Random movement
    Flocking,  // Flock with similar entities
    Solitary,  // Avoid other entities
    Predatory, // Hunt for prey
    Grazing,   // Move slowly and steadily
}

/// Per-organism lineage and life-cycle state used for generational tracking,
/// senescence, mitosis fission visuals, and interactive clade inspection.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LifeHistory {
    pub clade_id: u32,
    pub generation: u32,
    pub age: u32,
    pub max_age: u32,
    pub offspring_count: u16,
    pub kills: u16,
    /// Ticks elapsed since birth (saturates at `BIRTH_FADE_TICKS`).
    pub birth_age: u16,
    pub parent_x: f32,
    pub parent_y: f32,
    pub mutant_birth: bool,
}

impl Default for LifeHistory {
    fn default() -> Self {
        Self {
            clade_id: 1,
            generation: 0,
            age: 0,
            max_age: 1200,
            offspring_count: 0,
            kills: 0,
            birth_age: 24,
            parent_x: 0.0,
            parent_y: 0.0,
            mutant_birth: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_position_creation() {
        let pos = Position { x: 10.0, y: 20.0 };
        assert_eq!(pos.x, 10.0);
        assert_eq!(pos.y, 20.0);
    }

    #[test]
    fn test_energy_creation() {
        let energy = Energy {
            current: 50.0,
            max: 100.0,
        };
        assert_eq!(energy.current, 50.0);
        assert_eq!(energy.max, 100.0);
    }

    #[test]
    fn test_size_creation() {
        let size = Size { radius: 15.0 };
        assert_eq!(size.radius, 15.0);
    }

    #[test]
    fn test_velocity_creation() {
        let vel = Velocity { x: 5.0, y: -3.0 };
        assert_eq!(vel.x, 5.0);
        assert_eq!(vel.y, -3.0);
    }

    #[test]
    fn test_color_creation() {
        let color = Color {
            r: 1.0,
            g: 0.5,
            b: 0.0,
        };
        assert_eq!(color.r, 1.0);
        assert_eq!(color.g, 0.5);
        assert_eq!(color.b, 0.0);
    }

    #[test]
    fn test_color_from_hsv() {
        // Test red color
        let red = Color::from_hsv(0.0, 1.0, 1.0);
        assert!((red.r - 1.0).abs() < 0.001);
        assert!((red.g - 0.0).abs() < 0.001);
        assert!((red.b - 0.0).abs() < 0.001);

        // Test green color (120 degrees = 0.33 in HSV)
        let green = Color::from_hsv(0.33, 1.0, 1.0);
        println!(
            "Green HSV(0.33, 1.0, 1.0) -> RGB({:.3}, {:.3}, {:.3})",
            green.r, green.g, green.b
        );
        // Green should have g > r and g > b, and r and b should be close to 0
        assert!(green.g > green.r);
        assert!(green.g > green.b);
        assert!(green.r < 0.1);
        assert!(green.b < 0.1);

        // Test blue color (240 degrees = 0.67 in HSV)
        let blue = Color::from_hsv(0.67, 1.0, 1.0);
        println!(
            "Blue HSV(0.67, 1.0, 1.0) -> RGB({:.3}, {:.3}, {:.3})",
            blue.r, blue.g, blue.b
        );
        // Blue should have b > r and b > g, and r and g should be close to 0
        assert!(blue.b > blue.r);
        assert!(blue.b > blue.g);
        assert!(blue.r < 0.1);
        assert!(blue.g < 0.1);

        // Test white color (saturation = 0)
        let white = Color::from_hsv(0.0, 0.0, 1.0);
        assert!((white.r - 1.0).abs() < 0.001);
        assert!((white.g - 1.0).abs() < 0.001);
        assert!((white.b - 1.0).abs() < 0.001);
    }

    #[test]
    fn test_components_serialization() {
        let pos = Position { x: 10.0, y: 20.0 };
        let energy = Energy {
            current: 50.0,
            max: 100.0,
        };
        let size = Size { radius: 15.0 };
        let vel = Velocity { x: 5.0, y: -3.0 };
        let color = Color {
            r: 1.0,
            g: 0.5,
            b: 0.0,
        };

        // Test serialization and deserialization
        let pos_serialized = serde_json::to_string(&pos).unwrap();
        let pos_deserialized: Position = serde_json::from_str(&pos_serialized).unwrap();
        assert_eq!(pos.x, pos_deserialized.x);
        assert_eq!(pos.y, pos_deserialized.y);

        let energy_serialized = serde_json::to_string(&energy).unwrap();
        let energy_deserialized: Energy = serde_json::from_str(&energy_serialized).unwrap();
        assert_eq!(energy.current, energy_deserialized.current);
        assert_eq!(energy.max, energy_deserialized.max);

        let size_serialized = serde_json::to_string(&size).unwrap();
        let size_deserialized: Size = serde_json::from_str(&size_serialized).unwrap();
        assert_eq!(size.radius, size_deserialized.radius);

        let vel_serialized = serde_json::to_string(&vel).unwrap();
        let vel_deserialized: Velocity = serde_json::from_str(&vel_serialized).unwrap();
        assert_eq!(vel.x, vel_deserialized.x);
        assert_eq!(vel.y, vel_deserialized.y);

        let color_serialized = serde_json::to_string(&color).unwrap();
        let color_deserialized: Color = serde_json::from_str(&color_serialized).unwrap();
        assert_eq!(color.r, color_deserialized.r);
        assert_eq!(color.g, color_deserialized.g);
        assert_eq!(color.b, color_deserialized.b);
    }

    #[test]
    fn test_components_clone() {
        let pos = Position { x: 10.0, y: 20.0 };
        let energy = Energy {
            current: 50.0,
            max: 100.0,
        };
        let size = Size { radius: 15.0 };
        let vel = Velocity { x: 5.0, y: -3.0 };
        let color = Color {
            r: 1.0,
            g: 0.5,
            b: 0.0,
        };

        let pos_cloned = pos.clone();
        let energy_cloned = energy.clone();
        let size_cloned = size.clone();
        let vel_cloned = vel.clone();
        let color_cloned = color.clone();

        assert_eq!(pos.x, pos_cloned.x);
        assert_eq!(pos.y, pos_cloned.y);
        assert_eq!(energy.current, energy_cloned.current);
        assert_eq!(energy.max, energy_cloned.max);
        assert_eq!(size.radius, size_cloned.radius);
        assert_eq!(vel.x, vel_cloned.x);
        assert_eq!(vel.y, vel_cloned.y);
        assert_eq!(color.r, color_cloned.r);
        assert_eq!(color.g, color_cloned.g);
        assert_eq!(color.b, color_cloned.b);
    }

    proptest::proptest! {
        #[test]
        fn prop_color_from_hsv_bounds_and_roundtrip(
            h in 0.0f32..1.0f32,
            s in 0.0f32..=1.0f32,
            v in 0.0f32..=1.0f32,
        ) {
            let c = Color::from_hsv(h, s, v);
            proptest::prop_assert!(c.r.is_finite() && (0.0..=1.0).contains(&c.r));
            proptest::prop_assert!(c.g.is_finite() && (0.0..=1.0).contains(&c.g));
            proptest::prop_assert!(c.b.is_finite() && (0.0..=1.0).contains(&c.b));

            // Standard RGB -> HSV inverse check.
            let max = c.r.max(c.g).max(c.b);
            let min = c.r.min(c.g).min(c.b);
            let delta = max - min;
            proptest::prop_assert!((max - v).abs() < 1e-4);

            if v > 0.01 {
                let s_out = delta / max;
                proptest::prop_assert!((s_out - s).abs() < 1e-4);
            }
            if s > 0.01 && v > 0.01 && delta > 1e-5 {
                let mut h_out = if (max - c.r).abs() < 1e-6 {
                    ((c.g - c.b) / delta).rem_euclid(6.0) / 6.0
                } else if (max - c.g).abs() < 1e-6 {
                    (((c.b - c.r) / delta) + 2.0) / 6.0
                } else {
                    (((c.r - c.g) / delta) + 4.0) / 6.0
                };
                h_out = h_out.rem_euclid(1.0);
                let dh = (h_out - h).abs();
                let circular_dh = dh.min(1.0 - dh);
                proptest::prop_assert!(circular_dh < 1e-3, "h={h}, h_out={h_out}");
            }
        }
    }
}
