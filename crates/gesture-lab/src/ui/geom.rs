//! Tube geometry for `Lines` elements. The server builds an 8-sided tube along each line with
//! per-point radius (`thickness`) and colour, so short lathed runs make spheres and caps.
//! Big smooth surfaces (discs, plates) are meshes instead (see `mesh.rs`): 8 sides show.

use glam::Vec3;
use stardust_xr_fusion::{
    drawable::{Line, LinePoint},
    types::Color,
};

/// Split lines into groups that each serialize well under gluon's 8192-byte message limit
/// (`strong-ipc` `MAX_MESSAGE_SIZE`): a bigger `Lines` update is rejected and the element
/// silently draws nothing. A point is 32 bytes (position, radius, RGBA) plus framing.
pub fn chunks(lines: Vec<Line>) -> Vec<Vec<Line>> {
    const BUDGET: usize = 6000;
    let mut out: Vec<Vec<Line>> = vec![];
    let mut cur = vec![];
    let mut bytes = 0;
    for l in lines {
        let b = 16 + l.points.len() * 36;
        if bytes + b > BUDGET && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
            bytes = 0;
        }
        bytes += b;
        cur.push(l);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn lp(p: Vec3, radius: f32, color: Color) -> LinePoint {
    LinePoint {
        point: p.to_array().into(),
        thickness: radius,
        color,
    }
}

pub fn line(points: Vec<LinePoint>) -> Line {
    Line {
        points,
        cyclic: false,
    }
}

/// A sphere of radius `r` lathed along `axis` (unit).
pub fn sphere(c: Vec3, r: f32, color: Color, axis: Vec3) -> Line {
    let n = 6;
    line(
        (0..=n)
            .map(|i| {
                let a = i as f32 / n as f32 * std::f32::consts::PI;
                lp(c - axis * r * a.cos(), r * a.sin().max(0.0), color)
            })
            .collect(),
    )
}

/// A straight tube tapering from radius `r0` to `r1` with colours `c0`→`c1`.
pub fn tube(a: Vec3, b: Vec3, r0: f32, r1: f32, c0: Color, c1: Color) -> Line {
    line(vec![lp(a, r0, c0), lp(b, r1, c1)])
}

/// A circle (or arc from `a0` to `a1` radians) of radius `r` in the plane spanned by `u`,`v`.
#[allow(
    clippy::too_many_arguments,
    reason = "a plain geometric primitive; named args would only add noise"
)]
pub fn arc(
    c: Vec3,
    u: Vec3,
    v: Vec3,
    r: f32,
    a0: f32,
    a1: f32,
    thick: f32,
    color: Color,
    segs: usize,
) -> Line {
    let full = (a1 - a0).abs() >= std::f32::consts::TAU - 1e-4;
    let n = segs.max(2);
    let pts = (0..if full { n } else { n + 1 })
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            lp(c + (u * a.cos() + v * a.sin()) * r, thick, color)
        })
        .collect();
    Line {
        points: pts,
        cyclic: full,
    }
}

/// A flat round dot facing `normal` (a very short lathed cylinder). Only good for small radii.
pub fn dot(c: Vec3, r: f32, normal: Vec3, depth: f32, color: Color) -> Line {
    let h = normal * depth * 0.5;
    line(vec![
        lp(c - h, 0.0, color),
        lp(c - h, r, color),
        lp(c + h, r, color),
        lp(c + h, 0.0, color),
    ])
}

/// A polyline with constant radius and colour.
pub fn poly(points: &[Vec3], thick: f32, color: Color) -> Line {
    line(points.iter().map(|p| lp(*p, thick, color)).collect())
}

/// Check mark glyph in the XY plane, `size` tall, centred at `c`.
pub fn check(c: Vec3, size: f32, thick: f32, color: Color) -> Line {
    let s = size;
    poly(
        &[
            c + Vec3::new(-0.42 * s, 0.02 * s, 0.0),
            c + Vec3::new(-0.12 * s, -0.3 * s, 0.0),
            c + Vec3::new(0.45 * s, 0.38 * s, 0.0),
        ],
        thick,
        color,
    )
}

/// Cross glyph in the XY plane.
pub fn cross(c: Vec3, size: f32, thick: f32, color: Color) -> [Line; 2] {
    let s = size * 0.36;
    [
        poly(
            &[c + Vec3::new(-s, -s, 0.0), c + Vec3::new(s, s, 0.0)],
            thick,
            color,
        ),
        poly(
            &[c + Vec3::new(-s, s, 0.0), c + Vec3::new(s, -s, 0.0)],
            thick,
            color,
        ),
    ]
}
