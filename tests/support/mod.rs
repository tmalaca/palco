//! Optional off-screen renderer for Macs where the host withholds Metal.
//! Rasterise egui's actual clipped triangles, including its font atlas.
use eframe::egui::{
    self,
    epaint::{ImageData, Primitive},
    TextureId,
};
use image::RgbaImage;

#[derive(Default)]
pub struct Cpu(std::collections::HashMap<TextureId, egui::ColorImage>);

impl egui_kittest::TestRenderer for Cpu {
    fn handle_delta(&mut self, delta: &egui::TexturesDelta) {
        for (id, patch) in &delta.set {
            let pixels = match &patch.image {
                ImageData::Color(c) => (**c).clone(),
                ImageData::Font(f) => egui::ColorImage {
                    size: f.size,
                    pixels: f.srgba_pixels(None).collect(),
                },
            };
            if let Some([x, y]) = patch.pos {
                let dst = self.0.get_mut(id).unwrap();
                for (j, row) in pixels.pixels.chunks(pixels.width()).enumerate() {
                    let i = (j + y) * dst.width() + x;
                    dst.pixels[i..i + row.len()].copy_from_slice(row);
                }
            } else {
                self.0.insert(*id, pixels);
            }
        }
    }

    fn render(&mut self, ctx: &egui::Context, out: &egui::FullOutput) -> Result<RgbaImage, String> {
        let scale = ctx.pixels_per_point();
        let size = ctx.screen_rect().size() * scale;
        let mut img = RgbaImage::new(size.x as u32, size.y as u32);
        for item in ctx.tessellate(out.shapes.clone(), scale) {
            let Primitive::Mesh(mesh) = item.primitive else {
                return Err("Unsupported paint callback".into());
            };
            let tex = self.0.get(&mesh.texture_id).ok_or("Missing texture")?;
            for tri in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|i| mesh.vertices[i as usize]);
                let bounds = egui::Rect::from_two_pos(a.pos, b.pos)
                    .union(egui::Rect::from_min_max(c.pos, c.pos))
                    .intersect(item.clip_rect)
                    .intersect(ctx.screen_rect());
                let (ab, ac) = (b.pos - a.pos, c.pos - a.pos);
                let det = ab.x * ac.y - ab.y * ac.x;
                if det.abs() < 1e-6 {
                    continue;
                }
                let uniform = a.color == b.color && b.color == c.color && a.uv == b.uv && b.uv == c.uv && a.uv == egui::epaint::WHITE_UV;
                for y in (bounds.min.y * scale).round() as u32..(bounds.max.y * scale).round() as u32 {
                    for x in (bounds.min.x * scale).round() as u32..(bounds.max.x * scale).round() as u32 {
                        let p = egui::pos2((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale) - a.pos;
                        let v = (p.x * ac.y - p.y * ac.x) / det;
                        let w = (ab.x * p.y - ab.y * p.x) / det;
                        let u = 1. - v - w;
                        if v.min(w).min(u) < -0.00001 {
                            continue;
                        }
                        let src = if uniform {
                            a.color.to_array()
                        } else {
                            let uv = a.uv.to_vec2() * u + b.uv.to_vec2() * v + c.uv.to_vec2() * w;
                            let sample = tex[(
                                ((uv.x * tex.width() as f32) as usize).min(tex.width() - 1),
                                ((uv.y * tex.height() as f32) as usize).min(tex.height() - 1),
                            )];
                            std::array::from_fn(|i| {
                                ((a.color[i] as f32 * u + b.color[i] as f32 * v + c.color[i] as f32 * w) * sample[i] as f32 / 255.).round() as u8
                            })
                        };
                        let dst = &mut img.get_pixel_mut(x, y).0;
                        if src[3] == 255 {
                            *dst = src
                        } else {
                            let inv = 255 - src[3] as u16;
                            for i in 0..4 {
                                dst[i] = src[i].saturating_add((dst[i] as u16 * inv / 255) as u8)
                            }
                        }
                    }
                }
            }
        }
        Ok(img)
    }
}
