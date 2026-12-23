//! キーごとの設定（ラピッドトリガーなど）の並びと、選べる範囲。
//!
//! 範囲と連動のしかたは、公式ツール（Bibimbap）のnKeyの処理と同じ。
//! 距離はすべて0.01 mm単位。

use std::ops::RangeInclusive;

/// キーの表の大きさ（8行×12列）
pub const KEYS: usize = 96;
/// 先頭に、今のプロファイルの番号を置く
pub const PROFILE_OFFSET: usize = 0;
const HEADER: usize = 1;

/// キーごとの項目。データの中では、この順番に並べる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Param {
    /// 0 = 決まった深さで反応、1 = ラピッドトリガー、それ以外 = 特別な機能
    Mode,
    /// 決まった深さで反応するときの深さ
    Depth,
    /// ラピッドトリガーが始まる深さ
    Start,
    /// ラピッドトリガーで、オンになるまで押す距離
    Press,
    /// ラピッドトリガーで、オフになるまで戻す距離
    Release,
    /// 底打ち付近の誤動作を防ぐ範囲
    Bottom,
    Flags,
    /// スイッチの種類。表示の範囲を決めるために読むだけで、変えない
    Switch,
}

pub const PARAMS: [Param; 8] = [
    Param::Mode,
    Param::Depth,
    Param::Start,
    Param::Press,
    Param::Release,
    Param::Bottom,
    Param::Flags,
    Param::Switch,
];

/// キーごとの設定のあとに、ライトの設定を続ける。
/// 明るさ、効果、速さ、色（2）、オン・オフ、表示灯のオン・オフ、
/// Caps・Scroll・Winの色（3ずつ）、プロファイル1〜3の色（3ずつ）の順。
pub const LIGHT: usize = HEADER + PARAMS.len() * KEYS * 2;
pub const LIGHT_SIZE: usize = 25;

pub const LEN: usize = LIGHT + LIGHT_SIZE;

/// 機器が答えた、選べる範囲。0.001 mm単位。すべて0なら、機器は範囲を答えない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// 反応する深さの最小と最大
    pub min: u16,
    pub max: u16,
    /// ラピッドトリガーの距離の最大。最小は1目盛り
    pub rapid_max: u16,
    /// 1目盛りの大きさ
    pub step: u16,
}

impl Limits {
    pub const SIZE: usize = 8;

    pub fn read(data: &[u8], at: usize) -> Self {
        let get = |i: usize| u16::from_le_bytes([data[at + i * 2], data[at + i * 2 + 1]]);
        let (min, max, rapid_max, step) = (get(0), get(1), get(2), get(3));
        Self {
            min,
            max,
            rapid_max,
            step,
        }
    }

    /// 0.001 mm単位の値を、画面で使う0.01 mm単位に直す
    fn round(value: u32) -> u16 {
        u16::try_from((value + 5) / 10).unwrap_or(u16::MAX)
    }

    /// 目盛りの数を、0.01 mm単位の値に直す
    pub fn value(self, steps: u16) -> u16 {
        Self::round(u32::from(steps) * u32::from(self.step))
    }

    /// 0.01 mm単位の値に一番近い、目盛りの数
    pub fn steps(self, value: u16) -> u16 {
        let step = u32::from(self.step.max(1));
        u16::try_from((u32::from(value) * 10 + step / 2) / step).unwrap_or(u16::MAX)
    }

    /// 0.01 mm単位で選べる範囲。深さと、ラピッドトリガーの距離では違う
    fn range(self, param: Param) -> Option<RangeInclusive<u16>> {
        let round = |v: u16| Self::round(v.into());
        match param {
            Param::Depth | Param::Start => Some(round(self.min)..=round(self.max)),
            Param::Press | Param::Release => Some(round(self.step)..=round(self.rapid_max)),
            _ => None,
        }
    }

