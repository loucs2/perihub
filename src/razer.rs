//! Razerのマウスとキーボードとの通信。
//!
//! 命令の番号は、公開資料のOpenRazer（https://github.com/openrazer/openrazer）と
//! OpenMouse（https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::definition::{Brightness, Details};
use crate::link::{self, Driver, Port};
use crate::mouse::{self, Mouse};

/// 通信口の番号（0）のあとに90バイトが続く
const REPORT_SIZE: usize = 91;
/// 90バイトの中で、命令や返事の中身が始まる場所
const ARGS: usize = 8;
const CHECK: usize = 88;

const WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 35 });
const POLLS: usize = 12;

/// 命令。順に、長さ、種類、番号、中身の先頭2バイト
type Command = [u8; 5];

const DPI_LEVELS: Command = [38, 4, 134, 1, 0];
const DPI_NOW: Command = [7, 4, 133, 0, 0];
const RATE: Command = [1, 0, 133, 0, 0];
const FAST_RATE: Command = [1, 0, 192, 0, 0];
const BRIGHTNESS: Command = [3, 15, 132, 1, 5];
/// 古い形の、明るさの命令
const OLD_BRIGHTNESS: Command = [3, 3, 131, 1, 5];
/// 左手用のキーパッドの、明るさの命令
const KEYPAD_BRIGHTNESS: Command = [3, 15, 132, 1, 0];
/// 使用中のプロファイルの番号を聞く命令
const PROFILE: Command = [1, 5, 132, 0, 0];
/// 明るさを読んでよい、プロファイルの番号
const PROFILES: std::ops::RangeInclusive<u8> = 1..=6;
const ALLOWED: [Command; 8] = [
    DPI_LEVELS,
    DPI_NOW,
    RATE,
    FAST_RATE,
    BRIGHTNESS,
    OLD_BRIGHTNESS,
    KEYPAD_BRIGHTNESS,
    PROFILE,
];

/// プロファイルごとの、明るさの命令
fn profile_brightness(profile: u8) -> Command {
    [3, 15, 132, profile, 5]
}

/// 書き込みの命令の、長さ、種類、番号
const SET_LEVELS: [u8; 3] = [38, 4, 6];
const SET_DPI: [u8; 3] = [7, 4, 5];
const SET_RATE: [u8; 3] = [1, 0, 5];
const SET_FAST_RATE: [u8; 3] = [2, 0, 0x40];
const SET_BRIGHTNESS: [u8; 3] = [3, 15, 4];
const SET_OLD_BRIGHTNESS: [u8; 3] = [3, 3, 3];

const RATES: [(u16, u8); 3] = [(1000, 1), (500, 2), (125, 8)];
const FAST_RATES: [(u16, u8); 7] = [
    (8000, 1),
    (4000, 2),
    (2000, 4),
    (1000, 8),
    (500, 16),
    (250, 32),
    (125, 64),
];

/// 段階の数の上限
const LEVELS: usize = 5;

/// 機種ごとに違う、命令に付ける番号
const TRANSACTIONS: [u8; 4] = [0x1F, 0x3F, 0x9F, 0xFF];

fn report(transaction: u8, command: impl AsRef<[u8]>) -> Vec<u8> {
    let command = command.as_ref();
    let mut report = vec![0; REPORT_SIZE];
    let frame = &mut report[1..];
    frame[1] = transaction;
    frame[5..5 + command.len()].copy_from_slice(command);
    frame[CHECK] = frame[2..CHECK].iter().fold(0, |sum, b| sum ^ b);
    report
}

/// 決めた読み取りの命令と、全部のバイトが同じものだけを送れるようにする。
fn is_allowed(sent: &[u8]) -> bool {
    ALLOWED
        .into_iter()
        .chain(PROFILES.map(profile_brightness))
        .any(|c| TRANSACTIONS.iter().any(|t| report(*t, c) == sent))
}

