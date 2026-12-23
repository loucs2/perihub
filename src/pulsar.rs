//! Pulsar PCMK 2 HE TKL との通信。
//!
//! 命令の番号と手順は、公式ツール Bibimbap（https://bb.pulsar.gg/nKey/）と同じ。
//! 送るのは、設定を読む命令（2、32、34、36）と、キーごとの設定を書く命令（33）、
//! ライトの設定を書く命令（35の2、3、6と、保存の254）だけ。
//! 初期化やファームウェア更新の命令は、このプログラムのどこにも用意していない。

use std::ops::Range;
use std::time::Duration;

use crate::keyboard::{self, KEYS, LIGHT, LIGHT_SIZE, PARAMS, PROFILE_OFFSET, Param};
use crate::link::{self, Driver, Port};

/// 通信口の番号（report ID）は0。そのあとに64バイトが続く
const REPORT_SIZE: usize = 65;
const LAYOUT: [u8; 2] = [2, 5];
const PROFILE: u8 = 36;
const READ: u8 = 32;
const WRITE: u8 = 33;
/// `WRITE` の2バイト目に付けると、書いた内容をキーボード本体に保存する
const SAVE: u8 = 243;
const READ_LIGHT: u8 = 34;
/// 同じ番号に、ライト以外の項目（全キー同時押し、ポーリングレート）もあるので、
/// `LIGHTS` にあるものだけを送る。
const WRITE_LIGHT: u8 = 35;
/// `WRITE_LIGHT` の2バイト目に付けると、ライトの設定を本体に保存する
const SAVE_LIGHT: u8 = 254;
/// プロファイルごとのライトの項目。項目の番号と、データの中での範囲（`LIGHT` から数える）。
const LIGHTS: [([u8; 2], Range<usize>); 9] = [
    ([2, 1], 0..1),   // 明るさ
    ([2, 2], 1..2),   // 効果
    ([2, 3], 2..3),   // 速さ
    ([2, 4], 3..5),   // 色
    ([2, 5], 5..6),   // オン・オフ
    ([3, 1], 6..7),   // 表示灯のオン・オフ
    ([3, 2], 7..10),  // Caps Lockの色
    ([3, 3], 10..13), // Scroll Lockの色
    ([3, 5], 13..16), // Windowsキーのロックの色
];
/// プロファイル1〜3の色。3つまとめて読み書きする。
const PROFILE_COLORS: u8 = 6;
const PROFILE_COLORS_AT: Range<usize> = 16..LIGHT_SIZE;
/// 保存すると、明るさが小さくなることがある量（0〜255のうち）。
/// キーボードは明るさを狭い範囲に直して保存するため、端数が切り捨てられる
/// （実機では、59%を送ると58%と読めた）。
const BRIGHTNESS_ERROR: u8 = 4;
/// 1回に読めるキーの数
const READ_MAX: usize = 29;
const TIMEOUT: Duration = Duration::from_millis(1000);
/// 保存には時間がかかることがある
const SAVE_TIMEOUT: Duration = Duration::from_millis(3000);

const JIS: u8 = 2;

fn number(param: Param) -> u8 {
    match param {
        Param::Mode => 9,
        Param::Depth => 5,
        Param::Start => 18,
        Param::Press => 7,
        Param::Release => 8,
        Param::Bottom => 15,
        Param::Flags => 16,
        Param::Switch => 17,
    }
}

fn report(command: &[u8]) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[1..=command.len()].copy_from_slice(command);
    report
}

/// 命令を送り、同じ命令の番号が付いた返事を待つ。
fn exchange(port: &dyn Port, report: &[u8], timeout: Duration) -> Result<Vec<u8>, String> {
    port.send(report)?;
    link::wait_for(port, timeout, |r| r.len() >= 64 && r[0] == report[1])?
        .ok_or_else(|| "キーボードから返事がありませんでした".to_owned())
}

pub struct Pulsar;

