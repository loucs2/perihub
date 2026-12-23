//! 64バイトの「Feature」を使うマウスとの通信。
//!
//! LAMZU、WLmouse、HITSCANの一部、G-Wolvesの一部が、同じ形の命令を使う。
//! 命令の番号は、LAMZUの公式ツール（https://www.lamzu.net/）と、公開資料
//! OpenMouse（https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port};
use crate::mouse::{self, Mouse};

/// 通信口の番号（0）のあとに64バイトが続く
const REPORT_SIZE: usize = 65;
/// 64バイトのうち、先頭の8バイト。残りはすべて0にする。
type Command = [u8; 8];

const RATES: [(u16, u8); 7] = [
    (125, 8),
    (250, 4),
    (500, 2),
    (1000, 1),
    (2000, 32),
    (4000, 64),
    (8000, 128),
];

const PAIRED_MOUSE: Command = [0, 0, 1, 6, 0, 139, 2, 0];
const PROFILE: Command = [0, 0, 2, 1, 0, 133, 0, 0];

fn rate_of(profile: u8) -> Command {
    [0, 0, 2, 2, 1, 128, profile, 0]
}

fn levels_of(profile: u8, max: u8) -> Command {
    [0, 0, 2, 10, 1, 129, profile, max]
}

fn selected_level_of(profile: u8) -> Command {
    [0, 0, 2, 2, 1, 130, profile, 0]
}

/// G-Wolvesのレートだけは、古い形の命令で読む
fn old_rate(receiver: bool) -> Command {
    [0, 2, 130, receiver.into(), 0, 0, 0, 0]
}

const PROFILES: std::ops::RangeInclusive<u8> = 1..=10;

const OK: u8 = 0xA1;
/// WLmouseでは成功、ほかのメーカーでは「マウスが眠っている」
const OK_OR_ASLEEP: u8 = 2;
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 20 });
const POLLS: usize = 30;
const ATTEMPTS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    Lamzu,
    Wlmouse,
    Gwolves,
}

pub struct Aurora {
    pub maker: Maker,
    pub receiver: bool,
}

fn report(command: impl AsRef<[u8]>) -> Vec<u8> {
    let command = command.as_ref();
    let mut report = vec![0; REPORT_SIZE];
    report[1..=command.len()].copy_from_slice(command);
    report
}

/// 決めた読み取りの命令と、全部のバイトが同じものだけを送れるようにする。
fn is_allowed(sent: &[u8]) -> bool {
    let fixed = [PAIRED_MOUSE, PROFILE, old_rate(false), old_rate(true)];
    let by_profile = PROFILES.flat_map(|p| {
        let levels = [5, 6, 7].map(|max| levels_of(p, max));
        [rate_of(p), selected_level_of(p)].into_iter().chain(levels)
    });
    fixed
        .into_iter()
        .chain(by_profile)
        .any(|command| report(command) == sent)
}

/// 書き込みの命令のうち、使用中のプロファイルのレート、段階、段階ごとのDPIだけを許す。
fn is_allowed_write(maker: Maker, sent: &[u8]) -> bool {
    if sent.len() != REPORT_SIZE || sent[0] != 0 {
        return false;
    }
    let body = &sent[1..];
    let rate = |code: u8| RATES.iter().any(|(_, c)| *c == code);
    let empty = |from: usize| body[from..].iter().all(|b| *b == 0);
    let profile = PROFILES.contains(&body[6]) && (maker != Maker::Gwolves || body[6] == 1);
    match body[..6] {
        // G-Wolvesのレートだけは、古い形の命令で書く
        [0, 2, 2, 0 | 1, code, 0] => maker == Maker::Gwolves && rate(code) && empty(5),
        [0, 0, 2, 2, 1, 0] => maker != Maker::Gwolves && profile && rate(body[7]) && empty(8),
        [0, 0, 2, 2, 1, 2] => {
            maker != Maker::Gwolves && profile && (1..=6).contains(&body[7]) && empty(8)
        }
        [0, 0, 2, len, 1, 1] => {
            let count = usize::from(body[7]);
            let end = 6 + usize::from(len);
            let word = |at: usize| u16::from_be_bytes([body[at], body[at + 1]]);
            profile
                && (1..=maker.levels()).contains(&count)
                && usize::from(len) == maker.table_len(count)
                && (0..count * 2).all(|i| word(8 + i * 2) != 0)
                && empty(end)
        }
        _ => false,
    }
}

