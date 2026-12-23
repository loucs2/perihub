//! センサーXS-1を使うPulsarのマウスとの通信。書き込むのはDPIだけ。
//!
//! 命令の番号は、公開資料のOpenMouse
//! （https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port};
use crate::mouse::{self, Mouse};

/// 通信口の番号（0）のあとに64バイトが続く
const REPORT_SIZE: usize = 65;
const DPI: [u8; 3] = [5, 130, 5];
const RATE: [u8; 3] = [8, 133, 3];

const WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 25 });
const ATTEMPTS: usize = 5;

pub struct PulsarXs1 {
    pub receiver: bool,
}

/// DPIを書く命令。横と縦を同じ値にする
fn write_dpi(dpi: u16) -> Vec<u8> {
    let [low, high] = dpi.to_le_bytes();
    report(&[5, 2, 5, 0, 0, 1, low, high, low, high])
}

fn report(command: &[u8]) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[2..2 + command.len()].copy_from_slice(command);
    let sum: u16 = command.iter().map(|b| u16::from(*b)).sum();
    report[63..].copy_from_slice(&sum.to_le_bytes());
    report
}

impl PulsarXs1 {
    /// 返事の64バイトを受け取る。
    fn ask(&self, port: &dyn Port, command: [u8; 3]) -> Result<Vec<u8>, String> {
        if ![DPI, RATE].contains(&command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        for _ in 0..ATTEMPTS {
            port.send_feature(&report(&command))?;
            std::thread::sleep(WAIT);
            if let Ok(reply) = port.receive_feature(REPORT_SIZE)
                && reply.len() == REPORT_SIZE
                && reply[2..4] == command[..2]
            {
                return Ok(reply[1..].to_vec());
            }
        }
        Err(if self.receiver {
            link::NOT_CONNECTED.to_owned()
        } else {
            "マウスから返事がありませんでした".to_owned()
        })
    }
}

impl Driver for PulsarXs1 {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let dpi = self.ask(port, DPI)?;
        let word = |at: usize| u16::from_le_bytes([dpi[at], dpi[at + 1]]);
        let now = (word(7), word(9));
        if !(50..=26_000).contains(&now.0) {
            return Err("マウスから届いたDPIが、正しい値ではありませんでした".to_owned());
        }
        let rate = match self.ask(port, RATE)?[7] {
            240 => Some(125),
            120 => Some(250),
            60 => Some(500),
            30 => Some(1000),
            15 => Some(2000),
            8 => Some(4000),
            4 => Some(8000),
            _ => None,
        };
        Ok(Mouse {
            rate,
            now: Some(now),
            ..Mouse::default()
        }
        .into_data())
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let edits = mouse::edits(old, new)?;
        match edits.now {
            Some(dpi) if edits.rate.is_none() => Ok(vec![write_dpi(dpi)]),
            _ => Err("この機種では、DPIだけを変えられます".to_owned()),
        }
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        let allowed = command.len() == REPORT_SIZE && {
            let dpi = u16::from_le_bytes([command[8], command[9]]);
            (50..=26_000).contains(&dpi) && command == write_dpi(dpi)
        };
        if !allowed {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        // 返事はない。書けたかどうかは、あとで読み直して確かめる
        port.send_feature(command)?;
        std::thread::sleep(WAIT);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    #[test]
    fn reads_settings() {
        let port = FakePort::new(|sent| {
            let mut reply = sent.to_vec();
            match reply[2] {
                5 => reply[8..12].copy_from_slice(&[0x40, 6, 0x40, 6]),
                8 => reply[8] = 8,
                other => panic!("許可していない命令：{other}"),
            }
            vec![reply]
        });
        let expected = Mouse {
            rate: Some(4000),
            now: Some((1600, 1600)),
            ..Mouse::default()
        };
        let data = PulsarXs1 { receiver: true }.read(&port);
        assert_eq!(data.unwrap(), expected.into_data());
        let sent = port.sent.borrow();
        assert_eq!(sent[0][..5], [0, 0, 5, 130, 5]);
        assert_eq!(sent[0][63..], [140, 0]);
    }

    #[test]
    fn silence_and_other_commands() {
        let xs1 = PulsarXs1 { receiver: true };
        let silent = FakePort::new(|_| Vec::new());
        assert_eq!(xs1.read(&silent).unwrap_err(), link::NOT_CONNECTED);
        let port = FakePort::new(|_| panic!("送らないこと"));
        for command in [[5, 2, 5], [5, 1, 2], [8, 5, 3], [1, 135, 4]] {
            assert!(xs1.ask(&port, command).is_err());
        }
    }
}
