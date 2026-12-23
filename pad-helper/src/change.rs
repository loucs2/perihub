//! 設定を変える部分。公式ソフトのこの機種の画面で変えられる項目だけを扱う。

use crate::keys::{self, BUTTONS, Key, MACRO_SIZE, RAW_SIZE};

const SLEEP_MINUTES: [u8; 5] = [0, 1, 5, 10, 20];
const VIBRATION_LEVELS: [u8; 5] = [0, 25, 50, 75, 100];

/// 部品から読み取ったままの設定
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raw {
    /// スリープまでの時間（2バイト）と、自動スリープの設定
    pub params: [u8; 3],
    /// 先頭の2つが、左右の振動の強さ
    pub vibration: [u8; 6],
    /// 左右のトリガー
    pub triggers: [[u8; 16]; 2],
    /// 左右のスティック
    pub sticks: [[u8; 22]; 2],
    /// ホームのライト。名前の番号と、色4つ分（先頭だけを使う）
    pub light: [u8; 17],
    /// ボタンの割り当て。並びは `keys::BUTTONS`
    pub keys: [[u8; RAW_SIZE]; BUTTONS.len()],
    /// L4とR4のマクロの1手目
    pub macros: [[u8; MACRO_SIZE]; 2],
}

/// 書き込む内容1つ分
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    Params([u8; 3]),
    Vibration([u8; 6]),
    Trigger([u8; 16]),
    Stick([u8; 22]),
    Light([u8; 17]),
    Key([u8; RAW_SIZE]),
}

/// コントローラーとのやり取り。テストでは偽物に差し替える。
pub trait Pad {
    fn read(&mut self) -> Result<Raw, String>;
    fn write(&mut self, record: &Record) -> Result<(), String>;
}

const TRIGGERS: usize = 3;
const TRIGGER: usize = 3;
const STICKS: usize = TRIGGERS + TRIGGER * 2;
const STICK: usize = 11;
/// 自動でのオン・オフ
const AUTO: usize = STICKS + STICK * 2;
/// 色相（2バイト）、彩度、明るさ
const LIGHT: usize = AUTO + 1;
const KEYS: usize = LIGHT + 4;
const LEN: usize = KEYS + keys::SIZE * BUTTONS.len();

/// アプリとやり取りする値。並びはアプリの `src/gamesir.rs` と同じ（電池の残量は除く）。
///
/// スリープ、左の振動、右の振動、
/// 左右のトリガー（ヘアトリガー、始まり、終わり）、
/// 左右のスティック（軌道、デッドゾーンの始まりと終わり、アンチデッドゾーンの始まりと終わり、
/// カーブの種類、カーブの強さ、カーブの最初の点と最後の点の横・縦）、
/// 自動でのオン・オフ、ホームのライト（色相の2バイト、彩度、明るさ）、
/// ボタンの割り当て（1個8バイト。`keys::BUTTONS` の順）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Values([u8; LEN]);

impl Values {
    /// `10,75,75,…` の形
    pub fn parse(text: &str) -> Option<Self> {
        let list: Vec<u8> = text
            .split(',')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        Some(Self(list.try_into().ok()?))
    }

    fn of(raw: &Raw) -> Result<Self, String> {
        let mut v = [0; LEN];
        v[0] = u16::from_le_bytes([raw.params[0], raw.params[1]]).min(255) as u8;
        v[1..3].copy_from_slice(&raw.vibration[..2]);
        for (side, t) in raw.triggers.iter().enumerate() {
            let at = TRIGGERS + side * TRIGGER;
            // トリガーの終わりだけは、端からの距離で入っている（公式ソフトと同じ直し方）
            v[at..at + TRIGGER].copy_from_slice(&[t[1], t[4], 100u8.saturating_sub(t[12])]);
        }
        for (side, s) in raw.sticks.iter().enumerate() {
            let at = STICKS + side * STICK;
            v[at..at + STICK].copy_from_slice(&[
                s[8], s[10], s[18], s[11], s[19], s[20], s[21], s[12], s[13], s[16], s[17],
            ]);
        }
        v[AUTO] = raw.params[2];
        v[LIGHT..LIGHT + 4].copy_from_slice(&raw.light[1..5]);
        for (i, own) in BUTTONS.into_iter().enumerate() {
            let key = keys::from_raw(own, &raw.keys[i], macro_of(raw, i)).ok_or("key-number")?;
            keys::set(&mut v, KEYS, i, key);
        }
        Ok(Self(v))
    }

