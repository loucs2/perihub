//! STORIA Mercury 65 との通信。
//!
//! 命令の番号と手順は、公式ツール（https://mercury65.i-chain.co.jp/）と同じ。
//! 調べた内容と根拠は docs/storia-mercury-65.md にまとめてある。
//! この機種は、1バイト違うだけで書き込み、初期化、キャリブレーションになるので、
//! 読み取りは決めた命令と全部のバイトが同じものだけ、書き込みは形を全部確かめたものだけを送る。
//! 実機ではまだ確かめていないので、書き込みは「実機では未確認」扱いにする。

use std::time::Duration;

use crate::keyboard::{self, Limits, Param};
use crate::link::{self, Driver, Port};

/// 通信口の番号（report ID）は1。そのあとに63バイトが続く
const REPORT_ID: u8 = 1;
const REPORT_SIZE: usize = 64;
const TIMEOUT: Duration = Duration::from_millis(1000);

/// 63バイトのうち、先頭に入れる内容。残りはすべて0にする。
type Command = [u8; 8];

const INFO: Command = [13, 0, 0, 0, 0, 0, 0, 0];
const FEATURES: Command = [1, 0, 0, 0, 0, 0, 0, 0];
const TRAVEL: Command = [33, 0, 0, 0, 24, 4, 0, 0];
/// 7つ目が1だと書き込みになる
const RATE: Command = [33, 0, 0, 0, 1, 9, 0, 0];

fn key_command(code: usize) -> Command {
    let (row, column) = (code / COLUMNS, code % COLUMNS);
    [33, 0, 0, 0, 24, 5, row as u8, column as u8]
}

const PRODUCT: &str = "KG648UHERGB";
/// キーボードの中でのキーの番号は「行×22＋列」
const COLUMNS: usize = 22;
/// 公式ツールの表（config/keys/KG648UHERGB.json）にあるキーの番号
#[rustfmt::skip]
const KEYS: [usize; 68] = [
    22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 36, 38,
    44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 54, 55, 56, 58, 60,
    66, 68, 69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 80, 82,
    88, 90, 91, 92, 93, 94, 95, 96, 97, 98, 99, 101, 103, 104,
    110, 111, 112, 116, 119, 121, 122, 124, 125, 126,
];

/// 設定データの中でのキーの番号。使っているのは1〜5行目の17列だけなので、詰めて並べる。
/// 定義ファイルの index も、この番号で書く。
const fn slot(code: usize) -> usize {
    (code / COLUMNS - 1) * 17 + code % COLUMNS
}

// キーごとの設定のあとに続ける項目。定義ファイルの offset と同じ
const RATE_AT: usize = keyboard::LEN;
const RATE_SUPPORTED: usize = RATE_AT + 1;
const LIMITS: usize = RATE_SUPPORTED + 1;
const LEN: usize = LIMITS + Limits::SIZE;

/// 特別な機能として扱い、値を出さない
const OTHER_MODE: u16 = 2;

fn report(command: Command) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[0] = REPORT_ID;
    report[1..9].copy_from_slice(&command);
    report
}

fn is_allowed(sent: &[u8]) -> bool {
    [INFO, FEATURES, TRAVEL, RATE]
        .into_iter()
        .chain(KEYS.map(key_command))
        .any(|command| report(command) == sent)
}

/// 選べるレートの番号（1000、2000、4000、8000 Hz）
const RATES: [u8; 4] = [1, 2, 4, 8];

/// レートを書く命令
fn write_rate(code: u8) -> Vec<u8> {
    report([33, 0, 0, 0, 0, 9, 1, code])
}

/// 同じ内容にするキーをまとめて書く命令。`values` は順に、深さ、押す距離、戻す距離（目盛りの数）
fn write_keys(mode: u8, codes: &[usize], values: [u16; 3]) -> Vec<u8> {
    let mut report = report([33, 0, 0, 0, 24, mode, 0, 0]);
    let body = &mut report[1..];
    for code in codes {
        body[6 + code % COLUMNS] |= 1 << (code / COLUMNS);
    }
    // 深さだけが2か所にある
    let [depth, press, release] = values.map(u16::to_be_bytes);
    body[28..36].copy_from_slice(&[
        depth[1], depth[1], press[1], release[1], depth[0], depth[0], press[0], release[0],
    ]);
    report
}

