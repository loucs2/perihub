//! 16バイトの命令を使うマウスとの通信。
//!
//! SCYROX、HITSCAN、VGN、ATK、VXE、Pulsar、G-Wolvesの多くが、同じ形の命令を使う。
//! 命令の番号は、SCYROXの公式ツール（https://www.scyrox.net/）と、公開資料
//! OpenMouse（https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use crate::definition::{Details, DpiFormat};
use crate::link::{self, Driver, Port};
use crate::mouse::{self, Mouse};
use crate::scyrox_dongle::{self as base, INFO, ONLINE, READ, WRITE, packet};

/// ATKとVXEで、本体の種類を聞く命令
const ATK_MODEL: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    Scyrox,
    Hitscan,
    Vgn,
    Pulsar,
    Gwolves,
    Atk,
}

pub struct Compx {
    pub maker: Maker,
    pub details: Details,
}

// 設定が入っている場所
const AT_RATE: u16 = 0;
const AT_LEVEL: u16 = 4;
/// まわりの設定も一緒に送る受信機での、レートや段階が入った一帯の長さ
const SYSTEM_ROW: usize = 10;

/// 種類、接続、設定を読む命令と、レートと段階だけを書く命令を送れるようにする。
fn is_allowed(report: &[u8]) -> bool {
    // 通信口の番号と、最後に付ける確認用の数
    if report.len() != 17 || report[0] != 8 || report[16] != base::complement(&report[..16]) {
        return false;
    }
    match report[1] {
        INFO | ONLINE | READ | ATK_MODEL => true,
        WRITE => {
            let address = u16::from_be_bytes([report[3], report[4]]);
            let len = u16::from(report[5]);
            let levels = |start: u16, size: u16| {
                let end = start + mouse::LEVELS as u16 * size;
                (start..end).contains(&address)
                    && (address - start).is_multiple_of(size)
                    && address + len <= end
            };
            match len {
                2 => matches!(address, AT_RATE | AT_LEVEL),
                10 => address == 0,
                4 => levels(base::AT_DPI_3950, 4),
                8 => levels(base::AT_DPI_3950, 8),
                6 => levels(base::AT_DPI_3955, 6),
                _ => false,
            }
        }
        _ => false,
    }
}

/// 横と縦が同じDPIを、機器に書く形に直す。
fn encode(dpi: u16, format: DpiFormat) -> Vec<u8> {
    if format != DpiFormat::Step10 {
        return base::encode_dpi(dpi, format == DpiFormat::Step1);
    }
    let (count, mark) = if dpi > 10_000 {
        ((dpi - 10_050) / 50, 0x22)
    } else {
        (dpi / 10 - 1, 0)
    };
    let [low, high] = count.to_le_bytes();
    let mut bytes = vec![low, low, high << 2 | high << 6 | mark];
    bytes.push(base::complement(&bytes));
    bytes
}

/// DPI1段階分のデータを、横と縦の値に直す。
fn decode(bytes: &[u8], format: DpiFormat) -> Option<(u16, u16)> {
    if format != DpiFormat::Step10 {
        return base::decode_dpi(bytes, format == DpiFormat::Step1);
    }
    if base::complement(&bytes[..3]) != bytes[3] {
        return None;
    }
    let axis = |i: usize| {
        let bits = bytes[2] >> (i * 4);
        let count = u32::from(bits >> 2 & 3) << 8 | u32::from(bytes[i]);
        let value = if bits & 2 != 0 {
            10_050 + count * 50
        } else {
            (count + 1) * 10
        };
        let double = if bits & 1 != 0 { 2 } else { 1 };
        u16::try_from(value * double).ok()
    };
    Some((axis(0)?, axis(1)?))
}

impl Compx {
    fn ask(&self, port: &dyn Port, report: &[u8]) -> Result<Vec<u8>, String> {
        let reply = base::exchange_allowed(port, report, is_allowed);
        // 受信機では、本体が眠っていると返事がない
        reply.map_err(|e| {
            if self.details.receiver {
                link::NOT_CONNECTED.to_owned()
            } else {
                e
            }
        })
    }

    fn read_area(&self, port: &dyn Port, start: u16, len: usize) -> Result<Vec<u8>, String> {
        let mut area = Vec::with_capacity(len);
        while area.len() < len {
            let count = base::CHUNK.min(len - area.len());
            let address = start + area.len() as u16;
            let reply = self.ask(port, &packet(READ, address, count as u8, &[]))?;
            area.extend_from_slice(&reply[6..6 + count]);
        }
        Ok(area)
    }

