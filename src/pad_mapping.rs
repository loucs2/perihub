//! コントローラーのボタン1個分の割り当てを選ぶ画面。選べる内容は公式ソフトと同じ。
//!
//! ここで変わるのは画面の内容だけで、機器には何も送らない。

use eframe::egui::{self, Align, Layout, Ui, vec2};

use crate::definition::{PadButton, Part};
use crate::pad_keys::{self, Key};
use crate::theme::{Theme, bold};
use crate::{value, widgets};

/// 画面で開いているページ。ボタンを選び直すと、今の割り当てのページに戻る。
#[derive(Clone, Copy, PartialEq)]
struct Page {
    part: Part,
    kind: u8,
    /// 複数のボタンを割り当てるか
    multiple: bool,
}

pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    offset: usize,
    buttons: &[PadButton],
    part: Option<Part>,
    data: &mut [u8],
    editable: bool,
) {
    let Some(index) = buttons.iter().position(|b| Some(b.part) == part) else {
        ui.label(theme.weak("絵のボタンか、まわりの名前を押すと、割り当てを変えられます。"));
        return;
    };
    let own = pad_keys::BUTTONS[index];
    let key = pad_keys::get(data, offset, index);
    let original = pad_keys::pad(own, &[]);

    ui.horizontal(|ui| {
        ui.label(bold(&buttons[index].name, 18.0));
        ui.label("→");
        let text = value::pad_key(buttons, index, &key);
        ui.label(bold(text, 18.0).color(theme.accent));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let enabled = editable && key != original && pad_keys::is_changeable(&key);
            if widgets::plain_button(ui, theme, "元の役割に戻す", enabled).clicked() {
                pad_keys::set(data, offset, index, original);
            }
        });
    });
    if !pad_keys::is_changeable(&key) {
        ui.label("このボタンには、このアプリで扱えない割り当て（マクロなど）が入っています。変えるときは公式ソフトを使ってください。");
        return;
    }

    // 下の方に置くと、画面の外に隠れて気づけない
    if value::is_automatic(&key) {
        ui.label(format!("注意：{}", value::RULES));
        ui.add_space(4.0);
    }

    let page_id = ui.scope_id().with("page");
    let current = Page {
        part: buttons[index].part,
        kind: key[pad_keys::KIND],
        multiple: key[pad_keys::KIND] == pad_keys::PAD && pad_keys::codes(&key).len() > 1,
    };
    let mut page = ui
        .data(|d| d.get_temp::<Page>(page_id))
        .filter(|p| p.part == current.part)
        .unwrap_or(current);
    ui.horizontal_wrapped(|ui| {
        for (kind, name) in [
            (pad_keys::PAD, "コントローラー"),
            (pad_keys::KEYBOARD, "キーボード"),
            (pad_keys::MOUSE, "マウス"),
            (pad_keys::MEDIA, "音楽・音量"),
        ] {
            if widgets::tab(ui, theme, name, page.kind == kind).clicked() {
                page.kind = kind;
            }
        }
    });

    let same_kind = key[pad_keys::KIND] == page.kind;
    let codes = if same_kind {
        pad_keys::codes(&key)
    } else {
        &[]
    };
    let chosen = match page.kind {
        pad_keys::KEYBOARD => keyboard(ui, theme, codes, editable),
        pad_keys::MOUSE => mouse(ui, theme, codes, editable),
        pad_keys::MEDIA => media(ui, theme, codes, editable),
        _ => pad(ui, theme, buttons, own, codes, &mut page.multiple, editable),
    };
    ui.data_mut(|d| d.insert_temp(page_id, page));

    let mut new = chosen.unwrap_or(key);
    new[pad_keys::TOGGLE] = key[pad_keys::TOGGLE];
    new[pad_keys::TURBO] = key[pad_keys::TURBO];

    ui.add_space(6.0);
    let mut on = new[pad_keys::TOGGLE] != 0;
    if switch_row(
        ui,
        theme,
        "押すたびにオン・オフ（継続トリガー）",
        on,
        editable,
    ) {
        on = !on;
        new[pad_keys::TOGGLE] = on.into();
    }
    ui.label(theme.weak("1回押すと押したままになり、もう1回押すと離れます。"));
    ui.horizontal(|ui| {
        ui.label("連射（ターボ）");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let turbo = &mut new[pad_keys::TURBO];
            let text = match *turbo {
                0 => "オフ".to_owned(),
                speed => format!("{speed}Hz"),
            };
            ui.add_sized([44.0, 20.0], egui::Label::new(bold(text, 14.0)));
            ui.spacing_mut().slider_width = (ui.available_width() - 8.0).clamp(80.0, 320.0);
            let slider = egui::Slider::new(turbo, 0..=pad_keys::TURBO_MAX)
                .show_value(false)
                .clamping(egui::SliderClamping::Never)
                .trailing_fill(true);
            ui.add_enabled(editable, slider);
        });
    });
    ui.label(theme.weak("押している間、1秒間にこの回数だけ自動で連打します。"));

    if new != key && pad_keys::is_valid(own, &new) {
        pad_keys::set(data, offset, index, new);
    }
}

