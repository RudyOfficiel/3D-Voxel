//! Aléatoire déterministe : générateur xorshift64* et hachages reproductibles.

/// Générateur pseudo-aléatoire rapide et reproductible.
#[derive(Debug, Clone)]
pub struct Rng {
    state: u64,
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state }
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Nombre réel uniforme dans `[0, 1)`.
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    /// Nombre réel uniforme dans `[min, max)`.
    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }

    /// Entier uniforme dans `[min, max_exclusive)`.
    pub fn range_i32(&mut self, min: i32, max_exclusive: i32) -> i32 {
        if max_exclusive <= min {
            return min;
        }
        let span = (max_exclusive - min) as u64;
        min + (self.next_u64() % span) as i32
    }

    /// Vrai avec la probabilité `probability` (0..=1).
    pub fn chance(&mut self, probability: f32) -> bool {
        self.next_f32() < probability
    }
}

/// Mélangeur splitmix64 : avalanches de qualité pour les hachages entiers.
#[inline]
pub fn mix64(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Hachage déterministe de deux entiers et d'un sel.
#[inline]
pub fn hash2(x: i32, z: i32, salt: u64) -> u64 {
    let packed = (x as u32 as u64) | ((z as u32 as u64) << 32);
    mix64(packed ^ mix64(salt))
}

/// Hachage déterministe de trois entiers et d'un sel.
#[inline]
pub fn hash3(x: i32, y: i32, z: i32, salt: u64) -> u64 {
    let a = (x as u32 as u64) | ((y as u32 as u64) << 32);
    let b = (z as u32 as u64) ^ salt.rotate_left(23);
    mix64(mix64(a ^ salt) ^ b)
}

/// Convertit un hachage en réel dans `[0, 1)`.
#[inline]
pub fn hash_unit(hash: u64) -> f32 {
    (hash >> 40) as f32 / (1u64 << 24) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_and_in_range() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..100 {
            let va = a.next_f32();
            let vb = b.next_f32();
            assert_eq!(va, vb);
            assert!((0.0..1.0).contains(&va));
        }
        for _ in 0..100 {
            let v = a.range_i32(-5, 5);
            assert!((-5..5).contains(&v));
        }
    }

    #[test]
    fn hashes_are_stable_and_varied() {
        let h1 = hash2(10, -3, 7);
        assert_eq!(h1, hash2(10, -3, 7));
        assert_ne!(h1, hash2(10, -4, 7));
        assert_ne!(hash2(1, 0, 0), hash2(0, 1, 0));
        assert!((0.0..1.0).contains(&hash_unit(hash3(1, 2, 3, 99))));
    }
}
