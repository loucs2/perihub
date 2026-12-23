//! 設定の変更内容を確かめる部分。
//!
//! 画面で選んだ内容は「変更後の設定データ」として持つ。機器へ送る前に必ずここを通し、
//! 公式ソフトで選べる値だけが変わっていることを確かめる。

use crate::button;
use crate::color;
use crate::definition::{
    Alternative, Blocks, Choice, DPI_SIZE, Definition, DpiRange, Field, Key, Range, Setting, UNREAD,
};
use crate::keyboard::{self, Limits, Param};
use crate::pad_keys;
use crate::value::{self, LevelState};

/// 変更1件。許可を取る画面に出す。
#[derive(Debug, PartialEq, Eq)]
pub struct Change {
    pub label: String,
    pub from: String,
    pub to: String,
}

/// 感度の段階を1つ書き換える（縦横とも同じ値にする）。
pub fn set_dpi(data: &mut [u8], offset: usize, level: usize, range: &DpiRange, dpi: u16) {
    let [low, high] = range.round(dpi).to_le_bytes();
    let start = offset + level * DPI_SIZE;
    data[start..start + DPI_SIZE].copy_from_slice(&[0, low, high, low, high]);
}

/// `Field::Value` の値を変える。
pub fn set_value(data: &mut [u8], offset: usize, same: Option<usize>, value: u16) {
    for at in [Some(offset), same].into_iter().flatten() {
        data[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }
}

/// `backup` の設定に戻した内容を作る。戻せない項目があれば、その名前も返す。
///
/// 変えられない場所は、今のままにする。
pub fn restored(definition: &Definition, now: &[u8], backup: &[u8]) -> (Vec<u8>, Vec<String>) {
    let mut result = now.to_vec();
    if now.len() != backup.len() {
        return (result, vec!["設定全体".to_owned()]);
    }
    for setting in definition.settings() {
        copy_field(&setting.field, backup, &mut result);
    }
    if changes(definition, now, &result).is_ok() {
        return (result, Vec::new());
    }
    // 1つずつ試して、選べない値が入っている項目だけを残す
    let mut result = now.to_vec();
    let mut failed = Vec::new();
    for setting in definition.settings() {
        let mut next = result.clone();
        copy_field(&setting.field, backup, &mut next);
        if changes(definition, now, &next).is_ok() {
            result = next;
        } else {
            failed.push(setting.label.clone());
        }
    }
    (result, failed)
}

/// `backup` が、今の設定 `now` とどう違うかの説明。同じなら空
pub fn describe(definition: &Definition, now: &[u8], backup: &[u8]) -> Vec<String> {
    let (then, failed) = restored(definition, now, backup);
    let mut lines: Vec<_> = changes(definition, now, &then)
        .unwrap_or_default()
        .into_iter()
        .map(|c| format!("{}：{}（今は {}）", c.label, c.to, c.from))
        .collect();
    if !failed.is_empty() {
        lines.push(format!("戻せない項目：{}", failed.join("、")));
    }
    lines
}

/// 頼んだ変更（`old` から `new`）を、今の機器の設定 `current` に合わせて作り直す。
///
/// 本体のボタンなどで別の項目が変わっていても、頼んだ項目が前と同じなら続けられる。
/// 許可を取った内容と少しでも違う変更になるときは `None` にする。
pub fn rebased(definition: &Definition, old: &[u8], new: &[u8], current: &[u8]) -> Option<Vec<u8>> {
    if current == old {
        return Some(new.to_vec());
    }
    if current.len() != old.len() || new.len() != old.len() {
        return None;
    }
    let bytes = old.iter().zip(new).zip(current);
    let result: Vec<u8> = bytes
        .map(|((old, new), current)| if old == new { *current } else { *new })
        .collect();
    let same = changes(definition, current, &result).ok()? == changes(definition, old, new).ok()?;
    same.then_some(result)
}

/// 読み直した `result` に、頼んだ変更（`old` から `new`）が全部入っているか。
/// 変えられない項目が `expected` と違うときは、入っていないものとして扱う。
pub fn is_applied(
    definition: &Definition,
    old: &[u8],
    new: &[u8],
    expected: &[u8],
    result: &[u8],
) -> bool {
    if result.len() != old.len() || restored(definition, expected, result).0 != result {
        return false;
    }
    let now = changes(definition, old, &restored(definition, old, result).0).unwrap_or_default();
    changes(definition, old, new).is_ok_and(|asked| asked.iter().all(|c| now.contains(c)))
}

/// 機器が、送った値から自動で変えた項目。
pub fn adjusted(definition: &Definition, sent: &[u8], result: &[u8]) -> Vec<Change> {
    let result = restored(definition, sent, result).0;
    changes(definition, sent, &result).unwrap_or_default()
}

/// 変えられる項目だけを写す。
fn copy_field(field: &Field, from: &[u8], to: &mut [u8]) {
    let mut copy = |start: usize, len: usize| {
        to[start..start + len].copy_from_slice(&from[start..start + len]);
    };
    match field {
        Field::Choice {
            editable: true,
            offset,
            ..
        }
        | Field::Number {
            editable: true,
            offset,
            ..
        }
        | Field::Level {
            editable: true,
            offset,
        } => copy(*offset, 1),
        Field::Toggle {
            editable: true,
            offset,
            mask,
            inverted,
        } => {
            let on = is_on(from, *offset, *mask, *inverted);
            if on != is_on(to, *offset, *mask, *inverted) {
                set_on(to, *offset, *mask, *inverted, on);
            }
        }
        Field::Value {
            offset,
            options,
            range,
            same,
            ..
        } if !options.is_empty() || range.is_some() => {
            // 前に読めなかった値には戻せない
            if value::word(from, *offset) != UNREAD {
                copy(*offset, 2);
                if let Some(same) = same {
                    copy(*same, 2);
                }
            }
        }
        Field::Range(range) if range.editable => {
            copy(range.start, 1);
            copy(range.end, 1);
        }
        Field::DpiLevels {
            editable: true,
            count_offset,
            selected_offset,
            offset,
            levels,
            fixed_count,
            fixed_selected,
            ..
        } => {
            if !fixed_count {
                copy(*count_offset, 1);
            }
            if !fixed_selected {
                copy(*selected_offset, 1);
            }
            copy(*offset, levels * DPI_SIZE);
        }
        Field::Buttons {
            editable: true,
            offset,
            buttons,
            ..
        } => {
            for i in 0..buttons.len() {
                button::set_role(to, *offset, i, button::role(from, *offset, i));
                let at = button::click_at(*offset, i);
                to[at] = from[at];
            }
        }
        Field::PadButtons {
            editable: true,
            offset,
            buttons,
        } => copy(*offset, buttons.len() * pad_keys::SIZE),
        Field::Color {
            editable: true,
            offset,
            format,
        } => copy(*offset, format.size()),
        Field::Keys {
            editable: true,
            keys,
            ..
        } => {
            for key in keys {
                for param in keyboard::PARAMS {
                    keyboard::set(to, param, key.index, keyboard::get(from, param, key.index));
                }
            }
        }
        _ => {}
    }
}

/// 機器が対応している項目か。
pub fn is_supported(data: &[u8], setting: &Setting) -> bool {
    let has_value = match &setting.field {
        Field::Value {
            offset,
            optional: true,
            ..
        } => value::word(data, *offset) != UNREAD,
        Field::Text { offset, .. } => data[*offset] != 0,
        _ => true,
    };
    has_value && setting.requires.is_none_or(|offset| data[offset] != 0)
}

/// 画面で選んでいる内容で、出す項目か。
pub fn is_shown(data: &[u8], setting: &Setting) -> bool {
    setting
        .shown_when
        .as_ref()
        .is_none_or(|w| w.values.contains(&data[w.offset]))
}

/// 始まりと終わりのどちらか
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// 始まりか終わりを変える。選べる範囲を超えるときは、一番近い値にする。
pub fn set_range(data: &mut [u8], range: &Range, which: End, value: u8) {
    let (offset, low, high) = match which {
        End::Start => {
            let point = range.start_below.map_or(100, |o| data[o]);
            (range.start, 0, data[range.end].min(point).saturating_sub(1))
        }
        End::End => {
            let point = range.end_above.map_or(0, |o| data[o]);
            (range.end, data[range.start].max(point) + 1, 100)
        }
    };
    if low <= high {
        data[offset] = value.clamp(low, high);
    }
}

pub fn range_text(data: &[u8], range: &Range) -> String {
    format!("{}% 〜 {}%", data[range.start], data[range.end])
}

pub fn on_off(on: bool) -> &'static str {
    if on { "オン" } else { "オフ" }
}