    fn key(&self, index: usize) -> Key {
        keys::get(&self.0, KEYS, index)
    }

    /// `raw`（読み取った値が `old`）のうち、変えてよい場所だけを書き換える。
    fn put_into(&self, raw: &Raw, old: &Self) -> Raw {
        let mut new = *raw;
        if self.0[0] != old.0[0] {
            new.params[..2].copy_from_slice(&[self.0[0], 0]);
        }
        new.vibration[..2].copy_from_slice(&self.0[1..3]);
        for (side, t) in new.triggers.iter_mut().enumerate() {
            let at = TRIGGERS + side * TRIGGER;
            if self.0[at..at + TRIGGER] != old.0[at..at + TRIGGER] {
                t[1] = self.0[at];
                t[4] = self.0[at + 1];
                t[12] = 100u8.saturating_sub(self.0[at + 2]);
            }
        }
        for (side, s) in new.sticks.iter_mut().enumerate() {
            let at = STICKS + side * STICK;
            for (i, place) in [8, 10, 18, 11, 19, 20, 21].into_iter().enumerate() {
                s[place] = self.0[at + i];
            }
        }
        new.params[2] = self.0[AUTO];
        new.light[1..5].copy_from_slice(&self.0[LIGHT..LIGHT + 4]);
        for (i, own) in BUTTONS.into_iter().enumerate() {
            if self.key(i) != old.key(i) {
                new.keys[i] = key_record(own, &self.key(i));
            }
        }
        new
    }

    /// 変わった項目が、公式ソフトの範囲に入っているか
    fn is_allowed_from(&self, old: &Self) -> bool {
        let key_allowed = |i: usize| {
            let (new, old) = (self.key(i), old.key(i));
            new == old || (keys::is_changeable(&old) && keys::is_valid(BUTTONS[i], &new))
        };
        let (new, old) = (&self.0, &old.0);
        let one_of = |i: usize, list: &[u8]| new[i] == old[i] || list.contains(&new[i]);
        let changed = |at: usize, len: usize| new[at..at + len] != old[at..at + len];
        let trigger = |side: usize| {
            let at = TRIGGERS + side * TRIGGER;
            let (start, end) = (new[at + 1], new[at + 2]);
            !changed(at, TRIGGER) || (one_of(at, &[0, 1]) && start < end && end <= 100)
        };
        let stick = |side: usize| {
            let at = STICKS + side * STICK;
            let v = &new[at..at + STICK];
            !changed(at, STICK)
                || (one_of(at, &[0, 1])
                    && one_of(at + 5, &[0, 1, 2])
                    && v[1] < v[2]
                    && v[2] <= 100
                    && v[3] < v[4]
                    && v[4] <= 100
                    && v[6] <= 100
                    // カーブの点を追い越さない
                    && (v[1] < v[7] || v[1] == old[at + 1])
                    && (v[3] < v[8] || v[3] == old[at + 3])
                    && (v[2] > v[9] || v[2] == old[at + 2])
                    && (v[4] > v[10] || v[4] == old[at + 4]))
        };
        let light = || {
            let v = &new[LIGHT..LIGHT + 4];
            !changed(LIGHT, 4)
                || (u16::from_le_bytes([v[0], v[1]]) <= 360
                    && (1..=100).contains(&v[2])
                    && v[3] <= 100)
        };
        one_of(0, &SLEEP_MINUTES)
            && one_of(1, &VIBRATION_LEVELS)
            && one_of(2, &VIBRATION_LEVELS)
            && (0..2).all(|side| trigger(side) && stick(side))
            && one_of(AUTO, &[0, 1])
            && light()
            && (0..BUTTONS.len()).all(key_allowed)
    }
}

/// マクロを入れられるのは、最後の2つ（L4とR4）だけ
fn macro_of(raw: &Raw, index: usize) -> Option<&[u8; MACRO_SIZE]> {
    raw.macros.get(index.checked_sub(keys::TARGETS)?)
}

