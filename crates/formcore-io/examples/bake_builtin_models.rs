//! One-time baker: converts `model1..5.fbx` on Desktop into optimized embedded GLB 2.0 assets
//! under `assets/builtin/model1..5.glb` (rotating `model4` +180 deg Y so it faces +Z).

use std::path::Path;

use formcore::FormMesh;
use formcore_io::import_fbx::load_fbx_file_with_budget;
use formcore_io::import_gltf::load_gltf_slice_with_budget;
use formcore_io::optimize::MeshOptimizationBudget;

fn write_glb(mesh: &FormMesh, out_path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let v_count = mesh.vertices.len();
    let i_count = mesh.indices.len();

    let mut pos_min = [f32::INFINITY; 3];
    let mut pos_max = [f32::NEG_INFINITY; 3];
    for v in &mesh.vertices {
        for c in 0..3 {
            pos_min[c] = pos_min[c].min(v.position[c]);
            pos_max[c] = pos_max[c].max(v.position[c]);
        }
    }

    let mut bin = Vec::with_capacity(v_count * 32 + i_count * 4);
    let pos_offset = 0usize;
    for v in &mesh.vertices {
        for f in v.position {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let pos_len = v_count * 12;

    let norm_offset = bin.len();
    for v in &mesh.vertices {
        for f in v.normal {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let norm_len = v_count * 12;

    let uv_offset = bin.len();
    for v in &mesh.vertices {
        for f in v.uv {
            bin.extend_from_slice(&f.to_le_bytes());
        }
    }
    let uv_len = v_count * 8;

    let idx_offset = bin.len();
    for &idx in &mesh.indices {
        bin.extend_from_slice(&idx.to_le_bytes());
    }
    let idx_len = i_count * 4;

    while bin.len() % 4 != 0 {
        bin.push(0);
    }

    let json = serde_json::json!({
        "asset": { "version": "2.0", "generator": "heliodon-bake" },
        "scene": 0,
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0, "name": mesh.asset_id }],
        "meshes": [{
            "primitives": [{
                "attributes": { "POSITION": 0, "NORMAL": 1, "TEXCOORD_0": 2 },
                "indices": 3,
                "mode": 4
            }]
        }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteOffset": pos_offset, "byteLength": pos_len, "target": 34962 },
            { "buffer": 0, "byteOffset": norm_offset, "byteLength": norm_len, "target": 34962 },
            { "buffer": 0, "byteOffset": uv_offset, "byteLength": uv_len, "target": 34962 },
            { "buffer": 0, "byteOffset": idx_offset, "byteLength": idx_len, "target": 34963 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": v_count, "type": "VEC3", "min": pos_min, "max": pos_max },
            { "bufferView": 1, "componentType": 5126, "count": v_count, "type": "VEC3" },
            { "bufferView": 2, "componentType": 5126, "count": v_count, "type": "VEC2" },
            { "bufferView": 3, "componentType": 5125, "count": i_count, "type": "SCALAR" }
        ]
    });

    let mut json_bytes = serde_json::to_vec(&json)?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2_u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F534A_u32.to_le_bytes());
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E4942_u32.to_le_bytes());
    glb.extend_from_slice(&bin);

    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(out_path, glb)?;
    Ok(())
}

fn rotate_y_180(mesh: &mut FormMesh) {
    for v in &mut mesh.vertices {
        v.position[0] = -v.position[0];
        v.position[2] = -v.position[2];
        v.normal[0] = -v.normal[0];
        v.normal[2] = -v.normal[2];
        v.tangent[0] = -v.tangent[0];
        v.tangent[2] = -v.tangent[2];
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let specs = [
        ("model1", r"C:\Users\idris\Desktop\model1.fbx", true, 30_000usize, false),
        ("model2", r"C:\Users\idris\Desktop\model2.fbx", false, 30_000usize, false),
        ("model3", r"C:\Users\idris\Desktop\model3.fbx", false, 30_000usize, false),
        ("model4", r"C:\Users\idris\Desktop\model4.fbx", true, 30_000usize, true),
        ("model5", r"C:\Users\idris\Desktop\model5.fbx", true, 30_000usize, false),
    ];

    let out_dir = Path::new(r"C:\Users\idris\Desktop\ProjectY\assets\builtin");
    for (id, src, decimate, max_tris, flip_y_180) in specs {
        let budget = MeshOptimizationBudget {
            enabled: decimate,
            max_tris,
            target_error: 0.015,
        };
        let (mut mesh, _, report) =
            load_fbx_file_with_budget(Path::new(src), id, None, budget)?;
        if flip_y_180 {
            rotate_y_180(&mut mesh);
        }
        let out_file = out_dir.join(format!("{id}.glb"));
        write_glb(&mesh, &out_file)?;
        let glb_bytes = std::fs::read(&out_file)?;
        let (reloaded, _, _) = load_gltf_slice_with_budget(
            &glb_bytes,
            id,
            None,
            MeshOptimizationBudget {
                enabled: false,
                ..Default::default()
            },
        )?;
        println!(
            "{id}: orig=({}v, {}t) -> final=({}v, {}t, {:.1} KB, decimated={}, flipped={})",
            report.original_verts,
            report.original_tris,
            reloaded.vertices.len(),
            reloaded.indices.len() / 3,
            glb_bytes.len() as f64 / 1024.0,
            report.was_decimated,
            flip_y_180
        );
    }
    Ok(())
}