/// 今のモードで選べる候補。
pub fn choices<'a>(
    data: &[u8],
    options: &'a [Choice],
    alternative: Option<&'a Alternative>,
) -> &'a [Choice] {
    match alternative {
        Some(a) if data[a.offset] != 0 => &a.options,
        _ => options,
    }
}

pub fn is_on(data: &[u8], offset: usize, mask: u8, inverted: bool) -> bool {
    (data[offset] & mask != 0) != inverted
}

/// DPIの段階数を変える。選んでいる段階が使えなくなるときは、使える最後の段階を選ぶ。
pub fn set_dpi_count(data: &mut [u8], count_offset: usize, selected_offset: usize, count: u8) {
    data[count_offset] = count;
    data[selected_offset] = data[selected_offset].min(count - 1);
}

/// オン・オフを切り替える。1バイト全部を使う項目では、公式ソフトと同じく0か1にする。
pub fn set_on(data: &mut [u8], offset: usize, mask: u8, inverted: bool, on: bool) {
    let bits = if mask == 0xFF { 1 } else { mask };
    data[offset] &= !mask;
    if on != inverted {
        data[offset] |= bits;
    }
}

/// ほかの項目を変えられなくするモードと、その項目の変更が、同時に残らないようにする。
fn follow_blocks(offset: usize, blocks: &Blocks, old: &[u8], before: &[u8], new: &mut [u8]) {
    let is_on = |data: &[u8]| value::word(data, offset) == blocks.on;
    let same = |a: &[u8], b: &[u8]| {
        let mut offsets = blocks.offsets.iter();
        offsets.all(|at| value::word(a, *at) == value::word(b, *at))
    };
    if is_on(new) && !same(old, new) {
        if !is_on(before) {
            // 今オンを選んだので、変えられなくなる項目の変更はなかったことにする
            for at in &blocks.offsets {
                new[*at..at + 2].copy_from_slice(&old[*at..at + 2]);
            }
        } else if is_on(old) || !same(before, new) {
            set_value(new, offset, None, blocks.off);
        }
    } else if is_on(old)
        && value::word(new, offset) == blocks.off
        && !same(old, before)
        && same(old, new)
    {
        // 変えた項目を全部元に戻したので、モードも元に戻す
        set_value(new, offset, None, blocks.on);
    }
}

