//! ボタンの役割とクリック設定。選べる内容は公式ソフトと同じ。

use crate::definition::BUTTON_SIZE;

/// 役割を表す6バイト（種類1、値5）
pub type Role = [u8; 6];

const ROLE_SIZE: usize = BUTTON_SIZE - 1;

pub const LEFT_CLICK: Role = [0, 1, 0, 0, 0, 0];

/// 決まった役割
pub const FIXED_ROLES: [Role; 17] = [
    LEFT_CLICK,
    [0, 2, 0, 0, 0, 0],       // 右クリック
    [0, 4, 0, 0, 0, 0],       // 中クリック
    [0, 16, 0, 0, 0, 0],      // 進む
    [0, 8, 0, 0, 0, 0],       // 戻る
    [1, 1, 0, 0, 0, 0],       // 上スクロール
    [1, 0xFF, 0, 0, 0, 0],    // 下スクロール
    [9, 0xF1, 0, 0, 0, 0],    // DPI切り替え
    [0x20, 0xCD, 0, 0, 0, 0], // 再生・一時停止
    [0x20, 0xB5, 0, 0, 0, 0], // 次の曲
    [0x20, 0xB6, 0, 0, 0, 0], // 前の曲
    [0x20, 0xE2, 0, 0, 0, 0], // 消音
    [0x20, 0xE9, 0, 0, 0, 0], // 音量を上げる
    [0x20, 0xEA, 0, 0, 0, 0], // 音量を下げる
    [0x18, 0x96, 1, 0, 0, 0], // ブラウザー
    [0x18, 0x94, 1, 0, 0, 0], // エクスプローラー
    [0xFF, 0, 0, 0, 0, 0],    // 無効
];

const KEY: u8 = 2;
const FIXED_DPI: u8 = 12;

/// キーを割り当てる。`modifiers` は、下の桁から順にCtrl、Shift、Alt、Win。
pub fn key_role(modifiers: u8, code: u8) -> Role {
    [KEY, modifiers, code, 0, 0, 0]
}

/// キーの割り当てなら、一緒に押すキーとキー番号を返す。
pub fn as_key(role: Role) -> Option<(u8, u8)> {
    (role[0] == KEY).then_some((role[1], role[2]))
}

/// 公式ソフトと同じ範囲と刻みに直す。10〜30000で、10000までは10刻み、その上は50刻み。
pub fn round_dpi(dpi: u16) -> u16 {
    let step = dpi_step(dpi);
    (dpi.clamp(10, 30_000) + step / 2) / step * step
}

pub fn dpi_step(dpi: u16) -> u16 {
    if dpi > 10_000 { 50 } else { 10 }
}

pub fn dpi_role(dpi: u16) -> Role {
    let [low, high] = round_dpi(dpi).to_le_bytes();
    [FIXED_DPI, 0, low, high, low, high]
}

/// DPIの固定なら、その数字を返す。縦横で違うときは `None`。
pub fn as_dpi(role: Role) -> Option<u16> {
    let x = u16::from_le_bytes([role[2], role[3]]);
    (role[0] == FIXED_DPI && role[2..4] == role[4..6]).then_some(x)
}

/// 選べるキーの番号。キーボードの種類で文字が変わる記号のキーは入れていない。
pub fn keys() -> impl Iterator<Item = u8> {
    (0x04..=0x2C)
        .chain(0x3A..=0x57)
        .chain(0x59..=0x63)
        .chain([0x65])
        .chain(0xE0..=0xE7)
}

/// 公式ソフトで選べる役割か。
pub fn is_valid(role: Role) -> bool {
    FIXED_ROLES.contains(&role)
        || as_key(role).is_some_and(|(m, code)| {
            m < 16 && keys().any(|k| k == code) && role == key_role(m, code)
        })
        || as_dpi(role).is_some_and(|dpi| role == dpi_role(dpi))
}

pub fn role(data: &[u8], offset: usize, index: usize) -> Role {
    let start = offset + index * BUTTON_SIZE;
    std::array::from_fn(|i| data[start + i])
}

pub fn set_role(data: &mut [u8], offset: usize, index: usize, role: Role) {
    let start = offset + index * BUTTON_SIZE;
    data[start..start + ROLE_SIZE].copy_from_slice(&role);
}

/// クリック設定の位置
pub fn click_at(offset: usize, index: usize) -> usize {
    offset + index * BUTTON_SIZE + ROLE_SIZE
}

pub const GX_SAFE: u8 = 0xF0;
pub const GX_SPEED: u8 = 0xF1;
/// クリックのフィルターの標準値と最大値
pub const FILTER_DEFAULT: u8 = 8;
pub const FILTER_MAX: u8 = 25;

/// 左利きモードか（右ボタンが左クリックになっている状態）。
///
/// ボタンの並びは、先頭が左ボタン、次が右ボタン。
pub fn is_left_handed(data: &[u8], offset: usize) -> bool {
    role(data, offset, 1) == LEFT_CLICK && role(data, offset, 0) != LEFT_CLICK
}

/// 左右ボタンの役割を入れ替える。`with_click` なら、クリック設定も入れ替える。
pub fn set_left_handed(data: &mut [u8], offset: usize, on: bool, with_click: bool) {
    if is_left_handed(data, offset) == on {
        return;
    }
    let (left_click, other) = if on { (1, 0) } else { (0, 1) };
    let role = role(data, offset, left_click);
    set_role(data, offset, other, role);
    set_role(data, offset, left_click, LEFT_CLICK);
    if with_click {
        data.swap(click_at(offset, 0), click_at(offset, 1));
    }
}

/// 役割を変えられるボタンか。左右のうち、左クリックの側は変えられない。
pub fn is_assignable(data: &[u8], offset: usize, index: usize, role_editable: bool) -> bool {
    match index {
        0 => is_left_handed(data, offset),
        1 => !is_left_handed(data, offset),
        _ => role_editable,
    }
}
