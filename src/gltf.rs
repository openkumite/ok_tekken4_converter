//! Minimal glTF 2.0 binary (.glb) builder.
use serde_json::{json, Value};

#[derive(Default)]
pub struct Builder {
    pub bin: Vec<u8>,
    pub views: Vec<Value>,
    pub accessors: Vec<Value>,
    pub nodes: Vec<Value>,
    pub meshes: Vec<Value>,
    pub materials: Vec<Value>,
    pub textures: Vec<Value>,
    pub images: Vec<Value>,
    pub skins: Vec<Value>,
    pub animations: Vec<Value>,
    pub scene_roots: Vec<usize>,
    /// Extras stored on the glTF scene (e.g. stage background / fog colour).
    pub scene_extras: Option<Value>,
    /// Use KHR_materials_unlit for textured materials (pre-lit PS2 stages).
    pub unlit: bool,
    /// Materials are double-sided (stages: stored normals do not encode facing).
    pub double_sided: bool,
}

pub const FLOAT: u32 = 5126;
pub const USHORT: u32 = 5123;
pub const UINT: u32 = 5125;

impl Builder {
    fn view(&mut self, bytes: &[u8], target: Option<u32>) -> usize {
        while self.bin.len() % 4 != 0 { self.bin.push(0); }
        let off = self.bin.len();
        self.bin.extend_from_slice(bytes);
        let mut v = json!({"buffer": 0, "byteOffset": off, "byteLength": bytes.len()});
        if let Some(t) = target { v["target"] = json!(t); }
        self.views.push(v);
        self.views.len() - 1
    }

    pub fn floats(&mut self, data: &[f32], ty: &str, minmax: bool, target: Option<u32>) -> usize {
        let comps = match ty { "SCALAR" => 1, "VEC2" => 2, "VEC3" => 3, "VEC4" => 4, "MAT4" => 16, _ => 1 };
        let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
        let view = self.view(&bytes, target);
        let count = data.len() / comps;
        let mut a = json!({"bufferView": view, "componentType": FLOAT, "count": count, "type": ty});
        if minmax && count > 0 {
            let mut mn = vec![f32::MAX; comps];
            let mut mx = vec![f32::MIN; comps];
            for c in data.chunks(comps) {
                for k in 0..comps { mn[k] = mn[k].min(c[k]); mx[k] = mx[k].max(c[k]); }
            }
            a["min"] = json!(mn);
            a["max"] = json!(mx);
        }
        self.accessors.push(a);
        self.accessors.len() - 1
    }

    pub fn ushorts(&mut self, data: &[u16], ty: &str) -> usize {
        let comps = if ty == "VEC4" { 4 } else { 1 };
        let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
        let view = self.view(&bytes, Some(34962));
        self.accessors.push(json!({"bufferView": view, "componentType": USHORT, "count": data.len() / comps, "type": ty}));
        self.accessors.len() - 1
    }

    pub fn indices(&mut self, data: &[u32]) -> usize {
        let bytes: Vec<u8> = data.iter().flat_map(|x| x.to_le_bytes()).collect();
        let view = self.view(&bytes, Some(34963));
        self.accessors.push(json!({"bufferView": view, "componentType": UINT, "count": data.len(), "type": "SCALAR"}));
        self.accessors.len() - 1
    }

    /// Embed a PNG and return a material index using it.
    /// `clamp`: (u, v) sampler clamps to edge (GS CLAMP / REGION_CLAMP) instead of
    /// repeating; the GS sets the wrap mode per axis.
    /// `alpha`: "OPAQUE", "MASK" (cut-out) or "BLEND" (semi-transparent).
    /// Materials are single-sided: the PS2 vector unit culls back faces (seen as
    /// ADC bits in GS dumps) and triangle winding is oriented by the authored
    /// normals, so double-siding would show the black inside of enclosing shells.
    /// Extra texture (an animation frame) sharing `like`'s sampler; returns its index.
    pub fn frame_texture(&mut self, name: &str, png: &[u8], like: usize) -> usize {
        let view = self.view(png, None);
        self.images.push(json!({"bufferView": view, "mimeType": "image/png", "name": name}));
        let sampler = self.textures.get(like).and_then(|t| t.get("sampler")).cloned().unwrap_or(json!(0));
        self.textures.push(json!({"source": self.images.len() - 1, "sampler": sampler}));
        self.textures.len() - 1
    }