/// モードを切り替えるときに、確認画面に出す説明
pub fn mode_note<'a>(definition: &'a Definition, old: &[u8], new: &[u8]) -> Option<&'a str> {
    definition.settings().find_map(|s| match &s.field {
        Field::Value {
            offset,
            blocks: Some(blocks),
            ..
        } if value::word(old, *offset) != value::word(new, *offset) => Some(blocks.note.as_str()),
        _ => None,
    })
}

/// モードの切り替えに合わせて、連動する項目も公式ソフトと同じように変える。
///
/// `old` は機器の今の設定、`before` は切り替える直前の画面の内容。
pub fn follow_modes(definition: &Definition, old: &[u8], before: &[u8], new: &mut [u8]) {
    for setting in definition.settings() {
        if let Field::Value {
            offset,
            blocks: Some(blocks),
            ..
        } = &setting.field
        {
            follow_blocks(*offset, blocks, old, before, new);
        }
        if let Field::Buttons {
            offset,
            click_lock,
            buttons,
            ..
        } = &setting.field
            && before[*click_lock] != 0
            && new[*click_lock] == 0
        {
            // 公式ソフトと同じく、チェックを外すとクリック設定を標準に戻す
            for i in (0..buttons.len()).filter(|i| buttons[*i].click) {
                let at = button::click_at(*offset, i);
                new[at] = if old[*click_lock] == 0 {
                    old[at]
                } else {
                    button::FILTER_DEFAULT
                };
            }
        }
        let Field::Choice {
            offset,
            alternative,
            locked_by,
            ..
        } = &setting.field
        else {
            // 画面から消えた項目は、変更もなかったことにする
            let range = match &setting.field {
                Field::Number { offset, .. } => *offset..offset + 1,
                Field::Color { offset, format, .. } => *offset..offset + format.size(),
                _ => continue,
            };
            if !is_shown(new, setting) {
                new[range.clone()].copy_from_slice(&old[range]);
            }
            continue;
        };
        if locked_by.as_ref().is_some_and(|l| new[l.offset] != 0) {
            new[*offset] = old[*offset];
        }
        if let Some(a) = alternative {
            let mode = new[a.offset] != 0;
            if mode == (before[a.offset] != 0) {
                continue;
            }
            let table = if mode { &a.enter } else { &a.leave };
            if mode == (old[a.offset] != 0) {
                // 元のモードに戻したので、値も元に戻す
                new[*offset] = old[*offset];
            } else if let Some(value) = table.get(usize::from(new[*offset])) {
                new[*offset] = *value;
            }
        }
    }
}

