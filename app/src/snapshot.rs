//! A tiny software renderer for egui output, used by tests to look at screens as pictures.
//! Only used when a test is asked to (GLINT_SNAPSHOT_DIR), so normal runs skip it.

use std::collections::HashMap;

use egui::epaint::Primitive;
use egui::{Color32, TextureId};
use image::{Rgba, RgbaImage};

#[derive(Default)]
pub struct Raster {
    tex: HashMap<TextureId, (usize, usize, Vec<Color32>)>,
}

impl Raster {
    pub fn take_textures(&mut self, d: &mut egui::TexturesDelta) {
        for (id, deltas) in d.set.iter() {
            for delta in deltas.iter() {
                let egui::ImageData::Color(c) = &delta.image;
                let (w, h) = (c.resolution()[0], c.resolution()[1]);
                match delta.pos {
                    None => {
                        self.tex.insert(*id, (w, h, c.pixels().to_vec()));
                    }
                    Some(pos) => {
                        if let Some((tw, _, pix)) = self.tex.get_mut(id) {
                            for y in 0..h {
                                for x in 0..w {
                                    pix[(pos[1] + y) * *tw + pos[0] + x] = c.pixels()[y * w + x];
                                }
                            }
                        }
                    }
                }
            }
        }
        d.clear();
    }

    pub fn draw(&self, ctx: &egui::Context, out: &egui::FullOutput, size: (u32, u32)) -> RgbaImage {
        let ppp = out.pixels_per_point;
        let prims = ctx.tessellate(out.shapes.clone(), ppp);
        let mut img = RgbaImage::from_pixel(size.0, size.1, Rgba([255, 255, 255, 255]));
        for cp in &prims {
            let Primitive::Mesh(m) = &cp.primitive else { continue };
            let Some((tw, th, pix)) = self.tex.get(&m.texture_id) else { continue };
            let clip = cp.clip_rect;
            for t in m.indices.chunks_exact(3) {
                let v = [m.vertices[t[0] as usize], m.vertices[t[1] as usize], m.vertices[t[2] as usize]];
                let p: Vec<(f32, f32)> = v.iter().map(|v| (v.pos.x * ppp, v.pos.y * ppp)).collect();
                let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[1].1 - p[0].1) * (p[2].0 - p[0].0);
                if area.abs() < 1e-6 {
                    continue;
                }
                let minx = p.iter().map(|q| q.0).fold(f32::MAX, f32::min).max(clip.min.x * ppp).max(0.0).floor() as i32;
                let maxx = p.iter().map(|q| q.0).fold(f32::MIN, f32::max).min(clip.max.x * ppp).min(size.0 as f32).ceil() as i32;
                let miny = p.iter().map(|q| q.1).fold(f32::MAX, f32::min).max(clip.min.y * ppp).max(0.0).floor() as i32;
                let maxy = p.iter().map(|q| q.1).fold(f32::MIN, f32::max).min(clip.max.y * ppp).min(size.1 as f32).ceil() as i32;
                for y in miny..maxy {
                    for x in minx..maxx {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let w0 = ((p[1].0 - px) * (p[2].1 - py) - (p[1].1 - py) * (p[2].0 - px)) / area;
                        let w1 = ((p[2].0 - px) * (p[0].1 - py) - (p[2].1 - py) * (p[0].0 - px)) / area;
                        let w2 = 1.0 - w0 - w1;
                        if w0 < -0.001 || w1 < -0.001 || w2 < -0.001 {
                            continue;
                        }
                        let u = w0 * v[0].uv.x + w1 * v[1].uv.x + w2 * v[2].uv.x;
                        let vv = w0 * v[0].uv.y + w1 * v[1].uv.y + w2 * v[2].uv.y;
                        let (tx, ty) = (((u * *tw as f32) as usize).min(tw - 1), ((vv * *th as f32) as usize).min(th - 1));
                        let tc = pix[ty * tw + tx];
                        let c = |i: usize| (w0 * v[0].color[i] as f32 + w1 * v[1].color[i] as f32 + w2 * v[2].color[i] as f32) / 255.0;
                        let src = [c(0) * tc.r() as f32, c(1) * tc.g() as f32, c(2) * tc.b() as f32, c(3) * tc.a() as f32];
                        let d = img.get_pixel_mut(x as u32, y as u32);
                        let inv = 1.0 - src[3] / 255.0;
                        for i in 0..3 {
                            d[i] = (src[i] + d[i] as f32 * inv).clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
        }
        img
    }
}