    pub fn textured_material(&mut self, name: &str, png: &[u8], clamp: (bool, bool), alpha: &str) -> usize {
        let view = self.view(png, None);
        self.images.push(json!({"bufferView": view, "mimeType": "image/png", "name": name}));
        self.textures.push(json!({"source": self.images.len() - 1, "sampler": clamp.0 as usize + 2 * clamp.1 as usize}));
        let mut m = json!({
            "name": name, "doubleSided": self.double_sided,
            "pbrMetallicRoughness": {"baseColorTexture": {"index": self.textures.len() - 1}, "metallicFactor": 0.0, "roughnessFactor": 0.9}
        });
        m["alphaMode"] = json!(alpha);
        if self.unlit { m["extensions"] = json!({"KHR_materials_unlit": {}}); }
        if alpha == "MASK" { m["alphaCutoff"] = json!(0.5); }
        self.materials.push(m);
        self.materials.len() - 1
    }

    /// Copy of material `base` for a PS2 overlay pass drawn on top of the base
    /// surface with the given blend equation ("additive", "multiply", "alpha").
    /// Viewers that understand `extras.ps2_blend` (the gallery) reproduce it;
    /// others fall back to normal alpha blending.
    pub fn overlay_material(&mut self, base: usize, mode: &str) -> usize {
        let mut m = self.materials[base].clone();
        m["alphaMode"] = json!("BLEND");
        if let Some(o) = m.as_object_mut() { o.remove("alphaCutoff"); }
        let mut ex = m.get("extras").cloned().unwrap_or(json!({}));
        ex["ps2_blend"] = json!(mode);
        m["extras"] = ex;
        m["name"] = json!(format!("{}_{mode}", m["name"].as_str().unwrap_or("overlay")));
        self.materials.push(m);
        self.materials.len() - 1
    }

    /// Copy of `base` whose UVs are generated per pixel like the PS2 VU1 program does,
    /// from the world-space reflection vector R = reflect(view, normal):
    ///   mode 7 (cylindrical): u = 0.75 - atan2(R.x, R.z) / 2pi,  v = -(R.y + 1) / 2
    ///   mode 1 (planar):      u = 0.5 + 0.5 R.x,                v = 0.5 + 0.5 R.z
    /// then mapped into the cropped texture with uv * scale + offset
    /// (extras.ps2_envmap = [su, sv, ou, ov], extras.ps2_envmode = mode).
    pub fn env_material(&mut self, base: usize, map: [f32; 4], mode: u32) -> usize {
        let mut m = self.materials[base].clone();
        let mut ex = m.get("extras").cloned().unwrap_or(json!({}));
        ex["ps2_envmap"] = json!(map);
        ex["ps2_envmode"] = json!(mode);
        m["extras"] = ex;
        m["name"] = json!(format!("{}_env", m["name"].as_str().unwrap_or("env")));
        self.materials.push(m);
        self.materials.len() - 1
    }

    /// Copy of `base` with extras[key] = value merged in (cached by the caller).
    pub fn tagged_material(&mut self, base: usize, key: &str, value: Value) -> usize {
        let mut m = self.materials[base].clone();
        let mut ex = m.get("extras").cloned().unwrap_or(json!({}));
        ex[key] = value;
        m["extras"] = ex;
        m["name"] = json!(format!("{}_{key}", m["name"].as_str().unwrap_or("m")));
        self.materials.push(m);
        self.materials.len() - 1
    }