/// 変更点を調べる。変えてはいけない場所や、選べない値が混ざっていたらエラーにする。
pub fn changes(definition: &Definition, old: &[u8], new: &[u8]) -> Result<Vec<Change>, String> {
    if old.len() != new.len() || old.len() < definition.required_len() {
        return Err("設定データの長さが正しくありません".to_owned());
    }
    let mut changes = Vec::new();
    // 元のデータに、正しいと確かめた変更だけを足していく
    let mut checked = old.to_vec();

    for setting in (definition.settings()).filter(|s| is_supported(old, s) && is_shown(new, s)) {
        let invalid = || format!("「{}」に選べない値が入っています", setting.label);
        match &setting.field {
            Field::Choice {
                editable: true,
                offset,
                options,
                other,
                alternative,
                locked_by,
            } => {
                let label = |data: &[u8]| {
                    choices(data, options, alternative.as_ref())
                        .iter()
                        .find(|o| o.value == data[*offset])
                        .map(|o| o.label.clone())
                };
                // モードが変わると、同じ値でも意味が変わることがある
                if old[*offset] == new[*offset] && label(old) == label(new) {
                    continue;
                }
                if let Some(lock) = locked_by
                    && new[lock.offset] != 0
                {
                    return Err(lock.reason.clone());
                }
                checked[*offset] = new[*offset];
                changes.push(Change {
                    label: setting.label.clone(),
                    from: label(old)
                        .unwrap_or_else(|| value::other(other.as_deref(), old[*offset])),
                    to: label(new).ok_or_else(invalid)?,
                });
            }
            Field::Toggle {
                editable: true,
                offset,
                mask,
                inverted,
            } => {
                let read = |data| is_on(data, *offset, *mask, *inverted);
                if read(old) != read(new) {
                    set_on(&mut checked, *offset, *mask, *inverted, read(new));
                    changes.push(Change {
                        label: setting.label.clone(),
                        from: on_off(read(old)).to_owned(),
                        to: on_off(read(new)).to_owned(),
                    });
                }
            }
            Field::Number {
                editable: true,
                offset,
                min,
                max,
                unit,
                ..
            } if old[*offset] != new[*offset] => {
                let to = new[*offset].cast_signed();
                if !(*min..=*max).contains(&to) {
                    return Err(invalid());
                }
                checked[*offset] = new[*offset];
                changes.push(Change {
                    label: setting.label.clone(),
                    from: format!("{}{unit}", old[*offset].cast_signed()),
                    to: format!("{to}{unit}"),
                });
            }
            Field::Value {
                offset,
                options,
                range,
                same,
                ..
            } if !options.is_empty() || range.is_some() => {
                let (from, to) = (value::word(old, *offset), value::word(new, *offset));
                let paired = |data| same.is_none_or(|s| value::word(data, s) == to);
                if from == to && same.is_none_or(|s| value::word(old, s) == value::word(new, s)) {
                    continue;
                }
                let fits = |r: &DpiRange| (r.min..=r.max()).contains(&to) && r.round(to) == to;
                if from == UNREAD
                    || to == UNREAD
                    || !paired(new)
                    || !(options.contains(&to) || range.as_ref().is_some_and(fits))
                {
                    return Err(invalid());
                }
                set_value(&mut checked, *offset, *same, to);
                changes.push(Change {
                    label: setting.label.clone(),
                    from: value::shown(old, &setting.field),
                    to: value::shown(new, &setting.field),
                });
            }
            Field::Range(range) if range.editable => {
                let changed = |i: usize| old[i] != new[i];
                if !changed(range.start) && !changed(range.end) {
                    continue;
                }
                let (start, end) = (new[range.start], new[range.end]);
                let start_ok = range.start_below.is_none_or(|o| start < new[o]);
                let end_ok = range.end_above.is_none_or(|o| end > new[o]);
                if start >= end
                    || end > 100
                    || (changed(range.start) && !start_ok)
                    || (changed(range.end) && !end_ok)
                {
                    return Err(invalid());
                }
                checked[range.start] = start;
                checked[range.end] = end;
                changes.push(Change {
                    label: setting.label.clone(),
                    from: range_text(old, range),
                    to: range_text(new, range),
                });
            }
            Field::DpiLevels {
                editable: true,
                count_offset,
                selected_offset,
                offset,
                levels,
                range: dpi_range,
                fixed_count,
                fixed_selected,
            } => {
                let read =
                    |d| value::dpi_levels(d, *count_offset, *selected_offset, *offset, *levels);
                let (before, after) = (read(old), read(new));
                for (i, (b, a)) in before.iter().zip(&after).enumerate() {
                    let range = offset + i * DPI_SIZE..offset + (i + 1) * DPI_SIZE;
                    if old[range.clone()] == new[range.clone()] {
                        continue;
                    }
                    let mut expected = new.to_vec();
                    set_dpi(&mut expected, *offset, i, dpi_range, a.x);
                    if b.y.is_some() || expected != new {
                        return Err(invalid());
                    }
                    checked[range.clone()].copy_from_slice(&new[range]);
                    changes.push(Change {
                        label: format!("DPI {}の値", i + 1),
                        from: b.x.to_string(),
                        to: a.x.to_string(),
                    });
                }
                let count = new[*count_offset];
                if old[*count_offset] != count {
                    if *fixed_count
                        || !(1..=*levels).contains(&usize::from(count))
                        || after.iter().all(|l| l.state != LevelState::Selected)
                    {
                        return Err(invalid());
                    }
                    checked[*count_offset] = count;
                    changes.push(Change {
                        label: "DPIの段階数".to_owned(),
                        from: old[*count_offset].to_string(),
                        to: count.to_string(),
                    });
                }
                if old[*selected_offset] != new[*selected_offset] {
                    if *fixed_selected {
                        return Err(invalid());
                    }
                    let name = |levels: &[value::DpiLevel]| {
                        let i = levels
                            .iter()
                            .position(|l| l.state == LevelState::Selected)?;
                        Some(format!("DPI {}（{}）", i + 1, levels[i].x))
                    };
                    checked[*selected_offset] = new[*selected_offset];
                    changes.push(Change {
                        label: "使用中のDPI".to_owned(),
                        from: name(&before).unwrap_or_else(|| "不明".to_owned()),
                        to: name(&after).ok_or_else(invalid)?,
                    });
                }
            }
            Field::Buttons {
                editable: true,
                offset,
                click_lock,
                buttons,
            } => {
                for (i, b) in buttons.iter().enumerate() {
                    let (from, to) = (button::role(old, *offset, i), button::role(new, *offset, i));
                    if from != to {
                        if !(i < 2 || b.role) || !button::is_valid(to) {
                            return Err(invalid());
                        }
                        button::set_role(&mut checked, *offset, i, to);
                        changes.push(Change {
                            label: format!("{}の役割", b.name),
                            from: value::role_name(from),
                            to: value::role_name(to),
                        });
                    }
                    let at = button::click_at(*offset, i);
                    if old[at] != new[at] {
                        let allowed = match new[at] {
                            button::FILTER_DEFAULT => true,
                            0..=button::FILTER_MAX => new[*click_lock] != 0,
                            button::GX_SAFE | button::GX_SPEED => b.gx && new[*click_lock] != 0,
                            _ => false,
                        };
                        if !b.click || !allowed {
                            return Err(invalid());
                        }
                        checked[at] = new[at];
                        changes.push(Change {
                            label: format!("{}のクリック設定", b.name),
                            from: value::click(old[at]),
                            to: value::click(new[at]),
                        });
                    }
                }
                // 左クリックがなくなると、マウスで操作できなくなる
                let is_left = |i| button::role(new, *offset, i) == button::LEFT_CLICK;
                if !is_left(0) && !is_left(1) {
                    return Err("左右ボタンのどちらかは、左クリックにしてください".to_owned());
                }
            }
            Field::PadButtons {
                editable: true,
                offset,
                buttons,
            } => {
                for (i, button) in buttons.iter().enumerate() {
                    let (from, to) = (
                        pad_keys::get(old, *offset, i),
                        pad_keys::get(new, *offset, i),
                    );
                    if from == to {
                        continue;
                    }
                    if !pad_keys::is_changeable(&from)
                        || !pad_keys::is_valid(pad_keys::BUTTONS[i], &to)
                    {
                        return Err(invalid());
                    }
                    pad_keys::set(&mut checked, *offset, i, to);
                    changes.push(Change {
                        label: format!("{}の割り当て", button.name),
                        from: value::pad_key(buttons, i, &from),
                        to: value::pad_key(buttons, i, &to),
                    });
                }
            }
            Field::Color {
                editable: true,
                offset,
                format,
            } => {
                let range = *offset..offset + format.size();
                if old[range.clone()] == new[range.clone()] {
                    continue;
                }
                if !format.is_valid(new, *offset) {
                    return Err(invalid());
                }
                checked[range.clone()].copy_from_slice(&new[range]);
                changes.push(Change {
                    label: setting.label.clone(),
                    from: format.text(old, *offset),
                    to: format.text(new, *offset),
                });
            }
            Field::Level {
                editable: true,
                offset,
            } if old[*offset] != new[*offset] => {
                checked[*offset] = new[*offset];
                let text = |data: &[u8]| format!("{}%", color::percent(data[*offset]));
                changes.push(Change {
                    label: setting.label.clone(),
                    from: text(old),
                    to: text(new),
                });
            }
            Field::Keys {
                editable: true,
                keys,
                limits,
                ..
            } => {
                let limits = limits.map(|at| Limits::read(old, at));
                key_changes(keys, limits, old, new, &mut checked, &mut changes)
                    .ok_or_else(invalid)?;
            }
            _ => {}
        }
    }
    if checked != new {
        return Err("変更できない項目が混ざっています".to_owned());
    }
    Ok(changes)
}

