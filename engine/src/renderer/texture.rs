//! Atlas de textures procédural (8×8 tuiles de 16 px) et création de textures GPU.

use crate::voxel::block::tile;

/// Texture GPU avec sa vue et son échantillonneur.
pub struct GpuTexture {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
}

impl GpuTexture {
    /// Envoie une image RGBA8 (espace sRGB) sur le GPU avec filtrage au plus proche voisin.
    pub fn from_rgba8(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Self {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            // Permet une vue non sRGB pour l'interface egui (qui exige Rgba8Unorm).
            view_formats: &[wgpu::TextureFormat::Rgba8Unorm],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(&format!("{label}_sampler")),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            lod_min_clamp: 0.0,
            lod_max_clamp: 0.0,
            compare: None,
            anisotropy_clamp: 1,
            border_color: None,
        });
        Self {
            texture,
            view,
            sampler,
        }
    }
}

#[inline]
fn px_hash(x: u32, y: u32, tile_id: u32, salt: u32) -> u32 {
    let mut h = x.wrapping_mul(0x1657_4B0D)
        ^ y.wrapping_mul(0x27D4_EB2D)
        ^ tile_id.wrapping_mul(0x9E37_79B1)
        ^ salt.wrapping_mul(0x85EB_CA6B);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    h % 1000
}

#[inline]
fn to_rgba(rgb: [f32; 3]) -> [u8; 4] {
    [
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
        255,
    ]
}

#[inline]
fn shade(rgb: [f32; 3], factor: f32) -> [u8; 4] {
    to_rgba([rgb[0] * factor, rgb[1] * factor, rgb[2] * factor])
}

fn paint_tile(atlas: &mut [u8], tile_index: u8, f: impl Fn(u32, u32) -> [u8; 4]) {
    let col = tile_index as u32 % tile::ATLAS_COLS;
    let row = tile_index as u32 / tile::ATLAS_COLS;
    for y in 0..tile::TILE_PX {
        for x in 0..tile::TILE_PX {
            let pixel = f(x, y);
            let ax = col * tile::TILE_PX + x;
            let ay = row * tile::TILE_PX + y;
            let index = ((ay * tile::ATLAS_WIDTH + ax) * 4) as usize;
            atlas[index..index + 4].copy_from_slice(&pixel);
        }
    }
}

fn dirt_color(x: u32, y: u32, tile_id: u32) -> [u8; 4] {
    let base = [0.47, 0.33, 0.21];
    let n = px_hash(x, y, tile_id, 1);
    let factor = if n < 150 {
        0.80
    } else if n > 840 {
        1.17
    } else if (420..450).contains(&n) {
        0.92
    } else {
        1.0
    };
    shade(base, factor)
}

fn grass_top_color(x: u32, y: u32, tile_id: u32) -> [u8; 4] {
    let base = [0.33, 0.58, 0.22];
    let n = px_hash(x, y, tile_id, 2);
    let factor = if n < 160 {
        0.82
    } else if n > 830 {
        1.18
    } else {
        1.0
    };
    shade(base, factor)
}

fn stone_color(x: u32, y: u32, tile_id: u32) -> [u8; 4] {
    let base = [0.50, 0.51, 0.54];
    let n = px_hash(x, y, tile_id, 3);
    let strata = if (y + px_hash(x / 3, y, tile_id, 9) / 400) % 5 == 0 {
        0.93
    } else {
        1.0
    };
    let factor = if n < 110 {
        0.78
    } else if n > 860 {
        1.12
    } else {
        1.0
    };
    shade(base, factor * strata)
}

