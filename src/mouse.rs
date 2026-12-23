//! 多くのマウスで共通に使う、設定データの並び。
//!
//! メーカーごとに違う返事を、どの機種でもこの並びに直して画面に渡す。

use crate::definition::{DPI_SIZE, UNREAD};

/// 使用中の段階（0から）。わからないときは `UNKNOWN_LEVEL`
const SELECTED: usize = 0;
const COUNT: usize = 1;
const DPI: usize = 2;
pub const LEVELS: usize = 8;
/// ポーリングレート（Hz）
const RATE: usize = DPI + LEVELS * DPI_SIZE;
/// 受信機と組になっている本体の番号。ロジクールでは、オンボードメモリーの状態
const MODEL: usize = RATE + 2;
/// 段階がない機種の、今のDPI（横と縦）
const NOW: usize = MODEL + 2;
/// 機器が答えた名前
const NAME: usize = NOW + 4;
pub const NAME_SIZE: usize = 48;
const LEN: usize = NAME + NAME_SIZE;

const UNKNOWN_LEVEL: u8 = 0xFF;

/// 読み取った設定。読めなかったものは `None` のままにする。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mouse {
    /// 使用中の段階（0から）
    pub selected: Option<u8>,
    /// 段階ごとのDPI（横、縦）
    pub levels: Vec<(u16, u16)>,
    /// 切り替えに使う段階の数。`levels` より少ないことがある
    pub count: Option<u8>,
    pub rate: Option<u16>,
    pub model: Option<u16>,
    pub now: Option<(u16, u16)>,
    pub name: String,
}

impl Mouse {
    pub fn into_data(self) -> Vec<u8> {
        let mut data = vec![0; LEN];
        data[SELECTED] = self.selected.unwrap_or(UNKNOWN_LEVEL);
        data[COUNT] = self.count.unwrap_or(self.levels.len() as u8);
        for (i, (x, y)) in self.levels.into_iter().take(LEVELS).enumerate() {
            let at = DPI + i * DPI_SIZE;
            data[at] = (x != y).into();
            put(&mut data, at + 1, Some(x));
            put(&mut data, at + 3, Some(y));
        }
        put(&mut data, RATE, self.rate);
        put(&mut data, MODEL, self.model);
        put(&mut data, NOW, self.now.map(|n| n.0));
        put(&mut data, NOW + 2, self.now.map(|n| n.1));
        // 文字の途中で切れないように、入る分だけ入れる
        let mut end = self.name.len().min(NAME_SIZE);
        while !self.name.is_char_boundary(end) {
            end -= 1;
        }
        data[NAME..NAME + end].copy_from_slice(&self.name.as_bytes()[..end]);
        data
    }
}

/// 画面で変えた内容。変わっていないものは `None`
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Edits {
    /// 段階（0から）と、新しいDPI
    pub levels: Vec<(u8, u16)>,
    pub selected: Option<u8>,
    pub rate: Option<u16>,
    pub now: Option<u16>,
}

fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

/// 変えた内容を取り出す。このアプリで変えられない場所が変わっていたらエラーにする。
pub fn edits(old: &[u8], new: &[u8]) -> Result<Edits, String> {
    if old.len() != LEN || new.len() != LEN {
        return Err("設定データの長さが正しくありません".to_owned());
    }
    let mut edits = Edits::default();
    let mut checked = old.to_vec();
    for i in 0..usize::from(new[COUNT]).min(LEVELS) {
        let at = DPI + i * DPI_SIZE;
        if old[at..at + DPI_SIZE] == new[at..at + DPI_SIZE] {
            continue;
        }
        let dpi = word(new, at + 1);
        check_dpi(dpi)?;
        if new[at] != 0 || word(new, at + 3) != dpi {
            return Err("横と縦が違うDPIは書き込めません".to_owned());
        }
        checked[at..at + DPI_SIZE].copy_from_slice(&new[at..at + DPI_SIZE]);
        edits.levels.push((i as u8, dpi));
    }
    if old[SELECTED] != new[SELECTED] {
        if new[SELECTED] >= new[COUNT] {
            return Err("使用中の段階が正しくありません".to_owned());
        }
        checked[SELECTED] = new[SELECTED];
        edits.selected = Some(new[SELECTED]);
    }
    if word(old, RATE) != word(new, RATE) {
        checked[RATE..RATE + 2].copy_from_slice(&new[RATE..RATE + 2]);
        edits.rate = Some(word(new, RATE));
    }
    if old[NOW..NOW + 4] != new[NOW..NOW + 4] {
        let dpi = word(new, NOW);
        check_dpi(dpi)?;
        if word(new, NOW + 2) != dpi {
            return Err("横と縦が違うDPIは書き込めません".to_owned());
        }
        checked[NOW..NOW + 4].copy_from_slice(&new[NOW..NOW + 4]);
        edits.now = Some(dpi);
    }
    if checked != new {
        return Err("変えられない場所が変わっています".to_owned());
    }
    Ok(edits)
}

