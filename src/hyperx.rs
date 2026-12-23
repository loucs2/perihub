//! HyperXのマウス（Pulsefire Haste）との通信。
//!
//! 命令の番号は、公開資料のOpenMouse
//! （https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port};
use crate::mouse::{self, Mouse};

const LEVELS: usize = 5;
const TIMEOUT: Duration = Duration::from_millis(500);
const ATTEMPTS: usize = 2;

/// 初代Hasteの命令。通信口の番号（0）のあとに64バイトが続く
const OLD_SETTINGS: &[u8] = &[0, 0x53];
/// Haste 2の命令。順に、通信口の番号、命令の番号、見る場所（0は今使っている設定）
const SETTINGS: &[u8] = &[0x32, 2, 0];
/// 受信機に、本体とつながっているかを聞く命令
const CONNECTION: &[u8] = &[0x52, 1];

/// 初代Hasteの、DPIを書く命令と、変えた内容を本体に保存する命令
const OLD_SET: u8 = 0xD3;
const OLD_SAVE: [u8; 3] = [0, 0xDE, 3];
/// Haste 2の、段階の表を書く命令。後ろの2つは、保存する場所（1は本体）
const SET: [u8; 4] = [0x32, 1, 1, 0];
/// Haste 2の表の大きさ。レート、使う段階、使用中の段階と、段階ごとのDPIと色
const TABLE: usize = 3 + LEVELS * 5;
const RATES: [(u16, u8); 7] = [
    (125, 0x40),
    (250, 0x20),
    (500, 0x10),
    (1000, 0x08),
    (2000, 0x04),
    (4000, 0x02),
    (8000, 0x01),
];
/// 書いたあと、次の命令を送るまで待つ時間
const SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 60 });

/// 書き込みの命令のうち、DPIの段階、使用中の段階、レート、保存だけを許す。
fn is_allowed_write(sent: &[u8]) -> bool {
    let empty = |from: usize| sent[from..].iter().all(|b| *b == 0);
    match (sent.len(), sent.first()) {
        (65, Some(0)) => match sent[1..5] {
            [OLD_SET, 2, slot, 2] => {
                usize::from(slot) < LEVELS && (2..=160).contains(&word(sent, 5)) && empty(7)
            }
            [OLD_SET, 0, 0, 1] => usize::from(sent[5]) < LEVELS && empty(6),
            _ => sent[..3] == OLD_SAVE && empty(3),
        },
        (64, Some(_)) => {
            let used = sent[5];
            let dpi = |i: usize| u32::from(word(sent, 7 + i * 5)) * 50 + 50;
            sent[..4] == SET
                && RATES.iter().any(|(_, code)| *code == sent[4])
                && (1..1 << LEVELS).contains(&used)
                && usize::from(sent[6]) < LEVELS
                && used >> sent[6] & 1 == 1
                && (0..LEVELS)
                    .filter(|i| used >> i & 1 == 1)
                    .all(|i| (50..=u32::from(mouse::MAX_DPI)).contains(&dpi(i)))
                && empty(4 + TABLE)
        }
        _ => false,
    }
}

/// 使う段階が、機器の中の何番目に入っているか
fn slots(used: u8) -> Vec<usize> {
    (0..LEVELS).filter(|i| used >> i & 1 == 1).collect()
}

fn is_allowed(command: &[u8]) -> bool {
    [OLD_SETTINGS, SETTINGS, CONNECTION].contains(&command)
}

