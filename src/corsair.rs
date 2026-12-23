//! Corsairのマウスとキーボードとの通信。
//!
//! 命令の番号は、公開資料のckb-next（https://github.com/ckb-next/ckb-next）と
//! OpenMouse（https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port, Reader};
use crate::mouse::{self, Mouse};

/// 通信口の番号（0）のあとに64バイトが続く。もっと長い機種では、残りが0で埋められる
const REPORT_SIZE: usize = 65;
/// 命令の印。受信機では、何番目の本体かを足す
const MARK: u8 = 8;
/// 読み取りと書き込みの印
const GET: u8 = 2;
const SET: u8 = 1;

const RATE: u8 = 1;
/// 明るさ。0.1%単位
const BRIGHTNESS: u8 = 2;
/// 動き方。1は本体の設定、2はiCUEの設定。切り替えはしない
const MODE: u8 = 3;
const PRODUCT: u8 = 0x12;
const DPI_X: u8 = 0x21;
const DPI_Y: u8 = 0x22;
/// 受信機につながっている本体。下の桁から順に、その番号の本体があるかどうか
const SLOTS: u8 = 0x36;
const ALLOWED: [u8; 7] = [RATE, BRIGHTNESS, MODE, PRODUCT, DPI_X, DPI_Y, SLOTS];
/// 資料で書き込みを確かめられた範囲
const DPI_RANGE: std::ops::RangeInclusive<u16> = 100..=18_000;

const TIMEOUT: Duration = Duration::from_millis(300);
/// ケーブルでつながった機器か、受信機そのものを表す番号
const DIRECT: u8 = 0;

struct Device<'a> {
    port: &'a dyn Port,
    slot: u8,
}

impl Device<'_> {
    /// 値を1つ読む。機器が対応していないか、返事がなければ `None`。
    ///
    /// 返事には、どの値かが書かれていない。必ず1つずつ聞く。
    fn get(&self, property: u8) -> Result<Option<u32>, String> {
        if !ALLOWED.contains(&property) || self.slot > 7 {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        let mut report = vec![0; REPORT_SIZE];
        report[1..4].copy_from_slice(&[MARK | self.slot, GET, property]);
        link::discard_old(self.port)?;
        self.port.send(&report)?;
        let reply = link::wait_for(self.port, TIMEOUT, |r| {
            r.len() >= 7 && r[..2] == [self.slot, GET]
        })?;
        Ok(reply
            .filter(|r| r[2] == 0)
            .map(|r| u32::from_le_bytes([r[3], r[4], r[5], r[6]])))
    }

    /// DPIだけを書く。
    fn set_dpi(&self, property: u8, dpi: u16) -> Result<(), String> {
        if ![DPI_X, DPI_Y].contains(&property) || !DPI_RANGE.contains(&dpi) || self.slot != DIRECT {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        let [low, high] = dpi.to_le_bytes();
        let mut report = vec![0; REPORT_SIZE];
        report[1..7].copy_from_slice(&[MARK, SET, property, 0, low, high]);
        link::discard_old(self.port)?;
        self.port.send(&report)?;
        let reply = link::wait_for(self.port, TIMEOUT, |r| {
            r.len() >= 3 && r[..2] == [self.slot, SET]
        })?;
        match reply {
            Some(r) if r[2] == 0 => Ok(()),
            _ => Err("マウスが、この変更を受け付けませんでした".to_owned()),
        }
    }

    fn word(&self, property: u8) -> Result<Option<u16>, String> {
        Ok(self.get(property)?.and_then(|v| u16::try_from(v).ok()))
    }

    fn rate(&self) -> Result<Option<u16>, String> {
        let rates = [125, 250, 500, 1000, 2000, 4000, 8000];
        let code = self.word(RATE)?.and_then(|c| usize::from(c).checked_sub(1));
        Ok(code.and_then(|i| rates.get(i).copied()))
    }
}

fn no_answer() -> String {
    "機器から返事がありませんでした。iCUEが動いていたら、終了してから試してください".to_owned()
}

pub struct CorsairMouse {
    pub receiver: bool,
}

impl CorsairMouse {
    /// 受信機では、つながっている本体のうちマウスを探す。
    fn find<'a>(&self, port: &'a dyn Port) -> Result<Option<Device<'a>>, String> {
        let receiver = Device { port, slot: DIRECT };
        if !self.receiver {
            return Ok(Some(receiver));
        }
        let connected = receiver.get(SLOTS)?.unwrap_or(0);
        for slot in (1..=7).filter(|slot| connected >> slot & 1 == 1) {
            let device = Device { port, slot };
            // DPIを答えるものを、マウスとみなす
            if device.get(DPI_X)?.is_some() {
                return Ok(Some(device));
            }
        }
        Ok(None)
    }
}

