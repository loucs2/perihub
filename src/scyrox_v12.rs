//! SCYROX V12M Ultra（受信機）との通信。
//!
//! 命令の番号と手順は、公式ツール S-center（https://gaming.scyrox.net/）と同じ。
//! 使う命令は `ALLOWED` にあるものだけ。
//! 初期化やファームウェア更新の命令は、このプログラムのどこにも用意していない。

use std::time::{Duration, Instant};

use crate::link::{self, Driver, Port};
use crate::scyrox::*;

const REPORT_ID: u8 = 8;
const SIZE: usize = 64;
/// 0なら成功
const STATUS: usize = 62;
const CHECKSUM: usize = 63;

/// 全部の設定を返してもらう
const SYNC: u8 = 1;
/// マウスが受信機につながっているかなどの情報
const CARD: u8 = 46;
const SET_BUTTON: u8 = 9;
const SET_DPI: u8 = 10;
const SET_RATE: u8 = 12;
const SET_LOD: u8 = 17;
const SET_PERFORMANCE: u8 = 18;
const SET_DEBOUNCE: u8 = 19;
const SET_SLEEP: u8 = 21;
const SET_MOTION_SYNC: u8 = 22;
const SET_ANGLE: u8 = 23;
const SET_ANGLE_SNAP: u8 = 40;
const SET_RIPPLE: u8 = 60;

/// 送ってよい命令。これ以外は送る直前に止める。
const ALLOWED: [u8; 13] = [
    SYNC,
    CARD,
    SET_BUTTON,
    SET_DPI,
    SET_RATE,
    SET_LOD,
    SET_PERFORMANCE,
    SET_DEBOUNCE,
    SET_SLEEP,
    SET_MOTION_SYNC,
    SET_ANGLE,
    SET_ANGLE_SNAP,
    SET_RIPPLE,
];

/// 設定を変えたときの返事を待つ時間（公式ツールと同じ）
const TIMEOUT: Duration = Duration::from_secs(3);
/// 全部の設定が届くまで待つ時間（公式ツールと同じ）
const SYNC_TIMEOUT: Duration = Duration::from_secs(15);

fn checksum(report: &[u8]) -> u8 {
    report[..CHECKSUM]
        .iter()
        .fold(0, |sum: u8, b| sum.wrapping_add(*b))
}

fn packet(command: u8, len: u8, data: &[u8]) -> Vec<u8> {
    let mut report = vec![0; SIZE];
    report[0] = REPORT_ID;
    report[1] = command;
    report[3] = len;
    report[4..4 + data.len()].copy_from_slice(data);
    report[CHECKSUM] = checksum(&report);
    report
}

fn is_valid(report: &[u8]) -> bool {
    report.len() == SIZE && report[0] == REPORT_ID && report[CHECKSUM] == checksum(report)
}

