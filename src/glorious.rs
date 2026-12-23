//! Gloriousの有線マウス（Model OとModel D）との通信。
//!
//! 命令の番号は、公開資料のlibratbag（https://github.com/libratbag/libratbag）と
//! OpenMouse（https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port};
use crate::mouse::{self, LEVELS, Mouse};

/// 今の設定を用意してもらう命令
const READ: [u8; 6] = [5, 0x11, 0, 0, 0, 0];
/// 設定を受け取る口の番号。古い版では4、新しい版では6
const REPLIES: [u8; 2] = [4, 6];
const REPLY_SIZE: usize = 520;
/// 設定として正しい、一番短い長さ
const MIN_SIZE: usize = 123;
/// 書き込んでよい、一番長い長さ。これより長い返事は、知らない版とみなす
const MAX_SIZE: usize = 167;
/// 書いたあと、読み直すまで待つ時間
const SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 300 });
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 60 });
const ATTEMPTS: usize = 3;

/// 横と縦が別々のDPI
const SPLIT: u8 = 8;

pub struct Glorious;

fn settings(port: &dyn Port) -> Result<Vec<u8>, String> {
    for _ in 0..ATTEMPTS {
        port.send_feature(&READ)?;
        std::thread::sleep(WAIT);
        for id in REPLIES {
            // 機種によって、片方の口しかない
            let Ok(reply) = port.receive_feature_from(id, REPLY_SIZE) else {
                continue;
            };
            if reply.len() >= MIN_SIZE && reply[..2] == [id, READ[1]] {
                return Ok(reply);
            }
        }
    }
    Err(
        "マウスから返事がありませんでした。公式ソフトが動いていたら、終了してから試してください"
            .to_owned(),
    )
}

/// センサーごとの、DPIの数え始めと、選べる上限
fn sensor(r: &[u8]) -> Result<(u16, u16), String> {
    Ok(match r[9] {
        0x06 => (1, 12_000),
        0x0E => (1, 10_200),
        0x08 => (0, 7_200),
        0x0F => (0, 16_000),
        other => return Err(format!("センサーの種類がわかりません（{other}）")),
    })
}

/// 使う段階が、機器の中の何番目に入っているか
fn slots(r: &[u8]) -> impl Iterator<Item = usize> {
    let unused = r[12];
    (0..LEVELS).filter(move |i| unused >> i & 1 == 0)
}

fn is_split(r: &[u8]) -> bool {
    r[10] >> 4 & SPLIT != 0
}

impl Driver for Glorious {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        decode(&settings(port)?)
    }

    /// 命令ではなく、変えたあとの設定をそのまま渡す。
    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let edits = mouse::edits(old, new)?;
        if edits.now.is_some() {
            return Err("この機種では変えられない項目です".to_owned());
        }
        if edits.levels.iter().any(|(_, dpi)| !dpi.is_multiple_of(100)) {
            return Err("この機種のDPIは、100刻みです".to_owned());
        }
        Ok(vec![new.to_vec()])
    }

    /// 送る直前に今の内容を読み、変える所だけを入れ替えて書く。
    fn send(&self, port: &dyn Port, target: &[u8]) -> Result<(), String> {
        let now = settings(port)?;
        if now.len() > MAX_SIZE {
            return Err(link::not_written(
                "この版のマウスでは、書き方を確かめられていません".to_owned(),
            ));
        }
        let edits = mouse::edits(&decode(&now)?, target)?;
        let (add, max) = sensor(&now)?;
        let mut report = now.clone();
        let (slots, split): (Vec<_>, _) = (slots(&now).collect(), is_split(&now));
        for (level, dpi) in edits.levels {
            if !(400..=max).contains(&dpi) {
                return Err(link::not_written(format!(
                    "このマウスで選べるDPIは、400〜{max}です"
                )));
            }
            let slot = slots[usize::from(level)];
            let raw = u8::try_from(dpi / 100 - add).map_err(|_| "DPIが大きすぎます")?;
            if split {
                report[13 + slot * 2..15 + slot * 2].fill(raw);
            } else {
                report[13 + slot] = raw;
            }
        }
        if let Some(rate) = edits.rate {
            let code = RATES.iter().position(|r| *r == rate);
            let code = code.ok_or("この機種では選べないポーリングレートです")? as u8 + 1;
            report[10] = report[10] & 0xF0 | code;
        }
        if let Some(level) = edits.selected {
            report[11] = report[11] & 0x0F | (level + 1) << 4;
        }
        // 書き込みの印。書く長さを入れる
        report[3] = (now.len() - 8) as u8;
        report.resize(REPLY_SIZE, 0);
        port.send_feature(&report)?;
        std::thread::sleep(SETTLE);
        Ok(())
    }
}

const RATES: [u16; 4] = [125, 250, 500, 1000];

fn decode(r: &[u8]) -> Result<Vec<u8>, String> {
    let (add, _) = sensor(r)?;
    let dpi = |raw: u8| (u16::from(raw) + add) * 100;
    let split = is_split(r);
    let level = |i: usize| {
        let at = 13 + if split { i * 2 } else { i };
        (dpi(r[at]), dpi(r[at + usize::from(split)]))
    };
    let rate = usize::from(r[10] & 15).checked_sub(1);
    Ok(Mouse {
        // 使う段階だけを数えて、1から
        selected: (r[11] >> 4).checked_sub(1),
        levels: slots(r).map(level).collect(),
        rate: rate.and_then(|i| RATES.get(i).copied()),
        ..Mouse::default()
    }
    .into_data())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    pub fn device(id: u8, head: &'static [u8]) -> FakePort {
        let mut asked = false;
        FakePort::new(move |sent| {
            if sent == READ {
                asked = true;
                return Vec::new();
            }
            let [wanted] = sent else {
                panic!("許可していない命令：{sent:?}");
            };
            assert!(asked);
            if *wanted != id {
                return Vec::new();
            }
            let mut reply = vec![id, 0x11, 0, 0, 0, 0, 0, 0, 0];
            reply.extend(head);
            reply.resize(REPLY_SIZE, 0);
            vec![reply]
        })
    }

    #[test]
    fn reads_settings() {
        // 4段階のうち3番目を使わない。使用中は、使う段階の中の3番目
        let port = device(4, &[6, 0x04, 0x33, 0b1111_0100, 3, 7, 15, 31]);
        let expected = Mouse {
            selected: Some(2),
            levels: vec![(400, 400), (800, 800), (3200, 3200)],
            rate: Some(1000),
            ..Mouse::default()
        };
        assert_eq!(Glorious.read(&port).unwrap(), expected.into_data());
        assert_eq!(*port.sent.borrow(), [READ.to_vec()]);
    }

    #[test]
    fn reads_split_axes_from_the_newer_port() {
        let port = device(6, &[15, 0x83, 0x11, 0b1111_1110, 8, 16]);
        let expected = Mouse {
            selected: Some(0),
            levels: vec![(800, 1600)],
            rate: Some(500),
            ..Mouse::default()
        };
        assert_eq!(Glorious.read(&port).unwrap(), expected.into_data());
    }

    #[test]
    fn problems_are_explained() {
        let error = Glorious.read(&device(4, &[0x77])).unwrap_err();
        assert!(error.contains("センサー"));
        let silent = FakePort::new(|_| Vec::new());
        assert!(Glorious.read(&silent).unwrap_err().contains("返事"));
        // 決めた1つの命令のほかは、送っていないこと
        assert!(silent.sent.borrow().iter().all(|s| *s == READ));
    }
}