impl Maker {
    /// 段階の数の上限
    fn levels(self) -> usize {
        match self {
            Maker::Gwolves => 7,
            Maker::Lamzu | Maker::Wlmouse => 6,
        }
    }

    /// 段階の表を書く命令の長さ。WLmouseだけは、使う段階の分だけを送る
    fn table_len(self, count: usize) -> usize {
        match self {
            Maker::Wlmouse => 2 + count * 4,
            Maker::Lamzu | Maker::Gwolves => 2 + self.levels() * 4,
        }
    }
}

/// 番号を、1秒あたりの回数に直す。
fn rate(code: u8) -> Option<u16> {
    Some(match code {
        8 => 125,
        4 => 250,
        2 => 500,
        1 | 16 => 1000,
        32 => 2000,
        64 => 4000,
        128 => 8000,
        _ => return None,
    })
}

impl Aurora {
    /// 命令を送り、成功の返事（64バイト）を待つ。返事がなければ `None`。
    fn exchange(&self, port: &dyn Port, command: Command) -> Result<Option<Vec<u8>>, String> {
        let report = report(command);
        if !is_allowed(&report) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        self.transfer(port, &report)
    }

    fn transfer(&self, port: &dyn Port, report: &[u8]) -> Result<Option<Vec<u8>>, String> {
        let command = &report[1..];
        // 古い形の命令は、番号の位置が違う
        let echo = if command[1] == 0 { 5 } else { 2 };
        for _ in 0..ATTEMPTS {
            port.send_feature(report)?;
            for _ in 0..POLLS {
                std::thread::sleep(WAIT);
                // 準備ができていない間は、読み取りが失敗することもある
                let Ok(reply) = port.receive_feature(REPORT_SIZE) else {
                    continue;
                };
                let Some(reply) = reply.get(1..REPORT_SIZE) else {
                    continue;
                };
                if reply[echo] != command[echo] {
                    continue;
                }
                let asleep = reply[0] == OK_OR_ASLEEP && self.maker != Maker::Wlmouse;
                match reply[0] {
                    OK => return Ok(Some(reply.to_vec())),
                    OK_OR_ASLEEP if !asleep => return Ok(Some(reply.to_vec())),
                    OK_OR_ASLEEP => return Err(link::NOT_CONNECTED.to_owned()),
                    code if code > OK => break,
                    _ => {}
                }
            }
        }
        Ok(None)
    }

    fn ask(&self, port: &dyn Port, command: Command) -> Result<Vec<u8>, String> {
        let reply = self.exchange(port, command)?;
        reply.ok_or_else(|| {
            if self.receiver {
                link::NOT_CONNECTED.to_owned()
            } else {
                "マウスから返事がありませんでした".to_owned()
            }
        })
    }

    /// 受信機と組になっている本体の番号
    fn paired(&self, port: &dyn Port) -> Result<Option<u16>, String> {
        if !self.receiver || self.maker == Maker::Gwolves {
            return Ok(None);
        }
        let Some(reply) = self.exchange(port, PAIRED_MOUSE)? else {
            return Ok(None);
        };
        let product = u16::from_be_bytes([reply[10], reply[11]]);
        // LAMZUの373Eは、37B0と番号が重なるので、上の1ビットで分ける
        let mark = if reply[8..10] == [0x37, 0x3E] {
            0x8000
        } else {
            0
        };
        Ok((product != 0).then_some(product | mark))
    }
}