/// 書き込みの命令のうち、DPI、レート、明るさだけを許す。
fn is_allowed_write(sent: &[u8]) -> bool {
    if sent.len() != REPORT_SIZE || !TRANSACTIONS.contains(&sent[2]) {
        return false;
    }
    let args = &sent[ARGS + 1..CHECK + 1];
    let dpi = |at: usize| {
        let dpi = u16::from_be_bytes([args[at], args[at + 1]]);
        (100..=mouse::MAX_DPI).contains(&dpi)
    };
    let (len, valid) = match [sent[6], sent[7], sent[8]] {
        SET_LEVELS => {
            let count = usize::from(args[2]);
            let rows = args[3..].as_chunks::<7>().0.iter().take(count);
            let valid = args[0] == 1
                && (1..=LEVELS).contains(&count)
                && (1..=LEVELS as u8).contains(&args[1])
                && (0..count).all(|i| dpi(4 + i * 7) && dpi(6 + i * 7))
                && rows.clone().all(|r| usize::from(r[0]) <= LEVELS);
            (3 + count.min(LEVELS) * 7, valid)
        }
        SET_DPI => (5, args[0] == 1 && dpi(1) && dpi(3)),
        SET_RATE => (1, RATES.iter().any(|(_, c)| *c == args[0])),
        SET_FAST_RATE => (
            2,
            args[0] == 0 && FAST_RATES.iter().any(|(_, c)| *c == args[1]),
        ),
        SET_BRIGHTNESS => (3, PROFILES.contains(&args[0]) && [0, 5].contains(&args[1])),
        SET_OLD_BRIGHTNESS => (3, args[..2] == [1, 5]),
        _ => return false,
    };
    // 決めた場所のほかは、すべて0であること
    valid && report(sent[2], &sent[6..ARGS + 1 + len]) == sent
}