impl Driver for Pulsar {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        link::discard_old(port)?;
        let layout = exchange(port, &report(&LAYOUT), TIMEOUT)?[2];
        if layout != JIS {
            return Err(format!(
                "日本語配列ではないキーボードには、まだ対応していません（配列の番号 {layout}）"
            ));
        }
        // 返事は「36、今のプロファイル、プロファイルの数」
        let reply = exchange(port, &report(&[PROFILE]), TIMEOUT)?;
        let (profile, count) = (reply[1], reply[2]);
        // 存在しないプロファイルを読み書きすると、関係のない場所に触れてしまう
        if profile >= count {
            return Err(format!(
                "使用中のプロファイルがわかりませんでした（番号 {profile}、数 {count}）"
            ));
        }

        let mut data = vec![0; keyboard::LEN];
        data[PROFILE_OFFSET] = profile;
        for param in PARAMS {
            for start in (0..KEYS).step_by(READ_MAX) {
                let count = READ_MAX.min(KEYS - start);
                let command = [READ, number(param), profile, start as u8, count as u8];
                let reply = exchange(port, &report(&command), TIMEOUT)?;
                if reply[..5] != command {
                    return Err("キーボードから、頼んだものと違う返事が届きました".to_owned());
                }
                let to = keyboard::at(param, start);
                data[to..to + count * 2].copy_from_slice(&reply[5..5 + count * 2]);
            }
        }
        // 読む場所を間違えていないか、値の大きさで確かめる
        if (0..KEYS).any(|k| !(1..=400).contains(&keyboard::get(&data, Param::Depth, k))) {
            return Err("キーボードから届いた値が、正しい範囲ではありませんでした".to_owned());
        }

        let light = &mut data[LIGHT..];
        for ([group, item], range) in LIGHTS {
            let command = [READ_LIGHT, group, item, profile];
            let reply = exchange(port, &report(&command), TIMEOUT)?;
            if reply[..4] != command {
                return Err("キーボードから、頼んだものと違う返事が届きました".to_owned());
            }
            let len = range.len();
            light[range].copy_from_slice(&reply[4..4 + len]);
        }
        let command = [READ_LIGHT, PROFILE_COLORS];
        let reply = exchange(port, &report(&command), TIMEOUT)?;
        if reply[..2] != command {
            return Err("キーボードから、頼んだものと違う返事が届きました".to_owned());
        }
        light[PROFILE_COLORS_AT].copy_from_slice(&reply[2..2 + PROFILE_COLORS_AT.len()]);
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let profile = old[PROFILE_OFFSET];
        let mut commands = Vec::new();
        for param in PARAMS {
            for key in 0..KEYS {
                let value = keyboard::get(new, param, key);
                if value == keyboard::get(old, param, key) {
                    continue;
                }
                let [low, high] = value.to_le_bytes();
                commands.push(report(&[
                    WRITE,
                    number(param),
                    profile,
                    key as u8,
                    1,
                    low,
                    high,
                ]));
            }
        }
        if !commands.is_empty() {
            commands.push(report(&[WRITE, SAVE]));
        }

        let (old, new) = (&old[LIGHT..], &new[LIGHT..]);
        let changed = |range: &Range<usize>| old[range.clone()] != new[range.clone()];
        for ([group, item], range) in LIGHTS.into_iter().filter(|(_, r)| changed(r)) {
            let command = [&[WRITE_LIGHT, group, item, profile], &new[range]].concat();
            commands.push(report(&command));
        }
        if changed(&PROFILE_COLORS_AT) {
            let command = [&[WRITE_LIGHT, PROFILE_COLORS], &new[PROFILE_COLORS_AT]].concat();
            commands.push(report(&command));
        }
        if old != new {
            commands.push(report(&[WRITE_LIGHT, SAVE_LIGHT]));
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        let saves = [[WRITE, SAVE], [WRITE_LIGHT, SAVE_LIGHT]];
        let timeout = if saves.iter().any(|s| command[1..3] == *s) {
            // 公式ツールと同じく、少し間を空けてから保存する
            std::thread::sleep(if cfg!(test) {
                Duration::ZERO
            } else {
                Duration::from_millis(100)
            });
            SAVE_TIMEOUT
        } else {
            TIMEOUT
        };
        exchange(port, command, timeout).map(drop)
    }

