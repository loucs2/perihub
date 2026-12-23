//! SCYROX 8K Dongle（V6、V8など）との通信。
//!
//! 命令の番号と手順は、公式ツール S-center（https://www.scyrox.net/）と同じ。
//! 使う命令は「情報、接続の確認、設定を書く、設定を読む」の4つだけで、
//! 書ける場所も `WRITABLE` にあるところだけ。
//! ペアリング、初期化、ファームウェア更新の命令は、このプログラムのどこにも用意していない。

use std::time::Duration;

use crate::link::{self, Driver, Port};
use crate::scyrox::*;

const REPORT_ID: u8 = 8;
const SIZE: usize = 16;

pub const INFO: u8 = 1;
pub const ONLINE: u8 = 3;
pub const WRITE: u8 = 7;
pub const READ: u8 = 8;

/// SCYROXのマウスを表す番号
pub const SCYROX: u8 = 62;
/// 1回に読み書きできる長さ
pub const CHUNK: usize = 10;
pub const TIMEOUT: Duration = Duration::from_millis(200);
const MAX_ATTEMPTS: usize = 5;

// 設定が入っている場所
const AT_RATE: u16 = 0;
const AT_COUNT: u16 = 2;
const AT_LEVEL: u16 = 4;
const AT_LOD: u16 = 10;
pub const AT_DPI_3950: u16 = 12;
const AT_BUTTONS: u16 = 96;
const AT_DEBOUNCE: u16 = 169;
const AT_MOTION_SYNC: u16 = 171;
const AT_SLEEP: u16 = 173;
const AT_ANGLE_SNAP: u16 = 175;
const AT_RIPPLE: u16 = 177;
const AT_PERFORMANCE: u16 = 181;
/// 公式ツールは、スリープ時間をここにも書く
const AT_SLEEP_2: u16 = 183;
const AT_ANGLE: u16 = 189;
const AT_ANGLE_ON: u16 = 191;
pub const AT_DPI_3955: u16 = 6912;

/// 書いてよい場所。これ以外は送る直前に止める。
const WRITABLE: [std::ops::RangeInclusive<u16>; 7] = [
    0..=5,
    10..=31,
    // 右、ホイール、戻る、進むのボタン。左ボタンは書かない
    100..=115,
    169..=178,
    181..=184,
    189..=192,
    6912..=6941,
];

/// レートの値。並びは `RATE` の番号と同じ
pub const RATES: [u8; 7] = [8, 4, 2, 1, 16, 32, 64];

/// ボタンの役割（種類、値の上位・下位）。並びは定義ファイルの番号と同じ
const ROLES: [[u8; 3]; 12] = [
    [1, 0x01, 0],  // 左クリック
    [1, 0x02, 0],  // 右クリック
    [1, 0x04, 0],  // 中クリック
    [1, 0x08, 0],  // 戻る
    [1, 0x10, 0],  // 進む
    [2, 0x01, 0],  // DPI切り替え
    [2, 0x02, 0],  // DPIを上げる
    [2, 0x03, 0],  // DPIを下げる
    [11, 0x01, 0], // 上スクロール
    [11, 0x02, 0], // 下スクロール
    [3, 0x01, 0],  // 左スクロール
    [3, 0x02, 0],  // 右スクロール
];

/// 合計がこの値になるように、最後のバイトを決める
const TOTAL: u8 = 85;

pub fn complement(bytes: &[u8]) -> u8 {
    TOTAL.wrapping_sub(bytes.iter().fold(0, |sum: u8, b| sum.wrapping_add(*b)))
}

pub fn packet(command: u8, address: u16, len: u8, data: &[u8]) -> Vec<u8> {
    let mut report = vec![0; SIZE + 1];
    let [high, low] = address.to_be_bytes();
    report[..6].copy_from_slice(&[REPORT_ID, command, 0, high, low, len]);
    report[6..6 + data.len()].copy_from_slice(data);
    report[SIZE] = complement(&report[..SIZE]);
    report
}

pub fn write_packet(address: u16, data: &[u8]) -> Vec<u8> {
    packet(WRITE, address, data.len() as u8, data)
}

