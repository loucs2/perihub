//! LAMZU INCA 8K Receiver との通信。
//!
//! 命令の番号と手順は、公式ツール（https://www.lamzu.net/）と同じ。
//! 調べた内容と根拠は docs/lamzu-inca-8k.md にまとめてある。
//! 実機ではまだ確かめていないので、書き込みは「実機では未確認」扱いにする。

use std::time::Duration;

use crate::definition::DPI_SIZE;
use crate::link::{self, Driver, Port};

/// 通信口の番号（report ID）は0。そのあとに64バイトが続く
const REPORT_SIZE: usize = 65;

/// 64バイトのうち、2〜7バイト目に入れる内容。ほかはすべて0にする。
/// 順に、相手、長さ、分類、命令の番号、値2つ。
type Command = [u8; 6];

const RECEIVER_VERSION: Command = [0, 16, 0, 129, 0, 0];
const PAIRED_MOUSE: Command = [1, 6, 0, 139, 2, 0];
const PROFILE: Command = [2, 1, 0, 133, 0, 0];
const SENSOR: Command = [2, 1, 1, 143, 0, 0];

fn rate_of(profile: u8) -> Command {
    [2, 2, 1, 128, profile, 0]
}

fn levels_of(profile: u8) -> Command {
    [2, 10, 1, 129, profile, 6]
}

fn selected_level_of(profile: u8) -> Command {
    [2, 2, 1, 130, profile, 0]
}

/// 公式ツールで選べるプロファイル
const PROFILES: std::ops::RangeInclusive<u8> = 1..=3;
/// 組になっている本体が、INCAのときの番号
const INCA: [u8; 4] = [0x37, 0xB0, 0x00, 0x09];

/// 返事の先頭に付く、成功の印
const OK: u8 = 0xA1;
/// 返事を待つ間隔と回数は、公式ツールと同じ
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 15 });
const POLLS: usize = 30;
const ATTEMPTS: usize = 5;

// 設定データの並び。定義ファイルの offset と同じ
const PROFILE_AT: usize = 0;
const SELECTED: usize = 1;
const COUNT: usize = 2;
const DPI: usize = 3;
const LEVELS: usize = 5;
const RATE: usize = DPI + LEVELS * DPI_SIZE;
const SENSOR_AT: usize = RATE + 1;
const LEN: usize = SENSOR_AT + 1;

fn report(command: Command) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[3..9].copy_from_slice(&command);
    report
}

/// 決めた読み取りの命令と、全部のバイトが同じものだけを送れるようにする。
fn is_allowed(sent: &[u8]) -> bool {
    [RECEIVER_VERSION, PAIRED_MOUSE, PROFILE, SENSOR]
        .into_iter()
        .chain(PROFILES.flat_map(|p| [rate_of(p), levels_of(p), selected_level_of(p)]))
        .any(|command| report(command) == sent)
}

/// 段階の表を書く命令の長さ。いつも6段階分を送る
const TABLE_LEN: u8 = 26;
const RATE_CODES: [u8; 5] = [2, 1, 32, 64, 128];

/// 書き込みの命令のうち、レート、使用中の段階、段階ごとのDPIだけを許す。
fn is_allowed_write(sent: &[u8]) -> bool {
    if sent.len() != REPORT_SIZE || sent[..3] != [0, 0, 0] || !PROFILES.contains(&sent[7]) {
        return false;
    }
    let body = &sent[3..];
    let empty = |from: usize| body[from..].iter().all(|b| *b == 0);
    let word = |at: usize| u16::from_be_bytes([body[at], body[at + 1]]);
    match body[..4] {
        [2, 2, 1, 0] => RATE_CODES.contains(&body[5]) && empty(6),
        [2, 2, 1, 2] => (1..=LEVELS as u8).contains(&body[5]) && empty(6),
        [2, TABLE_LEN, 1, 1] => {
            let count = usize::from(body[5]);
            (1..=LEVELS).contains(&count)
                && (0..count * 2).all(|i| (50..=30_000).contains(&word(6 + i * 2)))
                && empty(4 + usize::from(TABLE_LEN))
        }
        _ => false,
    }
}

