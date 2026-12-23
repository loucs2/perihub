//! 設定データ（数字の並び）を、画面に出す値に直す部分。

use crate::button::Role;
use crate::definition::{BUTTON_SIZE, DPI_SIZE, Field, PadButton, UNREAD};
use crate::pad_keys;

/// 2バイトの値を取り出す。
pub fn word(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

/// 見るだけの項目（`Field::Value` と `Field::Text`）を、画面に出す文字に直す。
pub fn shown(data: &[u8], field: &Field) -> String {
    match field {
        Field::Value {
            offset,
            divide,
            unit,
            names,
            ..
        } => {
            let value = word(data, *offset);
            if value == UNREAD {
                return "読み取れませんでした".to_owned();
            }
            if names.is_empty() {
                return format!("{}{unit}", f64::from(value) / f64::from(*divide));
            }
            let found = names.iter().find(|n| n.value == value);
            found.map_or_else(
                || format!("名前がわからない種類（番号 {value:04X}）"),
                |n| n.label.clone(),
            )
        }
        Field::Text { offset, size } => String::from_utf8_lossy(&data[*offset..offset + size])
            .trim_end_matches('\0')
            .to_owned(),
        _ => String::new(),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct DpiLevel {
    pub x: u16,
    /// 縦方向の感度を別に設定しているときだけ `Some`
    pub y: Option<u16>,
    pub state: LevelState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LevelState {
    /// 今選ばれている
    Selected,
    /// DPIボタンで切り替えられる
    Available,
    /// 切り替えに使わない
    Unused,
}

pub fn dpi_levels(
    data: &[u8],
    count_offset: usize,
    selected_offset: usize,
    offset: usize,
    levels: usize,
) -> Vec<DpiLevel> {
    let selected = usize::from(data[selected_offset]);
    let active_count = usize::from(data[count_offset]);
    data[offset..offset + levels * DPI_SIZE]
        .chunks_exact(DPI_SIZE)
        .enumerate()
        .map(|(i, b)| DpiLevel {
            x: u16::from_le_bytes([b[1], b[2]]),
            y: (b[0] != 0).then(|| u16::from_le_bytes([b[3], b[4]])),
            state: if i >= active_count {
                LevelState::Unused
            } else if i == selected {
                LevelState::Selected
            } else {
                LevelState::Available
            },
        })
        .collect()
}

#[derive(Debug, PartialEq, Eq)]
pub struct Button {
    pub action: String,
    pub click: String,
}

pub fn button(data: &[u8], offset: usize, index: usize) -> Button {
    let start = offset + index * BUTTON_SIZE;
    let b = &data[start..start + BUTTON_SIZE];
    Button {
        action: action(b[0], &b[1..6]),
        click: click(b[6]),
    }
}

pub fn click(value: u8) -> String {
    match value {
        0xF0 => "GX Safe".to_owned(),
        0xF1 => "GX Speed".to_owned(),
        0..=25 => format!("フィルター {value}"),
        _ => unknown(value),
    }
}

pub fn role_name(role: Role) -> String {
    action(role[0], &role[1..])
}

fn action(kind: u8, v: &[u8]) -> String {
    let text = match (kind, v[0]) {
        (0, 1) => "左クリック",
        (0, 2) => "右クリック",
        (0, 4) => "中クリック",
        (0, 8) => "戻る",
        (0, 16) => "進む",
        (1, 1) => "上スクロール",
        (1, 0xFF) => "下スクロール",
        (2, modifiers) => return key_combo(modifiers, v[1]),
        (9, _) => "DPI切り替え",
        (12, _) => {
            let x = u16::from_le_bytes([v[1], v[2]]);
            let y = u16::from_le_bytes([v[3], v[4]]);
            return if x == y {
                format!("DPIを{x}に固定")
            } else {
                format!("DPIを横{x}・縦{y}に固定")
            };
        }
        (32, 0xCD) => "再生・一時停止",
        (32, 0xB5) => "次の曲",
        (32, 0xB6) => "前の曲",
        (32, 0xE2) => "消音",
        (32, 0xE9) => "音量を上げる",
        (32, 0xEA) => "音量を下げる",
        (0x18, 0x96) => "ブラウザー",
        (0x18, 0x94) => "エクスプローラー",
        (0xFF, _) => "無効",
        _ => return format!("不明（{kind:02X} {:02X}）", v[0]),
    };
    text.to_owned()
}

/// 色相の最大値
pub const HUE_MAX: u16 = 360;

/// 色相（度）、彩度（%）、明るさ（%）
pub fn color(data: &[u8], offset: usize) -> (u16, u8, u8) {
    let hue = u16::from_le_bytes([data[offset], data[offset + 1]]);
    (hue, data[offset + 2], data[offset + 3])
}

/// マウスのボタン。桁の順に並べる（USBの規格で決まっている）。
pub const PAD_MOUSE: [&str; 5] = ["左クリック", "右クリック", "中クリック", "戻る", "進む"];
/// 音楽や音量のキー。桁の順に並べる。
pub const PAD_MEDIA: [&str; 8] = [
    "消音",
    "音量を下げる",
    "音量を上げる",
    "マイクの消音",
    "再生・一時停止",
    "前の曲",
    "停止",
    "次の曲",
];

/// 割り当てた内容の名前。`names` はボタンの名前。
pub fn pad_target(names: &[PadButton], index: usize, key: &pad_keys::Key) -> String {
    let bits = |bits: u8, names: &[&str]| {
        let list = names.iter().enumerate();
        let list = list.filter(|(i, _)| bits & (1 << i) != 0);
        list.map(|(_, name)| *name).collect::<Vec<_>>().join(" + ")
    };
    let button = |code: &u8| match pad_keys::BUTTONS.iter().position(|b| b == code) {
        Some(i) => names[i].name.clone(),
        None => unknown(*code),
    };
    match (key[pad_keys::KIND], pad_keys::codes(key)) {
        // 背面のボタンには、元の役割がない
        (pad_keys::PAD, []) if index >= pad_keys::TARGETS => "未設定".to_owned(),
        (pad_keys::PAD, []) => "元のまま".to_owned(),
        (pad_keys::PAD, [pad_keys::NOTHING]) => "無効".to_owned(),
        (pad_keys::PAD, codes) => codes.iter().map(button).collect::<Vec<_>>().join(" + "),
        (pad_keys::KEYBOARD, [modifiers, keys @ ..]) => {
            let mut list = Vec::new();
            if *modifiers != 0 || keys.is_empty() {
                list.push(key_combo(*modifiers, 0));
            }
            list.extend(keys.iter().map(|k| key_name(*k)));
            list.join("+")
        }
        (pad_keys::MOUSE, [_, _, wheel, buttons]) => match wheel {
            1 => "上スクロール".to_owned(),
            255 => "下スクロール".to_owned(),
            _ => bits(*buttons, &PAD_MOUSE),
        },
        (pad_keys::MEDIA, [_, _, _, keys]) => bits(*keys, &PAD_MEDIA),
        (pad_keys::MACRO, _) => "マクロ".to_owned(),
        _ => "不明".to_owned(),
    }
}

/// ゲームや大会のルールで、禁止されていることがある機能についての注意
pub const RULES: &str = "オンラインゲームや大会では、連射、押したままにする機能、1つのボタンでの同時押しが禁止のことがあります。違反すると、利用停止などになるおそれがあります。使う前に、そのゲームのルールを確かめてください。";

/// 1回の操作で、何度も押す・押し続ける・いくつも押す割り当てか
pub fn is_automatic(key: &pad_keys::Key) -> bool {
    key[pad_keys::TOGGLE] != 0 || key[pad_keys::TURBO] != 0 || pad_keys::codes(key).len() > 1
}

/// 切り替えと連射も含めた、割り当ての説明
pub fn pad_key(names: &[PadButton], index: usize, key: &pad_keys::Key) -> String {
    let mut text = pad_target(names, index, key);
    if key[pad_keys::TOGGLE] != 0 {
        text += "・押すたびにオン/オフ";
    }
    if key[pad_keys::TURBO] != 0 {
        text += &format!("・連射{}Hz", key[pad_keys::TURBO]);
    }
    text
}

/// 知らない値は推測せず、そのまま見せる。
pub fn unknown(value: u8) -> String {
    format!("不明（{value:02X}）")
}

/// 候補にない値を、定義に書かれた表し方で見せる。なければ、そのままの値を見せる。
pub fn other(template: Option<&str>, value: u8) -> String {
    match template {
        Some(text) if value != 0xFF => text.replace("{}", &value.to_string()),
        _ => unknown(value),
    }
}

/// キーの番号はUSBの規格（HID Usage Tables）で決まっている。
pub fn key_name(code: u8) -> String {
    let name = match code {
        0x04..=0x1D => return char::from(b'A' + code - 0x04).to_string(),
        0x1E..=0x26 => return char::from(b'1' + code - 0x1E).to_string(),
        0x3A..=0x45 => return format!("F{}", code - 0x3A + 1),
        0x59..=0x61 => return format!("テンキー{}", code - 0x59 + 1),
        0x27 => "0",
        0x28 => "Enter",
        0x29 => "Esc",
        0x2A => "Backspace",
        0x2B => "Tab",
        0x2C => "Space",
        0x46 => "PrintScreen",
        0x47 => "ScrollLock",
        0x48 => "Pause",
        0x49 => "Insert",
        0x4A => "Home",
        0x4B => "PageUp",
        0x4C => "Delete",
        0x4D => "End",
        0x4E => "PageDown",
        0x4F => "→",
        0x50 => "←",
        0x51 => "↓",
        0x52 => "↑",
        0x53 => "NumLock",
        0x54 => "テンキー/",
        0x55 => "テンキー*",
        0x56 => "テンキー-",
        0x57 => "テンキー+",
        0x62 => "テンキー0",
        0x63 => "テンキー.",
        0x65 => "メニュー",
        0xE0 => "左Ctrl",
        0xE1 => "左Shift",
        0xE2 => "左Alt",
        0xE3 => "左Win",
        0xE4 => "右Ctrl",
        0xE5 => "右Shift",
        0xE6 => "右Alt",
        0xE7 => "右Win",
        _ => return format!("キー番号{code:02X}"),
    };
    name.to_owned()
}

/// 一緒に押すキーと合わせた名前
fn key_combo(modifiers: u8, code: u8) -> String {
    const MODIFIERS: [&str; 8] = [
        "Ctrl", "Shift", "Alt", "Win", "右Ctrl", "右Shift", "右Alt", "右Win",
    ];
    let mut keys: Vec<String> = (0..8)
        .filter(|bit| modifiers & (1 << bit) != 0)
        .map(|bit| MODIFIERS[bit].to_owned())
        .collect();
    if code != 0 {
        keys.push(key_name(code));
    }
    if keys.is_empty() {
        "キーなし".to_owned()
    } else {
        keys.join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::ValueName;
    use crate::definition::{Field, load_all};
    use crate::{button, edit, op1};

    #[test]
    fn reads_dpi_levels() {
        let levels = dpi_levels(&op1::sample(), 30, 29, 51, 4);
        let values: Vec<_> = levels.iter().map(|l| (l.x, l.y, l.state)).collect();
        assert_eq!(
            values,
            [
                (800, None, LevelState::Selected),
                (400, Some(1600), LevelState::Available),
                (3200, None, LevelState::Available),
                (6400, None, LevelState::Unused),
            ]
        );
    }

    #[test]
    fn reads_buttons() {
        let data = op1::sample();
        let actions: Vec<_> = (0..8).map(|i| super::button(&data, 71, i).action).collect();
        assert_eq!(
            actions,
            [
                "左クリック",
                "右クリック",
                "中クリック",
                "進む",
                "Ctrl+C",
                "DPI切り替え",
                "上スクロール",
                "無効"
            ]
        );
        assert_eq!(super::button(&data, 71, 0).click, "GX Speed");
        assert_eq!(super::button(&data, 71, 1).click, "GX Safe");
        assert_eq!(super::button(&data, 71, 2).click, "フィルター 8");
    }

    /// 実機のデータを読んだ結果が、同じときの公式ソフトの表示と一致すること。
    #[test]
    fn reads_real_data_with_definition() {
        let definition = &load_all()[0];
        let data = op1::REAL_DATA;
        assert_eq!(definition.required_len(), data.len());
        let mut checked = 0;
        for setting in definition.settings() {
            match &setting.field {
                Field::Buttons {
                    offset, buttons, ..
                } => {
                    let shown: Vec<_> = buttons
                        .iter()
                        .enumerate()
                        .map(|(i, b)| (b.name.as_str(), super::button(&data, *offset, i)))
                        .collect();
                    let actions: Vec<_> =
                        shown.iter().map(|(n, b)| (*n, b.action.as_str())).collect();
                    assert_eq!(
                        actions,
                        [
                            ("左ボタン", "左クリック"),
                            ("右ボタン", "右クリック"),
                            ("ホイールボタン", "中クリック"),
                            ("サイドボタン（前）", "進む"),
                            ("サイドボタン（後）", "戻る"),
                            ("DPIボタン", "DPI切り替え"),
                            ("ホイール上回転", "上スクロール"),
                            ("ホイール下回転", "下スクロール"),
                        ]
                    );
                    assert!(shown.iter().all(|(_, b)| b.click == "フィルター 8"));
                    checked += 1;
                }
                Field::DpiLevels {
                    count_offset,
                    selected_offset,
                    offset,
                    levels,
                    ..
                } => {
                    let found =
                        dpi_levels(&data, *count_offset, *selected_offset, *offset, *levels);
                    let x: Vec<_> = found.iter().map(|l| l.x).collect();
                    assert_eq!(x, [400, 800, 1600, 3200]);
                    // 公式ソフトでも DPI 2 が選ばれていた
                    let selected = found.iter().position(|l| l.state == LevelState::Selected);
                    assert_eq!(selected, Some(1));
                    checked += 1;
                }
                Field::Choice {
                    offset, options, ..
                } => {
                    let current = options.iter().find(|o| o.value == data[*offset]).unwrap();
                    let expected = match setting.label.as_str() {
                        "ポーリングレート" => "2000 Hz",
                        "リフトオフ距離" => "1.0 mm",
                        other => panic!("確認していない項目：{other}"),
                    };
                    assert_eq!(current.label, expected);
                    checked += 1;
                }
                Field::Number { offset, .. } => {
                    assert_eq!(data[*offset], 0);
                    checked += 1;
                }
                Field::Toggle {
                    offset,
                    mask,
                    inverted,
                    ..
                } => {
                    let on = ["Slamclickフィルター", "センサー最大fps固定"];
                    assert_eq!(
                        edit::is_on(&data, *offset, *mask, *inverted),
                        on.contains(&setting.label.as_str()),
                        "{}",
                        setting.label
                    );
                    checked += 1;
                }
                Field::Range(_)
                | Field::PadButtons { .. }
                | Field::Color { .. }
                | Field::Level { .. }
                | Field::Value { .. }
                | Field::Text { .. }
                | Field::KeyTest {} => {
                    panic!("OP1にはない項目")
                }
                Field::Keys { .. } => panic!("マウスにはない項目"),
            }
        }
        assert_eq!(checked, definition.settings().count());
    }

    #[test]
    fn view_only_values_are_readable() {
        let names = vec![ValueName {
            value: 2,
            label: "X2".to_owned(),
        }];
        let field = |divide, unit: &str, names| Field::Value {
            offset: 1,
            divide,
            unit: unit.to_owned(),
            names,
            optional: false,
            options: Vec::new(),
            range: None,
            same: None,
            blocks: None,
        };
        let data = |value: u16| [&[9], &value.to_le_bytes()[..]].concat();
        let hz = field(1, " Hz", Vec::new());
        assert_eq!(shown(&data(8000), &hz), "8000 Hz");
        assert_eq!(shown(&data(UNREAD), &hz), "読み取れませんでした");
        let mm = field(1000, " mm", Vec::new());
        assert_eq!(shown(&data(1250), &mm), "1.25 mm");
        assert_eq!(shown(&data(100), &mm), "0.1 mm");
        let model = field(1, "", names);
        assert_eq!(shown(&data(2), &model), "X2");
        assert!(shown(&data(0x1003), &model).contains("1003"));
        let text = Field::Text { offset: 1, size: 4 };
        assert_eq!(shown(b"_G703", &text), "G703");
        assert_eq!(shown(b"_G5\0\0", &text), "G5");
    }

    #[test]
    fn every_selectable_role_and_key_has_a_name() {
        let names = button::FIXED_ROLES.map(role_name);
        assert!(names.iter().all(|n| !n.starts_with("不明")), "{names:?}");
        assert!(button::FIXED_ROLES.into_iter().all(button::is_valid));
        for key in button::keys() {
            assert!(!key_name(key).starts_with("キー番号"), "{key:02X}");
        }
        assert_eq!(role_name(button::key_role(0b0011, 0x06)), "Ctrl+Shift+C");
        assert_eq!(role_name(button::dpi_role(800)), "DPIを800に固定");
    }

    #[test]
    fn pad_assignments_have_names() {
        let definitions = load_all();
        let names = definitions
            .iter()
            .flat_map(|d| d.settings())
            .find_map(|s| match &s.field {
                Field::PadButtons { buttons, .. } => Some(buttons),
                _ => None,
            })
            .unwrap();
        let l4 = pad_keys::TARGETS;
        let mut fast = pad_keys::pad(36, &[1, 4]);
        fast[pad_keys::TOGGLE] = 1;
        fast[pad_keys::TURBO] = 10;
        for (index, key, expected) in [
            (0, pad_keys::pad(1, &[1]), "元のまま"),
            (l4, pad_keys::pad(36, &[]), "未設定"),
            (l4, pad_keys::pad(36, &[255]), "無効"),
            (l4, fast, "A + LB・押すたびにオン/オフ・連射10Hz"),
            (l4, pad_keys::keyboard(0b11, 6), "Ctrl+Shift+C"),
            (l4, pad_keys::keyboard(0, 0x2C), "Space"),
            (l4, pad_keys::mouse(0, 0x08), "戻る"),
            (l4, pad_keys::mouse(255, 0), "下スクロール"),
            (l4, pad_keys::media(4), "音量を上げる"),
        ] {
            assert!(
                pad_keys::is_valid(pad_keys::BUTTONS[index], &key),
                "{expected}"
            );
            assert_eq!(pad_key(names, index, &key), expected);
        }
        for key in pad_keys::keyboard_keys() {
            assert!(!key_name(key).starts_with("キー番号"), "{key:02X}");
        }
    }

    #[test]
    fn unknown_values_are_not_guessed() {
        assert_eq!(click(0x80), "不明（80）");
        assert_eq!(action(0, 3u8.to_le_bytes().as_slice()), "不明（00 03）");
    }
}