/// 許可した書き込みの命令を送る。
fn write(port: &dyn Port, report: &[u8], receiver: bool) -> Result<(), String> {
    if !is_allowed_write(report) {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    match transfer(port, report, receiver)? {
        Some(_) => Ok(()),
        None => Err("この機種は、この項目の書き込みに対応していませんでした".to_owned()),
    }
}

/// 命令を送り、返事の中身を受け取る。機器が対応していない命令なら `None`。
fn exchange(
    port: &dyn Port,
    transaction: u8,
    command: Command,
    receiver: bool,
) -> Result<Option<Vec<u8>>, String> {
    let report = report(transaction, command);
    if !is_allowed(&report) {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    transfer(port, &report, receiver)
}

fn transfer(port: &dyn Port, report: &[u8], receiver: bool) -> Result<Option<Vec<u8>>, String> {
    port.send_feature(report)?;
    for _ in 0..POLLS {
        std::thread::sleep(WAIT);
        // 準備ができていない間は、読み取りが失敗することもある
        let Ok(reply) = port.receive_feature(REPORT_SIZE) else {
            continue;
        };
        let Some(frame) = reply.get(1..REPORT_SIZE) else {
            continue;
        };
        if frame[6..ARGS] != report[7..ARGS + 1] {
            continue;
        }
        match frame[0] {
            2 => return Ok(Some(frame[ARGS..CHECK].to_vec())),
            3 | 5 => return Ok(None),
            // 受信機から本体に届かなかった
            4 if receiver => return Err(link::NOT_CONNECTED.to_owned()),
            4 => break,
            _ => {}
        }
    }
    Err(if receiver {
        link::NOT_CONNECTED.to_owned()
    } else {
        "機器から返事がありませんでした。Razer Synapseが動いていたら、終了してから試してください"
            .to_owned()
    })
}

fn rate(table: &[(u16, u8)], code: u8) -> Option<u16> {
    let found = table.iter().find(|(_, c)| *c == code);
    found.map(|(hz, _)| *hz)
}

/// レートを書く命令の中身
fn set_rate(fast: bool, hz: u16) -> Result<Vec<u8>, String> {
    Ok(if fast {
        [&SET_FAST_RATE[..], &[0, mouse::rate_code(&FAST_RATES, hz)?]].concat()
    } else {
        [&SET_RATE[..], &[mouse::rate_code(&RATES, hz)?]].concat()
    })
}

fn percent(brightness: u8) -> u16 {
    (u16::from(brightness) * 100 + 127) / 255
}

/// `percent` の逆
fn brightness(percent: u8) -> u8 {
    ((u16::from(percent) * 255 + 50) / 100) as u8
}

pub struct RazerMouse(pub Details);

impl Driver for RazerMouse {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let [for_levels, transaction] = self
            .0
            .transactions
            .ok_or("定義ファイルに番号がありません")?;
        let ask = |transaction, command| exchange(port, transaction, command, self.0.receiver);
        let word = |data: &[u8], at: usize| u16::from_be_bytes([data[at], data[at + 1]]);

        let for_rate = self.0.rate_transaction.unwrap_or(transaction);
        let rate = if self.0.fast_rate {
            ask(for_rate, FAST_RATE)?.and_then(|r| rate(&FAST_RATES, r[1]))
        } else {
            ask(for_rate, RATE)?.and_then(|r| rate(&RATES, r[0]))
        };
        let now = ask(transaction, DPI_NOW)?.map(|r| (word(&r, 1), word(&r, 3)));
        let mut mouse = Mouse {
            rate,
            now,
            ..Mouse::default()
        };
        // 段階を読めるかわからない機種には、その命令を送らない
        let table = if self.0.no_levels {
            None
        } else {
            ask(for_levels, DPI_LEVELS)?
        };
        if let Some(table) = table {
            let count = mouse::check_count(table[2], LEVELS)?;
            let rows = table[3..].as_chunks::<7>().0.iter().take(count);
            mouse.levels = rows.map(|r| (word(r, 1), word(r, 3))).collect();
            // 機器の番号は1から
            mouse.selected = table[1].checked_sub(1);
        }
        Ok(mouse.into_data())
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let [for_levels, transaction] = self
            .0
            .transactions
            .ok_or("定義ファイルに番号がありません")?;
        let edits = mouse::edits(old, new)?;
        let mut commands = Vec::new();
        if !edits.levels.is_empty() || edits.selected.is_some() {
            // 段階の表は、変えない段階も含めてまとめて書く
            let levels = mouse::levels(new);
            let selected = mouse::selected(new).ok_or("使用中の段階がわかりません")?;
            let mut command = SET_LEVELS.to_vec();
            command.extend([1, selected + 1, levels.len() as u8]);
            for (i, (x, y)) in (0..).zip(levels) {
                command.push(i);
                command.extend([x.to_be_bytes(), y.to_be_bytes()].concat());
                command.extend([0, 0]);
            }
            commands.push(report(for_levels, command));
        }
        if let Some(dpi) = edits.now {
            if !self.0.no_levels {
                return Err("この機種では、段階ごとにDPIを変えてください".to_owned());
            }
            let [high, low] = dpi.to_be_bytes();
            let args = [1, high, low, high, low];
            commands.push(report(transaction, [&SET_DPI[..], &args].concat()));
        }
        if let Some(rate) = edits.rate {
            let for_rate = self.0.rate_transaction.unwrap_or(transaction);
            commands.push(report(for_rate, set_rate(self.0.fast_rate, rate)?));
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        if !is_allowed_write(command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        if command[6..9] != SET_LEVELS {
            return write(port, command, self.0.receiver);
        }
        // 段階に付いている番号は機種で違うので、今入っているものをそのまま使う
        let table = exchange(port, command[2], DPI_LEVELS, self.0.receiver)?
            .ok_or("段階の表を読めませんでした")?;
        let mut body = command[6..CHECK + 1].to_vec();
        if table[2] != body[5] {
            return Err("段階の数が変わっていました".to_owned());
        }
        for i in 0..usize::from(table[2]).min(LEVELS) {
            body[6 + i * 7] = table[3 + i * 7];
        }
        write(port, &report(command[2], body), self.0.receiver)
    }

    fn expected(&self, sent: &[u8], result: &[u8]) -> Vec<u8> {
        mouse::follow_now(sent, result)
    }
}

/// キーボードの並び。順に、レートと明るさ（％）
pub struct RazerKeyboard(pub Details);

impl Driver for RazerKeyboard {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let [for_brightness, for_rate] = self
            .0
            .transactions
            .ok_or("定義ファイルに番号がありません")?;
        let ask = |transaction, command| exchange(port, transaction, command, self.0.receiver);
        let command = match self.0.brightness {
            Brightness::Standard => Some(BRIGHTNESS),
            Brightness::Old => Some(OLD_BRIGHTNESS),
            Brightness::Keypad => Some(KEYPAD_BRIGHTNESS),
            Brightness::Profile => ask(for_brightness, PROFILE)?
                .map(|r| r[0])
                .filter(|p| PROFILES.contains(p))
                .map(profile_brightness),
        };
        let brightness = match command {
            Some(command) => ask(for_brightness, command)?,
            None => None,
        };
        let rate = if self.0.fast_rate {
            ask(for_rate, FAST_RATE)?.and_then(|r| rate(&FAST_RATES, r[1]))
        } else {
            None
        };
        let mut data = vec![0; 4];
        mouse::put(&mut data, 0, rate);
        mouse::put(&mut data, 2, brightness.map(|r| percent(r[2])));
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let [for_brightness, for_rate] = self
            .0
            .transactions
            .ok_or("定義ファイルに番号がありません")?;
        let (rate, percent) = mouse::keyboard_edits(old, new)?;
        let mut commands = Vec::new();
        if let Some(value) = percent.map(brightness) {
            let command = match self.0.brightness {
                Brightness::Old => [&SET_OLD_BRIGHTNESS[..], &[1, 5, value]],
                Brightness::Keypad => [&SET_BRIGHTNESS[..], &[1, 0, value]],
                Brightness::Standard | Brightness::Profile => [&SET_BRIGHTNESS[..], &[1, 5, value]],
            };
            commands.push(report(for_brightness, command.concat()));
        }
        if let Some(rate) = rate {
            if !self.0.fast_rate {
                return Err("この機種では変えられない項目です".to_owned());
            }
            commands.push(report(for_rate, set_rate(true, rate)?));
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        if !is_allowed_write(command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        if self.0.brightness != Brightness::Profile || command[6..9] != SET_BRIGHTNESS {
            return write(port, command, self.0.receiver);
        }
        // 使用中のプロファイルの番号は、送る直前に聞いて入れる
        let profile = exchange(port, command[2], PROFILE, self.0.receiver)?
            .ok_or("使用中のプロファイルがわかりませんでした")?[0];
        let mut body = command[6..CHECK + 1].to_vec();
        body[3] = profile;
        write(port, &report(command[2], body), self.0.receiver)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::link::fake::FakePort;
    use std::cell::Cell;

    pub fn device(change: impl Fn(&mut [u8]) + 'static) -> FakePort {
        let busy = Cell::new(true);
        FakePort::new(move |sent| {
            let mut frame = sent[1..].to_vec();
            frame[0] = 2;
            let args: &[u8] = match (frame[6], frame[7]) {
                (4, 134) => &[
                    1, 2, 3, 1, 1, 0x90, 1, 0x90, 0, 0, 2, 3, 0x20, 3, 0x20, 0, 0, 3, 6, 0x40, 3,
                    0x20, 0, 0,
                ],
                (4, 133) => &[0, 3, 0x20, 3, 0x20],
                (0, 133) => &[2],
                (0, 192) => &[0, 2],
                (15, 132) | (3, 131) => &[1, 5, 128],
                (5, 132) => &[3],
                other => panic!("許可していない命令：{other:?}"),
            };
            frame[ARGS..ARGS + args.len()].copy_from_slice(args);
            change(&mut frame);
            let wrap = |frame: Vec<u8>| [vec![0], frame].concat();
            let mut waiting = frame.clone();
            waiting[0] = 1;
            // 最初は「準備中」が返ることがある
            if busy.replace(false) {
                vec![wrap(waiting), wrap(frame)]
            } else {
                vec![wrap(frame)]
            }
        })
    }

    fn details(transactions: [u8; 2], fast_rate: bool) -> Details {
        Details {
            transactions: Some(transactions),
            fast_rate,
            ..Details::default()
        }
    }

    #[test]
    fn reads_mice() {
        for (fast, rate) in [(false, 500), (true, 4000)] {
            let port = device(|_| {});
            let data = RazerMouse(details([0xFF, 0x1F], fast)).read(&port);
            let expected = Mouse {
                selected: Some(1),
                levels: vec![(400, 400), (800, 800), (1600, 800)],
                rate: Some(rate),
                now: Some((800, 800)),
                ..Mouse::default()
            };
            assert_eq!(data.unwrap(), expected.into_data());
            let sent = port.sent.borrow();
            assert!(sent.iter().all(|s| is_allowed(s)));
            // 段階を読むときだけ、付ける番号が違う
            let transactions: Vec<_> = sent.iter().map(|s| s[2]).collect();
            assert_eq!(transactions, [0x1F, 0x1F, 0xFF]);
        }
    }

    /// 段階を読めるかわからない機種に、段階の命令を送らないこと
    #[test]
    fn levels_are_not_asked_when_unsure() {
        let details = Details {
            no_levels: true,
            rate_transaction: Some(0xFF),
            ..details([0x1F, 0x1F], false)
        };
        let port = device(|_| {});
        let expected = Mouse {
            rate: Some(500),
            now: Some((800, 800)),
            ..Mouse::default()
        };
        let data = RazerMouse(details).read(&port);
        assert_eq!(data.unwrap(), expected.into_data());
        let sent = port.sent.borrow();
        let sent: Vec<_> = sent.iter().map(|s| (s[2], s[7], s[8])).collect();
        assert_eq!(sent, [(0xFF, 0, 133), (0x1F, 4, 133)]);
    }

    /// OpenRazerが作る命令と、確認用のバイトまで同じになること
    #[test]
    fn frames_have_the_right_check_byte() {
        let report = report(0x1F, DPI_LEVELS);
        assert_eq!(report[..10], [0, 0, 0x1F, 0, 0, 0, 0x26, 4, 0x86, 1]);
        assert_eq!((report[89], report[90]), (0x26 ^ 4 ^ 0x86 ^ 1, 0));
    }

    #[test]
    fn unsupported_items_are_left_unread() {
        let port = device(|f| {
            if (f[6], f[7]) != (0, 133) {
                f[0] = 5;
            }
        });
        let data = RazerMouse(details([0x1F, 0x1F], false)).read(&port);
        let expected = Mouse {
            rate: Some(500),
            ..Mouse::default()
        };
        assert_eq!(data.unwrap(), expected.into_data());
    }

    #[test]
    fn unreachable_mouse_is_explained() {
        let read = |receiver| {
            let details = Details {
                receiver,
                ..details([0x1F, 0x1F], false)
            };
            RazerMouse(details).read(&device(|f| f[0] = 4)).unwrap_err()
        };
        assert_eq!(read(true), link::NOT_CONNECTED);
        assert!(read(false).contains("Synapse"));
    }

    #[test]
    fn reads_keyboards() {
        for (brightness, fast, expected) in [
            (Brightness::Standard, true, [0xA0, 0x0F, 50, 0]),
            (Brightness::Old, false, [255, 255, 50, 0]),
            (Brightness::Keypad, false, [255, 255, 50, 0]),
            (Brightness::Profile, false, [255, 255, 50, 0]),
        ] {
            let details = Details {
                brightness,
                ..details([0x1F, 0x1F], fast)
            };
            let port = device(|_| {});
            assert_eq!(RazerKeyboard(details).read(&port).unwrap(), expected);
            // 使用中のプロファイル（3番）の明るさを読むこと
            let last = port.sent.borrow().last().unwrap()[9];
            if brightness == Brightness::Profile {
                assert_eq!(last, 3);
            }
        }
    }

    /// 書き込み、初期化、更新の命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        for command in [
            [38, 4, 6, 1, 0],
            [7, 4, 5, 1, 0],
            [1, 0, 5, 1, 0],
            [2, 0, 64, 0, 1],
            [2, 0, 4, 3, 0],
            [3, 15, 4, 1, 5],
            [2, 5, 2, 1, 0],
            [1, 5, 4, 1, 0],
            [3, 15, 132, 7, 5],
        ] {
            assert!(
                exchange(&port, 0x1F, command, false).is_err(),
                "{command:?}"
            );
        }
        assert!(exchange(&port, 0x08, RATE, false).is_err());
    }
}
