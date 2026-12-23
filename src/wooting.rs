//! Wootingのキーボードとの通信。読み取りだけ。
//!
//! 命令の番号は、公開資料のOpenMouse
//! （https://github.com/OpenMouse-Project/keyboard-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Port, Reader};
use crate::mouse::put;

const REPORT_ID: u8 = 1;
const MARK: [u8; 2] = [0xD1, 0xDA];
const ACTIVE_PROFILE: u8 = 11;
const KEYBOARD_PROFILE: u8 = 39;
const PROFILES: u8 = 8;
/// 成功の印
const OK: u8 = 0x88;
const TIMEOUT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 400 });
const ATTEMPTS: usize = 3;

/// 命令を送り、返事の、成功の印より後ろを受け取る。
fn ask(port: &dyn Port, command: u8, profile: u8) -> Result<Vec<u8>, String> {
    let allowed = match command {
        ACTIVE_PROFILE => profile == 0,
        KEYBOARD_PROFILE => profile < PROFILES,
        _ => false,
    };
    if !allowed {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    let report = [REPORT_ID, MARK[0], MARK[1], command, profile, 0, 0, 0];
    let head = [MARK[0], MARK[1], command];
    for _ in 0..ATTEMPTS {
        link::discard_old(port)?;
        port.send_feature(&report)?;
        // 先頭に通信口の番号が付くことがあるので、印の場所を探す
        let start = |r: &[u8]| (0..2).find(|i| r[*i..].starts_with(&head));
        let reply = link::wait_for(port, TIMEOUT, |r| r.len() > 8 && start(r).is_some())?;
        let Some(reply) = reply else { continue };
        let body = &reply[start(&reply).unwrap_or(0) + 3..];
        if body[0] != OK {
            return Err("キーボードが命令を受け付けませんでした".to_owned());
        }
        return Ok(body[1..].to_vec());
    }
    Err("キーボードから返事がありませんでした".to_owned())
}

/// 届いたデータ（protobufという形）から、項目の番号と値を取り出す。
fn fields(mut data: &[u8]) -> Option<Vec<(u64, Value<'_>)>> {
    fn number(data: &mut &[u8]) -> Option<u64> {
        let mut value = 0;
        for shift in (0..63).step_by(7) {
            let (byte, rest) = data.split_first()?;
            *data = rest;
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
    let mut found = Vec::new();
    while !data.is_empty() {
        let key = number(&mut data)?;
        let value = match key & 7 {
            0 => Value::Number(number(&mut data)?),
            2 => {
                let len = usize::try_from(number(&mut data)?).ok()?;
                let (part, rest) = data.split_at_checked(len)?;
                data = rest;
                Value::Part(part)
            }
            _ => return None,
        };
        found.push((key >> 3, value));
    }
    Some(found)
}

enum Value<'a> {
    Number(u64),
    Part(&'a [u8]),
}

/// 機器の数字を、1/1000 mmに直す。16384が0 mm、4096が1 mm
fn micrometres(raw: u64) -> Option<u16> {
    u16::try_from((raw.checked_sub(16_384)? * 1000 + 2048) / 4096).ok()
}

/// 並びは順に、プロファイル番号、作動点、ラピッドトリガー、感度
pub struct Wooting;

impl Reader for Wooting {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let active = ask(port, ACTIVE_PROFILE, 0)?;
        // 順に、電源を入れたときの番号（2バイト）、今の番号
        let profile = active[2];
        if profile >= PROFILES {
            return Err(format!(
                "使用中のプロファイルがわかりませんでした（番号 {profile}）"
            ));
        }
        let reply = ask(port, KEYBOARD_PROFILE, profile)?;
        let broken = "キーボードから届いた設定が、正しい形ではありませんでした";
        // 先頭の2バイトは、中身の長さ
        let len = usize::from(u16::from_le_bytes([reply[0], reply[1]]));
        let body = reply.get(2..2 + len).ok_or(broken)?;
        // 設定は、1番の項目の中に入っている
        let outer = fields(body).ok_or(broken)?;
        let inner = outer.into_iter().find_map(|(id, value)| match value {
            Value::Part(part) if id == 1 => fields(part),
            _ => None,
        });
        let inner = inner.ok_or(broken)?;
        let get = |wanted: u64| {
            inner.iter().find_map(|(id, value)| match value {
                Value::Number(n) if *id == wanted => Some(*n),
                _ => None,
            })
        };
        let mut data = vec![0; 8];
        put(&mut data, 0, Some(u16::from(profile) + 1));
        put(&mut data, 2, get(1).and_then(micrometres));
        put(&mut data, 4, get(3).map(|on| u16::from(on != 0)));
        put(&mut data, 6, get(4).and_then(micrometres));
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    /// 公開資料にある、実機の返事と同じ中身
    const BODY: [u8; 22] = [
        0x0A, 0x14, 0x08, 0xB3, 0x86, 0x01, 0x10, 0x01, 0x18, 0x01, 0x20, 0x9A, 0x83, 0x01, 0x28,
        0x00, 0x30, 0x02, 0x38, 0x00, 0x48, 0x00,
    ];

    fn device(prefix: &'static [u8], status: u8) -> FakePort {
        FakePort::new(move |sent| {
            let body = match sent[3] {
                ACTIVE_PROFILE => vec![0, 0, 2, 0],
                KEYBOARD_PROFILE => [&[22, 0][..], &BODY].concat(),
                other => panic!("許可していない命令：{other}"),
            };
            let mut reply = [prefix, &sent[1..4], &[status], &body].concat();
            reply.resize(64, 0);
            vec![reply]
        })
    }

    #[test]
    fn reads_the_active_profile() {
        for prefix in [&[][..], &[1]] {
            let port = device(prefix, OK);
            let expected = [3u16, 200, 1, 100].map(u16::to_le_bytes).concat();
            // 0.20 mmは17203、0.10 mmは16794で、丸めると200と100になる
            assert_eq!(Wooting.read(&port).unwrap(), expected);
            let sent = port.sent.borrow();
            assert_eq!(sent[1], [1, 0xD1, 0xDA, 39, 2, 0, 0, 0]);
        }
    }

    #[test]
    fn problems_and_other_commands() {
        let error = Wooting.read(&device(&[], 0x66)).unwrap_err();
        assert!(error.contains("受け付け"));
        let silent = FakePort::new(|_| Vec::new());
        assert!(Wooting.read(&silent).unwrap_err().contains("返事"));
        assert!(fields(&[0x0A, 0x05, 1]).is_none());
        let port = FakePort::new(|_| panic!("送らないこと"));
        for command in (0..=255).filter(|c| ![ACTIVE_PROFILE, KEYBOARD_PROFILE].contains(c)) {
            assert!(ask(&port, command, 0).is_err());
        }
        assert!(ask(&port, KEYBOARD_PROFILE, 8).is_err());
    }
}
