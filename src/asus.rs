//! ASUS（ROGとTUF GAMING）のマウスとの通信。
//!
//! 命令の番号は、公開資料のlibratbag（https://github.com/libratbag/libratbag）、
//! G-Helper（https://github.com/seerge/g-helper）、
//! OpenMouse（https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::definition::Details;
use crate::link::{self, Driver, Port};
use crate::mouse::{self, Mouse};

/// 通信口の番号（0）のあとに64バイトが続く
const REPORT_SIZE: usize = 65;
const REPLY_SIZE: usize = 64;
const TIMEOUT: Duration = Duration::from_millis(500);
/// 眠っている間は、最初の命令で起きるだけのことがある
const ATTEMPTS: usize = 2;

/// 読み取りの命令
type Command = [u8; 3];
const PROFILE: Command = [0x12, 0, 0];
const SETTINGS: Command = [0x12, 4, 0];
/// 縦と横が別々のDPI
const SPLIT_DPI: Command = [0x12, 4, 2];
/// 段階ごとの、ランプの色
const COLORS: Command = [0x12, 4, 3];
const ALLOWED: [Command; 4] = [PROFILE, SETTINGS, SPLIT_DPI, COLORS];

/// DPIとレートを書く命令。次のバイトが項目の番号になる
const SET: [u8; 2] = [0x51, 0x31];
/// 使用中の段階を表す、項目の番号
const SELECTED: u8 = 9;
/// 変えた内容を、本体に保存する命令
const SAVE: [u8; 2] = [0x50, 3];

/// 断られたか、眠っているときの返事
const REFUSED: [u8; 2] = [0xFF, 0xAA];
/// 返事の中で、値が始まる場所
const VALUES: usize = 4;
const RATES: [u16; 4] = [125, 250, 500, 1000];

pub struct Asus(pub Details);

fn report(body: &[u8]) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[1..=body.len()].copy_from_slice(body);
    report
}

impl Asus {
    /// 書き込みの命令のうち、DPI、レート、使用中の段階、保存だけを許す。
    ///
    /// 同じ形で項目の番号だけが違う、ほかの設定の命令は通さない。
    fn is_allowed_write(&self, sent: &[u8]) -> bool {
        let (Some(count), Some(step)) = (self.0.levels, self.0.dpi_step) else {
            return false;
        };
        if sent == report(&SAVE) {
            return true;
        }
        if sent.len() != REPORT_SIZE || sent[0] != 0 || sent[1..3] != SET || sent[4] != 0 {
            return false;
        }
        let (item, value) = (usize::from(sent[3]), sent[5]);
        let empty = |from: usize| sent[from..].iter().all(|b| *b == 0);
        if item < count {
            let raw = u16::from_le_bytes([value, sent[6]]);
            let dpi = u32::from(raw) * u32::from(step) + u32::from(step);
            let max = self.0.max_dpi.unwrap_or(mouse::MAX_DPI);
            (50..=u32::from(max)).contains(&dpi) && empty(if self.0.dpi_colors { 10 } else { 7 })
        } else if item == count {
            usize::from(value) < RATES.len() && empty(6)
        } else {
            sent[3] == SELECTED
                && !self.0.fixed_selected
                && (1..=count).contains(&value.into())
                && empty(6)
        }
    }
    fn ask(&self, port: &dyn Port, command: Command) -> Result<Vec<u8>, String> {
        if !ALLOWED.contains(&command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        self.transfer(port, &report(&command), &command)
    }

    /// 命令を送り、`head` で始まる返事を待つ。
    fn transfer(&self, port: &dyn Port, report: &[u8], head: &[u8]) -> Result<Vec<u8>, String> {
        for _ in 0..ATTEMPTS {
            link::discard_old(port)?;
            port.send(report)?;
            let reply = link::wait_for(port, TIMEOUT, |r| {
                r.len() >= REPLY_SIZE && (r.starts_with(head) || r.starts_with(&REFUSED))
            })?;
            if let Some(reply) = reply.filter(|r| r.starts_with(head)) {
                return Ok(reply);
            }
        }
        Err(if self.0.receiver {
            link::NOT_CONNECTED.to_owned()
        } else {
            "マウスから返事がありませんでした。Armoury Crateが動いていたら、終了してから試してください"
                .to_owned()
        })
    }
}

impl Driver for Asus {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let (Some(count), Some(step)) = (self.0.levels, self.0.dpi_step) else {
            return Err("定義ファイルに番号がありません".to_owned());
        };
        let settings = self.ask(port, SETTINGS)?;
        let word = |r: &[u8], at: usize| u16::from_le_bytes([r[at], r[at + 1]]);
        let dpi = |raw: u16| raw.saturating_add(1).saturating_mul(step);

