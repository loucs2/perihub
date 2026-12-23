//! アプリのアイコン。絵はここで計算して作る。
//!
//! `assets/icon.ico` も同じ絵で、`cargo test make_icon -- --ignored` で作り直せる。

use eframe::egui::IconData;

const BACK: [u8; 3] = [0x1C, 0x1D, 0x21];
const EDGE: [u8; 3] = [0x1F, 0x5E, 0x58];
const TEAL: [u8; 3] = [0x2D, 0xD4, 0xBF];
const DARK: [u8; 3] = [0x08, 0x2F, 0x2B];
const WHITE: [u8; 3] = [0xF2, 0xF3, 0xF5];

/// 角の丸い四角の内側か。
fn inside(p: [f32; 2], [left, top, right, bottom]: [f32; 4], radius: f32) -> bool {
    let distance = |v: f32, low: f32, high: f32| (low + radius - v).max(v - high + radius).max(0.0);
    let (x, y) = (distance(p[0], left, right), distance(p[1], top, bottom));
    x * x + y * y <= radius * radius
}

/// 64×64の座標での色。マウスの下半分に、設定のつまみを2本描く。
fn color(p: [f32; 2]) -> Option<[u8; 3]> {
    if !inside(p, [1.0, 1.0, 63.0, 63.0], 15.0) {
        return None;
    }
    if !inside(p, [2.5, 2.5, 61.5, 61.5], 13.5) {
        return Some(EDGE);
    }
    if !inside(p, [16.0, 7.0, 48.0, 57.0], 16.0) {
        return Some(BACK);
    }
    let shapes: [([f32; 4], f32, [u8; 3]); 8] = [
        ([29.5, 12.5, 34.5, 22.5], 2.5, WHITE),
        ([27.5, 10.5, 36.5, 24.5], 4.5, DARK),
        ([31.0, 7.0, 33.0, 28.0], 0.0, DARK),
        ([16.0, 27.0, 48.0, 29.0], 0.0, DARK),
        ([22.0, 33.5, 30.0, 41.5], 4.0, WHITE),
        ([34.0, 43.0, 42.0, 51.0], 4.0, WHITE),
        ([22.0, 36.0, 42.0, 39.0], 1.5, DARK),
        ([22.0, 45.5, 42.0, 48.5], 1.5, DARK),
    ];
    let found = shapes.iter().find(|(area, r, _)| inside(p, *area, *r));
    Some(found.map_or(TEAL, |(_, _, color)| *color))
}

/// 1辺が `size` の絵（RGBA）。ふちがなめらかになるよう、1点を16か所で調べる。
fn render(size: u32) -> Vec<u8> {
    const N: u32 = 4;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let (mut sum, mut count) = ([0u32; 3], 0);
            for i in 0..N * N {
                let at =
                    |v: u32, i: u32| (v as f32 + (i as f32 + 0.5) / N as f32) * 64.0 / size as f32;
                if let Some(c) = color([at(x, i % N), at(y, i / N)]) {
                    count += 1;
                    for (s, c) in sum.iter_mut().zip(c) {
                        *s += u32::from(c);
                    }
                }
            }
            pixels.extend(sum.map(|s| (s / count.max(1)) as u8));
            pixels.push((count * 255 / (N * N)) as u8);
        }
    }
    pixels
}

/// 画面左上とタスクバーに出すアイコン
pub fn window() -> IconData {
    const SIZE: u32 = 64;
    IconData {
        rgba: render(SIZE),
        width: SIZE,
        height: SIZE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATH: &str = "assets/icon.ico";

    /// Windowsのアイコンファイルの形にする。
    fn ico() -> Vec<u8> {
        const SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
        let mut head = vec![0, 0, 1, 0, SIZES.len() as u8, 0];
        let mut body: Vec<u8> = Vec::new();
        for size in SIZES {
            let mut image = Vec::new();
            for v in [40, size, size * 2] {
                image.extend(v.to_le_bytes());
            }
            image.extend([1, 0, 32, 0]);
            image.extend([0; 24]);
            // 下の行から、青・緑・赤・透明度の順に並べる
            for row in render(size).chunks_exact((size * 4) as usize).rev() {
                for p in row.chunks_exact(4) {
                    image.extend([p[2], p[1], p[0], p[3]]);
                }
            }
            image.extend(vec![0; (size.div_ceil(32) * 4 * size) as usize]);

            // 256は0と書く決まり
            head.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
            head.extend((image.len() as u32).to_le_bytes());
            head.extend((6 + 16 * SIZES.len() as u32 + body.len() as u32).to_le_bytes());
            body.extend(image);
        }
        [head, body].concat()
    }

    #[test]
    #[ignore = "アイコンの絵を変えたときだけ使う"]
    fn make_icon() {
        std::fs::create_dir_all("assets").unwrap();
        std::fs::write(PATH, ico()).unwrap();
    }

    #[test]
    fn file_matches_the_picture() {
        assert!(
            std::fs::read(PATH).unwrap() == ico(),
            "make_icon で作り直すこと"
        );
    }
}
