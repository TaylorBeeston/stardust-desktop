//! Procedural meshes written as tiny `.glb` files (unlit, vertex-coloured, alpha-blended).
//!
//! The server lights models with ambient light only, so all shading (bevels, gradients,
//! rim light) is baked into vertex colours and the material is `KHR_materials_unlit`.
//! Nothing here is authored by hand or downloaded: every mesh is generated at startup.

use glam::{Vec2, Vec3};
use std::path::{Path, PathBuf};

#[derive(Default, Clone)]
pub struct Mesh {
    pub pos: Vec<[f32; 3]>,
    pub nrm: Vec<[f32; 3]>,
    pub col: Vec<[f32; 4]>,
    pub idx: Vec<u32>,
    /// opaque surfaces go through the depth-tested opaque pass, so text and lines in front
    /// of them stay crisp (the server blends every BLEND surface order-independently, which
    /// washes text into whatever translucent surface lies just behind it)
    pub opaque: bool,
}

impl Mesh {
    pub fn vert(&mut self, p: Vec3, n: Vec3, c: [f32; 4]) -> u32 {
        self.pos.push(p.to_array());
        self.nrm.push(n.normalize_or_zero().to_array());
        self.col.push(c);
        (self.pos.len() - 1) as u32
    }
    pub fn tri(&mut self, a: u32, b: u32, c: u32) {
        self.idx.extend([a, b, c]);
    }
    pub fn quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.idx.extend([a, b, c, a, c, d]);
    }
    pub fn solid(mut self) -> Mesh {
        self.opaque = true;
        self
    }

    /// Serialize as a single-node binary glTF named `mesh`.
    pub fn to_glb(&self) -> Vec<u8> {
        let n = self.pos.len();
        let mut bin: Vec<u8> = Vec::with_capacity(n * 40 + self.idx.len() * 4);
        let push =
            |bin: &mut Vec<u8>, v: &[f32]| v.iter().for_each(|f| bin.extend(f.to_le_bytes()));
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for p in &self.pos {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
            push(&mut bin, p);
        }
        let nrm_off = bin.len();
        self.nrm.iter().for_each(|v| push(&mut bin, v));
        let col_off = bin.len();
        self.col.iter().for_each(|v| push(&mut bin, v));
        let idx_off = bin.len();
        self.idx.iter().for_each(|i| bin.extend(i.to_le_bytes()));
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let json = serde_json::json!({
            "asset": {"version": "2.0", "generator": "gesture-lab ui::mesh"},
            "extensionsUsed": ["KHR_materials_unlit"],
            "scene": 0,
            "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "mesh", "mesh": 0}],
            "meshes": [{"primitives": [{
                "attributes": {"POSITION": 0, "NORMAL": 1, "COLOR_0": 2},
                "indices": 3, "material": 0
            }]}],
            "materials": [{
                "pbrMetallicRoughness": {"baseColorFactor": [1.0, 1.0, 1.0, 1.0], "metallicFactor": 0.0, "roughnessFactor": 1.0},
                "alphaMode": if self.opaque { "OPAQUE" } else { "BLEND" }, "doubleSided": true,
                "extensions": {"KHR_materials_unlit": {}}
            }],
            "buffers": [{"byteLength": bin.len()}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": nrm_off, "target": 34962},
                {"buffer": 0, "byteOffset": nrm_off, "byteLength": col_off - nrm_off, "target": 34962},
                {"buffer": 0, "byteOffset": col_off, "byteLength": idx_off - col_off, "target": 34962},
                {"buffer": 0, "byteOffset": idx_off, "byteLength": self.idx.len() * 4, "target": 34963}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": n, "type": "VEC3", "min": lo, "max": hi},
                {"bufferView": 1, "componentType": 5126, "count": n, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5126, "count": n, "type": "VEC4"},
                {"bufferView": 3, "componentType": 5125, "count": self.idx.len(), "type": "SCALAR"}
            ]
        });
        let mut js = serde_json::to_vec(&json).unwrap();
        while !js.len().is_multiple_of(4) {
            js.push(b' ');
        }
        let total = 12 + 8 + js.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend(0x4654_6C67u32.to_le_bytes()); // "glTF"
        out.extend(2u32.to_le_bytes());
        out.extend((total as u32).to_le_bytes());
        out.extend((js.len() as u32).to_le_bytes());
        out.extend(0x4E4F_534Au32.to_le_bytes()); // JSON
        out.extend(&js);
        out.extend((bin.len() as u32).to_le_bytes());
        out.extend(0x004E_4942u32.to_le_bytes()); // BIN
        out.extend(&bin);
        out
    }
}

fn lerp4(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * t)
}