/// 1バイトの設定は、確認用のバイトと2つ1組で書く。
pub fn write_byte(address: u16, value: u8) -> Vec<u8> {
    write_packet(address, &[value, complement(&[value])])
}

fn is_allowed(report: &[u8]) -> bool {
    match report[1] {
        INFO | ONLINE | READ => true,
        WRITE => {
            let start = u16::from_be_bytes([report[3], report[4]]);
            let end = start + u16::from(report[5]).max(1) - 1;
            WRITABLE
                .iter()
                .any(|r| r.contains(&start) && r.contains(&end))
        }
        _ => false,
    }
}

fn exchange(port: &dyn Port, report: &[u8]) -> Result<Vec<u8>, String> {
    exchange_allowed(port, report, is_allowed)
}

/// 命令を送り、返事を待つ。公式ツールと同じく、返事がなければ5回まで送り直す。
/// `is_allowed` が認めない命令は送らない。
pub fn exchange_allowed(
    port: &dyn Port,
    report: &[u8],
    is_allowed: fn(&[u8]) -> bool,
) -> Result<Vec<u8>, String> {
    if !is_allowed(report) {
        return Err("このアプリで許可していない命令です".to_owned());
    }
    // 読み取りの返事は、場所と長さも同じか確かめる
    let same = if report[1] == READ { 6 } else { 4 };
    for _ in 0..MAX_ATTEMPTS {
        port.send(report)?;
        let reply = link::wait_for(port, TIMEOUT, |r| {
            r.len() == SIZE + 1
                && r[..2] == report[..2]
                && (r[2] == 1 || r[..same] == report[..same])
        })?;
        match reply {
            Some(r) if r[2] == 1 => {
                return Err("マウスが命令を受け付けませんでした".to_owned());
            }
            Some(r) => return Ok(r),
            None => {}
        }
    }
    Err("マウスから返事がありませんでした".to_owned())
}

fn check_online(port: &dyn Port) -> Result<(), String> {
    if exchange(port, &packet(ONLINE, 0, 0, &[]))?[6] == 1 {
        return Ok(());
    }
    Err(link::NOT_CONNECTED.to_owned())
}

fn read_area(port: &dyn Port, start: u16, len: usize) -> Result<Vec<u8>, String> {
    let mut area = Vec::with_capacity(len);
    while area.len() < len {
        let count = CHUNK.min(len - area.len());
        let address = start + area.len() as u16;
        let reply = exchange(port, &packet(READ, address, count as u8, &[]))?;
        area.extend_from_slice(&reply[6..6 + count]);
    }
    Ok(area)
}

/// 種類の番号から、センサーが3955かどうかを返す。知らない種類は `None`。
pub fn is_3955(model: u8) -> Option<bool> {
    match model {
        1 | 2 | 10..=13 => Some(false),
        5..=9 | 14..=19 => Some(true),
        _ => None,
    }
}

/// DPI1段階分を読む。横と縦の値を返す。
pub fn decode_dpi(bytes: &[u8], sensor_3955: bool) -> Option<(u16, u16)> {
    let (data, check) = bytes.split_at(bytes.len() - 1);
    if complement(data) != check[0] {
        return None;
    }
    let (low, high) = if sensor_3955 {
        let word = |i| u32::from(u16::from_le_bytes([data[i], data[i + 1]]));
        ([word(0), word(2)], data[4])
    } else {
        ([data[0].into(), data[1].into()], data[2])
    };
    let shift = if sensor_3955 { 16 } else { 8 };
    let axis = |i: usize| {
        let bits = high >> (i * 4);
        let value = (u32::from(bits >> 2 & 3) << shift | low[i]) + 1;
        let double = if bits & 1 != 0 { 2 } else { 1 };
        u16::try_from(value * if sensor_3955 { 1 } else { 50 } * double).ok()
    };
    Some((axis(0)?, axis(1)?))
}

pub fn encode_dpi(dpi: u16, sensor_3955: bool) -> Vec<u8> {
    let mut bytes = if sensor_3955 {
        let [low, high] = (dpi - 1).to_le_bytes();
        vec![low, high, low, high, 0]
    } else {
        let [low, high] = (dpi / 50 - 1).to_le_bytes();
        vec![low, low, high << 2 | high << 6]
    };
    bytes.push(complement(&bytes));
    bytes
}