/// 命令を送り、成功の返事（64バイト）を待つ。返事がなければ `None`。
fn exchange(port: &dyn Port, command: Command) -> Result<Option<Vec<u8>>, String> {
    let report = report(command);
    if !is_allowed(&report) {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    transfer(port, &report)
}

fn transfer(port: &dyn Port, report: &[u8]) -> Result<Option<Vec<u8>>, String> {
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
            if reply[0] == OK && reply[5] == report[6] {
                return Ok(Some(reply.to_vec()));
            }
            if reply[0] > OK {
                break;
            }
        }
    }
    Ok(None)
}

fn ask_mouse(port: &dyn Port, command: Command) -> Result<Vec<u8>, String> {
    exchange(port, command)?.ok_or_else(|| link::NOT_CONNECTED.to_owned())
}

pub struct Lamzu;

impl Driver for Lamzu {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        if exchange(port, RECEIVER_VERSION)?.is_none() {
            return Err("受信機から返事がありませんでした".to_owned());
        }
        // この受信機は、INCA以外のマウスとも組にできる
        let paired = ask_mouse(port, PAIRED_MOUSE)?;
        let id = &paired[8..12];
        if id[2..] == [0, 0] {
            return Err(link::NOT_CONNECTED.to_owned());
        }
        if id != INCA {
            return Err(format!(
                "受信機と組になっているマウスが、INCAではありません（番号 {:02X}{:02X}:{:02X}{:02X}）",
                id[0], id[1], id[2], id[3]
            ));
        }

        let profile = ask_mouse(port, PROFILE)?[6];
        if !PROFILES.contains(&profile) {
            return Err(format!(
                "使用中のプロファイルがわかりませんでした（番号 {profile}）"
            ));
        }
        let mut data = vec![0; LEN];
        data[PROFILE_AT] = profile;
        data[SENSOR_AT] = ask_mouse(port, SENSOR)?[6];
        // 公式ツールは、16も1000 Hzとして扱う
        data[RATE] = match ask_mouse(port, rate_of(profile))?[7] {
            16 => 1,
            rate => rate,
        };

        let levels = ask_mouse(port, levels_of(profile))?;
        let count = levels[7];
        if !(1..=LEVELS as u8).contains(&count) {
            return Err(format!("DPIの段階の数が正しくありません（{count}）"));
        }
        data[COUNT] = count;
        for (i, bytes) in levels[8..].chunks(4).take(LEVELS).enumerate() {
            let x = u16::from_be_bytes([bytes[0], bytes[1]]);
            let y = u16::from_be_bytes([bytes[2], bytes[3]]);
            if x == 0 && i < usize::from(count) {
                return Err("マウスから届いたDPIが、正しい値ではありませんでした".to_owned());
            }
            set_dpi(&mut data, i, x, y);
        }
        // 機器の番号は1から。0が届いたときは、どの段階でもない番号にする
        let selected = ask_mouse(port, selected_level_of(profile))?[7];
        data[SELECTED] = selected.wrapping_sub(1);
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        if old.len() != LEN || new.len() != LEN {
            return Err("設定データの長さが正しくありません".to_owned());
        }
        let fixed = [PROFILE_AT, COUNT, SENSOR_AT];
        if fixed.iter().any(|i| old[*i] != new[*i]) {
            return Err("変えられない場所が変わっています".to_owned());
        }
        let (profile, count) = (new[PROFILE_AT], usize::from(new[COUNT]));
        let command = |body: &[u8]| {
            let mut report = vec![0; REPORT_SIZE];
            report[3..3 + body.len()].copy_from_slice(body);
            report
        };
        let mut commands = Vec::new();
        if old[DPI..RATE] != new[DPI..RATE] {
            let mut body = vec![2, TABLE_LEN, 1, 1, profile, count as u8];
            for level in new[DPI..RATE].chunks(DPI_SIZE).take(count) {
                body.extend([level[2], level[1], level[4], level[3]]);
            }
            commands.push(command(&body));
        }
        if old[RATE] != new[RATE] {
            commands.push(command(&[2, 2, 1, 0, profile, new[RATE]]));
        }
        if old[SELECTED] != new[SELECTED] {
            commands.push(command(&[
                2,
                2,
                1,
                2,
                profile,
                new[SELECTED].wrapping_add(1),
            ]));
        }
        if commands.iter().all(|c| is_allowed_write(c)) {
            Ok(commands)
        } else {
            Err("公式ツールの範囲にない値が入っています".to_owned())
        }
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        let mut command = command.to_vec();
        if command.get(6) == Some(&1) {
            // 使っていない段階は、今入っている値のまま送り返す
            let table = ask_mouse(port, levels_of(command[7]))?;
            let used = 8 + usize::from(command[8]) * 4;
            let end = 6 + usize::from(TABLE_LEN);
            if used < end {
                command[1 + used..=end].copy_from_slice(&table[used..end]);
            }
        }
        if !is_allowed_write(&command) {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        match transfer(port, &command)? {
            Some(_) => Ok(()),
            None => Err("マウスから、書き込みの返事がありませんでした".to_owned()),
        }
    }
}