fn send(port: &dyn Port, report: &[u8]) -> Result<(), String> {
    if !ALLOWED.contains(&report[1]) {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    port.send(report)
}

/// 命令を送り、同じ番号の返事を待つ。
fn exchange(port: &dyn Port, report: &[u8]) -> Result<Vec<u8>, String> {
    send(port, report)?;
    let reply = link::wait_for(port, TIMEOUT, |r| is_valid(r) && r[1] == report[1])?
        .ok_or("マウスから返事がありませんでした")?;
    if reply[STATUS] != 0 {
        return Err(format!(
            "マウスが命令を受け付けませんでした（番号 {}）",
            reply[STATUS]
        ));
    }
    Ok(reply)
}

fn u16_at(report: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([report[i], report[i + 1]])
}

/// 届いた設定1つ分を、共通の並びに入れる。
fn accept(data: &mut [u8], xy: &mut [[u16; 2]; LEVELS], r: &[u8]) -> Result<(), String> {
    match r[1] {
        SYNC => {
            data[PROFILE] = r[4];
            data[LEVEL] = r[6];
            data[COUNT] = r[7];
            for i in 0..LEVELS {
                let value = u16_at(r, 8 + i * 2);
                set_dpi(data, i, value, value, false);
            }
            data[RATE] = r[18];
            data[LOD] = r[23];
            data[PERFORMANCE] = r[24];
            data[DEBOUNCE] = r[25];
            let sleep = u32::from_le_bytes([r[27], r[28], r[29], r[30]]);
            data[SLEEP] = match u8::try_from(sleep / 10_000) {
                Ok(n) if sleep.is_multiple_of(10_000) && n < OTHER_ROLE => n,
                _ => OTHER_SLEEP,
            };
            data[MOTION_SYNC] = u8::from(r[31] != 0);
            let angle = r[32].cast_signed();
            // 公式ツールと同じ読み替え
            let angle = if (31..=61).contains(&angle) {
                angle - 31
            } else {
                angle
            };
            data[ANGLE] = angle.cast_unsigned();
            if r[3] >= 35 && r[39] <= 1 {
                data[RIPPLE] = r[39];
                data[RIPPLE_SUPPORTED] = 1;
            }
        }
        11 => {
            data[LEVEL] = r[4];
            data[COUNT] = r[5];
            for i in 0..LEVELS.min(r[5].into()) {
                let value = u16_at(r, 6 + i * 2);
                set_dpi(data, i, value, value, false);
            }
        }
        // 縦横別々の値
        35 => {
            for (i, value) in xy.iter_mut().enumerate().take(r[3].into()) {
                *value = [u16_at(r, 5 + i * 4), u16_at(r, 7 + i * 4)];
            }
        }
        // 縦横を別々にしている段階
        37 => {
            for i in 0..LEVELS.min(r[3].into()) {
                data[DPI + i * crate::definition::DPI_SIZE] = u8::from(r[4 + i] != 0);
            }
        }
        SET_ANGLE_SNAP => data[ANGLE_SNAP] = u8::from(r[4] != 0),
        SET_RIPPLE => data[RIPPLE] = u8::from(r[4] != 0),
        // ボタンの割り当て。キーやマクロの割り当ては「その他」として扱う
        kind @ (6..=9 | 59) => {
            let (size, button_at) = match kind {
                8 => (4, 2),
                9 | 59 => (2, 0),
                _ => (3, 0),
            };
            if r[3] > 6 {
                return Err("マウスから、知らない形の設定が届きました".to_owned());
            }
            for entry in r[4..].chunks_exact(size).take(r[3].into()) {
                let button = usize::from(entry[button_at]);
                if (1..=BUTTON_COUNT).contains(&button) {
                    let role = if kind == SET_BUTTON {
                        entry[1]
                    } else {
                        OTHER_ROLE
                    };
                    data[BUTTONS + button - 1] = if matches!(role, 0..=4 | 11) {
                        role
                    } else {
                        OTHER_ROLE
                    };
                }
            }
        }
        _ => {}
    }
    Ok(())
}

pub struct ScyroxV12;

impl Driver for ScyroxV12 {
    /// 接続の確認と同じ命令の返事に、マウス本体の番号も入っている。
    fn firmware(&self, port: &dyn Port) -> Option<[u16; 2]> {
        let reply = exchange(port, &packet(CARD, 0, &[])).ok()?;
        let version = [u16_at(&reply, 7), u16_at(&reply, 9)];
        // 公式ツールと同じで、0.0はまだわからない印
        (reply[6] == 1 && version != [0, 0]).then_some(version)
    }

    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        link::discard_old(port)?;
        if exchange(port, &packet(CARD, 0, &[]))?[6] != 1 {
            return Err(link::NOT_CONNECTED.to_owned());
        }

        send(port, &packet(SYNC, 0, &[]))?;
        let mut data = vec![0; LEN];
        data[ANGLE_SUPPORTED] = 1;
        data[SENSOR_3955] = 1;
        // 割り当てが届かないボタンは、初めの役割のまま
        data[BUTTONS..BUTTONS + BUTTON_COUNT].copy_from_slice(&[1, 2, 3, 4]);
        let mut xy = [[0; 2]; LEVELS];
        let mut started = false;
        let deadline = Instant::now() + SYNC_TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let r = link::wait_for(port, left, is_valid)?
                .ok_or("マウスの設定が、最後まで届きませんでした")?;
            if r[STATUS] != 0 {
                return Err("マウスの設定を読み取れませんでした".to_owned());
            }
            if r[1] == SYNC && r[3] == 0 {
                break;
            }
            started |= r[1] == SYNC;
            accept(&mut data, &mut xy, &r)?;
        }
        if !started
            || !(1..=LEVELS).contains(&data[COUNT].into())
            || data[LEVEL] >= data[COUNT]
            || data[RATE] > 6
        {
            return Err("マウスから届いた設定が、正しい形ではありませんでした".to_owned());
        }
        for (i, [x, y]) in xy.into_iter().enumerate() {
            if is_split(&data, i) {
                set_dpi(&mut data, i, x, y, true);
            }
        }
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let is_changed = |i: usize| changed(old, new, i..i + 1);
        let mut commands = Vec::new();
        if changed(old, new, LEVEL..RATE) {
            // DPIは全段階をまとめて送るので、縦横別々の設定があると壊すおそれがある
            if (0..LEVELS).any(|i| is_split(old, i) || is_split(new, i)) {
                return Err(
                    "縦と横で違うDPIを使っている段階があるため、DPIは変更できません".to_owned(),
                );
            }
            let mut values = vec![new[LEVEL], new[COUNT]];
            for i in 0..LEVELS {
                if !(100..=50_000).contains(&dpi(new, i)) {
                    return Err("DPIの値が、公式ツールの範囲を超えています".to_owned());
                }
                values.extend(dpi(new, i).to_le_bytes());
            }
            commands.push(packet(SET_DPI, 12, &values));
        }
        for (offset, command, len) in [
            (RATE, SET_RATE, 1),
            (LOD, SET_LOD, 1),
            (PERFORMANCE, SET_PERFORMANCE, 1),
            (DEBOUNCE, SET_DEBOUNCE, 2),
            (MOTION_SYNC, SET_MOTION_SYNC, 1),
            (ANGLE, SET_ANGLE, 1),
            (ANGLE_SNAP, SET_ANGLE_SNAP, 0),
            (RIPPLE, SET_RIPPLE, 1),
        ] {
            if is_changed(offset) {
                commands.push(packet(command, len, &[new[offset]]));
            }
        }
        if is_changed(SLEEP) {
            let millis = u32::from(new[SLEEP]) * 10_000;
            commands.push(packet(SET_SLEEP, 4, &millis.to_le_bytes()));
        }
        for i in 0..BUTTON_COUNT {
            if is_changed(BUTTONS + i) {
                let data = [i as u8 + 1, new[BUTTONS + i]];
                commands.push(packet(SET_BUTTON, 1, &data));
            }
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        exchange(port, command).map(drop)
    }
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let mut data = crate::scyrox::sample();
    data[SENSOR_3955] = 1;
    data
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::{Definition, load_all};
    use crate::link::fake::FakePort;
    use std::cell::RefCell;
    use std::rc::Rc;

    fn definition() -> Definition {
        load_all()
            .into_iter()
            .find(|d| d.vendor_id == 0x395A)
            .unwrap()
    }

    /// 読み取りの命令だけを送り、届いたままのデータを表示する。
    #[test]
    #[ignore = "SCYROXの受信機が必要"]
    fn print_raw_replies() {
        let (device, _) = link::open(&definition()).unwrap();
        link::discard_old(&device).unwrap();
        println!("{:?}", exchange(&device, &packet(CARD, 0, &[])));
        send(&device, &packet(SYNC, 0, &[])).unwrap();
        while let Some(r) = link::wait_for(&device, TIMEOUT, is_valid).unwrap() {
            println!("{r:?}");
            if r[1] == SYNC && r[3] == 0 {
                break;
            }
        }
    }

    /// 設定を返し、書き換えるマウスの代わり
    fn fake_mouse(data: Vec<u8>, online: bool) -> FakePort {
        let data = Rc::new(RefCell::new(data));
        FakePort::new(move |r| {
            assert!(is_valid(r));
            assert!(ALLOWED.contains(&r[1]), "許可していない命令：{}", r[1]);
            let mut d = data.borrow_mut();
            let v = &r[4..];
            match r[1] {
                CARD => {
                    return vec![
                        packet(42, 1, &[1]),
                        packet(CARD, 26, &[80, 0, online.into()]),
                    ];
                }
                SYNC => return stream(&d),
                SET_DPI => {
                    (d[LEVEL], d[COUNT]) = (v[0], v[1]);
                    for i in 0..LEVELS {
                        let value = u16_at(v, 2 + i * 2);
                        set_dpi(&mut d, i, value, value, false);
                    }
                }
                SET_RATE => d[RATE] = v[0],
                SET_LOD => d[LOD] = v[0],
                SET_PERFORMANCE => d[PERFORMANCE] = v[0],
                SET_DEBOUNCE => d[DEBOUNCE] = v[0],
                SET_SLEEP => {
                    let millis = u32::from_le_bytes([v[0], v[1], v[2], v[3]]);
                    d[SLEEP] = (millis / 10_000) as u8;
                }
                SET_MOTION_SYNC => d[MOTION_SYNC] = v[0],
                SET_ANGLE => d[ANGLE] = v[0],
                SET_ANGLE_SNAP => d[ANGLE_SNAP] = v[0],
                SET_RIPPLE => d[RIPPLE] = v[0],
                SET_BUTTON => d[BUTTONS + usize::from(v[0]) - 1] = v[1],
                _ => unreachable!(),
            }
            vec![packet(14, 1, &[80]), r.to_vec()]
        })
    }

    fn stream(d: &[u8]) -> Vec<Vec<u8>> {
        let mut first = [0u8; 36];
        first[0] = d[PROFILE];
        (first[2], first[3]) = (d[LEVEL], d[COUNT]);
        for i in 0..LEVELS {
            first[4 + i * 2..6 + i * 2].copy_from_slice(&dpi(d, i).to_le_bytes());
        }
        first[14] = d[RATE];
        (first[19], first[20], first[21]) = (d[LOD], d[PERFORMANCE], d[DEBOUNCE]);
        first[23..27].copy_from_slice(&(u32::from(d[SLEEP]) * 10_000).to_le_bytes());
        (first[27], first[28], first[35]) = (d[MOTION_SYNC], d[ANGLE], d[RIPPLE]);
        let split: Vec<u8> = (0..LEVELS).map(|i| is_split(d, i).into()).collect();
        let xy: Vec<u8> = std::iter::once(0)
            .chain((0..LEVELS).flat_map(|i| {
                let at = DPI + i * 5;
                d[at + 1..at + 5].to_vec()
            }))
            .collect();
        let buttons: Vec<u8> = (0..BUTTON_COUNT)
            .flat_map(|i| [i as u8 + 1, d[BUTTONS + i]])
            .collect();
        vec![
            packet(SYNC, 36, &first),
            packet(35, 5, &xy),
            packet(37, 5, &split),
            packet(SET_ANGLE_SNAP, 1, &[d[ANGLE_SNAP]]),
            packet(SET_BUTTON, 4, &buttons),
            packet(SYNC, 0, &[]),
        ]
    }

    #[test]
    fn reads_all_settings() {
        let mut data = sample();
        data[ANGLE] = (-7i8).cast_unsigned();
        data[BUTTONS + 1] = 11;
        set_dpi(&mut data, 2, 1600, 900, true);
        let port = fake_mouse(data.clone(), true);
        assert_eq!(ScyroxV12.read(&port).unwrap(), data);
        let commands: Vec<_> = port.sent.borrow().iter().map(|r| r[1]).collect();
        assert_eq!(commands, [CARD, SYNC]);
    }

    /// 実機から届いたデータ（V12M Ultra、2026年12月22日）
    #[test]
    fn reads_the_mouse_firmware_version() {
        let version = |online: u8, reply: [u8; 4]| {
            let [a, b, c, d] = reply;
            let reply = packet(CARD, 25, &[25, 0, online, a, b, c, d]);
            ScyroxV12.firmware(&FakePort::new(move |_| vec![reply.clone()]))
        };
        assert_eq!(version(1, [24, 0, 1, 1]), Some([24, 257]));
        assert_eq!(version(0, [24, 0, 0, 0]), None);
        assert_eq!(version(1, [0; 4]), None);
    }

    #[test]
    fn reads_real_packets() {
        let port = FakePort::new(|r| match r[1] {
            CARD => vec![packet(CARD, 25, &[25, 0, 1])],
            _ => vec![
                packet(
                    SYNC,
                    35,
                    &[
                        0, 0, 1, 5, 144, 1, 32, 3, 64, 6, 128, 12, 0, 25, 3, 0, 25, 10, 0, 1, 0, 0,
                        0, 96, 234,
                    ],
                ),
                packet(SET_BUTTON, 6, &[0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5]),
                packet(37, 5, &[]),
                packet(SYNC, 0, &[]),
            ],
        });
        // 見本データと同じ内容だった
        assert_eq!(ScyroxV12.read(&port).unwrap(), sample());
    }

    #[test]
    fn disconnected_mouse_is_explained() {
        let port = fake_mouse(sample(), false);
        assert!(ScyroxV12.read(&port).unwrap_err().contains("受信機"));
        assert_eq!(port.sent.borrow().len(), 1);
    }

    #[test]
    fn writes_approved_changes_and_reads_them_back() {
        let old = sample();
        let mut new = old.clone();
        set_dpi(&mut new, 1, 850, 850, false);
        new[LEVEL] = 2;
        new[RATE] = 6;
        new[LOD] = 0;
        new[PERFORMANCE] = 1;
        new[DEBOUNCE] = 4;
        new[SLEEP] = 30;
        new[MOTION_SYNC] = 1;
        new[ANGLE] = (-30i8).cast_unsigned();
        new[ANGLE_SNAP] = 1;
        new[RIPPLE] = 1;
        new[BUTTONS + 3] = 11;
        let port = fake_mouse(old.clone(), true);
        let result = link::write_to(&port, &ScyroxV12, &definition(), &old, &new, || {
            Err(String::new())
        });
        assert_eq!(result.unwrap(), new);
        let sent = port.sent.borrow();
        let sleep = sent.iter().find(|r| r[1] == SET_SLEEP).unwrap();
        assert_eq!(sleep[3..8], [4, 0xE0, 0x93, 0x04, 0]); // 300000ミリ秒
    }

    #[test]
    fn split_dpi_is_not_overwritten() {
        let mut old = sample();
        set_dpi(&mut old, 2, 1600, 900, true);
        let mut new = old.clone();
        new[LEVEL] = 0;
        assert!(ScyroxV12.plan(&old, &new).is_err());
        let mut new = old.clone();
        new[RATE] = 6;
        assert_eq!(ScyroxV12.plan(&old, &new).unwrap().len(), 1);
    }

    #[test]
    fn dangerous_commands_are_blocked() {
        let port = FakePort::new(|_| vec![]);
        for command in [133, 134, 200, 255, 2, 26, 30, 49, 59] {
            assert!(ScyroxV12.send(&port, &packet(command, 0, &[])).is_err());
        }
        assert!(port.sent.borrow().is_empty());
    }

    #[test]
    fn refusal_from_mouse_is_reported() {
        let port = FakePort::new(|r| {
            let mut reply = r.to_vec();
            reply[STATUS] = 3;
            reply[CHECKSUM] = checksum(&reply);
            vec![reply]
        });
        assert!(ScyroxV12.send(&port, &packet(SET_RATE, 1, &[3])).is_err());
    }
}