fn ask(
    port: &dyn Port,
    command: &[u8],
    size: usize,
    head: &[u8],
    receiver: bool,
) -> Result<Vec<u8>, String> {
    if !is_allowed(command) {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    let mut report = command.to_vec();
    report.resize(size, 0);
    for _ in 0..ATTEMPTS {
        link::discard_old(port)?;
        port.send(&report)?;
        let reply = link::wait_for(port, TIMEOUT, |r| r.len() >= 64 && r.starts_with(head))?;
        if let Some(reply) = reply {
            return Ok(reply);
        }
    }
    Err(if receiver {
        link::NOT_CONNECTED.to_owned()
    } else {
        "マウスから返事がありませんでした。NGENUITYが動いていたら、終了してから試してください"
            .to_owned()
    })
}

/// 使う段階だけを取り出す。`used` は、下の桁から順に、その段階を使うかどうか
fn levels(all: [u16; LEVELS], used: u8, active: u8) -> Mouse {
    let slots = slots(used);
    let selected = slots.iter().position(|i| *i == usize::from(active));
    Mouse {
        selected: selected.map(|i| i as u8),
        levels: slots.iter().map(|i| (all[*i], all[*i])).collect(),
        ..Mouse::default()
    }
}

fn word(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

/// 初代Haste。レートは、機器が答えない
pub struct Haste {
    pub receiver: bool,
}

impl Haste {
    fn settings(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        ask(port, OLD_SETTINGS, 65, &OLD_SETTINGS[1..], self.receiver)
    }
}

fn decode_old(r: &[u8]) -> Vec<u8> {
    let all = std::array::from_fn(|i| word(r, 12 + i * 2).saturating_mul(100));
    levels(all, r[5], r[4]).into_data()
}

/// どちらの機種も、送る直前に今の内容を読み、変える所だけを入れ替えて書く。
/// そのため `plan` は命令ではなく、変えたあとの設定をそのまま渡す。
fn target(old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    if mouse::edits(old, new)?.now.is_some() {
        return Err("この機種では変えられない項目です".to_owned());
    }
    Ok(vec![new.to_vec()])
}

impl Driver for Haste {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        Ok(decode_old(&self.settings(port)?))
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let edits = mouse::edits(old, new)?;
        if edits.rate.is_some() {
            return Err("この機種では、レートを変えられません".to_owned());
        }
        if edits.levels.iter().any(|(_, dpi)| !dpi.is_multiple_of(100)) {
            return Err("この機種のDPIは、100刻みです".to_owned());
        }
        target(old, new)
    }

    fn send(&self, port: &dyn Port, target: &[u8]) -> Result<(), String> {
        let now = self.settings(port)?;
        let edits = mouse::edits(&decode_old(&now), target)?;
        let slots = slots(now[5]);
        let mut commands = Vec::new();
        for (level, dpi) in edits.levels {
            let [low, high] = (dpi / 100).to_le_bytes();
            let slot = slots[usize::from(level)] as u8;
            commands.push(vec![0, OLD_SET, 2, slot, 2, low, high]);
        }
        if let Some(level) = edits.selected {
            let slot = slots[usize::from(level)] as u8;
            commands.push(vec![0, OLD_SET, 0, 0, 1, slot]);
        }
        commands.push(OLD_SAVE.to_vec());
        for mut command in commands {
            command.resize(65, 0);
            if !is_allowed_write(&command) {
                return Err("このアプリで許可していない命令です".to_owned());
            }
            // 返事はない。書けたかどうかは、あとで読み直して確かめる
            port.send(&command)?;
            std::thread::sleep(SETTLE);
        }
        Ok(())
    }
}

/// Haste 2とHaste 2 S
pub struct Haste2 {
    pub receiver: bool,
}

impl Haste2 {
    fn settings(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let ask = |command, head: &[u8]| ask(port, command, 64, head, self.receiver);
        if self.receiver && ask(CONNECTION, &[0x53, 1])?[2] != 1 {
            return Err(link::NOT_CONNECTED.to_owned());
        }
        ask(SETTINGS, &[0x33, 2])
    }
}

fn decode(r: &[u8]) -> Vec<u8> {
    let all = std::array::from_fn(|i| word(r, 5 + i * 5).saturating_add(1).saturating_mul(50));
    let rate = RATES.iter().find(|(_, code)| *code == r[2]);
    Mouse {
        rate: rate.map(|(hz, _)| *hz),
        ..levels(all, r[3], r[4])
    }
    .into_data()
}

impl Driver for Haste2 {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        Ok(decode(&self.settings(port)?))
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        target(old, new)
    }

    fn send(&self, port: &dyn Port, target: &[u8]) -> Result<(), String> {
        let now = self.settings(port)?;
        let edits = mouse::edits(&decode(&now), target)?;
        let slots = slots(now[3]);
        let mut report = SET.to_vec();
        report.extend(&now[2..2 + TABLE]);
        report.resize(64, 0);
        for (level, dpi) in edits.levels {
            let at = 7 + slots[usize::from(level)] * 5;
            report[at..at + 2].copy_from_slice(&(dpi / 50 - 1).to_le_bytes());
        }
        if let Some(rate) = edits.rate {
            report[4] = mouse::rate_code(&RATES, rate)?;
        }
        if let Some(level) = edits.selected {
            report[6] = slots[usize::from(level)] as u8;
        }
        if !is_allowed_write(&report) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        link::discard_old(port)?;
        port.send(&report)?;
        // 返事をしない機種もある。断られたときだけ、はっきり返ってくる
        let reply = link::wait_for(port, TIMEOUT, |r| {
            r.len() >= 17
                && r[..2] == [0xFF, 1]
                && [SET[0], SET[0] + 1].contains(&r[14])
                && r[15] == SET[1]
        })?;
        match reply {
            Some(r) if r[16] != 0 => Err("マウスが、この変更を断りました".to_owned()),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    fn reply(head: &[u8]) -> Vec<Vec<u8>> {
        let mut reply = head.to_vec();
        reply.resize(64, 0);
        vec![vec![0xFB; 64], reply]
    }

    pub fn haste() -> FakePort {
        FakePort::new(|sent| {
            assert_eq!((sent.len(), &sent[..3]), (65, &[0, 0x53, 0][..]));
            // 1、2、4番目の段階を使い、4番目が使用中
            let mut head = vec![0x53, 0, 0, 0, 3, 0b1011, 0, 0, 160, 0, 0, 0];
            head.extend([4, 0, 8, 0, 16, 0, 160, 0, 0, 0]);
            reply(&head)
        })
    }

    #[test]
    fn reads_the_first_haste() {
        let expected = Mouse {
            selected: Some(2),
            levels: vec![(400, 400), (800, 800), (16_000, 16_000)],
            ..Mouse::default()
        };
        let data = Haste { receiver: false }.read(&haste());
        assert_eq!(data.unwrap(), expected.into_data());
    }

    pub fn haste_2(connected: u8) -> FakePort {
        FakePort::new(move |sent| {
            assert_eq!(sent.len(), 64);
            match sent[..3] {
                [0x52, 1, 0] => reply(&[0x53, 1, connected]),
                [0x32, 2, 0] => reply(&[
                    0x33, 2, 8, 0b11, 1, 7, 0, 255, 0, 0, 0x07, 0x02, 0, 255, 0, 31, 0,
                ]),
                _ => panic!("許可していない命令：{:?}", &sent[..3]),
            }
        })
    }

    #[test]
    fn reads_the_haste_2() {
        let expected = Mouse {
            selected: Some(1),
            levels: vec![(400, 400), (26_000, 26_000)],
            rate: Some(1000),
            ..Mouse::default()
        };
        for receiver in [true, false] {
            let port = haste_2(1);
            let data = Haste2 { receiver }.read(&port);
            assert_eq!(data.unwrap(), expected.clone().into_data());
            assert_eq!(port.sent.borrow().len(), 1 + usize::from(receiver));
        }
    }

    #[test]
    fn problems_are_explained() {
        let error = Haste2 { receiver: true }.read(&haste_2(0));
        assert_eq!(error.unwrap_err(), link::NOT_CONNECTED);
        let silent = FakePort::new(|_| Vec::new());
        let error = Haste { receiver: false }.read(&silent);
        assert!(error.unwrap_err().contains("NGENUITY"));
    }

    /// 変更、保存、初期化の命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        for command in [
            &[0, 0xD0][..],
            &[0, 0xD3],
            &[0, 0xDE],
            &[0x32, 1, 0],
            &[0x36, 1],
            &[0x20, 5],
            &[0x50, 1],
        ] {
            assert!(ask(&port, command, 64, &[], false).is_err());
        }
    }
}