fn set_dpi(data: &mut [u8], level: usize, x: u16, y: u16) {
    let at = DPI + level * DPI_SIZE;
    data[at] = (x != y).into();
    data[at + 1..at + 3].copy_from_slice(&x.to_le_bytes());
    data[at + 3..at + 5].copy_from_slice(&y.to_le_bytes());
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let mut data = vec![0; LEN];
    data[PROFILE_AT] = 1;
    data[SELECTED] = 1;
    data[COUNT] = 4;
    for (i, dpi) in [400, 800, 1600, 3200].into_iter().enumerate() {
        set_dpi(&mut data, i, dpi, dpi);
    }
    data[RATE] = 128;
    data[SENSOR_AT] = 2;
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    /// 公式ツールと同じ並びで返事をする、偽の受信機。`change` で返事を変える。
    fn receiver(change: impl Fn(u8, &mut [u8]) + 'static) -> FakePort {
        FakePort::new(move |sent| {
            let body = &sent[1..];
            let mut reply = body.to_vec();
            reply[0] = OK;
            match body[5] {
                139 => reply[8..12].copy_from_slice(&INCA),
                133 => reply[6] = 1,
                143 => reply[6] = 2,
                128 => reply[7] = 128,
                130 => reply[7] = 2,
                129 if body[4] == 1 => {
                    reply[7] = 4;
                    for (i, dpi) in [400u16, 800, 1600, 3200].into_iter().enumerate() {
                        let at = 8 + i * 4;
                        reply[at..at + 2].copy_from_slice(&dpi.to_be_bytes());
                        reply[at + 2..at + 4].copy_from_slice(&dpi.to_be_bytes());
                    }
                }
                _ => {}
            }
            change(body[5], &mut reply);
            let mut report = vec![0];
            report.extend(reply);
            vec![report]
        })
    }

    #[test]
    fn reads_the_settings() {
        let port = receiver(|_, _| {});
        assert_eq!(Lamzu.read(&port).unwrap(), sample());
        // 送ったのは、決めた読み取りの命令だけ
        let sent = port.sent.borrow();
        let bodies: Vec<_> = sent.iter().map(|s| s[3..9].to_vec()).collect();
        assert_eq!(
            bodies,
            [
                [0, 16, 0, 129, 0, 0],
                [1, 6, 0, 139, 2, 0],
                [2, 1, 0, 133, 0, 0],
                [2, 1, 1, 143, 0, 0],
                [2, 2, 1, 128, 1, 0],
                [2, 10, 1, 129, 1, 6],
                [2, 2, 1, 130, 1, 0],
            ]
        );
        assert!(sent.iter().all(|s| s.len() == 65 && is_allowed(s)));
    }

    #[test]
    fn split_dpi_and_old_1000hz_number() {
        let port = receiver(|command, reply| match command {
            128 => reply[7] = 16,
            129 if reply[4] == 1 => reply[11] = 0,
            _ => {}
        });
        let data = Lamzu.read(&port).unwrap();
        assert_eq!(data[RATE], 1);
        assert_eq!(data[DPI], 1);
    }

    /// 初期化、更新、書き込みなど、読み取り以外の命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        for body in [
            // プロファイルと全体の初期化
            [2, 1, 0, 13, 1, 0],
            [2, 2, 0, 0, 192, 1],
            // ファームウェア更新
            [2, 1, 0, 0, 176, 0],
            [2, 8, 176, 1, 0, 0],
            [2, 32, 176, 131, 32, 0],
            // 受信機のIDの書き換え
            [0, 8, 0, 16, 0x37, 0xB0],
            // ポーリングレート、DPIの書き込み
            [2, 2, 1, 0, 1, 1],
            [2, 2, 1, 2, 1, 1],
            [2, 26, 1, 1, 1, 4],
            // 知らないプロファイル
            [2, 2, 1, 128, 0, 0],
            [2, 2, 1, 128, 4, 0],
        ] {
            let port = receiver(|_, _| {});
            assert!(exchange(&port, body).is_err(), "{body:?}");
            assert!(port.sent.borrow().is_empty());
        }
        // 決めた場所以外に値が入っていてもだめ
        for i in [0, 1, 2, 9, 64] {
            let mut sent = report(PROFILE);
            sent[i] = 1;
            assert!(!is_allowed(&sent));
        }
    }

    /// 書き込みは、公式ツールと同じ場所と範囲だけを通すこと
    #[test]
    fn only_known_writes_are_allowed() {
        let mut new = sample();
        new[RATE] = 1;
        new[SELECTED] = 0;
        set_dpi(&mut new, 3, 30_000, 30_000);
        let commands = Lamzu.plan(&sample(), &new).unwrap();
        assert_eq!(commands.len(), 3);
        assert!(commands.iter().all(|c| is_allowed_write(c)));
        let port = receiver(|_, _| panic!("送らないこと"));
        assert!(Lamzu.send(&port, &report(PROFILE)).is_err());
        // 1か所でも違えば通さない（初期化やペアリングの命令も、ここで止まる）
        for i in 0..REPORT_SIZE {
            for command in &commands[1..] {
                let mut wrong = command.clone();
                wrong[i] ^= 0x40;
                assert!(!is_allowed_write(&wrong), "{i}");
            }
        }
        for body in [
            &[2, 1, 0, 13, 1, 0][..],
            &[2, 2, 0, 0, 192, 1],
            &[2, 1, 0, 0, 176, 0],
            &[2, 8, 176, 1, 0, 0],
            &[0, 8, 0, 16, 0x37, 0xB0],
        ] {
            let mut wrong = vec![0; REPORT_SIZE];
            wrong[3..3 + body.len()].copy_from_slice(body);
            assert!(Lamzu.send(&port, &wrong).is_err());
        }
        // 範囲の外や、変えられない場所
        for (at, value) in [(RATE, 7), (SELECTED, 5), (PROFILE_AT, 2), (SENSOR_AT, 9)] {
            let mut new = sample();
            new[at] = value;
            assert!(Lamzu.plan(&sample(), &new).is_err(), "{at}");
        }
        let mut new = sample();
        set_dpi(&mut new, 0, 30_050, 30_050);
        assert!(Lamzu.plan(&sample(), &new).is_err());
    }

    #[test]
    fn unusual_replies_are_explained() {
        let read = |change: fn(u8, &mut [u8])| Lamzu.read(&receiver(change)).unwrap_err();
        // 受信機も答えない
        assert!(read(|_, r| r[0] = 0).contains("受信機から返事"));
        // マウスの電源が切れている
        assert_eq!(
            read(|c, r| r[0] = if c == 133 { 0xA4 } else { OK }),
            link::NOT_CONNECTED
        );
        let unpaired = read(|c, r| {
            if c == 139 {
                r[8..12].fill(0);
            }
        });
        assert_eq!(unpaired, link::NOT_CONNECTED);
        let other = read(|c, r| {
            if c == 139 {
                r[11] = 0x05;
            }
        });
        assert!(
            other.contains("INCAではありません（番号 37B0:0005）"),
            "{other}"
        );
        let count = read(|c, r| {
            if c == 129 && r[4] == 1 {
                r[7] = 6;
            }
        });
        assert!(count.contains("段階の数"), "{count}");
        let zero = read(|c, r| {
            if c == 129 && r[4] == 1 {
                r[8..10].fill(0);
            }
        });
        assert!(zero.contains("DPI"), "{zero}");
    }
}
