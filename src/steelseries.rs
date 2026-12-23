//! SteelSeries Apex Pro TKL（2023）との通信。読み取りだけ。
//!
//! 命令の番号と値の表は、公開資料のOpenMouse
//! （https://github.com/OpenMouse-Project/keyboard-protocol）で確かめた。

use std::time::Duration;

use crate::link::{Port, Reader};
use crate::mouse::put;

/// 通信口の番号（0）のあとに644バイトが続く
const REPORT_SIZE: usize = 645;
const HEAD: [u8; 3] = [0x83, 0x01, 0x80];
/// 1回に読む長さと、全部を読む回数
const CHUNK: usize = 500;
const CHUNKS: usize = 25;
const WAIT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 10 });
const ATTEMPTS: usize = 3;

// 設定が入っている場所
const KEYS: usize = 68;
const FORMAT: usize = 1080;
const ACTUATION: usize = 1084;
const RESET: usize = 1154;
const RELEASE_MODE: usize = 1446;
const CHECK: usize = 12_320;

/// 作動点の値の組。並びは0.1 mmから4.0 mmまで、0.1 mmごと
const POINTS: [(u8, u8); 40] = [
    (5, 5),
    (5, 4),
    (6, 5),
    (8, 6),
    (10, 8),
    (12, 10),
    (14, 12),
    (16, 14),
    (18, 16),
    (21, 18),
    (24, 21),
    (27, 24),
    (30, 27),
    (33, 29),
    (36, 33),
    (39, 36),
    (43, 40),
    (47, 42),
    (52, 47),
    (57, 52),
    (62, 57),
    (68, 62),
    (74, 68),
    (81, 74),
    (88, 81),
    (95, 87),
    (104, 95),
    (114, 104),
    (124, 114),
    (134, 123),
    (147, 134),
    (161, 147),
    (175, 161),
    (189, 174),
    (197, 189),
    (206, 197),
    (215, 206),
    (224, 215),
    (224, 217),
    (224, 219),
];

fn report(chunk: usize) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[1..4].copy_from_slice(&HEAD);
    report[4..6].copy_from_slice(&(CHUNK as u16).to_le_bytes());
    let offset = (chunk * CHUNK) as u32;
    report[6..10].copy_from_slice(&offset.to_le_bytes());
    report
}

/// 保存されている設定を、`chunk` 番目の部分だけ読む。
fn read_chunk(port: &dyn Port, chunk: usize) -> Result<Vec<u8>, String> {
    for _ in 0..ATTEMPTS {
        port.send_feature(&report(chunk))?;
        // すぐに受け取ると、最初の部分が0になることがある
        std::thread::sleep(WAIT);
        let reply = port.receive_feature(REPORT_SIZE);
        if let Ok(reply) = reply
            && reply.len() >= 3 + CHUNK
            && reply[1] == HEAD[0]
        {
            return Ok(reply[3..3 + CHUNK].to_vec());
        }
    }
    Err("キーボードから返事がありませんでした".to_owned())
}

/// 届いたデータが壊れていないか確かめるための値
fn checksum(data: &[u8]) -> u32 {
    let mut sum = u32::MAX;
    for byte in data
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|word| word.iter().rev())
    {
        sum ^= u32::from(*byte) << 24;
        for _ in 0..8 {
            let carry = sum & 1 << 31 != 0;
            sum <<= 1;
            if carry {
                sum ^= 0x04C1_1DB7;
            }
        }
    }
    sum
}

/// 並びは順に、作動点の最小と最大、ラピッドトリガーが入っているキーの数
pub struct SteelSeries;

impl Reader for SteelSeries {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let mut all = Vec::with_capacity(CHUNK * CHUNKS);
        for chunk in 0..CHUNKS {
            all.extend(read_chunk(port, chunk)?);
        }
        if all[CHECK..CHECK + 4] != checksum(&all[..CHECK]).to_le_bytes() {
            return Err(
                "キーボードから届いた設定が壊れていました。もう一度読み取ってください".to_owned(),
            );
        }
        if all[FORMAT] != 8 {
            return Err(format!(
                "確認していない版のキーボードです（番号 {}）",
                all[FORMAT]
            ));
        }
        let points: Vec<_> = (0..KEYS)
            .filter_map(|i| {
                let point = (all[ACTUATION + i], all[RESET + i]);
                let place = POINTS.iter().position(|p| *p == point)?;
                u16::try_from((place + 1) * 100).ok()
            })
            .collect();
        let modes = &all[RELEASE_MODE..RELEASE_MODE + KEYS];
        let rapid = modes.iter().filter(|m| **m == 2).count();
        let mut data = vec![0; 6];
        put(&mut data, 0, points.iter().min().copied());
        put(&mut data, 2, points.iter().max().copied());
        put(&mut data, 4, u16::try_from(rapid).ok());
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    fn device(change: impl Fn(&mut Vec<u8>)) -> FakePort {
        let mut all = vec![0; CHUNK * CHUNKS];
        all[FORMAT] = 8;
        for i in 0..KEYS {
            (all[ACTUATION + i], all[RESET + i]) = POINTS[17];
        }
        (all[ACTUATION + 3], all[RESET + 3]) = POINTS[1];
        all[RELEASE_MODE + 3] = 2;
        let sum = checksum(&all[..CHECK]);
        all[CHECK..CHECK + 4].copy_from_slice(&sum.to_le_bytes());
        change(&mut all);
        FakePort::new(move |sent| {
            assert_eq!(
                (sent.len(), &sent[..4]),
                (REPORT_SIZE, &[0, 0x83, 1, 0x80][..])
            );
            let at = u32::from_le_bytes(sent[6..10].try_into().unwrap()) as usize;
            let mut reply = vec![0; REPORT_SIZE];
            reply[1..3].copy_from_slice(&[0x83, 1]);
            reply[3..3 + CHUNK].copy_from_slice(&all[at..at + CHUNK]);
            vec![reply]
        })
    }

    #[test]
    fn reads_the_stored_settings() {
        let port = device(|_| {});
        let expected = [200u16, 1800, 1].map(u16::to_le_bytes).concat();
        assert_eq!(SteelSeries.read(&port).unwrap(), expected);
        assert_eq!(port.sent.borrow().len(), CHUNKS);
        assert_eq!(port.sent.borrow()[24][4..10], [0xF4, 1, 0xE0, 0x2E, 0, 0]);
    }

    #[test]
    fn broken_data_is_refused() {
        let error = SteelSeries.read(&device(|all| all[5000] ^= 1));
        assert!(error.unwrap_err().contains("壊れて"));
        let silent = FakePort::new(|_| Vec::new());
        assert!(SteelSeries.read(&silent).unwrap_err().contains("返事"));
    }

    /// 広く使われているCRC-32/MPEG-2の、公開されている確認値と同じになること
    #[test]
    fn checksum_matches_the_standard() {
        let bytes = b"12345678";
        let swapped: Vec<_> = bytes
            .chunks(4)
            .flat_map(|w| w.iter().rev())
            .copied()
            .collect();
        let mut sum = checksum(&swapped);
        sum ^= u32::from(b'9') << 24;
        for _ in 0..8 {
            sum = if sum & 1 << 31 != 0 {
                sum << 1 ^ 0x04C1_1DB7
            } else {
                sum << 1
            };
        }
        assert_eq!(sum, 0x0376_E6E7);
    }
}