pub struct ScyroxDongle;

impl Driver for ScyroxDongle {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        link::discard_old(port)?;
        check_online(port)?;
        let info = exchange(port, &packet(INFO, 0, 8, &[0x5A, 0x3C, 0x71, 0x96]))?;
        let (maker, model) = (info[10], info[11]);
        let Some(sensor_3955) = is_3955(model).filter(|_| maker == SCYROX) else {
            return Err(format!(
                "確認していない種類のマウスです（番号 {maker}-{model}）"
            ));
        };

        let area = read_area(port, 0, 256)?;
        let get = |at: u16| area[usize::from(at)];
        let on = |at: u16| u8::from(get(at) == 1);
        let mut data = vec![0; LEN];
        data[MODEL] = model;
        data[SENSOR_3955] = sensor_3955.into();
        data[COUNT] = get(AT_COUNT);
        data[LEVEL] = get(AT_LEVEL);
        let rate = RATES.iter().position(|r| *r == get(AT_RATE));
        let (Some(rate), 1..=5) = (rate, data[COUNT]) else {
            return Err("マウスから届いた設定が、正しい形ではありませんでした".to_owned());
        };
        data[RATE] = rate as u8;
        data[LOD] = get(AT_LOD);
        data[PERFORMANCE] = on(AT_PERFORMANCE);
        data[DEBOUNCE] = get(AT_DEBOUNCE);
        data[SLEEP] = get(AT_SLEEP);
        data[MOTION_SYNC] = on(AT_MOTION_SYNC);
        data[ANGLE_SNAP] = on(AT_ANGLE_SNAP);
        data[RIPPLE] = on(AT_RIPPLE);
        data[RIPPLE_SUPPORTED] = 1;
        let has = |at: u16| get(at + 1) == complement(&[get(at)]);
        if has(AT_ANGLE) && has(AT_ANGLE_ON) {
            data[ANGLE_SUPPORTED] = 1;
            data[ANGLE] = if get(AT_ANGLE_ON) == 1 {
                get(AT_ANGLE)
            } else {
                0
            };
        }