/// 書き込みの命令のうち、レートとキーの設定だけを許す。
///
/// 6つ目が1つ違うだけで初期化やキャリブレーションになるので、作り直して全部のバイトを比べる。
fn is_allowed_write(sent: &[u8]) -> bool {
    if sent.len() != REPORT_SIZE {
        return false;
    }
    if RATES.iter().any(|code| write_rate(*code) == sent) {
        return true;
    }
    let body = &sent[1..];
    let codes: Vec<usize> = KEYS
        .into_iter()
        .filter(|code| body[6 + code % COLUMNS] >> (code / COLUMNS) & 1 == 1)
        .collect();
    let value = |low: usize, high: usize| u16::from_be_bytes([body[high], body[low]]);
    let values = [value(28, 32), value(30, 34), value(31, 35)];
    [0, 12, 13].contains(&body[5])
        && !codes.is_empty()
        && values[0] != 0
        && (body[5] == 0 || values[1] != 0 && values[2] != 0)
        && write_keys(body[5], &codes, values) == sent
}

/// 順に、モード、深さと押す・戻す距離（目盛りの数）
type KeyValues = (u8, [u16; 3]);

/// キー1つ分の、機器に送る内容
fn key_values(data: &[u8], limits: Limits, key: usize) -> KeyValues {
    let get = |param| keyboard::get(data, param, key);
    let rapid = get(Param::Mode) == keyboard::RAPID;
    let separate = rapid && keyboard::has_flag(data, key, keyboard::SEPARATE);
    let depth = get(if rapid { Param::Start } else { Param::Depth });
    let press = get(Param::Press);
    let release = if rapid && !separate {
        press
    } else {
        get(Param::Release)
    };
    let mode = match (rapid, separate) {
        (false, _) => 0,
        (true, false) => 12,
        (true, true) => 13,
    };
    (mode, [depth, press, release].map(|v| limits.steps(v)))
}