/// キーごとの変更点を、同じ内容のキーをまとめて `changes` に足す。
fn key_changes(
    keys: &[Key],
    limits: Option<Limits>,
    old: &[u8],
    new: &[u8],
    checked: &mut [u8],
    changes: &mut Vec<Change>,
) -> Option<()> {
    // 項目名、変更前、変更後、キーの名前
    let mut groups: Vec<(&str, String, String, Vec<&str>)> = Vec::new();
    for key in keys {
        let i = key.index;
        let same = |p: &Param| keyboard::get(old, *p, i) == keyboard::get(new, *p, i);
        if keyboard::PARAMS.iter().all(same) {
            continue;
        }
        if !keyboard::is_valid_change(old, new, i, limits) {
            return None;
        }
        for param in keyboard::PARAMS {
            keyboard::set(checked, param, i, keyboard::get(new, param, i));
        }
        let describe = |data: &[u8]| {
            let distance = |p| keyboard::millimeters(keyboard::get(data, p, i));
            let flag = |f| on_off(keyboard::has_flag(data, i, f)).to_owned();
            [
                (
                    "反応のしかた",
                    keyboard::mode_name(keyboard::get(data, Param::Mode, i)).to_owned(),
                ),
                ("反応する深さ", distance(Param::Depth)),
                ("ラピッドトリガーが始まる深さ", distance(Param::Start)),
                ("押すときの距離", distance(Param::Press)),
                ("戻すときの距離", distance(Param::Release)),
                ("押すと戻すを別々にする", flag(keyboard::SEPARATE)),
                ("一番上に戻るまで続ける", flag(keyboard::CONTINUOUS)),
                (
                    "底打ち保護",
                    keyboard::bottom(data, i).map_or("オフ".to_owned(), keyboard::millimeters),
                ),
            ]
        };
        for ((label, from), (_, to)) in describe(old).into_iter().zip(describe(new)) {
            if from == to {
                continue;
            }
            match groups
                .iter_mut()
                .find(|g| (g.0, &g.1, &g.2) == (label, &from, &to))
            {
                Some(group) => group.3.push(&key.name),
                None => groups.push((label, from, to, vec![&key.name])),
            }
        }
    }
    changes.extend(groups.into_iter().map(|(label, from, to, names)| {
        let names = if names.len() == keys.len() {
            "全部のキー".to_owned()
        } else {
            names.join("、")
        };
        Change {
            label: format!("{label}（{names}）"),
            from,
            to,
        }
    }));
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::load_all;
    use crate::op1::REAL_DATA;

    fn check(edit: impl FnOnce(&mut Vec<u8>)) -> Result<Vec<(String, String, String)>, String> {
        check_from(&REAL_DATA, edit)
    }

    fn check_from(
        old: &[u8],
        edit: impl FnOnce(&mut Vec<u8>),
    ) -> Result<Vec<(String, String, String)>, String> {
        let mut new = old.to_vec();
        edit(&mut new);
        let changes = changes(&load_all()[0], old, &new)?;
        Ok(changes
            .into_iter()
            .map(|c| (c.label, c.from, c.to))
            .collect())
    }

    fn change(label: &str, from: &str, to: &str) -> (String, String, String) {
        (label.to_owned(), from.to_owned(), to.to_owned())
    }

    fn dpi_range(definition: &Definition) -> &DpiRange {
        definition
            .settings()
            .find_map(|s| match &s.field {
                Field::DpiLevels { range, .. } => Some(range),
                _ => None,
            })
            .unwrap()
    }

    fn set_dpi(data: &mut [u8], offset: usize, level: usize, dpi: u16) {
        super::set_dpi(data, offset, level, dpi_range(&load_all()[0]), dpi);
    }

    #[test]
    fn dpi_is_rounded_like_official_software() {
        for (input, expected) in [
            (0, 10),
            (14, 10),
            (15, 20),
            (800, 800),
            (10_000, 10_000),
            (10_024, 10_000),
            (10_025, 10_050),
            (30_000, 30_000),
            (u16::MAX, 30_000),
        ] {
            assert_eq!(dpi_range(&load_all()[0]).round(input), expected, "{input}");
            assert_eq!(button::round_dpi(input), expected, "{input}");
        }
        for (index, input, expected) in [
            (2, 0, 100),
            (2, 801, 801),
            (2, u16::MAX, 50_000),
            (3, 0, 50),
            (3, 824, 800),
            (3, u16::MAX, 30_000),
        ] {
            assert_eq!(dpi_range(&load_all()[index]).round(input), expected);
        }
    }

    #[test]
    fn allowed_changes_are_explained() {
        assert_eq!(check(|_| {}).unwrap(), []);
        assert_eq!(
            check(|d| d[29] = 2).unwrap(),
            [change("使用中のDPI", "DPI 2（800）", "DPI 3（1600）")]
        );
        assert_eq!(
            check(|d| {
                set_dpi(d, 51, 1, 850);
                d[21] = 1;
            })
            .unwrap(),
            [
                change("DPI 2の値", "800", "850"),
                change("ポーリングレート", "2000 Hz", "8000 Hz"),
            ]
        );
    }

    #[test]
    fn other_changes_are_refused() {
        // 選べない値
        assert!(check(|d| d[21] = 3).is_err());
        assert!(check(|d| d[29] = 4).is_err());
        assert!(check(|d| d[30] = 0).is_err());
        assert!(check(|d| d[30] = 5).is_err());
        // 使えなくなる段階を選んだまま
        assert!(check(|d| d[30] = 1).is_err());
        assert!(check(|d| d[52] = 0x91).is_err());
        assert!(check(|d| d[51] = 1).is_err());
        // まだ変更に対応していない場所
        let editable =
            |i: usize| matches!(i, 21 | 22 | 24..=30 | 51..=70 | 71..=105 | 113..=126 | 127..=130);
        for offset in (0..REAL_DATA.len()).filter(|i| !editable(*i)) {
            assert!(check(|d| d[offset] ^= 1).is_err(), "{offset}");
        }
        assert!(check(|d| d[22] ^= 2).is_err());
        assert!(check(|d| d[24] = 2).is_err());
        assert!(check(|d| d[25] = 11).is_err());
        assert!(check(|d| d[28] = 2).is_err());
        assert!(check(|d| d[128] = 0x80).is_err());
        assert!(check(|d| d.push(0)).is_err());
    }

    /// 段階数を超えるDPIは選べない。縦横を分けた段階は、片方を消さないよう変更しない。
    #[test]
    fn unused_and_split_levels_are_protected() {
        let mut old = REAL_DATA;
        old[30] = 2;
        assert!(check_from(&old, |d| d[29] = 2).is_err());
        old[51] = 1;
        assert!(check_from(&old, |d| set_dpi(d, 51, 0, 500)).is_err());
    }

    /// 公式ソフトと同じく、ガラスモード中はポーリングレートを変えられない。
    #[test]
    fn polling_rate_is_locked_in_glass_mode() {
        let mut old = REAL_DATA;
        old[127] = 1;
        assert!(check_from(&old, |d| d[21] = 1).is_err());
        assert!(check_from(&old, |d| d[29] = 0).is_ok());
        assert!(check(|d| (d[127], d[21], d[25]) = (1, 1, 1)).is_err());
    }

    #[test]
    fn switches_and_numbers_are_explained() {
        let changed = check(|d| {
            set_on(d, 22, 0x10, false, true);
            set_on(d, 24, 0xFF, true, true);
            set_on(d, 28, 0xFF, false, true);
            d[128] = (-5i8).cast_unsigned();
        });
        assert_eq!(
            changed.unwrap(),
            [
                change("Motion Sync", "オフ", "オン"),
                change("センサーの角度", "0", "-5"),
                change("持ち上げたらLEDを消す", "オフ", "オン"),
                change("ジッターフィルター", "オフ", "オン"),
            ]
        );
        let mut data = REAL_DATA;
        set_on(&mut data, 22, 0x10, false, true);
        set_on(&mut data, 24, 0xFF, true, true);
        assert_eq!((data[22], data[24]), (0x11, 0));
    }

    /// 画面でガラスモードを切り替えたときと同じ動き。
    fn switch_glass(old: &[u8], data: &[u8], on: bool) -> Vec<u8> {
        let mut new = data.to_vec();
        set_on(&mut new, 127, 0xFF, false, on);
        follow_modes(&load_all()[0], old, data, &mut new);
        new
    }

    #[test]
    fn glass_mode_changes_lift_off_distance_like_official_software() {
        for (normal, glass) in [(0, 1), (3, 1), (7, 1), (8, 2), (10, 2)] {
            let mut old = REAL_DATA;
            old[25] = normal;
            let on = switch_glass(&old, &old, true);
            assert_eq!((on[127], on[25]), (1, glass));
            // すぐ戻せば、元の設定のまま
            assert_eq!(switch_glass(&old, &on, false), old);
        }
        for (glass, normal) in [(1, 3), (2, 10)] {
            let mut old = REAL_DATA;
            (old[127], old[25]) = (1, glass);
            let off = switch_glass(&old, &old, false);
            assert_eq!((off[127], off[25]), (0, normal));
        }
    }

    #[test]
    fn glass_mode_restores_polling_rate_and_explains_same_value() {
        let mut old = REAL_DATA;
        old[25] = 1; // 0.8 mm。ガラスモードでは、同じ1が1.0 mmになる
        let mut draft = old;
        draft[21] = 1;
        let new = switch_glass(&old, &draft, true);
        assert_eq!(new[21], old[21]);
        let changes = check_from(&old, |d| *d = new).unwrap();
        assert_eq!(
            changes,
            [
                change("リフトオフ距離", "0.8 mm", "1.0 mm"),
                change("ガラスモード", "オフ", "オン"),
            ]
        );
    }

    #[test]
    fn dpi_count_can_be_changed() {
        assert_eq!(
            check(|d| set_dpi_count(d, 30, 29, 1)).unwrap(),
            [
                change("DPIの段階数", "4", "1"),
                change("使用中のDPI", "DPI 2（800）", "DPI 1（400）"),
            ]
        );
    }

    #[test]
    fn button_roles_can_be_changed() {
        let set = |i, role| check(|d| button::set_role(d, 71, i, role));
        assert_eq!(
            set(4, button::key_role(1, 0x06)).unwrap(),
            [change("サイドボタン（後）の役割", "戻る", "Ctrl+C")]
        );
        assert!(set(1, button::dpi_role(400)).is_ok());
        // DPIボタンは、公式ソフトでも変えられない
        assert!(set(5, button::LEFT_CLICK).is_err());
        // 左クリックをなくさない
        assert!(set(0, [0xFF, 0, 0, 0, 0, 0]).is_err());
        // 公式ソフトにない役割
        for role in [
            [0, 3, 0, 0, 0, 0],
            [2, 16, 0x06, 0, 0, 0],
            [2, 0, 0x06, 1, 0, 0],
            [12, 0, 0x21, 3, 0x21, 3],
            [12, 0, 0x20, 3, 0x90, 1],
        ] {
            assert!(set(4, role).is_err(), "{role:?}");
        }
    }

    #[test]
    fn left_handed_mode_swaps_left_and_right() {
        let mut data = REAL_DATA;
        button::set_left_handed(&mut data, 71, true, false);
        assert!(button::is_left_handed(&data, 71));
        assert_eq!(
            check(|d| *d = data.to_vec()).unwrap(),
            [
                change("左ボタンの役割", "左クリック", "右クリック"),
                change("右ボタンの役割", "右クリック", "左クリック"),
            ]
        );
        assert!(button::is_assignable(&data, 71, 0, false));
        assert!(!button::is_assignable(&data, 71, 1, false));
        button::set_left_handed(&mut data, 71, false, false);
        assert_eq!(data, REAL_DATA);
    }

    #[test]
    fn click_settings_need_acknowledgement() {
        let left = button::click_at(71, 0);
        assert!(check(|d| d[left] = 5).is_err());
        let set = |i, value| {
            check(|d| {
                d[130] = 1;
                d[button::click_at(71, i)] = value;
            })
        };
        assert_eq!(
            set(0, button::GX_SPEED).unwrap(),
            [
                change("クリック設定の注意を確認した", "オフ", "オン"),
                change("左ボタンのクリック設定", "フィルター 8", "GX Speed"),
            ]
        );
        assert!(set(2, 25).is_ok());
        // GXは左右だけ。DPIボタンとホイール回転にはクリック設定がない
        for (i, value) in [(0, 26), (2, button::GX_SAFE), (5, 0), (6, 0)] {
            assert!(set(i, value).is_err(), "{i} {value}");
        }

        // チェックを外すと標準に戻る
        let mut old = REAL_DATA;
        (old[130], old[left]) = (1, button::GX_SPEED);
        let mut new = old;
        new[130] = 0;
        follow_modes(&load_all()[0], &old, &old, &mut new);
        assert_eq!(new[left], button::FILTER_DEFAULT);
        assert!(check_from(&old, |d| *d = new.to_vec()).is_ok());
    }

    #[test]
    fn blocking_mode_and_other_changes_do_not_mix() {
        let all = load_all();
        let logitech = |d: &&Definition| (d.vendor_id, d.product_id) == (0x046D, 0xC547);
        let definition = all.iter().find(logitech).unwrap();
        let sample = crate::protocol::sample(definition);
        let with = |mode, rate, dpi| {
            let mut data = sample.clone();
            set_value(&mut data, 44, None, mode);
            set_value(&mut data, 42, None, rate);
            set_value(&mut data, 46, Some(48), dpi);
            data
        };
        let follow = |old: &[u8], before: &[u8], new: Vec<u8>| {
            let mut new = new;
            follow_modes(definition, old, before, &mut new);
            assert!(changes(definition, old, &new).is_ok());
            new
        };
        let (on, off) = (with(1, 1000, 800), with(2, 500, 800));
        assert_eq!(follow(&on, &on, with(1, 1000, 1600)), with(2, 1000, 1600));
        // まだ片方が変わっているうちは、オフのまま
        let both = with(2, 500, 1600);
        assert_eq!(follow(&on, &both, with(2, 500, 800)), with(2, 500, 800));
        // 元からオフなら、何も連動しない
        assert_eq!(follow(&off, &off, with(2, 1000, 800)), with(2, 1000, 800));
        assert_eq!(follow(&off, &off, with(1, 500, 800)), with(1, 500, 800));
        // バックアップから戻すときは、オンと値の両方をそのまま使う
        assert_eq!(follow(&off, &on, on.clone()), on);
        // オンか読めない機種では、勝手に切り替えない
        let unread = with(UNREAD, 1000, 800);
        let changed = with(UNREAD, 500, 800);
        assert_eq!(follow(&unread, &unread, changed.clone()), changed);
    }

    fn keyboard_changes(edit: impl FnOnce(&mut Vec<u8>)) -> Result<Vec<Change>, String> {
        let old = crate::pulsar::sample();
        let mut new = old.clone();
        edit(&mut new);
        changes(&load_all()[1], &old, &new)
    }

    #[test]
    fn key_changes_are_grouped() {
        let found = keyboard_changes(|d| {
            for key in [61, 62] {
                keyboard::set_mode(d, key, keyboard::RAPID, None);
                keyboard::set_distance(d, Param::Press, key, 15, None);
            }
            keyboard::set_bottom(d, 61, Some(20));
        })
        .unwrap();
        let text: Vec<_> = found
            .iter()
            .map(|c| format!("{} {} → {}", c.label, c.from, c.to))
            .collect();
        assert_eq!(
            text,
            [
                "反応のしかた（A、S） 決まった深さで反応 → ラピッドトリガー",
                "押すときの距離（A、S） 0.30 mm → 0.15 mm",
                "戻すときの距離（A、S） 0.30 mm → 0.15 mm",
                "底打ち保護（A） オフ → 0.20 mm",
            ]
        );
    }

    #[test]
    fn wrong_key_values_are_refused() {
        // 範囲の外
        for (param, value) in [
            (Param::Mode, 2),
            (Param::Depth, 9),
            (Param::Depth, 401),
            (Param::Start, 401),
            (Param::Press, 201),
            (Param::Release, 9),
            (Param::Bottom, 20),
            (Param::Flags, 2),
            (Param::Switch, 1),
        ] {
            let result = keyboard_changes(|d| keyboard::set(d, param, 61, value));
            assert!(result.is_err(), "{param:?}");
        }
        // 絵にないキーと、プロファイルの番号
        assert!(keyboard_changes(|d| keyboard::set(d, Param::Depth, 95, 100)).is_err());
        assert!(keyboard_changes(|d| d[0] = 1).is_err());
        // 押すと戻すを分けていないのに、違う値になっている
        assert!(keyboard_changes(|d| keyboard::set(d, Param::Press, 61, 50)).is_err());
    }

    #[test]
    fn unsupported_items_cannot_be_changed() {
        use crate::scyrox::{ANGLE, ANGLE_SUPPORTED};
        let definition = &load_all()[2];
        let mut old = crate::scyrox_v12::sample();
        let mut new = old.clone();
        new[ANGLE] = 5;
        assert_eq!(changes(definition, &old, &new).unwrap()[0].to, "5°");
        old[ANGLE_SUPPORTED] = 0;
        new[ANGLE_SUPPORTED] = 0;
        assert!(changes(definition, &old, &new).is_err());
    }
}
