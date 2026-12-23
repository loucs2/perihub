//! Keychronの磁気式（HE）キーボードとの通信。読み取りだけ。
//!
//! 命令の番号は、公開資料のOpenMouse
//! （https://github.com/OpenMouse-Project/keyboard-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Port, Reader};
use crate::mouse::put;

/// 通信口の番号（0）のあとに32バイトが続く
const REPORT_SIZE: usize = 33;
const HE: u8 = 0xA9;
const VERSION: u8 = 0x01;
const PROFILES: u8 = 0x10;
const READ: u8 = 0x12;

const TIMEOUT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 1000 });
const ATTEMPTS: usize = 3;

/// 命令を送り、返事（通信口の番号を除いた32バイト）を待つ。
/// `args` は `READ` で使う、プロファイルの番号と読む長さ
fn ask(port: &dyn Port, command: u8, args: Option<(u8, u8)>) -> Result<Vec<u8>, String> {
    let body = match (command, args) {
        (VERSION | PROFILES, None) => [HE, command, 0, 0, 0, 0],
        // 先頭にある、全体の設定だけを読む
        (READ, Some((profile, len @ (4 | 7)))) => [HE, command, profile, 0, 0, len],
        _ => return Err("このアプリで許可していない命令です".to_owned()),
    };
    let mut report = vec![0; REPORT_SIZE];
    report[1..7].copy_from_slice(&body);
    let same = if command == READ { 6 } else { 2 };
    for _ in 0..ATTEMPTS {
        port.send(&report)?;
        let reply = link::wait_for(port, TIMEOUT, |r| {
            r.len() == REPORT_SIZE - 1 && r[..same] == body[..same]
        })?;
        if let Some(reply) = reply {
            return Ok(reply);
        }
    }
    Err("キーボードから返事がありませんでした".to_owned())
}

/// 並びは順に、プロファイル番号、反応のしかた、作動点、押す感度、離す感度
pub struct Keychron;

impl Reader for Keychron {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        link::discard_old(port)?;
        let version = ask(port, VERSION, None)?[2];
        if !(1..=5).contains(&version) {
            return Err(format!(
                "確認していない版のキーボードです（番号 {version}）"
            ));
        }
        let info = ask(port, PROFILES, None)?;
        let (profile, total) = (info[2], info[3]);
        if profile >= total {
            return Err("使用中のプロファイルがわかりませんでした".to_owned());
        }
        // 版によって、値の細かさと長さが違う
        let (len, bits, unit) = match (version, info[8]) {
            (5, 2) => (7, 14, 10),
            (5, 3) => (7, 14, 1),
            (5, _) => (7, 14, 100),
            _ => (4, 6, 100),
        };
        let reply = ask(port, READ, Some((profile, len)))?;
        let slot = reply[6..6 + usize::from(len)].iter().rev();
        let all = slot.fold(0u64, |v, b| v << 8 | u64::from(*b));
        let part = |i: u32| {
            let value = all >> (2 + i * bits) & ((1 << bits) - 1);
            u16::try_from(value * unit).ok()
        };
        let mut data = vec![0; 10];
        put(&mut data, 0, Some(u16::from(profile) + 1));
        put(&mut data, 2, Some((all & 3) as u16));
        for i in 0..3 {
            put(&mut data, 4 + i as usize * 2, part(i));
        }
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    fn device(version: u8, unit: u8, slot: u64) -> FakePort {
        FakePort::new(move |sent| {
            let mut reply = sent[1..].to_vec();
            match reply[1] {
                VERSION => reply[2] = version,
                PROFILES => {
                    reply[2..4].copy_from_slice(&[1, 3]);
                    reply[8] = unit;
                }
                READ => {
                    let len = usize::from(reply[5]);
                    reply[6..6 + len].copy_from_slice(&slot.to_le_bytes()[..len]);
                }
                other => panic!("許可していない命令：{other}"),
            }
            vec![reply]
        })
    }

    #[test]
    fn reads_both_layouts() {
        let words = |list: [u16; 5]| list.map(u16::to_le_bytes).concat();
        // 作動点1.5 mm、押す0.3 mm、離す0.4 mm、ラピッドトリガー
        let old = 2 | 15 << 2 | 3 << 8 | 4 << 14;
        let data = Keychron.read(&device(3, 0, old)).unwrap();
        assert_eq!(data, words([2, 2, 1500, 300, 400]));
        let new = 2 | 150 << 2 | 30 << 16 | 40 << 30;
        let data = Keychron.read(&device(5, 2, new)).unwrap();
        assert_eq!(data, words([2, 2, 1500, 300, 400]));
    }

    #[test]
    fn unknown_versions_and_other_commands() {
        assert!(Keychron.read(&device(6, 0, 0)).unwrap_err().contains('6'));
        let port = FakePort::new(|_| panic!("送らないこと"));
        for command in (0..=255).filter(|c| ![VERSION, PROFILES, READ].contains(c)) {
            assert!(ask(&port, command, None).is_err());
            assert!(ask(&port, command, Some((0, 4))).is_err());
        }
        assert!(ask(&port, READ, Some((0, 26))).is_err());
    }
}
