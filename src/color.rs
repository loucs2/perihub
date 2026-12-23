//! 機種ごとに違う色のデータの形を、色相・鮮やかさ・明るさに直す部分。

use serde::Deserialize;

use crate::value;

/// 色相（度）、鮮やかさ（%）、明るさ（%）
pub type Hsv = (u16, u8, u8);

/// データの中での色の持ち方
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// 色相（0〜360、2バイト）、鮮やかさ（1〜100）、明るさ（0〜100）
    #[default]
    Percent,
    /// 色相と鮮やかさ（どちらも0〜255）。明るさは別の項目にある。
    HueSaturation,
    /// 赤、緑、青（0〜255）
    Rgb,
}

/// 公式ツール（Bibimbap）は、色相365度を255として計算している
const HUE_SCALE: f32 = 365.0;
/// 公式ツールで選べる、色相の一番大きな値
const HUE_LAST: u8 = 251;

/// 0〜255の値を%で表す。
pub fn percent(value: u8) -> u8 {
    (f32::from(value) / 2.55).round() as u8
}

/// %を0〜255の値にする。
pub fn from_percent(percent: u8) -> u8 {
    (f32::from(percent.min(100)) * 2.55).round() as u8
}

impl Format {
    pub fn size(self) -> usize {
        match self {
            Format::Percent => 4,
            Format::HueSaturation => 2,
            Format::Rgb => 3,
        }
    }

    pub fn hue_max(self) -> u16 {
        match self {
            Format::HueSaturation => 359,
            _ => value::HUE_MAX,
        }
    }

    pub fn saturation_min(self) -> u8 {
        u8::from(self == Format::Percent)
    }

    pub fn has_brightness(self) -> bool {
        self != Format::HueSaturation
    }

    pub fn read(self, data: &[u8], offset: usize) -> Hsv {
        let at = &data[offset..offset + self.size()];
        match self {
            Format::Percent => value::color(data, offset),
            Format::HueSaturation => {
                let hue = f32::from(at[0]) / 255.0 * HUE_SCALE;
                (hue.round() as u16, percent(at[1]), 100)
            }
            Format::Rgb => {
                let [r, g, b] = [at[0], at[1], at[2]].map(f32::from);
                let max = r.max(g).max(b);
                let range = max - r.min(g).min(b);
                let hue = if range == 0.0 {
                    0.0
                } else if max == r {
                    ((g - b) / range).rem_euclid(6.0)
                } else if max == g {
                    (b - r) / range + 2.0
                } else {
                    (r - g) / range + 4.0
                };
                let saturation = if max == 0.0 { 0.0 } else { range / max };
                (
                    (hue * 60.0).round() as u16,
                    (saturation * 100.0).round() as u8,
                    percent(max as u8),
                )
            }
        }
    }

    pub fn write(self, data: &mut [u8], offset: usize, (hue, saturation, brightness): Hsv) {
        let at = &mut data[offset..offset + self.size()];
        match self {
            Format::Percent => {
                at[..2].copy_from_slice(&hue.to_le_bytes());
                (at[2], at[3]) = (saturation, brightness);
            }
            Format::HueSaturation => {
                at[0] = (f32::from(hue) / HUE_SCALE * 255.0).round() as u8;
                at[1] = from_percent(saturation);
            }
            Format::Rgb => {
                let value = f32::from(brightness) * 2.55;
                let depth = value * f32::from(saturation) / 100.0;
                // 赤、緑、青は、色相の輪の上で120度ずつ離れている
                for (byte, start) in at.iter_mut().zip([5.0, 3.0, 1.0]) {
                    let k = (start + f32::from(hue) / 60.0) % 6.0;
                    *byte = (value - depth * k.min(4.0 - k).clamp(0.0, 1.0)).round() as u8;
                }
            }
        }
    }

    /// 公式ツールで選べる色か。
    pub fn is_valid(self, data: &[u8], offset: usize) -> bool {
        match self {
            Format::Percent => {
                let (hue, saturation, brightness) = self.read(data, offset);
                hue <= value::HUE_MAX && (1..=100).contains(&saturation) && brightness <= 100
            }
            Format::HueSaturation => data[offset] <= HUE_LAST,
            Format::Rgb => true,
        }
    }

    pub fn text(self, data: &[u8], offset: usize) -> String {
        let (hue, saturation, brightness) = self.read(data, offset);
        let mut text = format!("色相{hue}度・鮮やかさ{saturation}%");
        if self.has_brightness() {
            text += &format!("・明るさ{brightness}%");
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percent_survives_round_trip() {
        for p in 0..=100 {
            assert_eq!(percent(from_percent(p)), p);
        }
        assert_eq!((from_percent(0), from_percent(100)), (0, 255));
    }

    #[test]
    fn hue_matches_official_tool() {
        let format = Format::HueSaturation;
        let mut data = [0; 2];
        for hue in 0..=format.hue_max() {
            format.write(&mut data, 0, (hue, 100, 100));
            assert!(format.is_valid(&data, 0), "{hue}");
        }
        assert_eq!(data, [251, 255]);
        // 読んで書き直しても、同じ値のままになること
        for byte in 0..=HUE_LAST {
            let hsv = format.read(&[byte, 128], 0);
            format.write(&mut data, 0, hsv);
            assert_eq!(data, [byte, 128]);
        }
        assert!(!format.is_valid(&[252, 0], 0));
    }

    #[test]
    fn rgb_is_converted() {
        for (rgb, hsv) in [
            ([255, 0, 0], (0, 100, 100)),
            ([0, 255, 0], (120, 100, 100)),
            ([0, 0, 255], (240, 100, 100)),
            ([255, 0, 255], (300, 100, 100)),
            ([255, 255, 255], (0, 0, 100)),
            ([0, 0, 0], (0, 0, 0)),
        ] {
            assert_eq!(Format::Rgb.read(&rgb, 0), hsv);
            let mut data = [9; 3];
            Format::Rgb.write(&mut data, 0, hsv);
            assert_eq!(data, rgb);
        }
        // 公式の初期値
        assert_eq!(Format::Rgb.read(&[150, 150, 150], 0), (0, 0, 59));
        assert_eq!(Format::Rgb.read(&[50, 50, 0], 0), (60, 100, 20));
    }
}