    fn expected(&self, sent: &[u8], result: &[u8]) -> Vec<u8> {
        let mut expected = sent.to_vec();
        let (to, now) = (sent[LIGHT], result[LIGHT]);
        // 光るはずが消えている場合は、ずれとみなさない
        if now > 0 && now <= to && to - now <= BRIGHTNESS_ERROR {
            expected[LIGHT] = now;
        }
        expected
    }
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let mut data = vec![0; keyboard::LEN];
    for key in 0..KEYS {
        keyboard::set(&mut data, Param::Depth, key, 120);
        keyboard::set(&mut data, Param::Start, key, 50);
        keyboard::set(&mut data, Param::Press, key, 30);
        keyboard::set(&mut data, Param::Release, key, 30);
    }
    data[LIGHT..].copy_from_slice(&[
        128, 1, 102, 120, 255, 1, 1, // 明るさ、効果、速さ、色、オン・オフ
        150, 150, 150, 150, 150, 150, 150, 150, 150, // 表示灯
        255, 255, 255, 50, 50, 0, 0, 0, 50, // プロファイル
    ]);
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::{Definition, load_all};
    use crate::link::fake::FakePort;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// 読み取りの命令だけを送り、届いたままのデータを表示する。
    #[test]
    #[ignore = "Pulsarの実機が必要"]
    fn print_raw_replies() {
        let (device, _) = link::open(&definition()).unwrap();
        link::discard_old(&device).unwrap();
        let mut commands = vec![vec![1], vec![17], LAYOUT.to_vec(), vec![PROFILE], vec![46]];
        for profile in 0..3 {
            for number in 1..=5 {
                commands.push(vec![34, 2, number, profile]);
            }
        }
        for number in [1, 2, 3, 5] {
            commands.push(vec![34, 3, number, 0]);
        }
        commands.push(vec![34, 6]);
        for command in commands {
            let reply = exchange(&device, &report(&command), TIMEOUT).unwrap();
            println!("{command:?} {:?}", &reply[..14]);
        }
    }