/// 変えられるのはDPIだけ。変えた値は、USBを抜き差しすると元に戻る。
impl Driver for CorsairMouse {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let device = self.find(port)?.ok_or(link::NOT_CONNECTED)?;
        let now = device.word(DPI_X)?.zip(device.word(DPI_Y)?);
        let rate = device.rate()?;
        if now.is_none() && rate.is_none() {
            return Err(no_answer());
        }
        Ok(Mouse {
            now,
            rate,
            model: device.word(PRODUCT)?,
            ..Mouse::default()
        }
        .into_data())
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let edits = mouse::edits(old, new)?;
        if self.receiver || edits.rate.is_some() {
            return Err("この機種では変えられない項目です".to_owned());
        }
        let dpi = edits.now.ok_or("変更がありません")?;
        let command = |property| [&[property][..], &dpi.to_le_bytes()].concat();
        Ok(vec![command(DPI_X), command(DPI_Y)])
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        let [property, low, high] = *command else {
            return Err("このアプリで許可していない命令です".to_owned());
        };
        let device = Device { port, slot: DIRECT };
        if device.word(MODE)? != Some(1) {
            return Err(link::not_written(
                "iCUEの設定で動いています。iCUEを終了してから試してください".to_owned(),
            ));
        }
        device.set_dpi(property, u16::from_le_bytes([low, high]))
    }
}

/// キーボードの並び。順に、レートと明るさ（％）
pub struct CorsairKeyboard;

impl Reader for CorsairKeyboard {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let device = Device { port, slot: DIRECT };
        let rate = device.rate()?;
        let brightness = device.word(BRIGHTNESS)?.filter(|b| *b <= 1000);
        if rate.is_none() && brightness.is_none() {
            return Err(no_answer());
        }
        let mut data = vec![0; 4];
        mouse::put(&mut data, 0, rate);
        mouse::put(&mut data, 2, brightness.map(|b| b / 10));
        Ok(data)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::link::fake::FakePort;

    /// `slot` 番に本体がある偽の機器。`connected` は受信機が答える値
    pub fn device(slot: u8, connected: u8) -> FakePort {
        FakePort::new(move |sent| {
            assert_eq!((sent.len(), sent[0], sent[2]), (REPORT_SIZE, 0, GET));
            assert!(sent[4..].iter().all(|b| *b == 0));
            let asked = sent[1] & 7;
            let value: Option<u16> = match sent[3] {
                SLOTS => (asked == DIRECT && slot != DIRECT).then_some(connected.into()),
                _ if asked != slot => None,
                RATE => Some(4),
                BRIGHTNESS => Some(660),
                PRODUCT => Some(0x1B4C),
                DPI_X => Some(1600),
                DPI_Y => Some(800),
                other => panic!("許可していない命令：{other}"),
            };
            let mut reply = vec![0; 64];
            reply[..3].copy_from_slice(&[asked, GET, if value.is_some() { 0 } else { 5 }]);
            reply[3..5].copy_from_slice(&value.unwrap_or(0).to_le_bytes());
            vec![vec![3; 64], reply]
        })
    }

    #[test]
    fn reads_mice() {
        let expected = Mouse {
            now: Some((1600, 800)),
            rate: Some(1000),
            model: Some(0x1B4C),
            ..Mouse::default()
        };
        // 受信機の1番はキーボードで、3番がマウス
        for (slot, connected) in [(DIRECT, 0), (3, 0b1010)] {
            let receiver = slot != DIRECT;
            let data = CorsairMouse { receiver }.read(&device(slot, connected));
            assert_eq!(data.unwrap(), expected.clone().into_data());
        }
    }

    #[test]
    fn reads_keyboards() {
        let data = Reader::read(&CorsairKeyboard, &device(DIRECT, 0));
        assert_eq!(data.unwrap(), [0xE8, 3, 66, 0]);
    }

    #[test]
    fn problems_are_explained() {
        let error = CorsairMouse { receiver: true }.read(&device(3, 0));
        assert_eq!(error.unwrap_err(), link::NOT_CONNECTED);
        let silent = FakePort::new(|_| Vec::new());
        let error = CorsairMouse { receiver: false }.read(&silent);
        assert!(error.unwrap_err().contains("iCUE"));
        assert!(Reader::read(&CorsairKeyboard, &silent).is_err());
    }

    /// 決めた値の読み取りのほかは送れないこと。
    /// 特に3番（動作の切り替え）は、読むだけでも使わない
    #[test]
    fn other_commands_are_refused() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        let device = |slot| Device { port: &port, slot };
        for property in (0..=255).filter(|p| !ALLOWED.contains(p)) {
            assert!(device(DIRECT).get(property).is_err());
        }
        assert!(device(8).get(RATE).is_err());
    }
}