/// 割り当てを、公式ソフトが書き込む形にする。
fn key_record(own: u8, key: &Key) -> [u8; RAW_SIZE] {
    let codes = match keys::codes(key) {
        // 元の役割のままにするときは、自分の番号を入れる
        [] => &[own],
        codes => codes,
    };
    let mut raw = [0; RAW_SIZE];
    raw[7] = own;
    raw[8] = key[keys::TOGGLE];
    raw[9] = key[keys::TURBO];
    raw[10] = key[keys::TURBO];
    raw[11] = key[keys::KIND];
    raw[12] = codes.len() as u8;
    raw[13..13 + codes.len()].copy_from_slice(codes);
    raw
}

/// 変わったところだけを、公式ソフトと同じ形にする。
fn records(old: &Raw, new: &Raw) -> Vec<Record> {
    let mut list = Vec::new();
    if old.params != new.params {
        list.push(Record::Params(new.params));
    }
    if old.vibration != new.vibration {
        list.push(Record::Vibration(new.vibration));
    }
    for side in 0..2 {
        if old.triggers[side] != new.triggers[side] {
            let mut t = new.triggers[side];
            // 読み取りでは左右の番号が入らないので、書き込むときに入れる
            t[0] = side as u8;
            list.push(Record::Trigger(t));
        }
    }
    for side in 0..2 {
        if old.sticks[side] != new.sticks[side] {
            let mut s = new.sticks[side];
            s[..8].copy_from_slice(&[side as u8, 0, side as u8, 0, 0, 0, 0, 0]);
            list.push(Record::Stick(s));
        }
    }
    if old.light != new.light {
        let mut light = [0; 17];
        light[1..5].copy_from_slice(&new.light[1..5]);
        list.push(Record::Light(light));
    }
    for (old, new) in old.keys.iter().zip(&new.keys) {
        if old != new {
            list.push(Record::Key(*new));
        }
    }
    list
}