    pub fn write(self, data: &mut [u8], at: usize) {
        let values = [self.min, self.max, self.rapid_max, self.step];
        for (i, value) in values.into_iter().enumerate() {
            data[at + i * 2..at + i * 2 + 2].copy_from_slice(&value.to_le_bytes());
        }
    }
}

pub const FIXED: u16 = 0;
pub const RAPID: u16 = 1;

/// 押し切るまで、始まる深さより上でもラピッドトリガーを続ける
pub const CONTINUOUS: u16 = 1;
const BOTTOM_ON: u16 = 4;
/// 押す距離と戻す距離を別々にする
pub const SEPARATE: u16 = 16;

pub const DISTANCE: RangeInclusive<u16> = 10..=200;
pub const BOTTOM: RangeInclusive<u16> = 10..=50;

pub fn at(param: Param, key: usize) -> usize {
    HEADER + (param as usize * KEYS + key) * 2
}

pub fn get(data: &[u8], param: Param, key: usize) -> u16 {
    let i = at(param, key);
    u16::from_le_bytes([data[i], data[i + 1]])
}

pub fn set(data: &mut [u8], param: Param, key: usize, value: u16) {
    let i = at(param, key);
    data[i..i + 2].copy_from_slice(&value.to_le_bytes());
}

/// 深さとして選べる範囲。スイッチの種類で変わる。
pub fn depth_range(data: &[u8], key: usize) -> RangeInclusive<u16> {
    10..=if get(data, Param::Switch, key) == 0 {
        400
    } else {
        330
    }
}

/// 公式ツールで選べる範囲。範囲で決まらない項目は `None`。
/// `limits` は、機器が範囲を答える機種だけで使う。
pub fn range(
    data: &[u8],
    param: Param,
    key: usize,
    limits: Option<Limits>,
) -> Option<RangeInclusive<u16>> {
    if let Some(limits) = limits {
        return limits.range(param);
    }
    match param {
        Param::Depth | Param::Start => Some(depth_range(data, key)),
        Param::Press | Param::Release => Some(DISTANCE),
        _ => None,
    }
}

/// 特別な機能（1つのキーに複数の動きを割り当てるなど）が付いたキーは変えない。
pub fn is_editable(data: &[u8], key: usize) -> bool {
    matches!(get(data, Param::Mode, key), FIXED | RAPID)
}

pub fn has_flag(data: &[u8], key: usize, flag: u16) -> bool {
    get(data, Param::Flags, key) & flag != 0
}

fn set_flag(data: &mut [u8], key: usize, flag: u16, on: bool) {
    let flags = get(data, Param::Flags, key);
    let flags = if on { flags | flag } else { flags & !flag };
    set(data, Param::Flags, key, flags);
}

/// 反応のしかたを変える。範囲の外の値が残っていたら、範囲に収める。
pub fn set_mode(data: &mut [u8], key: usize, mode: u16, limits: Option<Limits>) {
    if limits.is_some() && mode != get(data, Param::Mode, key) {
        // 機器が持つ深さは1つだけなので、切り替えても同じ深さを使う
        let from = if mode == RAPID {
            Param::Depth
        } else {
            Param::Start
        };
        let depth = get(data, from, key);
        set(data, Param::Depth, key, depth);
        set(data, Param::Start, key, depth);
        if mode != RAPID {
            // この設定は、ラピッドトリガーの間だけ機器に残る
            set_flag(data, key, SEPARATE, false);
        } else if !has_flag(data, key, SEPARATE) {
            let press = get(data, Param::Press, key);
            set(data, Param::Release, key, press);
        }
    }
    set(data, Param::Mode, key, mode);
    let params: &[Param] = if mode == RAPID {
        &[Param::Start, Param::Press, Param::Release]
    } else {
        &[Param::Depth]
    };
    for param in params {
        if let Some(range) = range(data, *param, key, limits) {
            let value = get(data, *param, key).clamp(*range.start(), *range.end());
            set(data, *param, key, value);
        }
    }
}

