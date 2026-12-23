//! 画面を開かずに、見た目を画像にする（テスト用）。

use std::collections::HashMap;

use eframe::egui::{self, Color32, ColorImage, ImageData, TextureId, Ui};

/// 何コマか描いて、最後のコマをBMPで保存する。
pub fn save(path: &str, size: egui::Vec2, mut draw: impl FnMut(&mut Ui)) {
    let ctx = egui::Context::default();
    crate::theme::install_fonts(&ctx);
    crate::theme::DARK.apply(&ctx);
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let mut shapes = Vec::new();
    for i in 0..4 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(f64::from(i)),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, &mut draw);
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                let ImageData::Color(image) = &delta.image;
                match delta.pos {
                    None => {
                        textures.insert(*id, (**image).clone());
                    }
                    Some([x, y]) => {
                        let target = textures.get_mut(id).unwrap();
                        for row in 0..image.resolution()[1] {
                            for column in 0..image.resolution()[0] {
                                target[(x + column, y + row)] = image[(column, row)];
                            }
                        }
                    }
                }
            }
        }
        output.textures_delta.clear();
        shapes = output.shapes;
    }

    let (width, height) = (size.x as usize, size.y as usize);
    let mut pixels = vec![[0.0f32; 3]; width * height];
    for primitive in ctx.tessellate(shapes, 1.0) {
        let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else {
            continue;
        };
        let clip = primitive.clip_rect;
        let texture = &textures[&mesh.texture_id];
        for t in mesh.indices.chunks_exact(3) {
            let v = [0, 1, 2].map(|i| mesh.vertices[t[i] as usize]);
            triangle(&mut pixels, width, height, clip, texture, v);
        }
    }

    let mut file = b"BM".to_vec();
    for n in [
        0,
        0,
        54,
        40,
        width as i32,
        -(height as i32),
        0x0020_0001,
        0,
        0,
        0,
        0,
        0,
        0,
    ] {
        file.extend(n.to_le_bytes());
    }
    for [r, g, b] in pixels {
        file.extend([b, g, r, 255.0].map(|v| v.round() as u8));
    }
    std::fs::write(path, file).unwrap();
}

fn triangle(
    pixels: &mut [[f32; 3]],
    width: usize,
    height: usize,
    clip: egui::Rect,
    texture: &ColorImage,
    v: [egui::epaint::Vertex; 3],
) {
    let [a, b, c] = v.map(|v| v.pos);
    let cross = |p: egui::Pos2, q: egui::Pos2, r: egui::Pos2| {
        (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x)
    };
    let area = cross(a, b, c);
    if area == 0.0 {
        return;
    }
    let bounds = egui::Rect::from_points(&[a, b, c]).intersect(clip);
    for y in bounds.top().max(0.0) as usize..(bounds.bottom().ceil().max(0.0) as usize).min(height)
    {
        for x in
            bounds.left().max(0.0) as usize..(bounds.right().ceil().max(0.0) as usize).min(width)
        {
            let p = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
            let w = [cross(b, c, p), cross(c, a, p), cross(a, b, p)].map(|w| w / area);
            // 隣り合う三角形の境目を2回塗らないようにする
            if w.iter().any(|w| *w < 0.0) || !clip.contains(p) {
                continue;
            }
            let mix = |f: &dyn Fn(usize) -> f32| (0..3).map(|i| w[i] * f(i)).sum::<f32>();
            let u = mix(&|i| v[i].uv.x) * texture.resolution()[0] as f32 - 0.5;
            let t = mix(&|i| v[i].uv.y) * texture.resolution()[1] as f32 - 0.5;
            let texel = sample(texture, u, t);
            let color: [f32; 4] = std::array::from_fn(|k| {
                mix(&|i| f32::from(v[i].color.to_array()[k])) * texel[k] / 255.0
            });
            let pixel = &mut pixels[y * width + x];
            for k in 0..3 {
                pixel[k] = (color[k] + pixel[k] * (1.0 - color[3] / 255.0)).min(255.0);
            }
        }
    }
}

/// 周りの4点を混ぜて、画像の色を調べる。
fn sample(texture: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let at = |x: f32, y: f32| -> Color32 {
        let limit = |n: f32, size: usize| (n.max(0.0) as usize).min(size - 1);
        texture[(
            limit(x, texture.resolution()[0]),
            limit(y, texture.resolution()[1]),
        )]
    };
    let (x, y) = (u.floor(), v.floor());
    let (fx, fy) = (u - x, v - y);
    let corners = [
        (at(x, y), (1.0 - fx) * (1.0 - fy)),
        (at(x + 1.0, y), fx * (1.0 - fy)),
        (at(x, y + 1.0), (1.0 - fx) * fy),
        (at(x + 1.0, y + 1.0), fx * fy),
    ];
    std::array::from_fn(|k| {
        corners
            .iter()
            .map(|(c, w)| f32::from(c.to_array()[k]) * w)
            .sum()
    })
}