    /// 読み取った本体の番号から、DPIの表し方を決める。
    fn format_of(&self, model: Option<u16>) -> Result<DpiFormat, String> {
        let unknown = || "確認していない種類のマウスです".to_owned();
        match (self.maker, model) {
            (Maker::Scyrox, model) => {
                let model = model.and_then(|m| u8::try_from(m).ok());
                let is_3955 = model.and_then(base::is_3955).ok_or_else(unknown)?;
                Ok(if is_3955 {
                    DpiFormat::Step1
                } else {
                    DpiFormat::Step50
                })
            }
            (Maker::Atk, Some(model)) => {
                let mut formats = self.details.models.iter();
                let found = formats.find(|f| f.numbers.contains(&model));
                found.map(|f| f.dpi).ok_or_else(unknown)
            }
            _ => Ok(self.details.dpi),
        }
    }

    /// 今の内容を読み、変えるところだけを入れ替えた命令を作る。
    fn whole_row(&self, port: &dyn Port, command: &[u8]) -> Result<Vec<u8>, String> {
        let address = u16::from_be_bytes([command[3], command[4]]);
        let (start, len) = if usize::from(address) < SYSTEM_ROW {
            (0, SYSTEM_ROW)
        } else {
            let start = base::AT_DPI_3950;
            (start + (address - start) / 8 * 8, 8)
        };
        let mut row = self.read_area(port, start, len)?;
        let at = usize::from(address - start);
        let size = usize::from(command[5]);
        row[at..at + size].copy_from_slice(&command[6..6 + size]);
        Ok(base::write_packet(start, &row))
    }

    /// 本体の種類と、DPIの表し方を調べる。
    fn model(&self, port: &dyn Port) -> Result<(Option<u16>, DpiFormat), String> {
        let known = self.details.dpi;
        let info = || self.ask(port, &packet(INFO, 0, 8, &[0x5A, 0x3C, 0x71, 0x96]));
        let unknown = |maker: u8, model: u8| {
            format!("確認していない種類のマウスです（番号 {maker}-{model}）")
        };
        match self.maker {
            Maker::Hitscan | Maker::Vgn => Ok((None, known)),
            Maker::Scyrox => {
                let info = info()?;
                let sensor = base::is_3955(info[11]).filter(|_| info[10] == base::SCYROX);
                let format = if sensor.ok_or_else(|| unknown(info[10], info[11]))? {
                    DpiFormat::Step1
                } else {
                    DpiFormat::Step50
                };
                Ok((Some(info[11].into()), format))
            }
            Maker::Pulsar => {
                let info = info()?;
                Ok((Some(u16::from_be_bytes([info[10], info[11]])), known))
            }
            Maker::Gwolves if self.details.receiver => {
                // 古い受信機は、HTS Plusを0と答える
                let model = info()?[11];
                Ok((Some(if model == 0 { 2 } else { model.into() }), known))
            }
            Maker::Gwolves => Ok((None, known)),
            Maker::Atk if self.details.models.is_empty() => Ok((None, known)),
            Maker::Atk => {
                let reply = self.ask(port, &packet(ATK_MODEL, 0, 0, &[]))?;
                let model = u16::from_be_bytes([reply[6], reply[7]]);
                let mut formats = self.details.models.iter();
                let found = formats.find(|f| f.numbers.contains(&model));
                let found = found.ok_or_else(|| unknown(reply[6], reply[7]))?;
                Ok((Some(model), found.dpi))
            }
        }
    }
}