        let levels = if self.0.split_dpi {
            let reply = self.ask(port, SPLIT_DPI)?;
            let at = |i| VALUES + i * 4;
            (0..count)
                .map(|i| (dpi(word(&reply, at(i))), dpi(word(&reply, at(i) + 2))))
                .collect()
        } else {
            (0..count)
                .map(|i| dpi(word(&settings, VALUES + i * 2)))
                .map(|d| (d, d))
                .collect()
        };
        // 上の4ビットは、別売りの部品で速くしたときの値。確かめていないので表示しない
        let rate = settings[VALUES + count * 2];
        // 使用中の段階は1から。わからないときは0が入る
        let selected = self.ask(port, PROFILE)?[11].checked_sub(1);
        Ok(Mouse {
            selected: selected.filter(|s| usize::from(*s) < count),
            levels,
            rate: RATES.get(usize::from(rate)).copied(),
            ..Mouse::default()
        }
        .into_data())
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let (Some(count), Some(step)) = (self.0.levels, self.0.dpi_step) else {
            return Err("定義ファイルに番号がありません".to_owned());
        };
        let edits = mouse::edits(old, new)?;
        if edits.now.is_some() {
            return Err("この機種では変えられない項目です".to_owned());
        }
        let mut commands = Vec::new();
        for (level, dpi) in edits.levels {
            if !dpi.is_multiple_of(step) {
                return Err(format!("この機種のDPIは、{step}刻みです"));
            }
            let [low, high] = (dpi / step - 1).to_le_bytes();
            commands.push(report(&[SET[0], SET[1], level, 0, low, high]));
        }
        if let Some(rate) = edits.rate {
            let code = RATES.iter().position(|r| *r == rate);
            let code = code.ok_or("この機種では選べないポーリングレートです")? as u8;
            commands.push(report(&[SET[0], SET[1], count as u8, 0, code]));
        }
        if let Some(level) = edits.selected {
            commands.push(report(&[SET[0], SET[1], SELECTED, 0, level + 1]));
        }
        commands.push(report(&SAVE));
        if commands.iter().all(|c| self.is_allowed_write(c)) {
            Ok(commands)
        } else {
            Err("この機種では選べない値が入っています".to_owned())
        }
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        let mut command = command.to_vec();
        if self.0.dpi_colors
            && command.get(1..3) == Some(&SET)
            && self
                .0
                .levels
                .is_some_and(|count| usize::from(command[3]) < count)
        {
            // ランプの色も同じ命令で送る機種では、今の色をそのまま入れる
            let colors = self.ask(port, COLORS)?;
            let at = VALUES + usize::from(command[3]) * 3;
            command[7..10].copy_from_slice(&colors[at..at + 3]);
        }
        if !self.is_allowed_write(&command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        self.transfer(port, &command, &command[1..3]).map(drop)
    }

    /// 横と縦を別々に持つ機種では、縦が変わるかどうかを資料で確かめられなかった。
    /// 縦だけは、読み直した値を正しいものとする。
    fn expected(&self, sent: &[u8], result: &[u8]) -> Vec<u8> {
        if self.0.split_dpi {
            mouse::follow_vertical(sent, result)
        } else {
            sent.to_vec()
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    pub fn device(count: usize, change: impl Fn(&mut Vec<u8>) + 'static) -> FakePort {
        FakePort::new(move |sent| {
            assert_eq!((sent.len(), sent[0]), (REPORT_SIZE, 0));
            assert!(sent[4..].iter().all(|b| *b == 0));
            let mut reply = sent[1..].to_vec();
            let mut put = |at: usize, value: u16| {
                reply[at..at + 2].copy_from_slice(&value.to_le_bytes());
            };
            match [sent[1], sent[2], sent[3]] {
                PROFILE => put(11, 2),
                SETTINGS => {
                    for i in 0..count {
                        put(4 + i * 2, 7 + 8 * i as u16);
                    }
                    put(4 + count * 2, 3);
                }
                SPLIT_DPI => {
                    for i in 0..count {
                        put(4 + i * 4, 7 + 8 * i as u16);
                        put(6 + i * 4, 7);
                    }
                }
                other => panic!("許可していない命令：{other:?}"),
            }
            change(&mut reply);
            vec![vec![1; 64], reply]
        })
    }

    fn details(levels: usize, dpi_step: u16, split_dpi: bool) -> Asus {
        Asus(Details {
            levels: Some(levels),
            dpi_step: Some(dpi_step),
            split_dpi,
            ..Details::default()
        })
    }

    #[test]
    fn reads_settings() {
        let mouse = |levels: &[(u16, u16)]| Mouse {
            selected: Some(1),
            levels: levels.to_vec(),
            rate: Some(1000),
            ..Mouse::default()
        };
        let data = details(2, 100, false).read(&device(2, |_| {}));
        let expected = mouse(&[(800, 800), (1600, 1600)]);
        assert_eq!(data.unwrap(), expected.into_data());
        let data = details(4, 50, true).read(&device(4, |_| {}));
        let expected = mouse(&[(400, 400), (800, 400), (1200, 400), (1600, 400)]);
        assert_eq!(data.unwrap(), expected.into_data());
    }

    #[test]
    fn unknown_values_are_left_unread() {
        let port = device(4, |r| {
            r[11] = 0;
            r[12] = 0x60;
        });
        let data = details(4, 50, false).read(&port).unwrap();
        assert_eq!((data[0], data[42], data[43]), (255, 255, 255));
    }

    #[test]
    fn problems_are_explained() {
        let read = |receiver, port: FakePort| {
            let mut asus = details(4, 50, false);
            asus.0.receiver = receiver;
            asus.read(&port).unwrap_err()
        };
        let asleep = device(4, |r| r[..2].copy_from_slice(&REFUSED));
        assert_eq!(read(true, asleep), link::NOT_CONNECTED);
        let silent = FakePort::new(|_| Vec::new());
        assert!(read(false, silent).contains("Armoury"));
    }

    /// 保存、変更、初期化、センサーの調整の命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        for command in [
            [0x50, 3, 0],
            [0x50, 2, 0],
            [0x50, 4, 0],
            [0x51, 0x31, 0],
            [0x51, 0x35, 1],
            [0x51, 0x36, 0],
        ] {
            assert!(details(4, 50, false).ask(&port, command).is_err());
        }
    }
}