/// 名前とスイッチ。押されたら `true` を返す。
fn switch_row(ui: &mut Ui, theme: &Theme, label: &str, on: bool, enabled: bool) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            widgets::switch(ui, theme, label, on, enabled).clicked()
        })
        .inner
    })
    .inner
}

fn pad(
    ui: &mut Ui,
    theme: &Theme,
    buttons: &[PadButton],
    own: u8,
    codes: &[u8],
    multiple: &mut bool,
    enabled: bool,
) -> Option<Key> {
    let mut chosen = None;
    let nothing = codes == [pad_keys::NOTHING];
    ui.horizontal_wrapped(|ui| {
        for (button, code) in buttons
            .iter()
            .zip(pad_keys::BUTTONS)
            .take(pad_keys::TARGETS)
        {
            // 元の役割のままなら、自分のボタンを選んだ状態に見せる
            let selected = codes.contains(&code) || (codes.is_empty() && code == own);
            let size = vec2(76.0, 36.0);
            let name = &button.name;
            if !widgets::option_box_sized(ui, theme, name, selected, enabled, size).clicked() {
                continue;
            }
            let mut list = if *multiple && !nothing {
                codes.to_vec()
            } else {
                Vec::new()
            };
            if list.contains(&code) {
                list.retain(|c| *c != code);
            } else {
                list.push(code);
                // 公式ソフトと同じく、4個目を選ぶと、最初に選んだものを外す
                if list.len() > pad_keys::MULTIPLE {
                    list.remove(0);
                }
            }
            chosen = Some(pad_keys::pad(own, &list));
        }
        let size = vec2(76.0, 36.0);
        if widgets::option_box_sized(ui, theme, "無効", nothing, enabled, size).clicked() {
            chosen = Some(pad_keys::pad(own, &[pad_keys::NOTHING]));
        }
    });
    let label = "複数のボタンを同時に押す（最大3個）";
    if switch_row(ui, theme, label, *multiple, enabled) {
        *multiple = !*multiple;
        if let (false, [first, _, ..]) = (*multiple, codes) {
            chosen = Some(pad_keys::pad(own, &[*first]));
        }
    }
    chosen
}

fn keyboard(ui: &mut Ui, theme: &Theme, codes: &[u8], enabled: bool) -> Option<Key> {
    let old = codes.first().copied().unwrap_or(0);
    let old_key = codes.get(1).copied();
    let (mut modifiers, mut code) = (old, old_key);
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("キー");
            let text = code.map_or("選んでください".to_owned(), value::key_name);
            egui::ComboBox::from_id_salt("key")
                .selected_text(text)
                .height(420.0)
                .show_ui(ui, |ui| {
                    for key in pad_keys::keyboard_keys() {
                        ui.selectable_value(&mut code, Some(key), value::key_name(key));
                    }
                });
            ui.label("一緒に押すキー（2つまで）");
            for (bit, name) in ["Ctrl", "Shift", "Alt", "Win"].into_iter().enumerate() {
                let mut on = modifiers & (1 << bit) != 0;
                let room = on || modifiers.count_ones() < 2;
                let check = egui::Checkbox::new(&mut on, name);
                if ui.add_enabled(room && code.is_some(), check).changed() {
                    modifiers ^= 1 << bit;
                }
            }
        });
    });
    ui.label(theme.weak("記号のキーは、キーボードの種類で文字が変わるため選べません。"));
    if (modifiers, code) == (old, old_key) {
        return None;
    }
    code.map(|code| pad_keys::keyboard(modifiers, code))
}

fn mouse(ui: &mut Ui, theme: &Theme, codes: &[u8], enabled: bool) -> Option<Key> {
    let buttons = value::PAD_MOUSE.iter().enumerate();
    let buttons = buttons.map(|(bit, name)| (*name, pad_keys::mouse(0, 1 << bit)));
    let wheel = [
        ("上スクロール", pad_keys::mouse(1, 0)),
        ("下スクロール", pad_keys::mouse(255, 0)),
    ];
    options(ui, theme, codes, buttons.chain(wheel), enabled)
}

fn media(ui: &mut Ui, theme: &Theme, codes: &[u8], enabled: bool) -> Option<Key> {
    let keys = value::PAD_MEDIA.iter().enumerate();
    let keys = keys.map(|(bit, name)| (*name, pad_keys::media(1 << bit)));
    options(ui, theme, codes, keys, enabled)
}

fn options<'a>(
    ui: &mut Ui,
    theme: &Theme,
    codes: &[u8],
    list: impl Iterator<Item = (&'a str, Key)>,
    enabled: bool,
) -> Option<Key> {
    let mut chosen = None;
    ui.horizontal_wrapped(|ui| {
        for (name, key) in list {
            let selected = codes == pad_keys::codes(&key);
            let size = vec2(124.0, 36.0);
            if widgets::option_box_sized(ui, theme, name, selected, enabled, size).clicked() {
                chosen = Some(key);
            }
        }
    });
    chosen
}