impl Driver for Compx {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        link::discard_old(port)?;
        let has_online = matches!(self.maker, Maker::Scyrox | Maker::Hitscan | Maker::Gwolves);
        if self.details.receiver
            && has_online
            && self.ask(port, &packet(ONLINE, 0, 0, &[]))?[6] != 1
        {
            return Err(link::NOT_CONNECTED.to_owned());
        }
        let (model, format) = self.model(port)?;
        let system = self.read_area(port, 0, 6)?;
        let count = mouse::check_count(system[2], mouse::LEVELS)?;
        let (start, size) = if format == DpiFormat::Step1 {
            (base::AT_DPI_3955, 6)
        } else {
            (base::AT_DPI_3950, 4)
        };
        let levels = self
            .read_area(port, start, count * size)?
            .chunks_exact(size)
            .map(|bytes| decode(bytes, format))
            .collect::<Option<_>>()
            .ok_or("マウスから届いたDPIが、正しい形ではありませんでした")?;
        let rate = base::RATES.iter().position(|r| *r == system[0]);
        // 本体が速い設定のままでも、受信機の上限より速くはならない
        let limit = self.details.max_rate.unwrap_or(u16::MAX);
        Ok(Mouse {
            selected: Some(system[4]),
            levels,
            rate: rate.map(|i| limit.min(RATES[i])),
            model,
            ..Mouse::default()
        }
        .into_data())
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        let edits = mouse::edits(old, new)?;
        let model = mouse::model(new);
        let writable = &self.details.writable_models;
        if !writable.is_empty() && !model.is_some_and(|m| writable.contains(&m)) {
            return Err("この組み合わせのマウスでは、書き方を確かめられていません".to_owned());
        }
        if self.maker == Maker::Atk && model == Some(ATK_A9_ULTIMATE) {
            return Err("A9 Ultimateは保存の手順が違うので、まだ書き込めません".to_owned());
        }
        let format = self.format_of(model)?;
        let (start, size) = if format == DpiFormat::Step1 {
            (base::AT_DPI_3955, 6)
        } else {
            (base::AT_DPI_3950, 4)
        };
        let mut commands = Vec::new();
        for (level, dpi) in edits.levels {
            let address = start + u16::from(level) * size;
            commands.push(base::write_packet(address, &encode(dpi, format)));
        }
        if let Some(rate) = edits.rate {
            let found = RATES.iter().position(|r| *r == rate);
            let code = found.ok_or("ポーリングレートの値が正しくありません")?;
            commands.push(base::write_byte(AT_RATE, base::RATES[code]));
        }
        if let Some(level) = edits.selected {
            commands.push(base::write_byte(AT_LEVEL, level));
        }
        if edits.now.is_some() {
            return Err("この機種では、段階ごとにDPIを変えてください".to_owned());
        }
        Ok(commands)
    }

    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String> {
        if !is_allowed(command) || command[1] != WRITE {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        let command = if self.details.whole_rows {
            self.whole_row(port, command)?
        } else {
            command.to_vec()
        };
        match self.maker {
            // 返事をしない機種もある。書けたかどうかは、あとで読み直して確かめる
            Maker::Atk => {
                port.send(&command)?;
                link::wait_for(port, base::TIMEOUT, |r| r.get(1) == Some(&WRITE)).map(drop)
            }
            // 公式ツールと同じく、書く間だけ「PCから操作中」にする
            Maker::Pulsar => {
                self.control(port, true)?;
                let result = self.ask(port, &command).map(drop);
                let ended = self.control(port, false);
                result.and(ended)
            }
            _ => self.ask(port, &command).map(drop),
        }
    }
}

const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
/// ATK A9 Ultimateの番号
const ATK_A9_ULTIMATE: u16 = 0x0103;

