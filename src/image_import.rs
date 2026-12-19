//! Image importing: pictures from a web link (the AI finds them on Google), from
//! base64 data, or from a file in the documents folder. An image becomes a
//! picture plane, a reference board to model over, or a texture projected onto
//! an object. Downloads run on a thread so the app never freezes; the plane
//! appears at once (grey) and gets its picture when the download finishes.

use crate::app::App;
use crate::mesh::MeshData;
use crate::scene::{Kind, Object, PaintTexture};
use glam::Vec3;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

/// What the picture is used for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    /// A flat picture (poster, sign, decal).
    Plane,
    /// A big board to model on top of (front/side blueprint).
    Reference,
    /// Painted onto an existing object.
    Texture,
    /// The picture's shape cut out and made thick (logos, signs, pixel art).
    Extrude,
    /// Brighter is higher: terrain or a relief from the picture.
    Heightmap,
}

/// How a picture is laid onto an object (Role::Texture).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    /// Seen from the front, like a projector.
    Front,
    /// Each side gets the picture (good for boxes and crates).
    Box,
    /// Around the object (good for cans, trunks, columns).
    Wrap,
    /// Seen from above (terrain).
    Top,
}

pub struct Picture {
    pub w: u32,
    pub h: u32,
    /// Square RGBA texture (the picture stretched to fill it).
    pub square: Vec<u8>,
    pub size: u32,
}

pub struct Job {
    rx: Receiver<Result<Picture, String>>,
    pub object: String,
    pub role: Role,
    pub projection: Projection,
    /// Plane size: its longest side in metres.
    pub size: f32,
    /// Extrude/heightmap: 1 (blocky) .. 5 (fine).
    pub detail: u32,
    /// Extrude thickness / heightmap height in metres (0: automatic).
    pub depth: f32,
}

pub const ROLES: &str = "plane (picture/poster/decal), reference (big board to model over), texture (onto an object), extrude (the picture's shape as a thick 3D mesh: logos, signs, pixel art), heightmap (terrain/relief: brighter is higher)";

pub fn role_of(s: &str) -> Option<Role> {
    match s.to_ascii_lowercase().as_str() {
        "plane" | "image" | "picture" | "poster" | "decal" | "sign" => Some(Role::Plane),
        "reference" | "blueprint" | "ref" | "board" => Some(Role::Reference),
        "texture" | "material" | "apply" | "paint" => Some(Role::Texture),
        "extrude" | "logo" | "cutout" | "3d" | "mesh" | "pixel_art" => Some(Role::Extrude),
        "heightmap" | "terrain" | "relief" | "height" => Some(Role::Heightmap),
        _ => None,
    }
}

pub fn projection_of(s: &str) -> Option<Projection> {
    match s.to_ascii_lowercase().as_str() {
        "front" | "planar" | "project" => Some(Projection::Front),
        "box" | "cube" | "sides" => Some(Projection::Box),
        "wrap" | "cylinder" | "around" | "sphere" => Some(Projection::Wrap),
        "top" | "above" | "down" => Some(Projection::Top),
        _ => None,
    }
}

const MAX_BYTES: u64 = 25 * 1024 * 1024;

/// Reads the image bytes (blocking; runs on the import thread).
pub(crate) fn load_bytes(src: &str) -> Result<Vec<u8>, String> {
    let s = src.trim();
    if s.starts_with("http://") || s.starts_with("https://") {
        let r = ureq::get(s)
            .timeout(Duration::from_secs(25))
            .set("User-Agent", "Mozilla/5.0 (NexusWorks image import)")
            .set("Accept", "image/png,image/jpeg,image/webp,image/gif,image/*;q=0.8")
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(c, _) => format!("the website answered HTTP {c} (try another image link)"),
                e => format!("couldn't download the image: {e}"),
            })?;
        let ct = r.content_type().to_ascii_lowercase();
        if ct.starts_with("text/html") {
            return Err("that link is a web page, not an image: open the image itself and copy its address (it usually ends in .jpg, .png or .webp)".into());
        }
        let mut out = Vec::new();
        use std::io::Read;
        r.into_reader().take(MAX_BYTES).read_to_end(&mut out).map_err(|e| format!("download failed: {e}"))?;
        return Ok(out);
    }
    if let Some(rest) = s.strip_prefix("data:") {
        let b64 = rest.split_once(',').map(|x| x.1).unwrap_or(rest);
        return crate::mcp::unbase64(b64).ok_or_else(|| "bad base64 image data".to_string());
    }
    let p = PathBuf::from(s);
    let p = if p.is_absolute() { p } else { crate::files::docs_dir().join(p) };
    let meta = std::fs::metadata(&p).map_err(|_| format!("no image file at {}", p.display()))?;
    if meta.len() > MAX_BYTES {
        return Err("that image file is too big (25 MB max)".into());
    }
    std::fs::read(&p).map_err(|e| format!("couldn't read {}: {e}", p.display()))
}