/// 切り替えに使う段階すべてのDPI（横、縦）
pub fn levels(data: &[u8]) -> Vec<(u16, u16)> {
    (0..usize::from(data[COUNT]).min(LEVELS))
        .map(|i| DPI + i * DPI_SIZE)
        .map(|at| (word(data, at + 1), word(data, at + 3)))
        .collect()
}

pub fn selected(data: &[u8]) -> Option<u8> {
    Some(data[SELECTED]).filter(|s| *s < data[COUNT])
}

/// 受信機と組になっている本体の番号
pub fn model(data: &[u8]) -> Option<u16> {
    Some(word(data, MODEL)).filter(|m| *m != UNREAD)
}

pub fn set_model(data: &mut [u8], model: Option<u16>) {
    put(data, MODEL, model);
}

/// レートと番号の組から、機器に送る番号を探す。
pub fn rate_code(table: &[(u16, u8)], rate: u16) -> Result<u8, String> {
    let found = table.iter().find(|(hz, _)| *hz == rate);
    found
        .map(|(_, code)| *code)
        .ok_or_else(|| format!("この機種では選べないポーリングレートです（{rate} Hz）"))
}

/// キーボードの並び（レートと明るさ）で、変えた内容を取り出す。
pub fn keyboard_edits(old: &[u8], new: &[u8]) -> Result<(Option<u16>, Option<u8>), String> {
    if old.len() != 4 || new.len() != 4 {
        return Err("設定データの長さが正しくありません".to_owned());
    }
    let changed = |at| Some(word(new, at)).filter(|v| *v != word(old, at));
    let percent = match changed(2) {
        Some(value) => Some(
            u8::try_from(value)
                .ok()
                .filter(|p| *p <= 100)
                .ok_or("明るさの値が正しくありません")?,
        ),
        None => None,
    };
    Ok((changed(0), percent))
}

/// 段階を書くと、今のDPIも一緒に変わる。そこだけは、読み直した値を正しいものとする。
pub fn follow_now(sent: &[u8], result: &[u8]) -> Vec<u8> {
    let mut expected = sent.to_vec();
    if sent.len() == LEN && result.len() == LEN && sent[COUNT] != 0 {
        expected[NOW..NOW + 4].copy_from_slice(&result[NOW..NOW + 4]);
    }
    expected
}

/// 段階ごとの縦のDPIだけは、読み直した値を正しいものとする。
pub fn follow_vertical(sent: &[u8], result: &[u8]) -> Vec<u8> {
    let mut expected = sent.to_vec();
    if sent.len() == LEN && result.len() == LEN {
        for at in (0..LEVELS).map(|i| DPI + i * DPI_SIZE) {
            expected[at] = result[at];
            expected[at + 3..at + 5].copy_from_slice(&result[at + 3..at + 5]);
        }
    }
    expected
}

/// このアプリで書き込むDPIの上限
pub const MAX_DPI: u16 = 26_000;

/// どのメーカーの公式ツールでも選べる範囲。細かい範囲は、定義ファイルで決める。
fn check_dpi(dpi: u16) -> Result<(), String> {
    if (50..=MAX_DPI).contains(&dpi) && dpi.is_multiple_of(50) {
        Ok(())
    } else {
        Err(format!("DPIの値が範囲を超えています（{dpi}）"))
    }
}

/// `Field::Value` の値を入れる。
pub fn put(data: &mut [u8], at: usize, value: Option<u16>) {
    data[at..at + 2].copy_from_slice(&value.unwrap_or(UNREAD).to_le_bytes());
}

/// 段階の数が正しい範囲かを確かめる。
pub fn check_count(count: u8, max: usize) -> Result<usize, String> {
    let count = usize::from(count);
    if (1..=max).contains(&count) {
        Ok(count)
    } else {
        Err(format!("DPIの段階の数が正しくありません（{count}）"))
    }
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample(levels: usize) -> Mouse {
    let dpi = [400, 800, 1600, 3200, 6400, 12_800, 25_600, 26_000];
    Mouse {
        selected: Some(1),
        levels: dpi[..levels].iter().map(|d| (*d, *d)).collect(),
        count: Some(4.min(levels) as u8),
        rate: Some(1000),
        model: None,
        now: Some((800, 800)),
        name: "PRO X SUPERLIGHT".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unread_values_are_marked() {
        let data = Mouse::default().into_data();
        assert_eq!((data[SELECTED], data[COUNT]), (UNKNOWN_LEVEL, 0));
        assert_eq!(data[RATE..NAME], [0xFF; 8]);
        // 長い名前は、文字の途中で切らない
        let long = Mouse {
            name: format!("a{}", "あ".repeat(20)),
            ..Mouse::default()
        };
        let data = long.into_data();
        assert_eq!(data[NAME + 46..], [0, 0]);
        assert!(std::str::from_utf8(&data[NAME..]).is_ok());
    }

    #[test]
    fn split_axes_are_kept() {
        let mouse = Mouse {
            selected: Some(0),
            levels: vec![(800, 400)],
            ..Mouse::default()
        };
        assert_eq!(mouse.into_data()[..7], [0, 1, 1, 0x20, 3, 0x90, 1]);
    }
}