    /// キーの割り当て表を読むだけ。命令は、公式ツールがキーマップの画面で使う読み取り用のもの。
    #[test]
    #[ignore = "Pulsarの実機が必要"]
    fn print_keymap() {
        const READ_KEYMAP: u8 = 18;
        let definition = definition();
        let (device, _) = link::open(&definition).unwrap();
        link::discard_old(&device).unwrap();
        let mut codes = Vec::new();
        // 最初の層の分だけ（1キー2バイト）
        for start in (0..KEYS * 2).step_by(24) {
            let command = [READ_KEYMAP, 0, start as u8, 24];
            let reply = exchange(&device, &report(&command), TIMEOUT).unwrap();
            assert_eq!(reply[..4], command);
            codes.extend(
                reply[4..28]
                    .chunks(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]])),
            );
        }
        for key in definition
            .settings()
            .find_map(|s| match &s.field {
                crate::definition::Field::Keys { keys, .. } => Some(keys),
                _ => None,
            })
            .unwrap()
        {
            println!("{} {:04X} {:04X?}", key.name, codes[key.index], key.scan);
        }
    }

    fn definition() -> Definition {
        load_all()
            .into_iter()
            .find(|d| d.vendor_id == 0x3710)
            .unwrap()
    }

    /// 命令どおりに値を返し、書き換えるキーボードの代わり
    fn fake_keyboard(data: Vec<u8>, layout: u8) -> FakePort {
        let data = Rc::new(RefCell::new(data));
        FakePort::new(move |sent| {
            assert_eq!((sent.len(), sent[0]), (65, 0));
            let command = &sent[1..];
            let mut data = data.borrow_mut();
            let mut reply = command.to_vec();
            let param = |n| PARAMS.into_iter().find(|p| number(*p) == n).unwrap();
            match command[0] {
                2 => reply[2] = layout,
                36 => (reply[1], reply[2]) = (data[PROFILE_OFFSET], 3),
                32 => {
                    assert_eq!(command[2], data[PROFILE_OFFSET]);
                    let from = keyboard::at(param(command[1]), command[3].into());
                    let len = usize::from(command[4]) * 2;
                    reply[5..5 + len].copy_from_slice(&data[from..from + len]);
                }
                34 | 35 => {
                    let write = command[0] == 35;
                    if write && command[1] == 254 {
                        assert!(command[2..].iter().all(|b| *b == 0));
                        return vec![reply];
                    }
                    let (start, range) = if command[1] == 6 {
                        (2, PROFILE_COLORS_AT)
                    } else {
                        assert_eq!(command[3], data[PROFILE_OFFSET]);
                        let mut list = LIGHTS.into_iter();
                        (4, list.find(|(n, _)| command[1..3] == *n).unwrap().1)
                    };
                    let bytes = start..start + range.len();
                    let light = &mut data[LIGHT..][range];
                    if write {
                        light.copy_from_slice(&command[bytes]);
                    } else {
                        reply[bytes].copy_from_slice(light);
                    }
                }
                33 if command[1] == SAVE => assert!(command[2..].iter().all(|b| *b == 0)),
                33 => {
                    assert_eq!((command[2], command[4]), (data[PROFILE_OFFSET], 1));
                    let to = keyboard::at(param(command[1]), command[3].into());
                    data[to..to + 2].copy_from_slice(&command[5..7]);
                }
                other => panic!("許可していない命令：{other}"),
            }
            vec![vec![0xEE; 64], reply]
        })
    }

    #[test]
    fn reads_every_key() {
        let mut data = sample();
        data[PROFILE_OFFSET] = 1;
        for key in 0..KEYS {
            keyboard::set(&mut data, Param::Depth, key, 300 + key as u16);
        }
        let port = fake_keyboard(data.clone(), JIS);
        assert_eq!(Pulsar.read(&port).unwrap(), data);
        assert!(port.sent.borrow().iter().all(|r| ![33, 35].contains(&r[1])));
    }

    /// 公式ツールと同じ命令で、変えた項目だけを書いて、最後に保存すること
    #[test]
    fn writes_only_changed_lights() {
        let mut old = sample();
        old[PROFILE_OFFSET] = 2;
        let mut new = old.clone();
        new[LIGHT + 1] = 27;
        new[LIGHT + 3..LIGHT + 6].copy_from_slice(&[9, 8, 0]);
        new[LIGHT + 13..LIGHT + 16].copy_from_slice(&[1, 2, 3]);
        new[LIGHT + 24] = 77;
        let port = fake_keyboard(old.clone(), JIS);
        let result = link::write_to(&port, &Pulsar, &definition(), &old, &new, || {
            Err(String::new())
        });
        assert_eq!(result.unwrap(), new);
        let sent = port.sent.borrow();
        assert!(
            sent.iter().all(|r| r[1] != WRITE),
            "キーの設定は書かないこと"
        );
        let writes = sent.iter().filter(|r| r[1] == WRITE_LIGHT);
        let writes: Vec<_> = writes.map(|r| r[2..13].to_vec()).collect();
        assert_eq!(
            writes,
            [
                [2, 2, 2, 27, 0, 0, 0, 0, 0, 0, 0],
                [2, 4, 2, 9, 8, 0, 0, 0, 0, 0, 0],
                [2, 5, 2, 0, 0, 0, 0, 0, 0, 0, 0],
                [3, 5, 2, 1, 2, 3, 0, 0, 0, 0, 0],
                [6, 255, 255, 255, 50, 50, 0, 0, 0, 77, 0],
                [254, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            ]
        );
    }

    /// 明るさの端数が切り捨てられても、保存できたことにする。
    #[test]
    fn rounded_brightness_counts_as_saved() {
        let sent = sample();
        for (to, now, ok) in [
            (150, 150, true),
            (150, 148, true),
            (150, 140, false),
            (150, 151, false),
            (3, 0, false),
            (0, 0, true),
        ] {
            let (mut sent, mut result) = (sent.clone(), sent.clone());
            (sent[LIGHT], result[LIGHT]) = (to, now);
            assert_eq!(Pulsar.expected(&sent, &result) == result, ok, "{to} {now}");
        }
        // ほかの項目の違いは見逃さない
        let mut result = sent.clone();
        result[LIGHT] -= 1;
        result[LIGHT + 5] = 0;
        assert_ne!(Pulsar.expected(&sent, &result), result);
    }

    /// 公式ツールで選べない効果や色は、送る前に止めること
    #[test]
    fn unknown_lights_are_refused() {
        for (at, value) in [(1, 0), (1, 45), (3, 252)] {
            let (old, mut new) = (sample(), sample());
            new[LIGHT + at] = value;
            let port = fake_keyboard(old.clone(), JIS);
            link::write_to(&port, &Pulsar, &definition(), &old, &new, || {
                Err(String::new())
            })
            .unwrap_err();
            assert!(port.sent.borrow().is_empty());
        }
    }

    #[test]
    fn other_layouts_are_not_guessed() {
        assert!(Pulsar.read(&fake_keyboard(sample(), 1)).is_err());
    }

    #[test]
    fn strange_replies_are_refused() {
        let mut data = sample();
        data[PROFILE_OFFSET] = 3; // 0〜2しかない
        let port = fake_keyboard(data, JIS);
        assert!(Pulsar.read(&port).is_err());
        assert!(port.sent.borrow().iter().all(|r| r[1] != READ));

        let mut data = sample();
        keyboard::set(&mut data, Param::Depth, 5, 0xFFFF);
        assert!(Pulsar.read(&fake_keyboard(data, JIS)).is_err());
    }

    #[test]
    fn writes_only_changed_keys_and_saves_last() {
        let old = sample();
        let mut new = old.clone();
        keyboard::set_mode(&mut new, 61, keyboard::RAPID, None);
        keyboard::set_distance(&mut new, Param::Press, 61, 15, None);
        let port = fake_keyboard(old.clone(), JIS);
        let result = link::write_to(&port, &Pulsar, &definition(), &old, &new, || {
            Err(String::new())
        });
        assert_eq!(result.unwrap(), new);
        let sent = port.sent.borrow();
        let writes: Vec<_> = sent
            .iter()
            .filter(|r| r[1] == WRITE)
            .map(|r| r[2..8].to_vec())
            .collect();
        assert_eq!(
            writes,
            [
                [9, 0, 61, 1, 1, 0],
                [7, 0, 61, 1, 15, 0],
                [8, 0, 61, 1, 15, 0],
                [SAVE, 0, 0, 0, 0, 0],
            ]
        );
    }

    /// 読み取ったあとに、変えたいキーの設定が変わっていたら書かない。
    /// 関係のないキーの変化なら、それを残したまま書く
    #[test]
    fn changes_made_after_reading_are_respected() {
        let old = sample();
        let mut new = old.clone();
        keyboard::set_mode(&mut new, 61, keyboard::RAPID, None);
        for (key, param, value, written) in [
            (61, Param::Mode, keyboard::RAPID, false),
            (3, Param::Start, 150, true),
        ] {
            let mut current = old.clone();
            keyboard::set(&mut current, param, key, value);
            let port = fake_keyboard(current, JIS);
            let result = link::write_to(&port, &Pulsar, &definition(), &old, &new, || {
                Err(String::new())
            });
            let writes = port.sent.borrow().iter().any(|r| r[1] == WRITE);
            assert_eq!(writes, written);
            if written {
                let result = result.unwrap();
                assert_eq!(keyboard::get(&result, param, key), value);
                assert_eq!(keyboard::get(&result, Param::Mode, 61), keyboard::RAPID);
            } else {
                let error = result.unwrap_err();
                assert!(error.contains("書き込んでいません"), "{error}");
            }
        }
    }
}
