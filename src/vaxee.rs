//! VAXEE（ZYGENを含む）のマウスとの通信。
//!
//! 命令の番号は、公開資料のOpenMouse
//! （https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port};
use crate::mouse::{self, Mouse};

const REPORT_ID: u8 = 14;
const REPORT_SIZE: usize = 64;
const MARK: u8 = 0xA5;
/// 読み取りと書き込みの印
const GET: u8 = 1;
const SET: u8 = 2;

const LEVEL: u8 = 2;
const DPI: u8 = 4;
const RATE: u8 = 7;
const MODEL: u8 = 10;

/// 1000 Hzより速いレートは、別の設定（競技モード）が必要なので書かない
const RATES: [(u16, u8); 2] = [(500, 1), (1000, 2)];

const LEVELS: u8 = 4;
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 100 });
const ATTEMPTS: usize = 3;

pub struct Vaxee {
    pub receiver: bool,
}

fn report(command: u8, len: u8, level: u8) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[..6].copy_from_slice(&[REPORT_ID, MARK, command, GET, len, level]);
    report
}

/// 決めた読み取りの命令と、全部のバイトが同じものだけを送れるようにする。
fn is_allowed(sent: &[u8]) -> bool {
    [(LEVEL, 1, 0), (RATE, 1, 0), (MODEL, 2, 0)]
        .into_iter()
        .chain((1..=LEVELS).map(|level| (DPI, 3, level)))
        .any(|(command, len, level)| report(command, len, level) == sent)
}

fn write_report(command: u8, values: &[u8]) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[..5].copy_from_slice(&[REPORT_ID, MARK, command, SET, values.len() as u8]);
    report[5..5 + values.len()].copy_from_slice(values);
    report
}

/// 書き込みの命令のうち、レート、使用中の段階、段階ごとのDPIだけを許す。
fn is_allowed_write(sent: &[u8]) -> bool {
    if sent.len() != REPORT_SIZE {
        return false;
    }
    let dpi = u16::from_le_bytes([sent[6], sent[7]]);
    let level = (1..=LEVELS).contains(&sent[5]);
    let (len, valid) = match sent[2] {
        LEVEL => (1, level),
        RATE => (1, RATES.iter().any(|(_, code)| *code == sent[5])),
        DPI => (
            3,
            level && (100..=26_000).contains(&dpi) && dpi.is_multiple_of(50),
        ),
        _ => return false,
    };
    valid && write_report(sent[2], &sent[5..5 + len]) == sent
}

impl Vaxee {
    fn ask(&self, port: &dyn Port, command: u8, len: u8, level: u8) -> Result<Vec<u8>, String> {
        let report = report(command, len, level);
        if !is_allowed(&report) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        for _ in 0..ATTEMPTS {
            port.send_feature(&report)?;
            std::thread::sleep(WAIT);
            let Ok(reply) = port.receive_feature(REPORT_SIZE) else {
                continue;
            };
            let end = 5 + usize::from(len);
            let same = reply.len() >= end
                && reply[..4] == report[..4]
                && reply[4] >= len
                && (command != DPI || reply[5] == level);
            if same {
                return Ok(reply[5..end].to_vec());
            }
        }
        Err(if self.receiver {
            link::NOT_CONNECTED.to_owned()
        } else {
            "マウスから返事がありませんでした".to_owned()
        })
    }
}

impl Driver for Vaxee {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let model = self.ask(port, MODEL, 2, 0)?;
        let selected = self.ask(port, LEVEL, 1, 0)?[0];
        if !(1..=LEVELS).contains(&selected) {
            return Err(format!("使用中のDPIの段階が正しくありません（{selected}）"));
        }
        let levels = (1..=LEVELS)
            .map(|level| {
                let reply = self.ask(port, DPI, 3, level)?;
                let dpi = u16::from_le_bytes([reply[1], reply[2]]);
                Ok((dpi, dpi))
            })
            .collect::<Result<_, String>>()?;
        let code = self.ask(port, RATE, 1, 0)?[0];
        let rates = [500, 1000, 2000, 4000, 8000];
        Ok(Mouse {
            selected: Some(selected - 1),
            levels,
            rate: usize::from(code)
                .checked_sub(1)
                .and_then(|i| rates.get(i).copied()),
            model: Some(u16::from_le_bytes([model[0], model[1]])),
            ..Mouse::default()
        }
        .into_data())
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let edits = mouse::edits(old, new)?;
        if edits.now.is_some() {
            return Err("この機種では変えられない項目です".to_owned());
        }
        let mut commands = Vec::new();
        for (level, dpi) in &edits.levels {
            let [low, high] = dpi.to_le_bytes();
            commands.push(write_report(DPI, &[level + 1, low, high]));
        }
        if let Some(rate) = edits.rate {
            commands.push(write_report(RATE, &[mouse::rate_code(&RATES, rate)?]));
        }
        // 使用中の段階の値は、段階を選び直すと反映される
        let selected = mouse::selected(new);
        if let Some(level) = selected
            && (edits.selected.is_some() || edits.levels.iter().any(|(l, _)| *l == level))
        {
            commands.push(write_report(LEVEL, &[level + 1]));
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        if !is_allowed_write(command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        port.send_feature(command)?;
        std::thread::sleep(WAIT);
        // 返事をしない版もある。書けたかどうかは、あとで読み直して確かめる
        let _ = port.receive_feature(REPORT_SIZE);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    fn device(selected: u8) -> FakePort {
        FakePort::new(move |sent| {
            let mut reply = sent.to_vec();
            match reply[2] {
                MODEL => reply[5..7].copy_from_slice(&[0x13, 0x10]),
                LEVEL => reply[5] = selected,
                RATE => reply[5] = 4,
                DPI => {
                    let dpi = 400 * u16::from(reply[5]);
                    reply[6..8].copy_from_slice(&dpi.to_le_bytes());
                }
                other => panic!("許可していない命令：{other}"),
            }
            vec![reply]
        })
    }

    #[test]
    fn reads_settings() {
        let port = device(2);
        let expected = Mouse {
            selected: Some(1),
            levels: [400, 800, 1200, 1600].map(|d| (d, d)).to_vec(),
            rate: Some(4000),
            model: Some(0x1013),
            ..Mouse::default()
        };
        let data = Vaxee { receiver: true }.read(&port);
        assert_eq!(data.unwrap(), expected.into_data());
        let sent = port.sent.borrow();
        assert_eq!(sent.len(), 7);
        assert!(sent.iter().all(|s| is_allowed(s) && s[3] == GET));
    }

    #[test]
    fn problems_are_explained() {
        let read = |port, receiver| Vaxee { receiver }.read(&port).unwrap_err();
        assert!(read(device(0), true).contains("段階"));
        let silent = || FakePort::new(|_| Vec::new());
        assert_eq!(read(silent(), true), link::NOT_CONNECTED);
        assert!(read(silent(), false).contains("返事"));
    }

    #[test]
    fn other_commands_are_refused() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        let vaxee = Vaxee { receiver: false };
        for command in (0..=255).filter(|c| ![LEVEL, DPI, RATE, MODEL].contains(c)) {
            assert!(vaxee.ask(&port, command, 1, 0).is_err());
        }
        assert!(vaxee.ask(&port, DPI, 3, 5).is_err());
        // 書き込みの印が付いたもの
        let mut write = report(LEVEL, 1, 0);
        write[3] = 2;
        assert!(!is_allowed(&write));
    }
}