/// Decodes and turns the image into a square texture.
pub fn decode(bytes: &[u8]) -> Result<Picture, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("not a picture NexusWorks can read (PNG, JPEG, WebP, GIF, BMP): {e}"))?;
    let (w, h) = (img.width(), img.height());
    if w == 0 || h == 0 {
        return Err("the image is empty".into());
    }
    // Phones: 1024 keeps memory low and still looks sharp.
    let size = w.max(h).next_power_of_two().clamp(128, 1024);
    let sq = img.resize_exact(size, size, image::imageops::FilterType::Triangle).to_rgba8();
    Ok(Picture { w, h, square: sq.into_raw(), size })
}

/// Lists pictures in the documents folder (for the Import Image window).
pub fn list_images() -> Vec<String> {
    let mut v: Vec<(std::time::SystemTime, String)> = std::fs::read_dir(crate::files::docs_dir())
        .map(|rd| {
            rd.flatten()
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
                    if !["png", "jpg", "jpeg", "webp", "gif", "bmp"].contains(&ext.as_str()) || name.starts_with("render") || name.starts_with("screenshot") {
                        return None;
                    }
                    Some((e.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH), name))
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    v.into_iter().map(|x| x.1).take(60).collect()
}

fn default_size(role: Role) -> f32 {
    match role {
        Role::Reference => 10.0,
        Role::Heightmap => 40.0,
        _ => 4.0,
    }
}

/// A quad `w` x `h` standing up, facing the front view (-Y), with corner UVs.
fn plane_mesh(w: f32, h: f32) -> (MeshData, Vec<[f32; 2]>) {
    let (x, z) = (w / 2.0, h / 2.0);
    let verts = vec![Vec3::new(-x, 0.0, -z), Vec3::new(x, 0.0, -z), Vec3::new(x, 0.0, z), Vec3::new(-x, 0.0, z)];
    let m = MeshData { verts, faces: vec![vec![0, 1, 2, 3]], edges: Vec::new() };
    (m, vec![[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]])
}

/// Projected UVs for every face corner of `m`.
fn project_uvs(m: &MeshData, how: Projection) -> Vec<[f32; 2]> {
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for v in &m.verts {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let sz = (hi - lo).max(Vec3::splat(1e-4));
    let c = (lo + hi) * 0.5;
    let rel = |p: Vec3| (p - lo) / sz; // 0..1 in the box
    let mut out = Vec::new();
    for f in &m.faces {
        let pts: Vec<Vec3> = f.iter().map(|&i| m.verts.get(i as usize).copied().unwrap_or(Vec3::ZERO)).collect();
        let n = if pts.len() >= 3 { (pts[1] - pts[0]).cross(pts[2] - pts[0]) } else { Vec3::Z };
        let mut uvs: Vec<[f32; 2]> = pts
            .iter()
            .map(|&p| {
                let r = rel(p);
                match how {
                    Projection::Front => [r.x, 1.0 - r.z],
                    Projection::Top => [r.x, 1.0 - r.y],
                    Projection::Box => {
                        let a = n.abs();
                        if a.z >= a.x && a.z >= a.y {
                            [r.x, if n.z > 0.0 { r.y } else { 1.0 - r.y }]
                        } else if a.x >= a.y {
                            [if n.x > 0.0 { r.y } else { 1.0 - r.y }, 1.0 - r.z]
                        } else {
                            [if n.y < 0.0 { r.x } else { 1.0 - r.x }, 1.0 - r.z]
                        }
                    }
                    Projection::Wrap => {
                        let d = p - c;
                        // Front of the object (-Y) is the middle of the picture.
                        let ang = d.x.atan2(-d.y);
                        [0.5 + ang / std::f32::consts::TAU, 1.0 - r.z]
                    }
                }
            })
            .collect();
        if how == Projection::Wrap {
            // A face across the seam: keep its corners on one side.
            let max = uvs.iter().map(|u| u[0]).fold(0.0f32, f32::max);
            let min = uvs.iter().map(|u| u[0]).fold(1.0f32, f32::min);
            if max - min > 0.5 {
                for u in &mut uvs {
                    if u[0] < 0.5 {
                        u[0] += 1.0;
                    }
                }
                for u in &mut uvs {
                    u[0] = u[0].min(1.0);
                }
            }
        }
        out.extend(uvs);
    }
    out
}

impl App {
    /// Starts importing `src` (link, data: URL or file name). Returns the object
    /// that will show it.
    pub fn import_image(&mut self, src: &str, role: Role, projection: Projection, target: Option<usize>, name: Option<&str>, size: f32) -> Result<String, String> {
        if src.trim().is_empty() {
            return Err("give an image link (https://...), a file name in the documents folder, or data:image/...;base64".into());
        }
        let object = match role {
            Role::Texture => {
                let i = target.ok_or("pick an object to put the picture on (name)")?;
                if self.scene.objects[i].mesh.is_none() {
                    return Err(format!("\"{}\" is not a mesh, so it can't take a picture", self.scene.objects[i].name));
                }
                self.scene.objects[i].name.clone()
            }
            Role::Plane | Role::Reference | Role::Extrude | Role::Heightmap => {
                let size = if size > 0.0 { size } else { default_size(role) };
                let (m, _) = plane_mesh(size, size);
                let base = name.unwrap_or(match role {
                    Role::Reference => "Reference",
                    Role::Extrude => "Logo",
                    Role::Heightmap => "Terrain",
                    _ => "Image",
                });
                let mut o = Object::new(self.scene.unique_name(base), Kind::Mesh);
                o.mesh = Some(m);
                o.color = macroquad::color::Color::new(0.75, 0.75, 0.78, 1.0);
                if role == Role::Reference {
                    // Behind the model, standing on the ground, facing the front view.
                    o.pos = Vec3::new(0.0, size * 0.6, size * 0.5);
                } else {
                    let p = self.cursor_or_origin();
                    let x = if p == Vec3::ZERO { 0.0 } else { p.x + size * 0.5 };
                    o.pos = Vec3::new(x, 0.0, size * 0.5);
                }
                o.touch();
                let n = o.name.clone();
                self.scene.objects.push(o);
                let i = self.scene.objects.len() - 1;
                self.select_only(i);
                n
            }
        };
        let (tx, rx) = channel();
        let s = src.to_string();
        std::thread::Builder::new()
            .name("image-import".into())
            .spawn(move || {
                let r = std::panic::catch_unwind(|| load_bytes(&s).and_then(|b| decode(&b))).unwrap_or_else(|_| Err("the image couldn't be read".into()));
                let _ = tx.send(r);
            })
            .map_err(|e| format!("couldn't start the download: {e}"))?;
        self.image_jobs.push(Job { rx, object: object.clone(), role, projection, size, detail: self.import_detail, depth: self.import_depth });
        Ok(object)
    }

    /// Finishes downloads that are ready (called every frame).
    pub fn image_poll(&mut self) {
        if self.image_jobs.is_empty() {
            return;
        }
        let mut done = Vec::new();
        let mut i = 0;
        while i < self.image_jobs.len() {
            match self.image_jobs[i].rx.try_recv() {
                Ok(r) => done.push((self.image_jobs.remove(i), r)),
                Err(std::sync::mpsc::TryRecvError::Empty) => i += 1,
                Err(_) => {
                    let j = self.image_jobs.remove(i);
                    done.push((j, Err("the import stopped".into())));
                }
            }
        }
        for (job, r) in done {
            match r {
                Ok(pic) => match self.apply_picture(&job, pic) {
                    Ok(()) => self.toast(format!("Image imported onto {}", job.object)),
                    Err(e) => self.toast(format!("Image import: {e}")),
                },
                Err(e) => {
                    self.image_errors.push(format!("{}: {e}", job.object));
                    self.toast(format!("Image import failed: {e}"));
                }
            }
        }
    }

    fn apply_picture(&mut self, job: &Job, pic: Picture) -> Result<(), String> {
        let i = self.scene.find(&job.object).ok_or("the object was deleted before the image arrived")?;
        let uv = match job.role {
            Role::Extrude | Role::Heightmap => {
                let size = if job.size > 0.0 { job.size } else { default_size(job.role) };
                let (m, how) = if job.role == Role::Extrude {
                    let depth = if job.depth > 0.0 { job.depth } else { size * 0.08 };
                    (crate::meshgen::picture_extrude(&pic.square, pic.size, pic.w, pic.h, job.detail, size, depth)?, Projection::Front)
                } else {
                    let height = if job.depth > 0.0 { job.depth } else { size * 0.15 };
                    (crate::meshgen::picture_heightmap(&pic.square, pic.size, pic.w, pic.h, job.detail, size, height), Projection::Top)
                };
                let uv = project_uvs(&m, how);
                let o = &mut self.scene.objects[i];
                // The mesh's bottom is at 0: it stands on the ground.
                o.pos.z = 0.0;
                o.mesh = Some(m);
                o.modifiers.clear();
                o.color = macroquad::color::WHITE;
                uv
            }
            Role::Plane | Role::Reference => {
                let size = if job.size > 0.0 { job.size } else { default_size(job.role) };
                let aspect = pic.w as f32 / pic.h as f32;
                let (w, h) = if aspect >= 1.0 { (size, size / aspect) } else { (size * aspect, size) };
                let (m, uv) = plane_mesh(w, h);
                let o = &mut self.scene.objects[i];
                if job.role == Role::Reference || (o.pos.z - size * 0.5).abs() < 1e-4 {
                    // Keep it standing on the ground now that the height is known.
                    o.pos.z = h * 0.5;
                }
                o.mesh = Some(m);
                o.modifiers.clear();
                o.color = macroquad::color::WHITE;
                uv
            }
            Role::Texture => {
                // Bake modifiers that change the shape so the picture follows it.
                self.ensure_texture(i, true)?;
                let o = &mut self.scene.objects[i];
                o.color = macroquad::color::WHITE;
                project_uvs(o.mesh.as_ref().ok_or("not a mesh")?, job.projection)
            }
        };
        let o = &mut self.scene.objects[i];
        let m = o.mesh.as_ref().ok_or("not a mesh")?;
        o.texture = Some(PaintTexture { size: pic.size, uv, sig: crate::mesh::topo_sig(m), pixels: Arc::new(pic.square) });
        o.tex_rev = crate::scene::next_id();
        o.touch();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_png_and_makes_square_texture() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(300, 100, image::Rgba([255, 0, 0, 255]));
        image::DynamicImage::ImageRgba8(img).write_to(&mut std::io::Cursor::new(&mut png), image::ImageOutputFormat::Png).unwrap();
        let p = decode(&png).unwrap();
        assert_eq!((p.w, p.h, p.size), (300, 100, 512));
        assert_eq!(p.square.len(), 512 * 512 * 4);
        assert!(decode(b"<html>not an image</html>").is_err());
    }

    #[test]
    fn projected_uvs_cover_every_corner() {
        let m = crate::mesh::cube();
        for how in [Projection::Front, Projection::Box, Projection::Wrap] {
            let uv = project_uvs(&m, how);
            assert_eq!(uv.len(), m.faces.iter().map(|f| f.len()).sum::<usize>());
            assert!(uv.iter().all(|u| (0.0..=1.0).contains(&u[0]) && (0.0..=1.0).contains(&u[1])));
        }
    }
}
