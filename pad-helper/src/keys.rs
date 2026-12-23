//! ボタン1個分の割り当て。アプリ本体と補助プログラムの両方で使う。
//!
//! 番号と選べる範囲は、公式ソフト（GameSir Connect 1.14.5）のこの機種の画面に合わせている。

/// 割り当てを変えられるボタンの番号。設定データの中でも、この順に並べる。
///
/// A、B、X、Y、LB、LT、LSB、RB、RT、RSB、上、下、左、右、View、Menu、撮影、L4、R4
pub const BUTTONS: [u8; 19] = [
    1, 0, 3, 2, 4, 5, 6, 7, 8, 9, 14, 15, 12, 13, 10, 11, 45, 36, 37,
];
/// 先頭からこの数までが、割り当て先にも選べる（背面のL4とR4は選べない）
pub const TARGETS: usize = 17;
/// 何も起きないようにする番号
pub const NOTHING: u8 = 255;

/// 1個分のバイト数
pub const SIZE: usize = 8;
/// 種類、使う数、内容4つ、押すたびに切り替えるか、連射の速さ（Hz）
pub type Key = [u8; SIZE];

pub const KIND: usize = 0;
const COUNT: usize = 1;
const CODES: std::ops::Range<usize> = 2..6;
pub const TOGGLE: usize = 6;
pub const TURBO: usize = 7;

/// コントローラーのボタン。使う数が0なら、元の役割のまま。
pub const PAD: u8 = 1;
/// 一緒に押すキー（1つ目）と、キーの番号
pub const KEYBOARD: u8 = 2;
/// 3つ目がホイール、4つ目がボタン
pub const MOUSE: u8 = 3;
/// 4つ目が、音楽や音量のキー
pub const MEDIA: u8 = 4;
/// マクロが入っている。このアプリでは変えない。
pub const MACRO: u8 = 5;
/// 知らない形。このアプリでは変えない。
pub const UNKNOWN: u8 = 255;

pub const TURBO_MAX: u8 = 30;
/// 一度に割り当てられる数
pub const MULTIPLE: usize = 3;

pub const RAW_SIZE: usize = 21;
pub const MACRO_SIZE: usize = 16;

/// 内容だけを決める。切り替えと連射はオフ。
fn key(kind: u8, codes: &[u8]) -> Key {
    let mut key = [0; SIZE];
    key[KIND] = kind;
    key[COUNT] = codes.len() as u8;
    key[CODES][..codes.len()].copy_from_slice(codes);
    key
}

/// コントローラーのボタンを割り当てる。空か、自分自身だけなら、元の役割のままにする。
pub fn pad(own: u8, buttons: &[u8]) -> Key {
    key(PAD, if buttons == [own] { &[] } else { buttons })
}

/// `modifiers` は、下の桁から左のCtrl、Shift、Alt、Win、右のCtrl、Shift、Alt。
pub fn keyboard(modifiers: u8, code: u8) -> Key {
    key(KEYBOARD, &[modifiers, code])
}

pub fn mouse(wheel: u8, buttons: u8) -> Key {
    key(MOUSE, &[0, 0, wheel, buttons])
}

pub fn media(bit: u8) -> Key {
    key(MEDIA, &[0, 0, 0, bit])
}

/// 使っている内容
pub fn codes(key: &Key) -> &[u8] {
    &key[CODES][..usize::from(key[COUNT]).min(CODES.len())]
}

/// このアプリで変えてよい割り当てか。
pub fn is_changeable(key: &Key) -> bool {
    !matches!(key[KIND], MACRO | UNKNOWN)
}

/// 公式ソフトの部品から読んだ形を直す。ボタンの番号が合わなければ `None`。
pub fn from_raw(
    own: u8,
    raw: &[u8; RAW_SIZE],
    macro_step: Option<&[u8; MACRO_SIZE]>,
) -> Option<Key> {
    if raw[7] != own {
        return None;
    }
    let values = &raw[13..];
    let count = usize::from(raw[12]);
    let mut result = if macro_step.is_some_and(|m| m[6] != 0) {
        key(MACRO, &[])
    } else {
        match raw[11] {
            // 空きは、公式ソフトでも「無効」と出る
            0 => pad(own, &[NOTHING]),
            PAD if count <= CODES.len() => pad(own, &values[..count]),
            KEYBOARD => {
                let mut list = vec![values[0]];
                list.extend(values[1..].iter().filter(|v| **v != 0));
                if list.len() <= CODES.len() {
                    key(KEYBOARD, &list)
                } else {
                    key(UNKNOWN, &[])
                }
            }
            kind @ (MOUSE | MEDIA) => key(kind, &values[..4]),
            _ => key(UNKNOWN, &[]),
        }
    };
    result[TOGGLE] = raw[8];
    result[TURBO] = raw[10];
    Some(result)
}

/// 選べるキーの番号。キーボードの種類で文字が変わる記号のキーは入れていない。
pub fn keyboard_keys() -> impl Iterator<Item = u8> {
    (0x04..=0x2C)
        .chain(0x3A..=0x45)
        .chain(0x49..=0x57)
        .chain(0x59..=0x63)
}

/// 公式ソフトで選べる割り当てか。
pub fn is_valid(own: u8, key: &Key) -> bool {
    let used = codes(key);
    let distinct = |list: &[u8]| (1..list.len()).all(|i| !list[..i].contains(&list[i]));
    let content = match key[KIND] {
        PAD => {
            used == [NOTHING]
                || (used.len() <= MULTIPLE
                    && used != [own]
                    && distinct(used)
                    && used.iter().all(|c| BUTTONS[..TARGETS].contains(c)))
        }
        KEYBOARD => used.split_first().is_some_and(|(modifiers, keys)| {
            let pressed = modifiers.count_ones() as usize + keys.len();
            // 一番上の桁（右のWin）は、公式ソフトでは使わない
            modifiers & 0x80 == 0
                && (1..=MULTIPLE).contains(&pressed)
                && distinct(keys)
                && keys.iter().all(|k| keyboard_keys().any(|v| v == *k))
        }),
        MOUSE => match used {
            [0, 0, 1 | 255, 0] => true,
            [0, 0, 0, buttons] => buttons.count_ones() == 1 && *buttons < 0x20,
            _ => false,
        },
        MEDIA => matches!(used, [0, 0, 0, bit] if bit.count_ones() == 1),
        _ => false,
    };
    content
        && usize::from(key[COUNT]) == used.len()
        && key[CODES][used.len()..].iter().all(|v| *v == 0)
        && key[TOGGLE] <= 1
        && key[TURBO] <= TURBO_MAX
}

/// 設定データから、`index` 番目のボタンの割り当てを取り出す。
pub fn get(data: &[u8], offset: usize, index: usize) -> Key {
    let start = offset + index * SIZE;
    std::array::from_fn(|i| data[start + i])
}

pub fn set(data: &mut [u8], offset: usize, index: usize, key: Key) {
    let start = offset + index * SIZE;
    data[start..start + SIZE].copy_from_slice(&key);
}