        let (levels, size) = if sensor_3955 {
            (read_area(port, AT_DPI_3955, LEVELS * 6)?, 6)
        } else {
            let start = usize::from(AT_DPI_3950);
            (area[start..start + LEVELS * 4].to_vec(), 4)
        };
        for (i, bytes) in levels.chunks_exact(size).enumerate() {
            // 読めない段階は0にして、画面で気づけるようにする
            let (x, y) = decode_dpi(bytes, sensor_3955).unwrap_or((0, 0));
            set_dpi(&mut data, i, x, y, x != y);
        }
        for i in 0..BUTTON_COUNT {
            let start = usize::from(AT_BUTTONS) + (i + 1) * 4;
            let role = ROLES.iter().position(|r| *r == area[start..start + 3]);
            data[BUTTONS + i] = role.map_or(OTHER_ROLE, |r| r as u8);
        }
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let is_changed = |i: usize| changed(old, new, i..i + 1);
        let sensor_3955 = new[SENSOR_3955] != 0;
        let mut commands = Vec::new();
        for i in 0..LEVELS {
            let at = DPI + i * crate::definition::DPI_SIZE;
            if !changed(old, new, at..at + crate::definition::DPI_SIZE) {
                continue;
            }
            let value = dpi(new, i);
            if !(50..=30_000).contains(&value) || !value.is_multiple_of(50) || is_split(new, i) {
                return Err("DPIの値が、公式ツールの範囲を超えています".to_owned());
            }
            let (start, size) = if sensor_3955 {
                (AT_DPI_3955, 6)
            } else {
                (AT_DPI_3950, 4)
            };
            commands.push(write_packet(
                start + i as u16 * size,
                &encode_dpi(value, sensor_3955),
            ));
        }
        if is_changed(RATE) {
            let rate = RATES
                .get(usize::from(new[RATE]))
                .ok_or("ポーリングレートの値が正しくありません")?;
            commands.push(write_byte(AT_RATE, *rate));
        }
        // 種類5と6は、公式ツールでも15までしか選べない
        if is_changed(DEBOUNCE) && matches!(new[MODEL], 5 | 6) && new[DEBOUNCE] > 15 {
            return Err("このマウスのデバウンス時間は、15 msまでです".to_owned());
        }
        for (offset, address) in [
            (COUNT, AT_COUNT),
            (LEVEL, AT_LEVEL),
            (LOD, AT_LOD),
            (PERFORMANCE, AT_PERFORMANCE),
            (DEBOUNCE, AT_DEBOUNCE),
            (MOTION_SYNC, AT_MOTION_SYNC),
            (ANGLE_SNAP, AT_ANGLE_SNAP),
            (RIPPLE, AT_RIPPLE),
            (SLEEP, AT_SLEEP),
            (SLEEP, AT_SLEEP_2),
        ] {
            if is_changed(offset) {
                commands.push(write_byte(address, new[offset]));
            }
        }
        if is_changed(ANGLE) {
            commands.push(write_byte(AT_ANGLE_ON, 1));
            commands.push(write_byte(AT_ANGLE, new[ANGLE]));
        }
        for i in 0..BUTTON_COUNT {
            if is_changed(BUTTONS + i) {
                let role = ROLES
                    .get(usize::from(new[BUTTONS + i]))
                    .ok_or("ボタンの役割が正しくありません")?;
                let mut bytes = role.to_vec();
                bytes.push(complement(role));
                commands.push(write_packet(AT_BUTTONS + (i as u16 + 1) * 4, &bytes));
            }
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        // 公式ツールと同じく、書く前に毎回つながっているか確かめる
        check_online(port)?;
        exchange(port, command).map(drop)
    }
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let mut data = crate::scyrox::sample();
    data[MODEL] = 1;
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
            .find(|d| d.vendor_id == 0x3554)
            .unwrap()
    }

    /// 読み取りの命令だけを送り、届いたままのデータを表示する。
    #[test]
    #[ignore = "SCYROXの受信機が必要"]
    fn print_raw_replies() {
        let (device, _) = link::open(&definition()).unwrap();
        link::discard_old(&device).unwrap();
        for _ in 0..3 {
            println!("{:?}", exchange(&device, &packet(ONLINE, 0, 0, &[])));
        }
        println!(
            "{:?}",
            exchange(&device, &packet(INFO, 0, 8, &[1, 2, 3, 4]))
        );
        let area = read_area(&device, 0, 256).unwrap();
        for (i, bytes) in area.chunks(16).enumerate() {
            println!("{:3} {bytes:?}", i * 16);
        }
    }

    type Memory = Rc<RefCell<Vec<u8>>>;

    /// `sample` と同じ設定が入った、マウスの記憶領域の代わり
    fn memory(model: u8) -> Memory {
        let sensor_3955 = is_3955(model).unwrap();
        let mut memory = vec![0xFF; 7000];
        let mut put = |at: u16, bytes: &[u8]| {
            memory[usize::from(at)..usize::from(at) + bytes.len()].copy_from_slice(bytes);
        };
        for (at, value) in [
            (AT_RATE, 1),
            (AT_COUNT, 5),
            (AT_LEVEL, 1),
            (AT_LOD, 1),
            (AT_DEBOUNCE, 0),
            (AT_MOTION_SYNC, 0),
            (AT_SLEEP, 6),
            (AT_ANGLE_SNAP, 0),
            (AT_RIPPLE, 0),
            (AT_PERFORMANCE, 0),
            (AT_SLEEP_2, 6),
            (AT_ANGLE, 9),
            (AT_ANGLE_ON, 0),
        ] {
            put(at, &[value, complement(&[value])]);
        }
        for (i, dpi) in [400, 800, 1600, 3200, 6400].into_iter().enumerate() {
            let (start, size) = if sensor_3955 {
                (AT_DPI_3955, 6)
            } else {
                (AT_DPI_3950, 4)
            };
            put(start + i as u16 * size, &encode_dpi(dpi, sensor_3955));
        }
        for i in 0..5 {
            put(AT_BUTTONS + i * 4, &ROLES[usize::from(i)]);
        }
        Rc::new(RefCell::new(memory))
    }

    fn fake_mouse(memory: Memory, model: u8, online: bool) -> FakePort {
        FakePort::new(move |r| {
            assert_eq!((r.len(), r[0]), (17, REPORT_ID));
            assert_eq!(r[SIZE], complement(&r[..SIZE]));
            let mut reply = r.to_vec();
            let at = usize::from(u16::from_be_bytes([r[3], r[4]]));
            let len = usize::from(r[5]);
            match r[1] {
                INFO => (reply[10], reply[11]) = (SCYROX, model),
                ONLINE => reply[6] = online.into(),
                READ => reply[6..6 + len].copy_from_slice(&memory.borrow()[at..at + len]),
                WRITE => memory.borrow_mut()[at..at + len].copy_from_slice(&r[6..6 + len]),
                other => panic!("許可していない命令：{other}"),
            }
            // 関係のない通知が先に届くことがある
            let mut notice = vec![0; 17];
            (notice[0], notice[1]) = (REPORT_ID, 10);
            vec![notice, reply]
        })
    }

    fn expected(model: u8) -> Vec<u8> {
        let mut data = sample();
        data[MODEL] = model;
        data[SENSOR_3955] = is_3955(model).unwrap().into();
        data
    }

    #[test]
    fn reads_both_sensor_types() {
        for model in [1, 7] {
            let port = fake_mouse(memory(model), model, true);
            assert_eq!(ScyroxDongle.read(&port).unwrap(), expected(model));
            assert!(port.sent.borrow().iter().all(|r| r[1] != WRITE));
        }
    }

    #[test]
    fn disconnected_or_unknown_mouse_is_explained() {
        let port = fake_mouse(memory(1), 1, false);
        assert!(ScyroxDongle.read(&port).unwrap_err().contains("受信機"));
        let port = fake_mouse(memory(1), 99, true);
        assert!(ScyroxDongle.read(&port).unwrap_err().contains("62-99"));
    }

    #[test]
    fn writes_approved_changes_and_reads_them_back() {
        for model in [1, 7] {
            let old = expected(model);
            let mut new = old.clone();
            set_dpi(&mut new, 4, 26_000, 26_000, false);
            new[LEVEL] = 0;
            new[RATE] = 6;
            new[LOD] = 3;
            new[PERFORMANCE] = 1;
            new[DEBOUNCE] = 2;
            new[SLEEP] = 30;
            new[MOTION_SYNC] = 1;
            new[ANGLE] = (-5i8).cast_unsigned();
            new[ANGLE_SNAP] = 1;
            new[RIPPLE] = 1;
            new[BUTTONS + 3] = 5;
            let memory = memory(model);
            let before = memory.borrow().clone();
            let port = fake_mouse(memory.clone(), model, true);
            let result = link::write_to(&port, &ScyroxDongle, &definition(), &old, &new, || {
                Err(String::new())
            });
            assert_eq!(result.unwrap(), new);
            // 許した場所のほかは変わっていない
            for (i, (a, b)) in before.iter().zip(memory.borrow().iter()).enumerate() {
                assert!(a == b || WRITABLE.iter().any(|r| r.contains(&(i as u16))));
            }
            assert_eq!(memory.borrow()[96..100], before[96..100]);
        }
    }

    #[test]
    fn dpi_is_encoded_like_official_tool() {
        assert_eq!(encode_dpi(800, false), [15, 15, 0, 55]);
        assert_eq!(encode_dpi(26_000, false)[..3], [7, 7, 0x88]);
        for sensor_3955 in [false, true] {
            for dpi in [50, 12_800, 12_850, 25_650, 30_000] {
                let bytes = encode_dpi(dpi, sensor_3955);
                assert_eq!(decode_dpi(&bytes, sensor_3955), Some((dpi, dpi)));
            }
        }
        assert_eq!(decode_dpi(&[0xFF; 4], false), None);
    }

    #[test]
    fn dangerous_commands_and_places_are_blocked() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        for command in [0, 2, 5, 6, 9, 10, 15, 22, 183] {
            assert!(exchange(&port, &packet(command, 0, 0, &[])).is_err());
        }
        for address in [8, 44, 76, 96, 116, 160, 185, 256, 768, 6942, 7000] {
            assert!(exchange(&port, &write_byte(address, 1)).is_err());
        }
        assert!(exchange(&port, &write_packet(28, &[0; 10])).is_err());
    }
}