/// 命令を送り、返事（63バイト）を待つ。
///
/// キーごとの返事には、どのキーのものかが書かれていない。送り直すと返事がずれて
/// 違うキーの値になるおそれがあるので、1回だけ送り、届かなければやめる。
fn exchange(port: &dyn Port, command: Command) -> Result<Vec<u8>, String> {
    let report = report(command);
    if !is_allowed(&report) {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    port.send(&report)?;
    let reply = link::wait_for(port, TIMEOUT, |r| {
        r.len() == REPORT_SIZE
            && r[0] == REPORT_ID
            && r[1] == command[0]
            // 33番の返事は、何の返事かが6つ目に入る
            && (command[0] != 33 || r[6] == command[5])
    })?;
    reply
        .map(|r| r[1..].to_vec())
        .ok_or_else(|| "キーボードから返事がありませんでした".to_owned())
}

/// 届いた「,」区切りの文字から、製品名を取り出す。
fn product(reply: &[u8]) -> String {
    let text: Vec<u8> = reply[5..].iter().copied().take_while(|b| *b != 0).collect();
    let text = String::from_utf8_lossy(&text);
    text.split(',').nth(4).unwrap_or_default().trim().to_owned()
}

/// 深さの1目盛りの大きさ（0.001 mm単位）と、選べる範囲。
fn limits(reply: &[u8], precise: bool) -> Option<Limits> {
    let max = u16::from_be_bytes([reply[9], reply[6]]);
    let unit = match reply[7] {
        0 => 10,
        unit => u16::from(unit),
    };
    let step = if precise { unit } else { unit * 10 };
    // 最小が0のときの決まりは、公式ツールと同じ
    let min = match (reply[10], step) {
        (0, 40) => 3,
        (0, 80 | 100) => 1,
        (min, _) => u16::from(min),
    };
    Some(Limits {
        min: min.checked_mul(step)?,
        max: max.checked_mul(step).filter(|max| *max > 0)?,
        rapid_max: max.div_ceil(2) * step,
        step,
    })
}

pub struct Storia;

impl Driver for Storia {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        link::discard_old(port)?;
        let product = product(&exchange(port, INFO)?);
        if product != PRODUCT {
            return Err(format!(
                "確認していない種類のキーボードです（製品名「{product}」）"
            ));
        }
        let features = exchange(port, FEATURES)?;
        let (has_rate, precise) = (features[17] & 8 != 0, features[18] & 1 != 0);

        let limits = limits(&exchange(port, TRAVEL)?, precise)
            .ok_or("キーボードから届いた深さの範囲が、正しい値ではありませんでした")?;
        let mut data = vec![0; LEN];
        limits.write(&mut data, LIMITS);
        // 0.01 mm単位に直す
        let distance = |low: u8, high: u8| limits.value(u16::from_be_bytes([high, low]));
        for code in KEYS {
            let r = exchange(port, key_command(code))?;
            let travel = distance(r[7], r[11]);
            let (mode, flags) = match r[6] {
                0 => (keyboard::FIXED, 0),
                12 => (keyboard::RAPID, 0),
                13 => (keyboard::RAPID, keyboard::SEPARATE),
                _ => (OTHER_MODE, 0),
            };
            for (param, value) in [
                (Param::Mode, mode),
                (Param::Flags, flags),
                (Param::Depth, travel),
                (Param::Start, travel),
                (Param::Press, distance(r[9], r[13])),
                (Param::Release, distance(r[10], r[14])),
            ] {
                keyboard::set(&mut data, param, slot(code), value);
            }
        }
        if has_rate {
            data[RATE_SUPPORTED] = 1;
            data[RATE_AT] = exchange(port, RATE)?[6];
        }
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        if old.len() != LEN || new.len() != LEN || old[LIMITS..] != new[LIMITS..] {
            return Err("設定データの形が正しくありません".to_owned());
        }
        let limits = Limits::read(new, LIMITS);
        // 同じ内容にするキーは、1つの命令にまとめる
        let mut groups: Vec<(KeyValues, Vec<usize>)> = Vec::new();
        for code in KEYS {
            let key = slot(code);
            let changed = keyboard::PARAMS
                .iter()
                .any(|p| keyboard::get(old, *p, key) != keyboard::get(new, *p, key));
            if !changed {
                continue;
            }
            let values = key_values(new, limits, key);
            match groups.iter_mut().find(|(v, _)| *v == values) {
                Some((_, codes)) => codes.push(code),
                None => groups.push((values, vec![code])),
            }
        }
        let mut commands: Vec<_> = groups
            .iter()
            .map(|((mode, values), codes)| write_keys(*mode, codes, *values))
            .collect();
        if old[RATE_AT] != new[RATE_AT] {
            if new[RATE_SUPPORTED] != 1 {
                return Err("この版では、レートを変えられません".to_owned());
            }
            commands.push(write_rate(new[RATE_AT]));
        }
        if commands.iter().all(|c| is_allowed_write(c)) {
            Ok(commands)
        } else {
            Err("選べない値が入っています".to_owned())
        }
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        if !is_allowed_write(command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        link::discard_old(port)?;
        port.send(command)?;
        // 書けたかどうかは、あとで読み直して確かめる
        link::wait_for(port, TIMEOUT, |r| {
            r.len() == REPORT_SIZE && r[..2] == command[..2] && r[6] == command[6]
        })
        .map(drop)
    }

    /// 機器は、深さを1つだけ持つ。使っていない項目は、機器に入る形にそろえて比べる。
    fn expected(&self, sent: &[u8], _result: &[u8]) -> Vec<u8> {
        let mut expected = sent.to_vec();
        for key in KEYS
            .map(slot)
            .into_iter()
            .filter(|k| keyboard::is_editable(sent, *k))
        {
            let get = |param| keyboard::get(sent, param, key);
            let rapid = get(Param::Mode) == keyboard::RAPID;
            let depth = get(if rapid { Param::Start } else { Param::Depth });
            keyboard::set(&mut expected, Param::Depth, key, depth);
            keyboard::set(&mut expected, Param::Start, key, depth);
            if !rapid {
                keyboard::set(&mut expected, Param::Flags, key, 0);
            } else if !keyboard::has_flag(sent, key, keyboard::SEPARATE) {
                keyboard::set(&mut expected, Param::Release, key, get(Param::Press));
            }
        }
        expected
    }
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let mut data = vec![0; LEN];
    let limits = Limits {
        min: 100,
        max: 4000,
        rapid_max: 2000,
        step: 100,
    };
    limits.write(&mut data, LIMITS);
    for code in KEYS {
        // W、A、S、D
        let wasd = [46, 68, 69, 70].contains(&code);
        let depth = if wasd { 50 } else { 200 };
        for (param, value) in [
            (Param::Mode, u16::from(wasd)),
            (Param::Flags, if wasd { keyboard::SEPARATE } else { 0 }),
            (Param::Depth, depth),
            (Param::Start, depth),
            (Param::Press, 30),
            (Param::Release, if wasd { 20 } else { 30 }),
        ] {
            keyboard::set(&mut data, param, slot(code), value);
        }
    }
    data[RATE_AT] = 8;
    data[RATE_SUPPORTED] = 1;
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::{Field, load_all};
    use crate::link::fake::FakePort;
    use std::collections::HashSet;

    /// 公式ツールと同じ並びで返事をする、偽のキーボード。`change` で返事を変える。
    fn keyboard(change: impl Fn(&[u8], &mut [u8]) + 'static) -> FakePort {
        FakePort::new(move |sent| {
            let body = &sent[1..];
            let mut reply = vec![0; 63];
            reply[0] = body[0];
            match body[0] {
                13 => {
                    let text = b"a,b,c,d,KG648UHERGB,V1_13_15\0";
                    reply[4] = text.len() as u8;
                    reply[5..5 + text.len()].copy_from_slice(text);
                }
                1 => reply[17] = 8,
                _ => reply[5] = body[5],
            }
            match (body[0], body[5]) {
                // 最大40目盛り、1目盛り0.10 mm、最小1目盛り
                (33, 4) => reply[6..11].copy_from_slice(&[40, 10, 0, 0, 1]),
                (33, 9) => reply[6] = 8,
                (33, 5) => {
                    let code = usize::from(body[6]) * COLUMNS + usize::from(body[7]);
                    let wasd = [46, 68, 69, 70].contains(&code);
                    reply[6] = if wasd { 13 } else { 0 };
                    reply[7] = if wasd { 5 } else { 20 };
                    reply[9] = 3;
                    reply[10] = if wasd { 2 } else { 3 };
                }
                _ => {}
            }
            change(body, &mut reply);
            let mut report = vec![REPORT_ID];
            report.extend(reply);
            vec![report]
        })
    }

    #[test]
    fn reads_the_settings() {
        let port = keyboard(|_, _| {});
        assert_eq!(Storia.read(&port).unwrap(), sample());
        let sent = port.sent.borrow();
        assert_eq!(sent.len(), 4 + KEYS.len());
        assert!(sent.iter().all(|s| s.len() == 64 && is_allowed(s)));
        // 「ポーリングレートを読む」が、「書く」になっていないこと
        let rates: Vec<_> = sent.iter().filter(|s| s[1] == 33 && s[6] == 9).collect();
        assert_eq!(rates.len(), 1);
        assert_eq!(rates[0][7], 0);
    }

    /// 書き込み、初期化、キャリブレーションの命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        for body in [
            // トリガーの設定の初期化と、キャリブレーション
            [33, 0, 0, 0, 24, 6, 0, 0],
            [33, 0, 0, 0, 24, 8, 0, 0],
            [33, 0, 0, 0, 24, 8, 1, 0],
            [33, 0, 0, 0, 24, 15, 0, 0],
            [33, 0, 0, 0, 24, 16, 0, 0],
            // キーの設定とポーリングレートの書き込み
            [33, 0, 0, 0, 24, 0, 1, 0],
            [33, 0, 0, 0, 24, 12, 1, 0],
            [33, 0, 0, 0, 24, 13, 1, 0],
            [33, 0, 0, 0, 0, 9, 1, 8],
            [33, 0, 0, 0, 1, 9, 1, 8],
            // キーボード全体の初期化
            [20, 0, 0, 0, 1, 1, 0, 0],
            // 表にないキー
            key_command(0),
            key_command(35),
        ] {
            let port = keyboard(|_, _| {});
            assert!(exchange(&port, body).is_err(), "{body:?}");
            assert!(port.sent.borrow().is_empty());
        }
        for i in [0, 9, 30, 63] {
            let mut sent = report(TRAVEL);
            sent[i] = 9;
            assert!(!is_allowed(&sent));
        }
    }

    /// 書き込みは、レートとキーの設定だけを通すこと
    #[test]
    fn only_known_writes_are_allowed() {
        let mut new = sample();
        new[RATE_AT] = 1;
        for code in [68, 70] {
            keyboard::set(&mut new, Param::Start, slot(code), 100);
            keyboard::set(&mut new, Param::Depth, slot(code), 100);
        }
        let commands = Storia.plan(&sample(), &new).unwrap();
        // 同じ内容にする2つのキーは、1つの命令になる
        assert_eq!(commands.len(), 2);
        let port = keyboard(|_, _| panic!("送らないこと"));
        assert!(Storia.send(&port, &report(TRAVEL)).is_err());
        for command in &commands {
            assert!(is_allowed_write(command));
            // 6つ目が違うだけで、初期化やキャリブレーションになる
            for item in (1..=255).filter(|i| ![9, 12, 13].contains(i)) {
                let mut wrong = command.clone();
                wrong[6] = item;
                assert!(Storia.send(&port, &wrong).is_err(), "{item}");
            }
            for i in [0, 1, 2, 3, 4, 5, 40, 63] {
                let mut wrong = command.clone();
                wrong[i] ^= 0x40;
                assert!(!is_allowed_write(&wrong), "{i}");
            }
        }
        let mut wrong = sample();
        wrong[RATE_AT] = 3;
        assert!(Storia.plan(&sample(), &wrong).is_err());
    }

    #[test]
    fn precise_keyboard_and_large_values() {
        let port = keyboard(|sent, reply| match (sent[0], sent[5]) {
            (1, _) => reply[18] = 1,
            // 最大0x0154＝340目盛り、1目盛り0.010 mm
            (33, 4) => reply[6..11].copy_from_slice(&[0x54, 10, 0, 1, 10]),
            // 0x012C＝300目盛り
            (33, 5) => (reply[7], reply[11]) = (0x2C, 1),
            _ => {}
        });
        let data = Storia.read(&port).unwrap();
        let limits = Limits::read(&data, LIMITS);
        assert_eq!(
            (limits.min, limits.max, limits.rapid_max, limits.step),
            (100, 3400, 1700, 10)
        );
        assert_eq!(keyboard::get(&data, Param::Depth, slot(22)), 300);
    }

    #[test]
    fn missing_minimum_follows_the_official_tool() {
        let min = |unit| {
            let mut reply = [0; 63];
            (reply[6], reply[7]) = (40, unit);
            limits(&reply, false).unwrap().min
        };
        // 0は、10（0.1 mm）とみなす
        assert_eq!((min(0), min(10), min(8), min(4)), (100, 100, 80, 120));
        assert!(limits(&[0; 63], false).is_none());
    }

    #[test]
    fn unusual_replies_are_explained() {
        let read = |change: fn(&[u8], &mut [u8])| Storia.read(&keyboard(change));
        let other = read(|s, r| {
            if s[0] == 13 {
                r[13] = b'X';
            }
        });
        assert!(other.unwrap_err().contains("確認していない種類"));
        let silent = read(|_, r| r[0] = 0xFF);
        assert!(silent.unwrap_err().contains("返事がありません"));
        // 知らないモードのキーは「特別」、ポーリングレートに対応していなければ出さない
        let data = read(|s, r| match (s[0], s[5]) {
            (1, _) => r[17] = 0,
            (33, 5) => r[6] = 1,
            _ => {}
        })
        .unwrap();
        assert!(!keyboard::is_editable(&data, slot(22)));
        assert_eq!(data[RATE_SUPPORTED], 0);
    }

    /// 返事が1つ抜けたら、ほかのキーの値とまちがえずに止めること
    #[test]
    fn lost_reply_stops_reading() {
        let port = keyboard(|s, r| {
            if s[0] == 33 && s[5] == 5 && s[6..8] == [3, 2] {
                r[0] = 0;
            }
        });
        assert!(Storia.read(&port).is_err());
        let sent = port.sent.borrow();
        assert_eq!(sent.last().unwrap()[6..9], [5, 3, 2]);
    }

    #[test]
    fn definition_has_the_same_keys() {
        let definitions = load_all();
        let definition = definitions.iter().find(|d| d.maker == "STORIA").unwrap();
        let keys = definition.settings().find_map(|s| match &s.field {
            Field::Keys { keys, limits, .. } => Some((keys, limits)),
            _ => None,
        });
        let (keys, limits) = keys.unwrap();
        assert_eq!(*limits, Some(LIMITS));
        let slots: HashSet<_> = keys.iter().map(|k| k.index).collect();
        assert_eq!(slots, KEYS.map(slot).into());
        let at = |name| keys.iter().find(|k| k.name == name).unwrap().index;
        assert_eq!((at("W"), at("A")), (slot(46), slot(68)));
    }
}