/// Points on a rounded rectangle outline (counter-clockwise from +X), `per_corner` per arc.
fn rounded_outline(w: f32, h: f32, r: f32, per_corner: usize) -> Vec<Vec2> {
    let r = r.min(w / 2.0).min(h / 2.0);
    let (cx, cy) = (w / 2.0 - r, h / 2.0 - r);
    let mut pts = Vec::new();
    for (k, c) in [
        (0, Vec2::new(cx, cy)),
        (1, Vec2::new(-cx, cy)),
        (2, Vec2::new(-cx, -cy)),
        (3, Vec2::new(cx, -cy)),
    ] {
        for i in 0..=per_corner {
            let a = (k as f32 + i as f32 / per_corner as f32) * std::f32::consts::FRAC_PI_2;
            pts.push(c + Vec2::new(a.cos(), a.sin()) * r);
        }
    }
    pts
}

/// Shading for a soft-lit surface: a top-to-bottom gradient (light from above) on `base`.
pub struct Shade {
    pub top: [f32; 4],
    pub bottom: [f32; 4],
    /// colour of the bevel ring (rim light); alpha included
    pub rim: [f32; 4],
    /// colour of the sides/back
    pub side: [f32; 4],
}

/// A rounded slab facing +Z, front face at z = 0, back at z = −depth. The front face is a
/// fan from the centre with a bevel ring `bevel` wide whose outer edge drops back by `bevel`.
pub fn rounded_slab(w: f32, h: f32, radius: f32, depth: f32, bevel: f32, s: &Shade) -> Mesh {
    let mut m = Mesh::default();
    let outer = rounded_outline(w, h, radius, 6);
    let inner = rounded_outline(
        w - 2.0 * bevel,
        h - 2.0 * bevel,
        (radius - bevel).max(0.001),
        6,
    );
    let shade = |p: Vec2| lerp4(s.bottom, s.top, (p.y / h + 0.5).clamp(0.0, 1.0));
    let c = m.vert(Vec3::ZERO, Vec3::Z, shade(Vec2::ZERO));
    let n = outer.len() as u32;
    let fi: Vec<u32> = inner
        .iter()
        .map(|p| m.vert(p.extend(0.0), Vec3::Z, shade(*p)))
        .collect();
    let ri: Vec<u32> = inner
        .iter()
        .map(|p| m.vert(p.extend(0.0), Vec3::Z, lerp4(shade(*p), s.rim, 0.35)))
        .collect();
    let ro: Vec<u32> = outer
        .iter()
        .map(|p| {
            let up = (p.y / h + 0.5).clamp(0.0, 1.0);
            m.vert(
                p.extend(-bevel),
                p.extend(0.6).normalize(),
                lerp4(s.side, s.rim, 0.4 + 0.6 * up),
            )
        })
        .collect();
    let back: Vec<u32> = outer
        .iter()
        .map(|p| m.vert(p.extend(-depth), p.extend(0.0), s.side))
        .collect();
    for i in 0..n {
        let j = (i + 1) % n;
        m.tri(c, fi[i as usize], fi[j as usize]);
        m.quad(
            ri[i as usize],
            ro[i as usize],
            ro[j as usize],
            ri[j as usize],
        );
        m.quad(
            ro[i as usize],
            back[i as usize],
            back[j as usize],
            ro[j as usize],
        );
    }
    m
}

/// A flat disc in the XZ plane (normal +Y) with a radial colour ramp `stops` (t in 0..1).
pub fn radial_disc(radius: f32, segments: usize, stops: &[(f32, [f32; 4])]) -> Mesh {
    let mut m = Mesh::default();
    let at = |t: f32| {
        let mut c = stops[0].1;
        for w in stops.windows(2) {
            if t >= w[0].0 && t <= w[1].0 {
                c = lerp4(w[0].1, w[1].1, (t - w[0].0) / (w[1].0 - w[0].0).max(1e-6));
            }
        }
        if t > stops.last().unwrap().0 {
            c = stops.last().unwrap().1;
        }
        c
    };
    let rings: Vec<f32> = stops.iter().map(|s| s.0).collect();
    let mut prev: Option<Vec<u32>> = None;
    let center = m.vert(Vec3::ZERO, Vec3::Y, at(0.0));
    for &t in rings.iter().filter(|t| **t > 0.0) {
        let ring: Vec<u32> = (0..segments)
            .map(|i| {
                let a = i as f32 / segments as f32 * std::f32::consts::TAU;
                m.vert(
                    Vec3::new(a.cos() * radius * t, 0.0, a.sin() * radius * t),
                    Vec3::Y,
                    at(t),
                )
            })
            .collect();
        for i in 0..segments {
            let j = (i + 1) % segments;
            match &prev {
                None => m.tri(center, ring[j], ring[i]),
                Some(p) => m.quad(p[i], p[j], ring[j], ring[i]),
            }
        }
        prev = Some(ring);
    }
    m
}

