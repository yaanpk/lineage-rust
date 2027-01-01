//! A small, fast DXT1/DXT3/DXT5 encoder (bounding-box endpoints with inset), used to store
//! half-size copies of textures that come without a mip chain.

use crate::TextureFormat;

fn to565(c: [u8; 3]) -> u16 {
    (u16::from(c[0] >> 3) << 11) | (u16::from(c[1] >> 2) << 5) | u16::from(c[2] >> 3)
}

fn from565(v: u16) -> [i32; 3] {
    let r = i32::from((v >> 11) & 31);
    let g = i32::from((v >> 5) & 63);
    let b = i32::from(v & 31);
    [(r << 3) | (r >> 2), (g << 2) | (g >> 4), (b << 3) | (b >> 2)]
}

/// One 8-byte color block for 16 RGBA texels. `punch` uses DXT1's 3-color mode with index 3
/// transparent for texels whose alpha is under 128.
fn color_block(texels: &[[u8; 4]; 16], punch: bool) -> [u8; 8] {
    let transparent = |t: &[u8; 4]| punch && t[3] < 128;
    let (mut lo, mut hi) = ([255i32; 3], [0i32; 3]);
    for t in texels.iter().filter(|t| !transparent(t)) {
        for c in 0..3 {
            lo[c] = lo[c].min(i32::from(t[c]));
            hi[c] = hi[c].max(i32::from(t[c]));
        }
    }
    if lo[0] > hi[0] {
        lo = [0; 3];
        hi = [0; 3];
    }
    for c in 0..3 {
        let inset = (hi[c] - lo[c]) / 16;
        lo[c] += inset;
        hi[c] -= inset;
    }
    let clamp = |v: [i32; 3]| [v[0].clamp(0, 255) as u8, v[1].clamp(0, 255) as u8, v[2].clamp(0, 255) as u8];
    let (mut c0, mut c1) = (to565(clamp(hi)), to565(clamp(lo)));
    let three = punch && texels.iter().any(transparent);
    if three && c0 > c1 || !three && c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    let (p0, p1) = (from565(c0), from565(c1));
    let palette: Vec<[i32; 3]> = if three || c0 == c1 {
        vec![p0, p1, [(p0[0] + p1[0]) / 2, (p0[1] + p1[1]) / 2, (p0[2] + p1[2]) / 2]]
    } else {
        vec![
            p0,
            p1,
            [(2 * p0[0] + p1[0]) / 3, (2 * p0[1] + p1[1]) / 3, (2 * p0[2] + p1[2]) / 3],
            [(p0[0] + 2 * p1[0]) / 3, (p0[1] + 2 * p1[1]) / 3, (p0[2] + 2 * p1[2]) / 3],
        ]
    };
    let mut indices = 0u32;
    for (i, t) in texels.iter().enumerate() {
        let index = if transparent(t) {
            3
        } else {
            let d = |p: &[i32; 3]| (0..3).map(|c| (p[c] - i32::from(t[c])).pow(2)).sum::<i32>();
            (0..palette.len()).min_by_key(|&k| d(&palette[k])).unwrap_or(0) as u32
        };
        indices |= index << (2 * i);
    }
    let mut out = [0u8; 8];
    out[..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..].copy_from_slice(&indices.to_le_bytes());
    out
}

fn alpha_block_dxt5(texels: &[[u8; 4]; 16]) -> [u8; 8] {
    let a0 = texels.iter().map(|t| t[3]).max().unwrap_or(255);
    let a1 = texels.iter().map(|t| t[3]).min().unwrap_or(255);
    let mut out = [0u8; 8];
    out[0] = a0;
    out[1] = a1;
    if a0 == a1 {
        return out;
    }
    let (a0, a1) = (i32::from(a0), i32::from(a1));
    let palette: Vec<i32> = (0..8).map(|k| match k { 0 => a0, 1 => a1, k => ((8 - k) * a0 + (k - 1) * a1) / 7 }).collect();
    let mut bits = 0u64;
    for (i, t) in texels.iter().enumerate() {
        let index = (0..8).min_by_key(|&k| (palette[k] - i32::from(t[3])).abs()).unwrap_or(0) as u64;
        bits |= index << (3 * i);
    }
    out[2..].copy_from_slice(&bits.to_le_bytes()[..6]);
    out
}

fn alpha_block_dxt3(texels: &[[u8; 4]; 16]) -> [u8; 8] {
    let mut bits = 0u64;
    for (i, t) in texels.iter().enumerate() {
        bits |= u64::from(t[3] >> 4) << (4 * i);
    }
    bits.to_le_bytes()
}

/// RGBA8 rows (top first) to DXT blocks.
pub fn encode(format: TextureFormat, rgba: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    let (wide, high) = (width.div_ceil(4), height.div_ceil(4));
    let mut out = Vec::with_capacity(wide * high * 16);
    for by in 0..high {
        for bx in 0..wide {
            let mut texels = [[0u8; 4]; 16];
            for (i, texel) in texels.iter_mut().enumerate() {
                let x = (bx * 4 + i % 4).min(width - 1);
                let y = (by * 4 + i / 4).min(height - 1);
                texel.copy_from_slice(rgba.get((y * width + x) * 4..(y * width + x) * 4 + 4)?);
            }
            match format {
                TextureFormat::Dxt1 => out.extend_from_slice(&color_block(&texels, true)),
                TextureFormat::Dxt3 => {
                    out.extend_from_slice(&alpha_block_dxt3(&texels));
                    out.extend_from_slice(&color_block(&texels, false));
                }
                TextureFormat::Dxt5 => {
                    out.extend_from_slice(&alpha_block_dxt5(&texels));
                    out.extend_from_slice(&color_block(&texels, false));
                }
                _ => return None,
            }
        }
    }
    Some(out)
}

/// Halves RGBA8 rows with a 2×2 box filter.
pub fn halve(rgba: &[u8], width: usize, height: usize) -> (Vec<u8>, usize, usize) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let mut out = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            for c in 0..4 {
                let at = |xx: usize, yy: usize| u32::from(rgba[((yy.min(height - 1)) * width + xx.min(width - 1)) * 4 + c]);
                let sum = at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1);
                out[(y * w + x) * 4 + c] = ((sum + 2) / 4) as u8;
            }
        }
    }
    (out, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flat_color_survives_encode_and_decode() {
        let rgba: Vec<u8> = (0..64).flat_map(|_| [200u8, 100, 50, 255]).collect();
        for format in [TextureFormat::Dxt1, TextureFormat::Dxt3, TextureFormat::Dxt5] {
            let blocks = encode(format, &rgba, 8, 8).unwrap();
            let mip = crate::Mip { width: 8, height: 8, data: &blocks };
            let back = crate::decode_rgba(format, &mip, None).unwrap();
            for px in back.chunks(4) {
                assert!((i32::from(px[0]) - 200).abs() <= 8 && (i32::from(px[1]) - 100).abs() <= 4 && (i32::from(px[2]) - 50).abs() <= 8, "{format:?} {px:?}");
                assert!(px[3] >= 240, "{format:?} {px:?}");
            }
        }
    }
}
