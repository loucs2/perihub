//! キーボードの絵でキーを選び、選んだキーの反応をまとめて変える画面。

use std::collections::BTreeSet;

use eframe::egui::{
    self, Align2, FontId, Layout, Rect, Role, Sense, Slider, SliderClamping, Stroke, StrokeKind,
    Ui, WidgetInfo, pos2, vec2,
};

use crate::definition::Key;
use crate::edit::on_off;
use crate::keyboard::{self, FIXED, Limits, Param, RAPID};
use crate::theme::{Theme, bold_font};
use crate::widgets;

/// キーの絵と、選んだキーの設定を出す。
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    keys: &[Key],
    data: &mut [u8],
    selected: &mut BTreeSet<usize>,
    editable: bool,
    limits: Option<Limits>,
) {
    picture(ui, theme, keys, data, selected);
    ui.horizontal_wrapped(|ui| {
        if widgets::plain_button(ui, theme, "全部選ぶ", true).clicked() {
            selected.extend(
                keys.iter()
                    .map(|k| k.index)
                    .filter(|k| keyboard::is_editable(data, *k)),
            );
        }
        if widgets::plain_button(ui, theme, "WASDを選ぶ", true).clicked() {
            selected.clear();
            selected.extend(
                keys.iter()
                    .filter(|k| ["W", "A", "S", "D"].contains(&k.name.as_str()))
                    .map(|k| k.index)
                    .filter(|k| keyboard::is_editable(data, *k)),
            );
        }
        if widgets::plain_button(ui, theme, "選択を外す", !selected.is_empty()).clicked() {
            selected.clear();
        }
        ui.label(theme.weak(format!("{}個のキーを選択中", selected.len())));
    });

    if let Some(limits) = limits.filter(|_| !editable) {
        ui.separator();
        table(ui, theme, keys, data, selected, limits);
        return;
    }

    // 並びをキーボードの絵とそろえる
    let chosen: Vec<usize> = keys
        .iter()
        .map(|k| k.index)
        .filter(|k| selected.contains(k))
        .collect();
    let Some(first) = chosen.first().copied() else {
        ui.label("キーを選ぶと、ここで反応の深さやラピッドトリガーを変えられます。");
        return;
    };
    ui.separator();
    settings(ui, theme, data, &chosen, first, editable, limits);
    if let Some(limits) = limits {
        ui.label(theme.weak(limits_text(limits)));
    }
}

fn limits_text(limits: Limits) -> String {
    let text = |value: u16| {
        let text = format!("{}.{:03}", value / 1000, value % 1000);
        // 0.01 mmより細かくないときは、2桁で出す
        text.strip_suffix('0').unwrap_or(&text).to_owned()
    };
    format!(
        "このキーボードで選べる範囲：アクチュエーションポイント {}〜{} mm、ラピッドトリガー {}〜{} mm（{} mm刻み）",
        text(limits.min),
        text(limits.max),
        text(limits.step),
        text(limits.rapid_max),
        text(limits.step),
    )
}

/// 見るだけの機種で、選んだキーの値を表にして出す。
fn table(
    ui: &mut Ui,
    theme: &Theme,
    keys: &[Key],
    data: &[u8],
    selected: &BTreeSet<usize>,
    limits: Limits,
) {
    let chosen: Vec<_> = keys
        .iter()
        .filter(|k| selected.contains(&k.index))
        .collect();
    if chosen.is_empty() {
        ui.label("キーを選ぶと、ここにアクチュエーションポイントとラピッドトリガーの値が出ます。");
    } else {
        egui::Grid::new("key_values")
            .spacing(vec2(28.0, 8.0))
            .show(ui, |ui| {
                for title in [
                    "キー",
                    "アクチュエーションポイント",
                    "ラピッドトリガー",
                    "押すときの距離",
                    "戻すときの距離",
                ] {
                    ui.label(theme.weak(title));
                }
                ui.end_row();
                for key in chosen {
                    let get = |param| keyboard::get(data, param, key.index);
                    let rapid = get(Param::Mode) == RAPID;
                    ui.label(&key.name);
                    ui.label(keyboard::millimeters(get(Param::Depth)));
                    ui.label(on_off(rapid));
                    for param in [Param::Press, Param::Release] {
                        if rapid {
                            ui.label(keyboard::millimeters(get(param)));
                        } else {
                            ui.label(theme.weak("使わない"));
                        }
                    }
                    ui.end_row();
                }
            });
    }
    ui.label(theme.weak(limits_text(limits)));
}