/// An open cylinder (axis +Y, from y=0 to y=height) whose colour fades from `bottom` to `top`.
pub fn light_column(
    radius: f32,
    height: f32,
    segments: usize,
    bottom: [f32; 4],
    top: [f32; 4],
) -> Mesh {
    let mut m = Mesh::default();
    let rows = 6;
    let mut grid = Vec::new();
    for r in 0..=rows {
        let t = r as f32 / rows as f32;
        // ease the fade so the column dissolves softly upward
        let c = lerp4(bottom, top, t.powf(0.6));
        grid.push(
            (0..segments)
                .map(|i| {
                    let a = i as f32 / segments as f32 * std::f32::consts::TAU;
                    let n = Vec3::new(a.cos(), 0.0, a.sin());
                    m.vert(n * radius + Vec3::Y * height * t, n, c)
                })
                .collect::<Vec<_>>(),
        );
    }
    for r in 0..rows {
        for i in 0..segments {
            let j = (i + 1) % segments;
            m.quad(grid[r][i], grid[r][j], grid[r + 1][j], grid[r + 1][i]);
        }
    }
    m
}

/// A dial knob facing +Z: a short cylinder (front at z = 0) with `ridges` knurls on its rim
/// and a softly domed face shaded from above.
pub fn knob(
    radius: f32,
    depth: f32,
    ridges: usize,
    face_top: [f32; 4],
    face_bottom: [f32; 4],
    rim_hi: [f32; 4],
    rim_lo: [f32; 4],
) -> Mesh {
    let mut m = Mesh::default();
    let segs = ridges * 4;
    let ridge = radius * 0.06;
    let rim_r = |i: usize| {
        radius
            - if (i / 2).is_multiple_of(2) {
                0.0
            } else {
                ridge
            }
    };
    let face_r = radius * 0.86;
    let center = m.vert(
        Vec3::new(0.0, 0.0, 0.002),
        Vec3::Z,
        lerp4(face_bottom, face_top, 0.62),
    );
    let mut face = Vec::new();
    let mut rim_front = Vec::new();
    let mut rim_back = Vec::new();
    for i in 0..segs {
        let a = i as f32 / segs as f32 * std::f32::consts::TAU;
        let d = Vec2::new(a.cos(), a.sin());
        let shade = (d.y * 0.5 + 0.5).clamp(0.0, 1.0);
        face.push(m.vert(
            (d * face_r).extend(0.0),
            Vec3::Z,
            lerp4(face_bottom, face_top, shade),
        ));
        let rr = rim_r(i);
        let rim_c = lerp4(rim_lo, rim_hi, shade);
        rim_front.push(m.vert((d * rr).extend(-0.0015), d.extend(0.5), rim_c));
        rim_back.push(m.vert(
            (d * rr).extend(-depth),
            d.extend(0.0),
            lerp4(rim_c, rim_lo, 0.7),
        ));
    }
    for i in 0..segs {
        let j = (i + 1) % segs;
        m.tri(center, face[i], face[j]);
        m.quad(face[i], rim_front[i], rim_front[j], face[j]);
        m.quad(rim_front[i], rim_back[i], rim_back[j], rim_front[j]);
    }
    m
}

/// Write a mesh into `dir` named by its content hash (so stale files never alias), return path.
pub fn write_cached(dir: &Path, name: &str, mesh: &Mesh) -> std::io::Result<PathBuf> {
    let bytes = mesh.to_glb();
    let h = gesture_lab::hash::content_hash(&bytes);
    let p = dir.join(format!("{name}-{}.glb", &h[8..20]));
    if !p.exists() {
        std::fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{name}.tmp"));
        std::fs::write(&tmp, &bytes)?;
        std::fs::rename(&tmp, &p)?;
    }
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glb_is_well_formed() {
        let s = Shade {
            top: [1.0; 4],
            bottom: [0.5; 4],
            rim: [1.0; 4],
            side: [0.2; 4],
        };
        let m = rounded_slab(0.1, 0.05, 0.01, 0.01, 0.003, &s);
        let g = m.to_glb();
        assert_eq!(&g[0..4], b"glTF");
        assert_eq!(
            u32::from_le_bytes(g[8..12].try_into().unwrap()) as usize,
            g.len()
        );
        let jl = u32::from_le_bytes(g[12..16].try_into().unwrap()) as usize;
        let js: serde_json::Value = serde_json::from_slice(&g[20..20 + jl]).unwrap();
        assert_eq!(js["accessors"][0]["count"], m.pos.len());
        assert!(m.idx.iter().all(|&i| (i as usize) < m.pos.len()));
        assert_eq!(m.idx.len() % 3, 0);
    }
}
