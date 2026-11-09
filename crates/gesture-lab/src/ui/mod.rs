//! The lab's Stardust UI: theme, procedural meshes, tube geometry, layout, views and custom
//! elements. See docs/gesture-lab/DESIGN.md.
pub mod elements;
pub mod geom;
pub mod layout;
pub mod mesh;
pub mod play;
pub mod theme;
pub mod views;

use layout::*;
use mesh::Shade;
use std::collections::HashMap;
use std::path::PathBuf;
use theme::*;

/// Where generated `.glb` meshes are cached (never inside the data dir).
pub fn model_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join(gesture_lab::APP_ID).join("models")
}

/// Lookup key of a mesh (sized meshes carry their size).
pub fn mesh_key(name: &str, size: [f32; 2]) -> String {
    if size == [0.0; 2] {
        name.to_string()
    } else {
        format!("{name}@{:.3}x{:.3}", size[0], size[1])
    }
}

fn slate() -> Shade {
    Shade {
        top: SLATE.k(2.6).v(1.0),
        bottom: SLATE.k(1.35).v(1.0),
        rim: MIST.k(0.9).v(1.0),
        side: VOID.v(1.0),
    }
}

/// Every mesh the UI places, generated procedurally and written to the cache.
pub fn generate_meshes() -> std::io::Result<HashMap<String, PathBuf>> {
    let dir = model_dir();
    let mut out = HashMap::new();
    let mut put = |key: String, m: mesh::Mesh| -> std::io::Result<()> {
        let path = mesh::write_cached(&dir, &key.replace(['@', '.'], "_"), &m)?;
        out.insert(key, path);
        Ok(())
    };
    let plate = |_s: Surface, half_w: f32, y: (f32, f32)| {
        mesh::rounded_slab(
            2.0 * half_w,
            y.1 - y.0,
            0.022,
            0.006,
            0.0035,
            &Shade {
                top: SLATE.k(1.25).v(1.0),
                bottom: VOID.k(1.2).v(1.0),
                rim: ICE.k(0.42).v(1.0),
                side: VOID.v(1.0),
            },
        )
        .solid()
    };
    put("plate.main".into(), plate(MAIN, MAIN_HALF_W, MAIN_Y))?;
    put("plate.wing.l".into(), plate(WING_L, WING_HALF_W, WING_Y))?;
    put("plate.wing.r".into(), plate(WING_R, WING_HALF_W, WING_Y))?;
    let amber = Shade {
        top: AMBER.v(1.0),
        bottom: AMBER.k(0.62).v(1.0),
        rim: AMBER.mix(BONE, 0.55).v(1.0),
        side: AMBER.k(0.25).v(1.0),
    };
    let rose = Shade {
        top: ROSE.v(1.0),
        bottom: ROSE.k(0.6).v(1.0),
        rim: ROSE.mix(BONE, 0.5).v(1.0),
        side: ROSE.k(0.25).v(1.0),
    };
    let well = Shade {
        top: VOID.k(0.6).v(0.95),
        bottom: VOID.v(0.95),
        rim: MIST.k(0.35).v(0.9),
        side: VOID.v(0.95),
    };
    let cap = |w: f32, h: f32, s: &Shade| {
        mesh::rounded_slab(w, h, (h / 2.0).min(0.014), 0.007, 0.0028, s).solid()
    };
    for size in [
        PRIMARY,
        SECONDARY,
        TERTIARY,
        STOP,
        SMALL,
        TILE,
        HDR_INSPECT,
        HDR_DONE,
    ] {
        put(mesh_key("cap.primary", size), cap(size[0], size[1], &amber))?;
        put(mesh_key("cap.slate", size), cap(size[0], size[1], &slate()))?;
        put(mesh_key("cap.stop", size), cap(size[0], size[1], &rose))?;
        put(mesh_key("cap.tile", size), cap(size[0], size[1], &slate()))?;
        let ws = [size[0] + 0.006, size[1] + 0.006];
        put(
            mesh_key("well", ws),
            mesh::rounded_slab(ws[0], ws[1], (ws[1] / 2.0).min(0.016), 0.001, 0.002, &well).solid(),
        )?;
    }
    put(
        mesh_key("chip", CHIP),
        mesh::rounded_slab(
            CHIP[0],
            CHIP[1],
            0.010,
            0.004,
            0.0015,
            &Shade {
                top: SLATE.k(1.7).v(0.95),
                bottom: SLATE.k(1.1).v(0.95),
                rim: MIST.k(0.5).v(0.9),
                side: VOID.v(0.9),
            },
        )
        .solid(),
    )?;
    put(
        mesh_key("pill", views::PILL),
        mesh::rounded_slab(
            views::PILL[0],
            views::PILL[1],
            0.012,
            0.0015,
            0.0015,
            &Shade {
                top: SLATE.k(1.2).v(0.9),
                bottom: VOID.v(0.9),
                rim: ICE.k(0.35).v(0.8),
                side: VOID.v(0.9),
            },
        )
        .solid(),
    )?;
    let dw = 2.0 * (DIAL_R + 0.010);
    put(
        "dialwell".into(),
        mesh::rounded_slab(dw, dw, dw / 2.0, 0.001, 0.003, &well).solid(),
    )?;
    put(
        "knob".into(),
        mesh::knob(
            DIAL_R * 0.92,
            0.010,
            28,
            SLATE.k(3.0).v(1.0),
            SLATE.k(1.2).v(1.0),
            MIST.k(1.1).v(1.0),
            VOID.v(1.0),
        )
        .solid(),
    )?;
    put(
        "stage.disc".into(),
        mesh::radial_disc(
            views::STAGE_R + 0.016,
            96,
            &[
                (0.0, ICE.k(0.16).v(0.55)),
                (0.55, ICE.k(0.08).v(0.45)),
                (0.86, ICE.k(0.20).v(0.5)),
                (0.9, ICE.k(0.35).v(0.6)),
                (1.0, ICE.k(0.1).v(0.0)),
            ],
        ),
    )?;
    put(
        "stage.column".into(),
        mesh::light_column(views::STAGE_R * 0.92, 0.10, 64, ICE.v(0.05), ICE.v(0.0)),
    )?;
    put(
        "play.block".into(),
        mesh::rounded_slab(
            play::BLOCK,
            play::BLOCK,
            0.005,
            play::BLOCK,
            0.0022,
            // a light, warm toy block: seen from above, its "sides" are what faces you
            &Shade {
                top: BONE.mix(AMBER, 0.30).v(1.0),
                bottom: BONE.mix(AMBER, 0.45).v(1.0),
                rim: BONE.v(1.0),
                side: BONE.mix(AMBER, 0.40).k(0.85).v(1.0),
            },
        )
        .solid(),
    )?;
    put(
        "stage.shadow".into(),
        mesh::radial_disc(
            0.05,
            48,
            &[(0.0, VOID.v(0.75)), (0.6, VOID.v(0.45)), (1.0, VOID.v(0.0))],
        ),
    )?;
    Ok(out)
}