/// 距離や深さを変える。押す・戻すを分けていないときは、両方を同じにする。
pub fn set_distance(data: &mut [u8], param: Param, key: usize, value: u16, limits: Option<Limits>) {
    let Some(range) = range(data, param, key, limits) else {
        return;
    };
    let mut value = value.clamp(*range.start(), *range.end());
    if let Some(limits) = limits {
        // 機器の目盛りに合わせる
        value = limits.value(limits.steps(value));
        if matches!(param, Param::Depth | Param::Start) {
            set(data, Param::Depth, key, value);
            set(data, Param::Start, key, value);
        }
    }
    set(data, param, key, value);
    if param == Param::Press && !has_flag(data, key, SEPARATE) {
        set(data, Param::Release, key, value);
    }
}

pub fn set_separate(data: &mut [u8], key: usize, on: bool) {
    set_flag(data, key, SEPARATE, on);
    if !on {
        let press = get(data, Param::Press, key);
        set(data, Param::Release, key, press);
    }
}

pub fn set_continuous(data: &mut [u8], key: usize, on: bool) {
    set_flag(data, key, CONTINUOUS, on);
}

/// 底打ち保護の範囲。使っていなければ `None`。
pub fn bottom(data: &[u8], key: usize) -> Option<u16> {
    has_flag(data, key, BOTTOM_ON).then(|| get(data, Param::Bottom, key))
}

pub fn set_bottom(data: &mut [u8], key: usize, value: Option<u16>) {
    let value = value.map(|v| v.clamp(*BOTTOM.start(), *BOTTOM.end()));
    set(data, Param::Bottom, key, value.unwrap_or(0));
    set_flag(data, key, BOTTOM_ON, value.is_some());
}

/// 公式ツールで作れる変更か、1つのキーについて確かめる。
pub fn is_valid_change(old: &[u8], new: &[u8], key: usize, limits: Option<Limits>) -> bool {
    if !is_editable(old, key) || !is_editable(new, key) {
        return false;
    }
    let mode_changed = get(old, Param::Mode, key) != get(new, Param::Mode, key);
    let rapid = get(new, Param::Mode, key) == RAPID;
    for param in [Param::Depth, Param::Start, Param::Press, Param::Release] {
        let value = get(new, param, key);
        // モードを変えたときは、そのモードで使う値も正しいか確かめる
        let used = mode_changed && (rapid != (param == Param::Depth));
        if (used || value != get(old, param, key))
            && !(range(new, param, key, limits).is_some_and(|r| r.contains(&value))
                && limits.is_none_or(|l| l.value(l.steps(value)) == value))
        {
            return false;
        }
    }
    let bottom_same = get(old, Param::Bottom, key) == get(new, Param::Bottom, key)
        && bottom(old, key) == bottom(new, key);
    let bottom_valid = match bottom(new, key) {
        Some(value) => BOTTOM.contains(&value),
        None => get(new, Param::Bottom, key) == 0,
    };
    let allowed_flags = if limits.is_some() {
        SEPARATE
    } else {
        CONTINUOUS | BOTTOM_ON | SEPARATE
    };
    let changed_flags = get(old, Param::Flags, key) ^ get(new, Param::Flags, key);
    let split_ok = has_flag(new, key, SEPARATE)
        || (limits.is_some() && !rapid)
        || get(new, Param::Press, key) == get(new, Param::Release, key)
        || (get(old, Param::Press, key) == get(new, Param::Press, key)
            && get(old, Param::Release, key) == get(new, Param::Release, key));
    (bottom_same || bottom_valid)
        && split_ok
        && changed_flags & !allowed_flags == 0
        && get(old, Param::Switch, key) == get(new, Param::Switch, key)
}

pub fn millimeters(value: u16) -> String {
    format!("{}.{:02} mm", value / 100, value % 100)
}

pub fn mode_name(mode: u16) -> &'static str {
    match mode {
        FIXED => "決まった深さで反応",
        RAPID => "ラピッドトリガー",
        _ => "特別な機能",
    }
}
