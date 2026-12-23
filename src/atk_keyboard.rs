//! ATKとMADLIONSの磁気式キーボードとの通信。書き込むのはポーリングレートだけ。
//!
//! 命令の番号は、公開資料のOpenMouse
//! （https://github.com/OpenMouse-Project/keyboard-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port};
use crate::mouse::{self, put};

/// 通信口の番号（0）のあとに32バイトが続く
const REPORT_SIZE: usize = 33;
/// 設定を読む命令と、書く命令
const GET: [u8; 2] = [2, 0x96];
const SET: [u8; 2] = [3, 0x96];

const ACTUATION: u8 = 0x03;
const RAPID: u8 = 0x07;
const DEAD_ZONE: u8 = 0x0B;
const SLEEP: u8 = 0x26;
const RATE: u8 = 0x46;
/// レートを変える前に立てる印。変えたあと、キーボードがつながり直すことがある
const RESTART: u8 = 0x4E;
const RATES: [(u16, u8); 4] = [(8000, 0), (4000, 1), (2000, 2), (1000, 3)];

const TIMEOUT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1200 });
const ATTEMPTS: usize = 3;

/// MAD68 HEの、キーがある場所。行ごとに、列の番号
const MAD68: [&[u8]; 5] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14],
    &[0, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14],
    &[0, 1, 2, 6, 9, 10, 11, 12, 13, 14],
];

fn has_key(row: u8, column: u8) -> bool {
    MAD68
        .get(usize::from(row))
        .is_some_and(|columns| columns.contains(&column))
}

/// 命令を送り、返事（通信口の番号を除いた32バイト）を待つ。
fn ask(port: &dyn Port, item: u8, key: [u8; 2]) -> Result<Vec<u8>, String> {
    let allowed = match item {
        DEAD_ZONE | SLEEP | RATE => key == [0, 0],
        ACTUATION | RAPID => has_key(key[0], key[1]),
        _ => false,
    };
    if !allowed {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    let mut report = vec![0; REPORT_SIZE];
    report[1..6].copy_from_slice(&[GET[0], GET[1], item, key[0], key[1]]);
    // キーごとの返事では、場所も同じか確かめる
    let same = if matches!(item, ACTUATION | RAPID) {
        5
    } else {
        3
    };
    for _ in 0..ATTEMPTS {
        port.send(&report)?;
        let reply = link::wait_for(port, TIMEOUT, |r| {
            r.len() == REPORT_SIZE - 1 && r[..same] == report[1..=same]
        })?;
        if let Some(reply) = reply {
            return Ok(reply);
        }
    }
    Err("キーボードから返事がありませんでした".to_owned())
}

fn write_report(item: u8, value: u8) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[1..5].copy_from_slice(&[SET[0], SET[1], item, value]);
    report
}

fn word(reply: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([reply[at], reply[at + 1]])
}

/// 並びは順に、レート、ライトが消えるまでの分、キーの上と下の「反応しない範囲」、
/// 作動点の最小と最大、ラピッドトリガーが入っているキーの数、感度の最小と最大
pub struct AtkKeyboard {
    /// キーごとの設定も読むか（キーの場所がわかっている機種だけ）
    pub has_keys: bool,
}