/// Génère l'atlas complet (128×128, RGBA8) : tuiles de blocs, personnage, créatures, contour.
pub fn generate_atlas() -> Vec<u8> {
    // Fond opaque : les tuiles inutilisées restent neutres et ne percent jamais l'alpha.
    let mut atlas = vec![0u8; (tile::ATLAS_WIDTH * tile::ATLAS_HEIGHT * 4) as usize];
    for pixel in atlas.chunks_exact_mut(4) {
        pixel[0] = 30;
        pixel[1] = 30;
        pixel[2] = 34;
        pixel[3] = 255;
    }
    use tile::*;

    // --- Blocs ---
    paint_tile(&mut atlas, GRASS_TOP, |x, y| {
        grass_top_color(x, y, GRASS_TOP as u32)
    });
    paint_tile(&mut atlas, GRASS_SIDE, |x, y| {
        let edge = 3 + (px_hash(x, 0, GRASS_SIDE as u32, 4) % 3) as u32;
        if y <= edge {
            let base = [0.33, 0.58, 0.22];
            let n = px_hash(x, y, GRASS_SIDE as u32, 2);
            shade(base, if n < 160 { 0.82 } else { 1.05 })
        } else if y == edge + 1 {
            shade([0.36, 0.27, 0.17], 0.9)
        } else {
            dirt_color(x, y, GRASS_SIDE as u32)
        }
    });
    paint_tile(&mut atlas, DIRT, |x, y| dirt_color(x, y, DIRT as u32));
    paint_tile(&mut atlas, STONE, |x, y| stone_color(x, y, STONE as u32));
    paint_tile(&mut atlas, SAND, |x, y| {
        let base = [0.85, 0.77, 0.55];
        let n = px_hash(x, y, SAND as u32, 5);
        shade(
            base,
            if n < 140 {
                0.93
            } else if n > 870 {
                1.07
            } else {
                1.0
            },
        )
    });
    paint_tile(&mut atlas, LOG_SIDE, |x, y| {
        let base = [0.40, 0.27, 0.16];
        let streak = (x + px_hash(x, y / 5, LOG_SIDE as u32, 6) % 3) % 4;
        let n = px_hash(x, y, LOG_SIDE as u32, 7);
        let factor = if streak == 0 {
            0.78
        } else if n > 820 {
            1.14
        } else {
            1.0
        };
        shade(base, factor)
    });
    paint_tile(&mut atlas, LOG_TOP, |x, y| {
        let dx = (x as i32 - 7).unsigned_abs();
        let dy = (y as i32 - 7).unsigned_abs();
        let ring = dx.max(dy);
        if ring > 6 {
            shade([0.36, 0.24, 0.14], 0.95)
        } else if (ring / 2) % 2 == 0 {
            shade(
                [0.70, 0.55, 0.34],
                1.0 + px_hash(x, y, LOG_TOP as u32, 8) as f32 * 0.0002,
            )
        } else {
            shade([0.55, 0.41, 0.24], 1.0)
        }
    });
    paint_tile(&mut atlas, LEAVES, |x, y| {
        let base = [0.21, 0.45, 0.18];
        let n = px_hash(x, y, LEAVES as u32, 10);
        let factor = if n < 230 {
            0.72
        } else if n > 790 {
            1.32
        } else {
            1.0
        };
        shade(base, factor)
    });
    paint_tile(&mut atlas, PLANKS, |x, y| {
        let board = y / 4;
        let seam_row = y % 4 == 3;
        let seam_col = x == (board * 5 + 3) % 16;
        let n = px_hash(x, y, PLANKS as u32, 11);
        if seam_row || seam_col {
            shade([0.35, 0.24, 0.13], 0.95)
        } else {
            let base = [0.66, 0.49, 0.29];
            shade(
                base,
                if n < 160 {
                    0.90
                } else if n > 850 {
                    1.10
                } else {
                    1.0
                },
            )
        }
    });
    paint_tile(&mut atlas, TABLE_TOP, |x, y| {
        let border = x == 0 || y == 0 || x == 15 || y == 15;
        let inner_frame = (4..=11).contains(&x)
            && (4..=11).contains(&y)
            && (x == 4 || x == 11 || y == 4 || y == 11);
        let cross = (x == 7 || x == 8) && (5..=10).contains(&y)
            || (y == 7 || y == 8) && (5..=10).contains(&x);
        let nail = matches!((x, y), (2, 2) | (13, 2) | (2, 13) | (13, 13));
        let n = px_hash(x, y, TABLE_TOP as u32, 12);
        if border || nail {
            shade([0.28, 0.19, 0.10], 1.0)
        } else if inner_frame {
            shade([0.48, 0.34, 0.18], 1.0)
        } else if cross {
            shade([0.82, 0.70, 0.48], 1.0)
        } else {
            shade([0.64, 0.47, 0.27], if n < 160 { 0.92 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, TABLE_SIDE, |x, y| {
        let top_band = y < 2;
        let handle = (7..=8).contains(&x) && (5..=13).contains(&y);
        let head = (4..=11).contains(&x) && (5..=7).contains(&y);
        let seam = y == 11;
        let n = px_hash(x, y, TABLE_SIDE as u32, 13);
        if top_band {
            shade([0.35, 0.24, 0.13], 1.0)
        } else if head {
            shade([0.55, 0.56, 0.60], if y == 5 { 1.15 } else { 0.95 })
        } else if handle {
            shade([0.30, 0.20, 0.11], 1.0)
        } else if seam {
            shade([0.38, 0.27, 0.15], 1.0)
        } else {
            shade(
                [0.60, 0.44, 0.25],
                if n < 170 {
                    0.90
                } else if n > 850 {
                    1.08
                } else {
                    1.0
                },
            )
        }
    });
    paint_tile(&mut atlas, BEDROCK, |x, y| {
        let n = px_hash(x, y, BEDROCK as u32, 14);
        let base = [0.19, 0.19, 0.22];
        let factor = if n < 300 {
            0.55
        } else if n > 800 {
            1.6
        } else {
            1.0
        };
        shade(base, factor)
    });
    paint_tile(&mut atlas, SANDSTONE, |x, y| {
        let n = px_hash(x, y, SANDSTONE as u32, 15);
        let base = [0.78, 0.67, 0.45];
        let layer = y / 3;
        let seam = y % 3 == 0 && px_hash(x, layer, SANDSTONE as u32, 16) < 800;
        let strata = if (x / 5 + layer + px_hash(x / 5, layer, SANDSTONE as u32, 17) / 500) % 2 == 0
        {
            0.93
        } else {
            1.04
        };
        let grain = if n < 140 {
            0.86
        } else if n > 860 {
            1.10
        } else {
            1.0
        };
        let factor = strata * grain * if seam { 0.82 } else { 1.0 };
        shade(base, factor)
    });
    // Eau : bleu translucide (alpha 190/255), rides claires déterministes.
    paint_tile(&mut atlas, WATER, |x, y| {
        let n = px_hash(x, y, WATER as u32, 18);
        let wave = ((x + (y / 2) * 3 + px_hash(x / 4, y / 4, WATER as u32, 19) / 500) % 8) < 2;
        let crest = wave && y % 3 != 2;
        let base = if crest {
            [0.31, 0.62, 0.82]
        } else {
            [0.13, 0.40, 0.66]
        };
        let factor = if n < 120 {
            0.88
        } else if n > 890 {
            1.08
        } else {
            1.0
        };
        let rgb = shade(base, factor);
        [rgb[0], rgb[1], rgb[2], 190]
    });

    // Minerais : pierre tachetée de pépites colorées.
    let paint_ore = |atlas: &mut [u8], tile_id: u8, ore: [f32; 3], salt: u32| {
        paint_tile(atlas, tile_id, |x, y| {
            let n = px_hash(x, y, tile_id as u32, salt);
            let blob = px_hash(x / 3, y / 3, tile_id as u32, salt + 1) % 5 < 2;
            if blob && n > 180 {
                shade(
                    ore,
                    if n > 850 {
                        1.25
                    } else if n < 380 {
                        0.80
                    } else {
                        1.0
                    },
                )
            } else {
                stone_color(x, y, tile_id as u32)
            }
        });
    };
    paint_ore(&mut atlas, COAL_ORE, [0.10, 0.10, 0.12], 70);
    paint_ore(&mut atlas, IRON_ORE, [0.80, 0.58, 0.40], 71);
    paint_ore(&mut atlas, COPPER_ORE, [0.76, 0.44, 0.19], 72);
    paint_ore(&mut atlas, GOLD_ORE, [0.96, 0.79, 0.20], 73);

    // Coffre : planches cerclées de bois sombre avec serrure dorée.
    paint_tile(&mut atlas, CHEST, |x, y| {
        let border = x == 0 || y == 0 || y == 15 || y == 15;
        let band = y == 5 || y == 10;
        let lid = y == 4;
        let lock = (6..=9).contains(&x) && (5..=9).contains(&y);
        let latch = (7..=8).contains(&x) && (6..=8).contains(&y);
        let n = px_hash(x, y, CHEST as u32, 74);
        if border || band {
            shade([0.26, 0.17, 0.09], 1.0)
        } else if lock && latch {
            shade([0.95, 0.78, 0.28], if y == 6 { 1.15 } else { 1.0 })
        } else if lock {
            shade([0.58, 0.42, 0.20], 0.95)
        } else if lid {
            shade([0.48, 0.33, 0.17], 1.0)
        } else {
            let seam_col = x == (y / 5 * 5 + 4) % 16;
            let base = if seam_col {
                [0.40, 0.27, 0.14]
            } else {
                [0.62, 0.45, 0.24]
            };
            shade(
                base,
                if n < 150 {
                    0.88
                } else if n > 860 {
                    1.10
                } else {
                    1.0
                },
            )
        }
    });

    // --- Personnage ---
    paint_tile(&mut atlas, SKIN, |x, y| {
        let n = px_hash(x, y, SKIN as u32, 20);
        let base = [0.84, 0.64, 0.48];
        shade(
            base,
            if n < 120 {
                0.95
            } else if n > 900 {
                1.04
            } else {
                1.0
            },
        )
    });
    paint_tile(&mut atlas, HAIR, |x, y| {
        let n = px_hash(x, y / 2, HAIR as u32, 21);
        let base = [0.26, 0.17, 0.10];
        shade(
            base,
            if n > 700 {
                1.35
            } else if n < 200 {
                0.8
            } else {
                1.0
            },
        )
    });
    paint_tile(&mut atlas, TUNIC, |x, y| {
        let trim = y == 0 || y == 1 || y == 14 || y == 15;
        let belt = y == 10 || y == 11;
        let n = px_hash(x, y, TUNIC as u32, 22);
        if trim {
            shade([0.80, 0.66, 0.32], if n < 200 { 0.9 } else { 1.0 })
        } else if belt {
            shade([0.32, 0.22, 0.14], 1.0)
        } else {
            shade([0.15, 0.42, 0.50], if n < 180 { 0.88 } else { 1.03 })
        }
    });
    paint_tile(&mut atlas, SCARF, |x, y| {
        let stripe = (x + y) % 5 < 2;
        let n = px_hash(x, y, SCARF as u32, 23);
        if stripe {
            shade([0.58, 0.20, 0.12], 1.0)
        } else {
            shade([0.82, 0.36, 0.16], if n < 150 { 0.9 } else { 1.05 })
        }
    });
    paint_tile(&mut atlas, TROUSERS, |x, y| {
        let n = px_hash(x, y, TROUSERS as u32, 24);
        shade(
            [0.31, 0.27, 0.23],
            if n < 170 {
                0.88
            } else if n > 880 {
                1.10
            } else {
                1.0
            },
        )
    });
    paint_tile(&mut atlas, BOOTS, |x, y| {
        let sole = y >= 13;
        let n = px_hash(x, y, BOOTS as u32, 25);
        if sole {
            shade([0.10, 0.08, 0.07], 1.0)
        } else {
            shade([0.26, 0.18, 0.12], if n < 160 { 0.85 } else { 1.05 })
        }
    });
    paint_tile(&mut atlas, EYE_DARK, |x, y| {
        if (x, y) == (5, 5) {
            [245, 245, 250, 255]
        } else {
            to_rgba([0.07, 0.08, 0.11])
        }
    });

    // --- Sylvain (paisible) ---
    paint_tile(&mut atlas, FUR_CREAM, |x, y| {
        let n = px_hash(x, y, FUR_CREAM as u32, 30);
        let base = [0.87, 0.82, 0.70];
        shade(
            base,
            if n < 180 {
                0.92
            } else if n > 860 {
                1.05
            } else {
                1.0
            },
        )
    });
    paint_tile(&mut atlas, FUR_RUSSET, |x, y| {
        let n = px_hash(x, y / 2, FUR_RUSSET as u32, 31);
        let base = [0.60, 0.36, 0.19];
        shade(
            base,
            if n < 200 {
                0.80
            } else if n > 800 {
                1.18
            } else {
                1.0
            },
        )
    });
    paint_tile(&mut atlas, HOOF, |x, y| {
        let n = px_hash(x, y, HOOF as u32, 32);
        shade([0.19, 0.15, 0.13], if n > 850 { 1.3 } else { 1.0 })
    });
    paint_tile(&mut atlas, ANTLER, |x, y| {
        let n = px_hash(x, y, ANTLER as u32, 33);
        shade([0.74, 0.66, 0.50], if n < 200 { 0.9 } else { 1.0 })
    });

    // --- Roncier (hostile) ---
    paint_tile(&mut atlas, THORN_DARK, |x, y| {
        let n = px_hash(x, y, THORN_DARK as u32, 40);
        let streak = px_hash(x / 2, y, THORN_DARK as u32, 41) > 720;
        if streak {
            shade([0.30, 0.16, 0.38], 1.0)
        } else {
            shade([0.18, 0.10, 0.25], if n < 220 { 0.78 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, THORN_RED, |x, y| {
        let tip = y < 4;
        let n = px_hash(x, y, THORN_RED as u32, 42);
        if tip {
            shade([0.88, 0.30, 0.22], 1.0)
        } else {
            shade([0.62, 0.12, 0.20], if n < 200 { 0.82 } else { 1.08 })
        }
    });
    paint_tile(&mut atlas, EMBER, |x, y| {
        let dx = x as i32 - 8;
        let dy = y as i32 - 8;
        if dx * dx + dy * dy < 20 {
            [255, 214, 110, 255]
        } else {
            to_rgba([0.98, 0.55, 0.12])
        }
    });
    paint_tile(&mut atlas, CLAW, |x, y| {
        let n = px_hash(x, y, CLAW as u32, 43);
        shade([0.15, 0.12, 0.11], if n > 800 { 1.6 } else { 1.0 })
    });

    // --- Contour de sélection ---
    paint_tile(&mut atlas, OUTLINE, |x, y| {
        let n = px_hash(x, y, OUTLINE as u32, 50);
        shade([0.06, 0.05, 0.08], if n > 700 { 1.3 } else { 1.0 })
    });

    // --- Objets (icônes sur fond sombre) ---
    let icon_bg = [0.17, 0.19, 0.24];
    let wood = [0.72, 0.55, 0.34];
    let steel = [0.72, 0.75, 0.80];
    let steel_light = [0.90, 0.92, 0.96];
    let gold = [0.80, 0.64, 0.28];

    paint_tile(&mut atlas, STICK, |x, y| {
        let n = px_hash(x, y, STICK as u32, 60);
        if (x + y == 16 || x + y == 17) && (4..=13).contains(&x) {
            shade(wood, if x + y == 16 { 1.08 } else { 0.88 })
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, AXE, |x, y| {
        let handle = (x + y == 17 || x + y == 18) && (4..=13).contains(&x);
        let blade = (9..=13).contains(&x) && (2..=6).contains(&y) && (x + y >= 13) && (x + y <= 19);
        let edge = blade && (x == 13 || y == 2);
        let n = px_hash(x, y, AXE as u32, 61);
        if edge {
            shade(steel_light, 1.0)
        } else if blade {
            shade(steel, 0.95)
        } else if handle {
            shade(wood, 1.0)
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, PICKAXE, |x, y| {
        let handle = (7..=8).contains(&x) && (5..=14).contains(&y);
        let head = (3..=12).contains(&x) && (3..=4).contains(&y)
            || ((3..=4).contains(&x) || (11..=12).contains(&x)) && (5..=7).contains(&y);
        let edge = head && (y == 3 || ((x == 3 || x == 12) && y == 7));
        let n = px_hash(x, y, PICKAXE as u32, 62);
        if edge {
            shade(steel_light, 1.0)
        } else if head {
            shade(steel, 0.95)
        } else if handle {
            shade(wood, 1.0)
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, SWORD, |x, y| {
        let blade = (x + y == 15 || x + y == 16) && (6..=11).contains(&x) && (3..=9).contains(&y);
        let edge = blade && (x + y == 15);
        let guard = (x + y == 17 || x + y == 18) && (4..=7).contains(&x) && (8..=11).contains(&y);
        let grip = (x + y == 19 || x + y == 20) && (3..=5).contains(&x) && (10..=12).contains(&y);
        let n = px_hash(x, y, SWORD as u32, 63);
        if edge {
            shade(steel_light, 1.0)
        } else if blade {
            shade(steel, 0.95)
        } else if guard {
            shade(gold, 1.0)
        } else if grip {
            shade(wood, 0.9)
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, WOOL, |x, y| {
        let n = px_hash(x, y, WOOL as u32, 64);
        let curl = (x / 3 + y / 3) % 2 == 0;
        let base = if curl {
            [0.92, 0.88, 0.77]
        } else {
            [0.82, 0.77, 0.65]
        };
        shade(base, if n < 130 { 0.92 } else { 1.0 })
    });
    paint_tile(&mut atlas, SHARD, |x, y| {
        let n = px_hash(x, y, SHARD as u32, 65);
        let cx = x as i32 - 8;
        let cy = y as i32 - 8;
        let shard = (cx + cy).abs() <= 2 && cx.abs() <= 6 && cy.abs() <= 6;
        let highlight = shard && (cx + cy) <= 0 && cy < 0;
        if highlight {
            shade([0.88, 0.30, 0.24], 1.0)
        } else if shard {
            shade([0.42, 0.18, 0.52], 1.0 + n as f32 * 0.0002)
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, BERRIES, |x, y| {
        let n = px_hash(x, y, BERRIES as u32, 66);
        let berry = [(5i32, 7i32, 3i32), (10, 8, 3), (7, 11, 3)]
            .iter()
            .any(|&(cx, cy, r)| {
                let dx = x as i32 - cx;
                let dy = y as i32 - cy;
                dx * dx + dy * dy <= r * r
            });
        let highlight = matches!((x, y), (4, 6) | (9, 7) | (6, 10));
        let leaf = matches!((x, y), (8, 3) | (9, 3) | (10, 4) | (7, 4));
        if highlight {
            shade([0.98, 0.78, 0.80], 1.0)
        } else if berry {
            shade([0.62, 0.14, 0.30], if n < 200 { 0.86 } else { 1.0 })
        } else if leaf {
            shade([0.30, 0.56, 0.22], 1.0)
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, RAW_MEAT, |x, y| {
        let n = px_hash(x, y, RAW_MEAT as u32, 67);
        let dx = x as i32 - 7;
        let dy = y as i32 - 8;
        let meat = dx * dx / 16 + dy * dy / 9 <= 2 && !(x <= 1 || x >= 14);
        let fat = meat && ((x + y) % 5 == 0);
        if fat {
            shade([0.94, 0.80, 0.74], 1.0)
        } else if meat {
            shade([0.72, 0.22, 0.24], if n < 180 { 0.86 } else { 1.0 })
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, COOKED_MEAT, |x, y| {
        let n = px_hash(x, y, COOKED_MEAT as u32, 68);
        let dx = x as i32 - 7;
        let dy = y as i32 - 8;
        let meat = dx * dx / 16 + dy * dy / 9 <= 2 && !(x <= 1 || x >= 14);
        let grill = meat && ((x + y) % 4 == 1);
        if grill {
            shade([0.28, 0.14, 0.08], 1.0)
        } else if meat {
            shade([0.56, 0.32, 0.16], if n < 180 { 0.85 } else { 1.08 })
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });

    // Objets bruts des minerais : pépites sur fond sombre.
    paint_tile(&mut atlas, COAL, |x, y| {
        let n = px_hash(x, y, COAL as u32, 69);
        let cx = x as i32 - 8;
        let cy = y as i32 - 8;
        let chunk = ((cx + 1).abs() + cy.abs() < 5 && cx <= 3 && cy <= 2 && cx + cy >= -4)
            || ((cx - 3).abs() + (cy - 3).abs() < 3);
        let shine = chunk && cx + cy < -1 && (x + y) % 3 == 0;
        if shine {
            shade([0.42, 0.43, 0.48], 1.0)
        } else if chunk {
            shade([0.12, 0.12, 0.15], if n < 180 { 0.8 } else { 1.05 })
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, RAW_IRON, |x, y| {
        let n = px_hash(x, y, RAW_IRON as u32, 70);
        let dx = x as i32 - 8;
        let dy = y as i32 - 8;
        let nugget = dx * dx / 14 + dy * dy / 10 <= 2;
        let facet = nugget && (x + y) % 4 == 0;
        if facet {
            shade([0.96, 0.80, 0.66], 1.0)
        } else if nugget {
            shade([0.74, 0.52, 0.36], if n < 170 { 0.86 } else { 1.0 })
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, RAW_COPPER, |x, y| {
        let n = px_hash(x, y, RAW_COPPER as u32, 71);
        let dots = [(5i32, 6i32, 3i32), (10, 8, 4), (7, 11, 3)];
        let nugget = dots.iter().any(|&(cx, cy, r)| {
            let dx = x as i32 - cx;
            let dy = y as i32 - cy;
            dx * dx + dy * dy <= r * r
        });
        let glint = nugget && (x + y) % 5 == 0;
        if glint {
            shade([0.98, 0.72, 0.46], 1.0)
        } else if nugget {
            shade([0.72, 0.40, 0.16], if n < 170 { 0.85 } else { 1.05 })
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });
    paint_tile(&mut atlas, RAW_GOLD, |x, y| {
        let n = px_hash(x, y, RAW_GOLD as u32, 72);
        let dx = x as i32 - 8;
        let dy = y as i32 - 8;
        let ring = dx * dx + dy * dy <= 30 && dx * dx + dy * dy >= 9;
        let inner = dx.abs() <= 2 && dy.abs() <= 2;
        let shine = ring && dx + dy < -3;
        if shine {
            shade([1.0, 0.95, 0.64], 1.0)
        } else if ring {
            shade([0.88, 0.68, 0.16], if n < 160 { 0.82 } else { 1.06 })
        } else if inner {
            shade([0.62, 0.44, 0.10], 1.0)
        } else {
            shade(icon_bg, if n < 150 { 0.9 } else { 1.0 })
        }
    });

    atlas
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn atlas_has_expected_dimensions() {
        let atlas = generate_atlas();
        assert_eq!(atlas.len(), 128 * 128 * 4);
        // Seule la tuile d'eau porte un alpha translucide (190/255) ; le reste est opaque.
        let tile_alpha = |index: u8| -> Vec<u8> {
            let col = index as u32 % 8;
            let row = index as u32 / 8;
            let mut alphas = Vec::with_capacity(16 * 16);
            for y in 0..16 {
                for x in 0..16 {
                    let i = (((row * 16 + y) * 128 + (col * 16 + x)) * 4 + 3) as usize;
                    alphas.push(atlas[i]);
                }
            }
            alphas
        };
        assert!(
            tile_alpha(tile::WATER).iter().all(|&a| a == 190),
            "l'eau doit être translucide (alpha 190)"
        );
        for index in 0..tile::TILE_COUNT {
            if index != tile::WATER {
                assert!(
                    tile_alpha(index).iter().all(|&a| a == 255),
                    "la tuile {index} doit rester opaque"
                );
            }
        }
        // Les tuiles inutilisées restent opaques.
        for index in tile::TILE_COUNT..(tile::ATLAS_COLS * tile::ATLAS_ROWS) as u8 {
            assert!(
                tile_alpha(index).iter().all(|&a| a == 255),
                "la tuile inutilisée {index} doit rester opaque"
            );
        }
    }

    #[test]
    fn tiles_are_visually_distinct() {
        let atlas = generate_atlas();
        let tile_bytes = |index: u8| -> Vec<u8> {
            let col = index as u32 % 8;
            let row = index as u32 / 8;
            let mut out = Vec::with_capacity(16 * 16 * 4);
            for y in 0..16 {
                for x in 0..16 {
                    let ax = col * 16 + x;
                    let ay = row * 16 + y;
                    let i = ((ay * 128 + ax) * 4) as usize;
                    out.extend_from_slice(&atlas[i..i + 4]);
                }
            }
            out
        };
        let mut unique = HashSet::new();
        for index in 0..tile::TILE_COUNT {
            unique.insert(tile_bytes(index));
        }
        assert_eq!(
            unique.len(),
            tile::TILE_COUNT as usize,
            "chaque tuile doit être unique"
        );
    }

    #[test]
    fn dirt_tile_is_brown_and_grass_top_is_green() {
        let atlas = generate_atlas();
        let sample = |tile_index: u8| -> [u8; 4] {
            let col = tile_index as u32 % 8;
            let row = tile_index as u32 / 8;
            let i = (((row * 16 + 5) * 128 + (col * 16 + 5)) * 4) as usize;
            [atlas[i], atlas[i + 1], atlas[i + 2], atlas[i + 3]]
        };
        let dirt = sample(tile::DIRT);
        assert!(
            dirt[0] > dirt[1] && dirt[1] > dirt[2],
            "terre brune : {dirt:?}"
        );
        let grass = sample(tile::GRASS_TOP);
        assert!(
            grass[1] > grass[0] && grass[1] > grass[2],
            "herbe verte : {grass:?}"
        );
    }
}