    /// Untextured material with a fixed base colour (multiplied by vertex colours).
    pub fn color_material(&mut self, name: &str, rgb: [f32; 3]) -> usize {
        let mut m = json!({"name": name, "doubleSided": self.double_sided, "alphaMode": "OPAQUE",
            "pbrMetallicRoughness": {"baseColorFactor": [rgb[0], rgb[1], rgb[2], 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.9}});
        if self.unlit { m["extensions"] = json!({"KHR_materials_unlit": {}}); }
        self.materials.push(m);
        self.materials.len() - 1
    }

    pub fn plain_material(&mut self, name: &str) -> usize {
        self.materials.push(json!({"name": name, "doubleSided": false, "pbrMetallicRoughness": {"baseColorFactor": [0.8, 0.8, 0.8, 1.0], "metallicFactor": 0.0, "roughnessFactor": 0.9}}));
        self.materials.len() - 1
    }

    pub fn node(&mut self, v: Value) -> usize {
        self.nodes.push(v);
        self.nodes.len() - 1
    }

    pub fn to_glb(&self, generator: &str) -> Vec<u8> {
        let mut doc = json!({
            "asset": {"version": "2.0", "generator": generator},
            "scene": 0,
            "scenes": [if let Some(e) = &self.scene_extras { json!({"nodes": self.scene_roots, "extras": e}) } else { json!({"nodes": self.scene_roots}) }],
            "nodes": self.nodes,
            "buffers": [{"byteLength": self.bin.len()}],
            "bufferViews": self.views,
            "accessors": self.accessors,
        });
        for (k, v) in [("meshes", &self.meshes), ("materials", &self.materials), ("textures", &self.textures),
                       ("images", &self.images), ("skins", &self.skins), ("animations", &self.animations)] {
            if !v.is_empty() { doc[k] = json!(v); }
        }
        if self.unlit { doc["extensionsUsed"] = json!(["KHR_materials_unlit"]); }
        if !self.textures.is_empty() {
            doc["samplers"] = json!([
                {"magFilter": 9729, "minFilter": 9729, "wrapS": 10497, "wrapT": 10497},
                {"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 10497},
                {"magFilter": 9729, "minFilter": 9729, "wrapS": 10497, "wrapT": 33071},
                {"magFilter": 9729, "minFilter": 9729, "wrapS": 33071, "wrapT": 33071}
            ]);
        }
        let mut js = serde_json::to_vec(&doc).unwrap();
        while js.len() % 4 != 0 { js.push(b' '); }
        let mut bin = self.bin.clone();
        while bin.len() % 4 != 0 { bin.push(0); }
        let total = 12 + 8 + js.len() + 8 + bin.len();
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&(total as u32).to_le_bytes());
        out.extend_from_slice(&(js.len() as u32).to_le_bytes());
        out.extend_from_slice(b"JSON");
        out.extend_from_slice(&js);
        out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        out.extend_from_slice(b"BIN\0");
        out.extend_from_slice(&bin);
        out
    }
}

pub fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut v, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(rgba).unwrap();
    }
    v
}

// ---- small math helpers (column-major 4x4, glTF convention) ----
pub type M4 = [f32; 16];

pub fn euler_zyx(r: [f32; 3]) -> [[f32; 3]; 3] {
    let (sx, cx) = r[0].sin_cos();
    let (sy, cy) = r[1].sin_cos();
    let (sz, cz) = r[2].sin_cos();
    // R = Rz * Ry * Rx (row-major rows)
    [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]
}

pub fn quat(m: [[f32; 3]; 3]) -> [f32; 4] {
    let tr = m[0][0] + m[1][1] + m[2][2];
    let (x, y, z, w);
    if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        w = 0.25 * s; x = (m[2][1] - m[1][2]) / s; y = (m[0][2] - m[2][0]) / s; z = (m[1][0] - m[0][1]) / s;
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        w = (m[2][1] - m[1][2]) / s; x = 0.25 * s; y = (m[0][1] + m[1][0]) / s; z = (m[0][2] + m[2][0]) / s;
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        w = (m[0][2] - m[2][0]) / s; x = (m[0][1] + m[1][0]) / s; y = 0.25 * s; z = (m[1][2] + m[2][1]) / s;
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        w = (m[1][0] - m[0][1]) / s; x = (m[0][2] + m[2][0]) / s; y = (m[1][2] + m[2][1]) / s; z = 0.25 * s;
    }
    let n = (x * x + y * y + z * z + w * w).sqrt().max(1e-9);
    [x / n, y / n, z / n, w / n]
}

pub fn trs(t: [f32; 3], r: [[f32; 3]; 3]) -> M4 {
    [r[0][0], r[1][0], r[2][0], 0.0, r[0][1], r[1][1], r[2][1], 0.0, r[0][2], r[1][2], r[2][2], 0.0, t[0], t[1], t[2], 1.0]
}

pub fn mul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 { for r in 0..4 { o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum(); } }
    o
}

/// Inverse of a rigid transform (rotation + translation).
pub fn inv_rigid(m: &M4) -> M4 {
    let r = [[m[0], m[4], m[8]], [m[1], m[5], m[9]], [m[2], m[6], m[10]]];
    let t = [m[12], m[13], m[14]];
    let rt = [[r[0][0], r[1][0], r[2][0]], [r[0][1], r[1][1], r[2][1]], [r[0][2], r[1][2], r[2][2]]];
    let nt = [0, 1, 2].map(|i| -(rt[i][0] * t[0] + rt[i][1] * t[1] + rt[i][2] * t[2]));
    trs(nt, rt)
}

/// True when triangle (a, b, c) faces away from its vertices' summed normal,
/// i.e. its winding should be flipped. GS triangle strips do not carry a
/// consistent start parity, so winding is taken from the authored normals.
pub fn faces_away(p: [[f32; 3]; 3], n: [[f32; 3]; 3]) -> bool {
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let f = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let s = [0, 1, 2].map(|k| n[0][k] + n[1][k] + n[2][k]);
    f[0] * s[0] + f[1] * s[1] + f[2] * s[2] < 0.0
}