/// 設定を `old` から `new` に変える。
///
/// `before_writing` は、最初の書き込みの直前に1回だけ呼ぶ。
/// 呼ばれる前に失敗したときは、何も書き込んでいない。
pub fn apply(
    pad: &mut dyn Pad,
    old: Values,
    new: Values,
    before_writing: impl FnOnce(),
) -> Result<(), String> {
    if old == new {
        return Err("no-change".to_owned());
    }
    let now = pad.read()?;
    if Values::of(&now)? != old {
        return Err("changed-since-reading".to_owned());
    }
    let next = new.put_into(&now, &old);
    // 変えてはいけない場所の変更は、書き換えたあとの値が合わなくなるので、ここで止まる
    if !new.is_allowed_from(&old) || Values::of(&next)? != new {
        return Err("not-allowed".to_owned());
    }
    let list = records(&now, &next);

    before_writing();
    for record in &list {
        pad.write(record)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        raw: Raw,
        written: Vec<Record>,
        fail: bool,
    }

    impl Pad for Fake {
        fn read(&mut self) -> Result<Raw, String> {
            Ok(self.raw)
        }
        fn write(&mut self, record: &Record) -> Result<(), String> {
            self.written.push(*record);
            if self.fail {
                Err("set -11".to_owned())
            } else {
                Ok(())
            }
        }
    }

    const TRIGGER_RAW: [u8; 16] = [0, 1, 0, 0, 5, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0];
    const STICK_RAW: [u8; 22] = [
        0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 0, 25, 25, 50, 50, 75, 75, 100, 100, 0, 100,
    ];

    const LIGHT_RAW: [u8; 17] = [0, 0, 0, 100, 16, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    /// 何も入っていないマクロ
    const MACRO_RAW: [u8; 16] = [36, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

    /// 元の役割のままのとき、実機が返す形
    fn own_key(own: u8) -> [u8; RAW_SIZE] {
        let mut raw = [0; RAW_SIZE];
        (raw[7], raw[11]) = (own, 1);
        raw
    }

    /// 実機から読んだ値
    fn fake() -> Fake {
        Fake {
            raw: Raw {
                params: [20, 0, 1],
                vibration: [75, 75, 0, 0, 7, 8],
                triggers: [TRIGGER_RAW; 2],
                sticks: [STICK_RAW; 2],
                light: LIGHT_RAW,
                keys: BUTTONS.map(own_key),
                macros: [MACRO_RAW; 2],
            },
            written: Vec::new(),
            fail: false,
        }
    }

    fn old() -> Values {
        Values::of(&fake().raw).unwrap()
    }

    fn with(edits: &[(usize, u8)]) -> Values {
        let mut values = old();
        for (i, value) in edits {
            values.0[*i] = *value;
        }
        values
    }

    fn run(pad: &mut Fake, old: Values, new: Values) -> (Result<(), String>, bool) {
        let mut started = false;
        let result = apply(pad, old, new, || started = true);
        (result, started)
    }

    #[test]
    fn values_follow_the_app_layout() {
        let text = "20,75,75,1,5,95,1,5,95,0,5,100,0,100,0,100,25,25,75,75,0,5,100,0,100,0,100,25,25,75,75";
        let keys = ",1,0,0,0,0,0,0,0".repeat(BUTTONS.len());
        let text = &format!("{text},1,0,0,100,16{keys}");
        assert_eq!(Values::parse(text), Some(old()));
        for text in [
            "",
            "20,75",
            &format!("{text},1"),
            &text.replace("95", "256"),
            &text.replace("95", "a"),
        ] {
            assert_eq!(Values::parse(text), None, "{text}");
        }
    }

    #[test]
    fn writes_only_what_changed_and_keeps_the_rest() {
        let mut trigger = TRIGGER_RAW;
        (trigger[0], trigger[1], trigger[4], trigger[12]) = (1, 0, 10, 20);
        let mut stick = STICK_RAW;
        (stick[0], stick[2], stick[8], stick[10], stick[20]) = (1, 1, 1, 8, 2);
        for (edits, expected) in [
            (vec![(0, 10)], Record::Params([10, 0, 1])),
            (vec![(2, 0)], Record::Vibration([75, 0, 0, 0, 7, 8])),
            (vec![(6, 0), (7, 10), (8, 80)], Record::Trigger(trigger)),
            (vec![(20, 1), (21, 8), (25, 2)], Record::Stick(stick)),
        ] {
            let mut pad = fake();
            assert_eq!(run(&mut pad, old(), with(&edits)), (Ok(()), true));
            assert_eq!(pad.written, [expected]);
        }
    }

    fn with_key(index: usize, key: Key) -> Values {
        let mut values = old();
        keys::set(&mut values.0, KEYS, index, key);
        values
    }

    /// 公式ソフトが書き込む形と同じになること
    #[test]
    fn buttons_and_light_are_written_like_the_official_app() {
        let l4 = keys::TARGETS;
        let mut fast = keys::pad(36, &[1, 7]);
        (fast[keys::TOGGLE], fast[keys::TURBO]) = (1, 30);
        for (key, expected) in [
            (keys::pad(36, &[1]), [0, 0, 0, 1, 1, 1, 0, 0, 0]),
            (fast, [1, 30, 30, 1, 2, 1, 7, 0, 0]),
            (keys::pad(36, &[255]), [0, 0, 0, 1, 1, 255, 0, 0, 0]),
            (keys::keyboard(1, 6), [0, 0, 0, 2, 2, 1, 6, 0, 0]),
            (keys::mouse(255, 0), [0, 0, 0, 3, 4, 0, 0, 255, 0]),
            (keys::media(16), [0, 0, 0, 4, 4, 0, 0, 0, 16]),
        ] {
            let mut pad = fake();
            assert_eq!(run(&mut pad, old(), with_key(l4, key)), (Ok(()), true));
            let mut raw = [0; RAW_SIZE];
            raw[7] = 36;
            raw[8..17].copy_from_slice(&expected);
            assert_eq!(pad.written, [Record::Key(raw)]);
            // 書いた形を読み直すと、同じ割り当てになる
            assert_eq!(keys::from_raw(36, &raw, Some(&MACRO_RAW)), Some(key));

            // 元に戻すときは、自分の番号を入れる
            pad.raw.keys[l4] = raw;
            pad.written.clear();
            let now = Values::of(&pad.raw).unwrap();
            assert_eq!(run(&mut pad, now, old()), (Ok(()), true));
            let mut own = own_key(36);
            (own[12], own[13]) = (1, 36);
            assert_eq!(pad.written, [Record::Key(own)]);
            assert_eq!(keys::from_raw(36, &own, None), Some(keys::pad(36, &[])));
        }

        let mut pad = fake();
        let new = with(&[(LIGHT, 104), (LIGHT + 1, 1), (AUTO, 0)]);
        assert_eq!(run(&mut pad, old(), new).0, Ok(()));
        let mut light = LIGHT_RAW;
        (light[1], light[2]) = (104, 1);
        assert_eq!(
            pad.written,
            [Record::Params([20, 0, 0]), Record::Light(light)]
        );
    }

    #[test]
    fn strange_buttons_are_refused() {
        let a = 0;
        let mut turbo = keys::pad(1, &[]);
        turbo[keys::TURBO] = 31;
        let mut toggle = keys::pad(1, &[]);
        toggle[keys::TOGGLE] = 2;
        let mut rest = keys::pad(1, &[0]);
        rest[5] = 9;
        for key in [
            // 背面のボタン、同じボタンが2回、4個、無効と一緒
            keys::pad(1, &[36]),
            keys::pad(1, &[2, 2]),
            keys::pad(1, &[2, 3, 4, 5]),
            keys::pad(1, &[2, 255]),
            // 一覧にないキー、右のWin、押すキーが4つ
            keys::keyboard(0, 0x65),
            keys::keyboard(0x80, 4),
            keys::keyboard(7, 4),
            keys::keyboard(0, 0),
            keys::mouse(1, 1),
            keys::mouse(2, 0),
            keys::mouse(0, 0x20),
            keys::media(0),
            keys::media(3),
            turbo,
            toggle,
            rest,
            [5, 0, 0, 0, 0, 0, 0, 0],
            [0; 8],
        ] {
            let mut pad = fake();
            let (result, started) = run(&mut pad, old(), with_key(a, key));
            assert!(
                result.is_err() && !started && pad.written.is_empty(),
                "{key:?}"
            );
        }

        // マクロが入っているボタンは変えない
        let mut pad = fake();
        pad.raw.macros[1][6] = 1;
        let now = Values::of(&pad.raw).unwrap();
        assert_eq!(now.key(18)[keys::KIND], keys::MACRO);
        let (result, started) = run(&mut pad, now, old());
        assert!(result.is_err() && !started && pad.written.is_empty());

        // 番号が食い違ったら、読み取りの時点で止める
        pad.raw.keys[3][7] = 9;
        assert!(Values::of(&pad.raw).is_err());
    }

    #[test]
    fn refuses_before_writing() {
        let refused = [
            vec![],
            vec![(0, 15)],
            vec![(1, 80)],
            vec![(2, 101)],
            // トリガー：公式の画面にない種類、始まりと終わりが逆、範囲の外
            vec![(3, 2)],
            vec![(4, 95)],
            vec![(5, 5)],
            vec![(8, 101)],
            // スティック：カーブの点を追い越す、範囲の外、選べない種類
            vec![(9, 2)],
            vec![(10, 25)],
            vec![(11, 75)],
            vec![(12, 25)],
            vec![(13, 75)],
            vec![(13, 101)],
            vec![(14, 3)],
            vec![(15, 101)],
            // カーブの点は変えられない
            vec![(16, 30)],
            vec![(19, 80)],
            vec![(30, 80)],
            // 自動でのオン・オフ、色相361度、彩度0%と101%、明るさ101%
            vec![(AUTO, 2)],
            vec![(LIGHT, 105), (LIGHT + 1, 1)],
            vec![(LIGHT + 2, 0)],
            vec![(LIGHT + 2, 101)],
            vec![(LIGHT + 3, 101)],
            // 正しい変更に、いけない変更が混ざっている
            vec![(0, 10), (27, 30)],
        ];
        for edits in refused {
            let mut pad = fake();
            let (result, started) = run(&mut pad, old(), with(&edits));
            assert!(result.is_err() && !started, "{edits:?}");
            assert!(pad.written.is_empty());
        }
        // 読み取ったあとに、ほかで変えられていた
        let mut pad = fake();
        pad.raw.sticks[1][10] = 9;
        let (result, started) = run(&mut pad, old(), with(&[(0, 10)]));
        assert!(result.is_err() && !started && pad.written.is_empty());
    }

    #[test]
    fn stops_at_the_first_failure() {
        let mut pad = fake();
        pad.fail = true;
        let (result, started) = run(&mut pad, old(), with(&[(0, 10), (1, 50)]));
        assert!(result.is_err() && started);
        assert_eq!(pad.written.len(), 1);
    }
}