fn settings(
    ui: &mut Ui,
    theme: &Theme,
    data: &mut [u8],
    chosen: &[usize],
    first: usize,
    editable: bool,
    limits: Option<Limits>,
) {
    let mode = keyboard::get(data, Param::Mode, first);
    let same_mode = chosen
        .iter()
        .all(|k| keyboard::get(data, Param::Mode, *k) == mode);
    ui.label("反応のしかた");
    ui.horizontal_wrapped(|ui| {
        for (value, text) in [(FIXED, "決まった深さ"), (RAPID, "ラピッドトリガー")] {
            let on = same_mode && mode == value;
            let size = vec2(150.0, 36.0);
            if widgets::option_box_sized(ui, theme, text, on, editable, size).clicked() {
                for key in chosen {
                    keyboard::set_mode(data, *key, value, limits);
                }
            }
        }
    });
    if !same_mode {
        ui.label(theme.weak("選んだキーの中に、反応のしかたが違うキーがあります。上のどちらかを選ぶと、そろえて変えられます。"));
        return;
    }
    // 切り替えた直後の値で出す
    let mode = keyboard::get(data, Param::Mode, first);
    let mut slider = |ui: &mut Ui, param, label: &str, help: &str| {
        distance(
            ui, theme, data, chosen, param, label, help, editable, limits,
        );
    };
    if mode == FIXED {
        ui.label(theme.weak("決めた深さまで押すとオン、そこから上に戻るとオフになります。"));
        slider(
            ui,
            Param::Depth,
            "反応する深さ",
            "小さいほど、浅く押しただけで反応します。",
        );
        return;
    }
    ui.label(theme.weak("キーの位置に関係なく、少し押すとオン、少し戻すとオフになります。"));
    slider(
        ui,
        Param::Start,
        "ラピッドトリガーが始まる深さ",
        "この深さまで押すと、下の距離での反応が始まります。",
    );
    slider(
        ui,
        Param::Press,
        "押すときの距離",
        "この距離だけ押し込むとオンになります。",
    );
    let separate = keyboard::has_flag(data, first, keyboard::SEPARATE);
    if separate {
        distance(
            ui,
            theme,
            data,
            chosen,
            Param::Release,
            "戻すときの距離",
            "この距離だけ戻すとオフになります。",
            editable,
            limits,
        );
    }
    if toggle(
        ui,
        theme,
        "押すと戻すを別々にする",
        "オフのときは、戻すときも同じ距離になります。",
        separate,
        editable,
    ) {
        for key in chosen {
            keyboard::set_separate(data, *key, !separate);
        }
    }
    // ここから下は、範囲を答える機種にはない機能
    if limits.is_some() {
        return;
    }
    let continuous = keyboard::has_flag(data, first, keyboard::CONTINUOUS);
    if toggle(
        ui,
        theme,
        "一番上に戻るまで続ける（Continuous RT）",
        "始まる深さより浅く戻しても、キーを離しきるまでラピッドトリガーを続けます。",
        continuous,
        editable,
    ) {
        for key in chosen {
            keyboard::set_continuous(data, *key, !continuous);
        }
    }
    let bottom = keyboard::bottom(data, first);
    if toggle(
        ui,
        theme,
        "底打ち保護",
        "一番下まで押したときの揺れで、勝手にオフになるのを防ぎます。",
        bottom.is_some(),
        editable,
    ) {
        let value = bottom.is_none().then_some(*keyboard::BOTTOM.start());
        for key in chosen {
            keyboard::set_bottom(data, *key, value);
        }
    }
    if let Some(value) = bottom {
        let mixed = chosen
            .iter()
            .any(|k| keyboard::bottom(data, *k) != Some(value));
        if let Some(value) = slider_row(
            ui,
            theme,
            "保護する範囲",
            value,
            &keyboard::BOTTOM,
            mixed,
            editable,
        ) {
            for key in chosen {
                keyboard::set_bottom(data, *key, Some(value));
            }
        }
    }
}

#[expect(clippy::too_many_arguments, reason = "画面の1行分の内容をそのまま渡す")]
fn distance(
    ui: &mut Ui,
    theme: &Theme,
    data: &mut [u8],
    chosen: &[usize],
    param: Param,
    label: &str,
    help: &str,
    editable: bool,
    limits: Option<Limits>,
) {
    let value = keyboard::get(data, param, chosen[0]);
    let mixed = chosen
        .iter()
        .any(|k| keyboard::get(data, param, *k) != value);
    let Some(range) = keyboard::range(data, param, chosen[0], limits) else {
        return;
    };
    if let Some(value) = slider_row(ui, theme, label, value, &range, mixed, editable) {
        for key in chosen {
            keyboard::set_distance(data, param, *key, value, limits);
        }
    }
    ui.label(theme.weak(help));
}