impl Compx {
    fn control(&self, port: &dyn Port, start: bool) -> Result<(), String> {
        for _ in 0..20 {
            let mut command = packet(ONLINE, 0, 0, &[start.into()]);
            command[16] = base::complement(&command[..16]);
            let reply = self.ask(port, &command)?;
            // 1は、受信機がほかの処理をしている印
            if reply[10] == 1 {
                std::thread::sleep(std::time::Duration::from_millis(10));
                continue;
            }
            if start && reply[6] != 1 {
                return Err(link::NOT_CONNECTED.to_owned());
            }
            return Ok(());
        }
        Err("受信機がほかの処理をしています".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::ModelFormat;
    use crate::link::fake::FakePort;

    /// 決まった設定が入った、偽のマウス
    fn device(info: [u8; 2], dpi: Vec<Vec<u8>>, at: u16) -> FakePort {
        let mut memory = vec![0; 7000];
        memory[..6].copy_from_slice(&[32, 53, 2, 83, 1, 84]);
        let bytes = dpi.concat();
        memory[usize::from(at)..usize::from(at) + bytes.len()].copy_from_slice(&bytes);
        FakePort::new(move |sent| {
            assert_eq!((sent.len(), sent[0]), (17, 8));
            assert_eq!(sent[16], base::complement(&sent[..16]));
            let mut reply = sent.to_vec();
            let from = usize::from(u16::from_be_bytes([sent[3], sent[4]]));
            let len = usize::from(sent[5]);
            match sent[1] {
                INFO => reply[10..12].copy_from_slice(&info),
                ONLINE => reply[6] = 1,
                READ => reply[6..6 + len].copy_from_slice(&memory[from..from + len]),
                ATK_MODEL => {
                    reply[5] = 2;
                    reply[6..8].copy_from_slice(&info);
                }
                other => panic!("許可していない命令：{other}"),
            }
            vec![reply]
        })
    }

    fn compx(maker: Maker, details: Details) -> Compx {
        Compx { maker, details }
    }

    fn receiver() -> Details {
        Details {
            receiver: true,
            ..Details::default()
        }
    }

    fn expected(model: Option<u16>) -> Vec<u8> {
        Mouse {
            selected: Some(1),
            levels: vec![(800, 800), (1600, 1600)],
            rate: Some(4000),
            model,
            ..Mouse::default()
        }
        .into_data()
    }

    fn dpi(sensor_3955: bool) -> Vec<Vec<u8>> {
        [800, 1600]
            .map(|d| base::encode_dpi(d, sensor_3955))
            .to_vec()
    }

    fn commands(port: &FakePort) -> Vec<u8> {
        port.sent.borrow().iter().map(|r| r[1]).collect()
    }

    #[test]
    fn reads_each_maker() {
        for (maker, details, info, model, sent) in [
            (Maker::Vgn, receiver(), [0, 0], None, vec![8, 8]),
            (Maker::Hitscan, receiver(), [0, 0], None, vec![3, 8, 8]),
            (Maker::Hitscan, Details::default(), [0, 0], None, vec![8, 8]),
            (
                Maker::Gwolves,
                receiver(),
                [1, 0],
                Some(2),
                vec![3, 1, 8, 8],
            ),
            (
                Maker::Gwolves,
                receiver(),
                [1, 5],
                Some(5),
                vec![3, 1, 8, 8],
            ),
            (
                Maker::Pulsar,
                receiver(),
                [6, 4],
                Some(0x604),
                vec![1, 8, 8],
            ),
            (
                Maker::Scyrox,
                Details::default(),
                [62, 2],
                Some(2),
                vec![1, 8, 8],
            ),
        ] {
            let port = device(info, dpi(false), base::AT_DPI_3950);
            let data = compx(maker, details).read(&port);
            assert_eq!(data.unwrap(), expected(model), "{maker:?}");
            assert_eq!(commands(&port), sent, "{maker:?}");
        }
        // V8S
        let port = device([62, 5], dpi(true), base::AT_DPI_3955);
        let data = compx(Maker::Scyrox, receiver()).read(&port);
        assert_eq!(data.unwrap(), expected(Some(5)));
        assert_eq!(commands(&port), [3, 1, 8, 8, 8]);
    }

    #[test]
    fn atk_receivers_choose_the_format_by_model() {
        let details = Details {
            models: vec![ModelFormat {
                dpi: DpiFormat::Step1,
                numbers: vec![0x134],
            }],
            max_rate: Some(1000),
            ..receiver()
        };
        let port = device([1, 52], dpi(true), base::AT_DPI_3955);
        let data = compx(Maker::Atk, details.clone()).read(&port).unwrap();
        let mut limited = expected(Some(0x134));
        limited[42..44].copy_from_slice(&1000u16.to_le_bytes());
        assert_eq!(data, limited);
        let port = device([1, 53], dpi(true), base::AT_DPI_3955);
        let error = compx(Maker::Atk, details).read(&port).unwrap_err();
        assert!(error.contains("1-53"));
        // 知らない種類とわかったら、設定は読まない
        assert_eq!(commands(&port), [ATK_MODEL]);
    }

    /// 公開資料にある変換の例と同じになること
    #[test]
    fn ten_step_dpi_is_decoded() {
        let decode = |bytes: [u8; 3]| {
            let mut bytes = bytes.to_vec();
            bytes.push(base::complement(&bytes));
            decode(&bytes, DpiFormat::Step10)
        };
        assert_eq!(decode([79, 79, 0]), Some((800, 800)));
        assert_eq!(decode([0x3F, 0x9F, 0x04]), Some((3200, 1600)));
        assert_eq!(decode([0xE7, 0xE7, 0xCC]), Some((10_000, 10_000)));
        assert_eq!(decode([0, 0, 0x22]), Some((10_050, 10_050)));
        assert_eq!(decode([0x8F, 0x8F, 0x66]), Some((30_000, 30_000)));
        assert_eq!(super::decode(&[0; 4], DpiFormat::Step10), None);
    }

    #[test]
    fn silence_is_explained() {
        let silent = || FakePort::new(|_| Vec::new());
        let read = |details| compx(Maker::Vgn, details).read(&silent()).unwrap_err();
        assert_eq!(read(receiver()), link::NOT_CONNECTED);
        assert!(read(Details::default()).contains("返事"));
    }

    /// 書き込み、ペアリング、初期化、更新の命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        let compx = compx(Maker::Vgn, Details::default());
        for command in (0..=255).filter(|c| ![1, 3, 8, 16].contains(c)) {
            assert!(compx.ask(&port, &packet(command, 0, 0, &[])).is_err());
        }
    }
}