impl Driver for AtkKeyboard {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        link::discard_old(port)?;
        let mut data = vec![0; if self.has_keys { 18 } else { 8 }];
        let rate = ask(port, RATE, [0, 0])?[3];
        put(
            &mut data,
            0,
            RATES.iter().find(|(_, c)| *c == rate).map(|(hz, _)| *hz),
        );
        put(&mut data, 2, Some(ask(port, SLEEP, [0, 0])?[3].into()));
        let zone = ask(port, DEAD_ZONE, [0, 0])?;
        put(&mut data, 4, Some(word(&zone, 3)));
        put(&mut data, 6, Some(word(&zone, 5)));
        if !self.has_keys {
            return Ok(data);
        }
        let (mut points, mut senses) = (Vec::new(), Vec::new());
        for (row, columns) in (0..).zip(MAD68) {
            for column in columns {
                points.push(word(&ask(port, ACTUATION, [row, *column])?, 5));
                let rapid = ask(port, RAPID, [row, *column])?;
                if rapid[5] != 0 {
                    senses.extend([word(&rapid, 6), word(&rapid, 8)]);
                }
            }
        }
        put(&mut data, 8, points.iter().min().copied());
        put(&mut data, 10, points.iter().max().copied());
        put(&mut data, 12, u16::try_from(senses.len() / 2).ok());
        // 入っているキーがなければ、感度は0にする
        put(
            &mut data,
            14,
            Some(senses.iter().min().copied().unwrap_or(0)),
        );
        put(
            &mut data,
            16,
            Some(senses.iter().max().copied().unwrap_or(0)),
        );
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        if old.len() != new.len() || old.len() < 2 || old[2..] != new[2..] {
            return Err("この機種で変えられるのは、ポーリングレートだけです".to_owned());
        }
        let code = mouse::rate_code(&RATES, u16::from_le_bytes([new[0], new[1]]))?;
        Ok(vec![write_report(RESTART, 1), write_report(RATE, code)])
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        let rates = RATES.map(|(_, code)| write_report(RATE, code));
        if command != write_report(RESTART, 1) && !rates.iter().any(|r| r == command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        link::discard_old(port)?;
        port.send(command)?;
        // つながり直して返事が届かないこともある。書けたかどうかは、あとで読み直して確かめる
        link::wait_for(port, TIMEOUT, |r| r.starts_with(&command[1..4])).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    /// 公開資料にある、MAD68 HEの実機の返事と同じ中身
    fn device() -> FakePort {
        FakePort::new(|sent| {
            assert_eq!(sent.len(), REPORT_SIZE);
            let mut reply = sent[1..].to_vec();
            match reply[2] {
                RATE | SLEEP => {}
                DEAD_ZONE => reply[3..7].copy_from_slice(&[0, 0x10, 0, 0x10]),
                ACTUATION => reply[5..7].copy_from_slice(&[0, 0x96]),
                RAPID => reply[6..10].copy_from_slice(&[0, 0x32, 0, 0x32]),
                other => panic!("許可していない命令：{other}"),
            }
            // Escだけ、設定を変えてあることにする
            if reply[2..5] == [RAPID, 0, 0] {
                reply[5] = 1;
            } else if reply[2..5] == [ACTUATION, 0, 0] {
                reply[5..7].copy_from_slice(&[4, 0xB0]);
            }
            vec![reply]
        })
    }

    #[test]
    fn reads_shared_and_key_settings() {
        let words = |list: &[u16]| {
            list.iter()
                .flat_map(|w| w.to_le_bytes())
                .collect::<Vec<_>>()
        };
        let data = AtkKeyboard { has_keys: false }.read(&device());
        assert_eq!(data.unwrap(), words(&[8000, 0, 16, 16]));
        let port = device();
        let data = AtkKeyboard { has_keys: true }.read(&port);
        let expected = [8000, 0, 16, 16, 150, 1200, 1, 50, 50];
        assert_eq!(data.unwrap(), words(&expected));
        assert_eq!(port.sent.borrow().len(), 3 + 68 * 2);
        assert!(port.sent.borrow().iter().all(|r| r[..3] == [0, 2, 0x96]));
    }

    #[test]
    fn silence_and_other_commands() {
        let silent = FakePort::new(|_| Vec::new());
        let error = AtkKeyboard { has_keys: false }.read(&silent);
        assert!(error.unwrap_err().contains("返事"));
        let port = FakePort::new(|_| panic!("送らないこと"));
        for item in [0x4E, 0x20, 0x21, 0x40, 0x0F, 0x0D] {
            assert!(ask(&port, item, [0, 0]).is_err());
        }
        // キーがない場所
        for key in [[2, 12], [3, 1], [4, 3], [5, 0]] {
            assert!(ask(&port, ACTUATION, key).is_err());
        }
        assert!(ask(&port, RATE, [1, 0]).is_err());
    }
}