/// 0.01 mm単位の値を変える。変わったときだけ新しい値を返す。
fn slider_row(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    value: u16,
    range: &std::ops::RangeInclusive<u16>,
    mixed: bool,
    editable: bool,
) -> Option<u16> {
    let mut millimeters = f64::from(value) / 100.0;
    let (min, max) = (f64::from(*range.start()), f64::from(*range.end()));
    let changed = ui
        .horizontal(|ui| {
            ui.add_sized(
                [210.0, 20.0],
                egui::Label::new(label).halign(egui::Align::Min),
            );
            ui.spacing_mut().slider_width = 260.0;
            let slider = Slider::new(&mut millimeters, min / 100.0..=max / 100.0)
                .step_by(0.01)
                .fixed_decimals(2)
                .suffix(" mm")
                // 見ただけで値が変わらないようにする
                .clamping(SliderClamping::Edits)
                .update_while_editing(false);
            let changed = ui.add_enabled(editable, slider).changed();
            if mixed {
                ui.label(theme.weak("キーごとに違います"));
            }
            changed
        })
        .inner;
    let new = (millimeters * 100.0).round().clamp(min, max) as u16;
    (changed && new != value).then_some(new)
}

/// 押されたら `true` を返す。
fn toggle(ui: &mut Ui, theme: &Theme, label: &str, help: &str, on: bool, editable: bool) -> bool {
    let clicked = ui
        .horizontal(|ui| {
            ui.label(label);
            ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                let clicked = widgets::switch(ui, theme, label, on, editable).clicked();
                ui.label(theme.weak(on_off(on)));
                clicked
            })
            .inner
        })
        .inner;
    ui.label(theme.weak(help));
    clicked
}

fn picture(ui: &mut Ui, theme: &Theme, keys: &[Key], data: &[u8], selected: &mut BTreeSet<usize>) {
    let columns = keys.iter().map(|k| k.x + k.w).fold(1.0, f32::max);
    let rows = keys.iter().map(|k| k.y + k.h).fold(1.0, f32::max);
    let unit = (ui.available_width() / columns).min(52.0);
    let (area, _) = ui.allocate_exact_size(vec2(columns * unit, rows * unit), Sense::hover());

    for key in keys {
        let rect = Rect::from_min_size(
            pos2(area.left() + key.x * unit, area.top() + key.y * unit),
            vec2(key.w * unit, key.h * unit),
        )
        .shrink(1.5);
        let usable = keyboard::is_editable(data, key.index);
        let sense = if usable {
            Sense::click()
        } else {
            Sense::hover()
        };
        let response = ui.interact(rect, ui.scope_id().with(("key", key.index)), sense);
        if response.clicked() && !selected.remove(&key.index) {
            selected.insert(key.index);
        }
        let on = selected.contains(&key.index);
        let active = usable && (response.hovered() || response.has_focus());
        let (fill, stroke) = if on {
            (theme.accent_soft, theme.accent)
        } else if active {
            (theme.background, theme.text)
        } else {
            (theme.background, theme.border)
        };
        let rapid = usable && keyboard::get(data, Param::Mode, key.index) == RAPID;
        let painter = ui.painter_at(rect);
        painter.rect(rect, 5, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        painter.text(
            rect.center() - vec2(0.0, unit * if rapid { 0.25 } else { 0.15 }),
            Align2::CENTER_CENTER,
            &key.name,
            bold_font((unit * 0.26).min(12.0)),
            if usable { theme.text } else { theme.weak },
        );
        // 今の値。ラピッドトリガーは、始まる深さと押すときの距離の2つ
        let value = |param| {
            let value = keyboard::get(data, param, key.index);
            format!("{}.{:02}", value / 100, value % 100)
        };
        let values = if !usable {
            vec![(0.2, "特別".to_owned(), theme.weak)]
        } else if rapid {
            vec![
                (0.05, value(Param::Start), theme.weak),
                (0.28, value(Param::Press), theme.accent),
            ]
        } else {
            vec![(0.2, value(Param::Depth), theme.weak)]
        };
        let mut text = key.name.clone();
        for (down, value, color) in values {
            painter.text(
                rect.center() + vec2(0.0, unit * down),
                Align2::CENTER_CENTER,
                &value,
                FontId::proportional((unit * 0.22).min(11.0)),
                color,
            );
            text = format!("{text} {value}");
        }
        response.widget_info(move || WidgetInfo::selected(Role::CheckBox, usable, on, &text));
    }
    ui.label(theme.weak(
        "灰色の数字は、反応する深さ（ラピッドトリガーでは、始まる深さ）です。色つきの数字は、ラピッドトリガーの押すときの距離です。単位はmmです。",
    ));
}