impl Driver for Aurora {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let model = self.paired(port)?;
        let gwolves = self.maker == Maker::Gwolves;
        let profile = if gwolves {
            1
        } else {
            self.ask(port, PROFILE)?[6]
        };
        if !PROFILES.contains(&profile) {
            return Err(format!(
                "使用中のプロファイルがわかりませんでした（番号 {profile}）"
            ));
        }
        let code = if gwolves {
            match self.ask(port, old_rate(self.receiver))?[4] {
                // ケーブルでは、1000 Hzが64と届く
                64 if !self.receiver => 1,
                code => code,
            }
        } else {
            self.ask(port, rate_of(profile))?[7]
        };
        let max = self.maker.levels();
        let table = self.ask(port, levels_of(profile, max as u8))?;
        let count = mouse::check_count(table[7], max)?;
        let word = |at: usize| u16::from_be_bytes([table[at], table[at + 1]]);
        let levels: Vec<_> = (0..count)
            .map(|i| (word(8 + i * 4), word(10 + i * 4)))
            .collect();
        if levels.iter().any(|l| l.0 == 0) {
            return Err("マウスから届いたDPIが、正しい値ではありませんでした".to_owned());
        }
        let selected = self.ask(port, selected_level_of(profile))?[7];
        Ok(Mouse {
            // 機器の番号は1から
            selected: selected.checked_sub(1),
            levels,
            rate: rate(code),
            model,
            ..Mouse::default()
        }
        .into_data())
    }

    /// プロファイルの番号は、送る直前に聞いて入れる。
    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let edits = mouse::edits(old, new)?;
        let gwolves = self.maker == Maker::Gwolves;
        if edits.now.is_some() || gwolves && edits.selected.is_some() {
            return Err("この機種では変えられない項目です".to_owned());
        }
        let mut commands = Vec::new();
        if !edits.levels.is_empty() {
            // 段階の表は、変えない段階も含めてまとめて書く
            let levels = mouse::levels(new);
            let len = self.maker.table_len(levels.len()) as u8;
            let mut command = vec![0, 0, 2, len, 1, 1, 0, levels.len() as u8];
            for (x, y) in levels {
                command.extend([x.to_be_bytes(), y.to_be_bytes()].concat());
            }
            commands.push(report(command));
        }
        if let Some(rate) = edits.rate {
            let code = mouse::rate_code(&RATES, rate)?;
            commands.push(report(if gwolves {
                [0, 2, 2, self.receiver.into(), code, 0, 0, 0]
            } else {
                [0, 0, 2, 2, 1, 0, 0, code]
            }));
        }
        if let Some(level) = edits.selected {
            commands.push(report([0, 0, 2, 2, 1, 2, 0, level + 1]));
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        let mut command = command.to_vec();
        if command.get(2) == Some(&0) {
            let profile = if self.maker == Maker::Gwolves {
                1
            } else {
                self.ask(port, PROFILE)?[6]
            };
            command[7] = profile;
            if command[6] == 1 && PROFILES.contains(&profile) {
                // 使っていない段階は、今入っている値のまま送り返す
                let table = self.ask(port, levels_of(profile, self.maker.levels() as u8))?;
                let used = 8 + usize::from(command[8]) * 4;
                let end = 6 + usize::from(command[4]);
                if used < end {
                    command[1 + used..=end].copy_from_slice(&table[used..end]);
                }
            }
        }
        if !is_allowed_write(self.maker, &command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        match self.transfer(port, &command)? {
            Some(_) => Ok(()),
            None => Err("マウスから、書き込みの返事がありませんでした".to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    /// 公開資料と同じ並びで返事をする、偽のマウス
    fn device(change: impl Fn(&mut [u8]) + 'static) -> FakePort {
        FakePort::new(move |sent| {
            let mut reply = sent[1..].to_vec();
            reply[0] = OK;
            if reply[1] == 2 {
                reply[4] = 128;
            } else {
                match reply[5] {
                    139 => reply[8..12].copy_from_slice(&[0x37, 0x3E, 0, 0x1C]),
                    133 => reply[6] = 1,
                    128 => reply[7] = 64,
                    130 => reply[7] = 2,
                    129 => {
                        reply[7] = 2;
                        reply[8..16].copy_from_slice(&[1, 0x90, 1, 0x90, 3, 0x20, 6, 0x40]);
                    }
                    _ => {}
                }
            }
            change(&mut reply);
            let mut report = vec![0];
            report.extend(reply);
            vec![report]
        })
    }

    fn expected() -> Mouse {
        Mouse {
            selected: Some(1),
            levels: vec![(400, 400), (800, 1600)],
            rate: Some(4000),
            ..Mouse::default()
        }
    }

    fn bodies(port: &FakePort) -> Vec<Vec<u8>> {
        let sent = port.sent.borrow();
        assert!(sent.iter().all(|s| s.len() == 65 && is_allowed(s)));
        sent.iter().map(|s| s[1..9].to_vec()).collect()
    }

    #[test]
    fn reads_a_shared_receiver() {
        let port = device(|_| {});
        let aurora = Aurora {
            maker: Maker::Lamzu,
            receiver: true,
        };
        let model = Some(0x801C);
        let expected = Mouse {
            model,
            ..expected()
        };
        assert_eq!(aurora.read(&port).unwrap(), expected.into_data());
        assert_eq!(
            bodies(&port),
            [
                [0, 0, 1, 6, 0, 139, 2, 0],
                [0, 0, 2, 1, 0, 133, 0, 0],
                [0, 0, 2, 2, 1, 128, 1, 0],
                [0, 0, 2, 10, 1, 129, 1, 6],
                [0, 0, 2, 2, 1, 130, 1, 0],
            ]
        );
    }

    #[test]
    fn reads_gwolves_with_the_old_rate_command() {
        for (receiver, code, rate) in [(true, 64, 4000), (false, 64, 1000)] {
            let port = device(move |r| {
                if r[1] == 2 {
                    r[4] = code;
                }
            });
            let aurora = Aurora {
                maker: Maker::Gwolves,
                receiver,
            };
            let expected = Mouse {
                rate: Some(rate),
                ..expected()
            };
            assert_eq!(aurora.read(&port).unwrap(), expected.into_data());
            assert_eq!(
                bodies(&port),
                [
                    [0, 2, 130, receiver.into(), 0, 0, 0, 0],
                    [0, 0, 2, 10, 1, 129, 1, 7],
                    [0, 0, 2, 2, 1, 130, 1, 0],
                ]
            );
        }
    }

    /// 2という返事の意味は、メーカーで違う
    #[test]
    fn status_two_depends_on_the_maker() {
        let read = |maker, receiver| {
            let port = device(|r| r[0] = OK_OR_ASLEEP);
            Aurora { maker, receiver }.read(&port)
        };
        assert_eq!(read(Maker::Wlmouse, false).unwrap(), expected().into_data());
        for maker in [Maker::Lamzu, Maker::Gwolves] {
            assert_eq!(read(maker, true).unwrap_err(), link::NOT_CONNECTED);
        }
    }

    #[test]
    fn silent_and_broken_replies_are_explained() {
        let read = |receiver, change: fn(&mut [u8])| {
            let maker = Maker::Lamzu;
            Aurora { maker, receiver }
                .read(&device(change))
                .unwrap_err()
        };
        assert_eq!(read(true, |r| r[0] = 0xA0), link::NOT_CONNECTED);
        assert!(read(false, |r| r[0] = 0xA2).contains("返事"));
        assert!(
            read(false, |r| {
                if r[5] == 129 {
                    r[7] = 0;
                }
            })
            .contains("段階の数")
        );
    }

    /// 初期化、更新、書き込みの命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        let port = device(|_| panic!("送らないこと"));
        let aurora = Aurora {
            maker: Maker::Lamzu,
            receiver: true,
        };
        for command in [
            [0, 0, 2, 1, 0, 13, 1, 0],
            [0, 0, 2, 2, 0, 0, 192, 1],
            [0, 0, 2, 1, 0, 0, 176, 0],
            [0, 0, 2, 8, 176, 1, 0, 0],
            [0, 0, 0, 8, 0, 16, 0x37, 0xB0],
            [0, 0, 2, 2, 1, 0, 1, 1],
            [0, 0, 2, 26, 1, 1, 1, 4],
            [0, 2, 2, 1, 1, 0, 0, 0],
            [0, 0, 2, 2, 1, 128, 0, 0],
        ] {
            assert!(aurora.exchange(&port, command).is_err(), "{command:?}");
        }
        let mut long = report(PROFILE);
        long[20] = 1;
        assert!(!is_allowed(&long));
    }
}
