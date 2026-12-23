//! SCYROXのマウス2方式で共通の、設定データの並び。
//!
//! 機器から届く形は方式ごとに違うので、読み取ったあとにこの並びへそろえる。
//! 定義ファイルの offset は、ここの番号を指す。

use crate::definition::DPI_SIZE;

pub const LEVELS: usize = 5;

pub const PROFILE: usize = 0;
/// 使用中のDPIの段階（0から数える）
pub const LEVEL: usize = 1;
pub const COUNT: usize = 2;
/// 5段階分。1つは「縦横別々か、横2バイト、縦2バイト」
pub const DPI: usize = 3;
/// 0から順に 125、250、500、1000、2000、4000、8000 Hz
pub const RATE: usize = 28;
pub const LOD: usize = 29;
pub const PERFORMANCE: usize = 30;
pub const DEBOUNCE: usize = 31;
/// 10秒単位
pub const SLEEP: usize = 32;
pub const MOTION_SYNC: usize = 33;
/// 符号付き
pub const ANGLE: usize = 34;
pub const ANGLE_SNAP: usize = 35;
pub const RIPPLE: usize = 36;
/// 次の2つは、機器が対応していれば1
pub const RIPPLE_SUPPORTED: usize = 37;
pub const ANGLE_SUPPORTED: usize = 38;
/// 右、ホイール、戻る、進むの4つ分
pub const BUTTONS: usize = 39;
pub const BUTTON_COUNT: usize = 4;
/// センサーが3955なら1、3950なら0
pub const SENSOR_3955: usize = 43;
/// マウスの種類の番号
pub const MODEL: usize = 44;
pub const LEN: usize = 45;

/// このアプリで選べない役割
pub const OTHER_ROLE: u8 = 0xFE;
/// 10秒単位で表せないスリープ時間
pub const OTHER_SLEEP: u8 = 0xFF;

pub fn dpi(data: &[u8], level: usize) -> u16 {
    let i = DPI + level * DPI_SIZE;
    u16::from_le_bytes([data[i + 1], data[i + 2]])
}

pub fn is_split(data: &[u8], level: usize) -> bool {
    data[DPI + level * DPI_SIZE] != 0
}

pub fn set_dpi(data: &mut [u8], level: usize, x: u16, y: u16, split: bool) {
    let i = DPI + level * DPI_SIZE;
    let ([xl, xh], [yl, yh]) = (x.to_le_bytes(), y.to_le_bytes());
    data[i..i + DPI_SIZE].copy_from_slice(&[u8::from(split), xl, xh, yl, yh]);
}

/// `range` の中が変わったか
pub fn changed(old: &[u8], new: &[u8], range: std::ops::Range<usize>) -> bool {
    old[range.clone()] != new[range]
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let mut data = vec![0; LEN];
    data[LEVEL] = 1;
    data[COUNT] = 5;
    for (i, value) in [400, 800, 1600, 3200, 6400].into_iter().enumerate() {
        set_dpi(&mut data, i, value, value, false);
    }
    data[RATE] = 3;
    data[LOD] = 1;
    data[SLEEP] = 6;
    data[RIPPLE_SUPPORTED] = 1;
    data[ANGLE_SUPPORTED] = 1;
    data[BUTTONS..BUTTONS + BUTTON_COUNT].copy_from_slice(&[1, 2, 3, 4]);
    data
}
