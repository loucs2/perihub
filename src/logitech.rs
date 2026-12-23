//! ロジクール（Logitech）のマウスとキーボードとの通信。
//!
//! 「HID++」という、ロジクール共通の形を使う。機能の番号は、公開資料のlibratbag
//! （https://github.com/libratbag/libratbag）、Solaar（https://github.com/pwr-Solaar/Solaar）、
//! OpenMouse（https://github.com/OpenMouse-Project/mouse-protocol）で確かめた。

use std::time::Duration;

use crate::link::{self, Driver, Port, Reader};
use crate::mouse::{self, Mouse};

/// 長い形の命令（20バイト）の番号
const LONG: u8 = 0x11;
const SIZE: usize = 20;
/// 返事が自分の命令のものだとわかるように付ける番号
const APP: u8 = 5;
/// ケーブルでつながった本体を表す番号。受信機では、1から6が本体
const DIRECT: u8 = 0xFF;

const NAME: u16 = 0x0005;
const DPI: u16 = 0x2201;
const NEW_DPI: u16 = 0x2202;
const BRIGHTNESS: u16 = 0x8040;
const RATE: u16 = 0x8060;
const NEW_RATE: u16 = 0x8061;
/// 本体に保存した設定（オンボードメモリー）の機能。
/// 保存した中身を読み書きする命令もあるが、使うのは、オンかオフかの確認と切り替えだけ
const ONBOARD: u16 = 0x8100;
const ONBOARD_ON: u8 = 1;
const ONBOARD_OFF: u8 = 2;

const TIMEOUT: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 500 });

/// 読み取りに使う、機能の中の命令の番号
const READS: [(u16, &[u8]); 7] = [
    (NAME, &[0, 1]),
    (DPI, &[1, 2]),
    (NEW_DPI, &[1, 2, 5]),
    (BRIGHTNESS, &[0, 1]),
    (RATE, &[0, 1]),
    (NEW_RATE, &[1, 2]),
    (ONBOARD, &[2]),
];
/// 書き込みに使う、機能の中の命令の番号
const WRITES: [(u16, u8); 6] = [
    (DPI, 3),
    (NEW_DPI, 6),
    (BRIGHTNESS, 2),
    (RATE, 2),
    (NEW_RATE, 3),
    (ONBOARD, 1),
];
const RATES: [u16; 7] = [125, 250, 500, 1000, 2000, 4000, 8000];
/// 書いたあと、読み直すまで待つ時間
const SETTLE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 150 });

/// 書き込む前に用意した命令。順に、機能の場所、命令の番号、中身
type Ready = (Feature, u8, Vec<u8>);

struct Device<'a> {
    port: &'a dyn Port,
    /// 受信機につながった何番目の本体か
    number: u8,
}

/// 命令への答え方
enum Reply {
    /// 返事の中身（16バイト）
    Done(Vec<u8>),
    /// はっきり断った。中身は理由の番号
    Refused(u8),
    /// 返事がないか、知らない形
    Unclear,
}

/// 機器の中での、機能の場所
#[derive(Clone, Copy)]
struct Feature {
    code: u16,
    index: u8,
}

impl Device<'_> {
    /// 命令を送り、返事の中身（16バイト）を受け取る。断られたか、返事がなければ `None`。
    fn request(&self, index: u8, function: u8, args: &[u8]) -> Result<Option<Vec<u8>>, String> {
        Ok(match self.call(index, function, args)? {
            Reply::Done(body) => Some(body),
            Reply::Refused(_) | Reply::Unclear => None,
        })
    }

    fn call(&self, index: u8, function: u8, args: &[u8]) -> Result<Reply, String> {
        let mut report = vec![0; SIZE];
        let head = [LONG, self.number, index, function << 4 | APP];
        report[..4].copy_from_slice(&head);
        report[4..4 + args.len()].copy_from_slice(args);
        link::discard_old(self.port)?;
        self.port.send(&report)?;
        let reply = link::wait_for(self.port, TIMEOUT, |r| {
            r.len() >= 5
                && r[1] == head[1]
                && (r[2..4] == head[2..] || matches!(r[2], 0x8F | 0xFF) && r[3..5] == head[2..])
        })?;
        Ok(match reply {
            None => Reply::Unclear,
            Some(r) if r[2..4] != head[2..] => Reply::Refused(r.get(5).copied().unwrap_or(0)),
            Some(r) if r.len() == SIZE => Reply::Done(r[4..].to_vec()),
            Some(_) => Reply::Unclear,
        })
    }

    /// 機能の場所を調べる。その機能がなければ `None`。
    fn feature(&self, code: u16) -> Result<Option<Feature>, String> {
        let reply = self.request(0, 0, &code.to_be_bytes())?;
        let index = reply.map_or(0, |r| r[0]);
        Ok((index != 0).then_some(Feature { code, index }))
    }

    /// `READS` にある命令だけを送る。
    fn ask(&self, feature: Feature, function: u8, arg: u8) -> Result<Option<Vec<u8>>, String> {
        self.ask_page(feature, function, arg, 0)
    }

    fn ask_page(
        &self,
        feature: Feature,
        function: u8,
        arg: u8,
        page: u8,
    ) -> Result<Option<Vec<u8>>, String> {
        let allowed = READS
            .iter()
            .any(|(code, reads)| *code == feature.code && reads.contains(&function));
        if !allowed {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        self.request(feature.index, function, &[arg, 0, page])
    }

    /// 全部の命令が用意できたときだけ、順に送る。
    fn write_all(&self, commands: Result<Vec<Ready>, String>) -> Result<(), String> {
        let commands = commands.map_err(link::not_written)?;
        for (i, (feature, function, args)) in commands.into_iter().enumerate() {
            if let Some(reason) = self.write(feature, function, &args)? {
                // 1つ目をはっきり断られたなら、まだ何も変わっていない
                return Err(if i == 0 {
                    link::not_written(reason)
                } else {
                    reason
                });
            }
        }
        Ok(())
    }

    /// `WRITES` にある命令だけを送る。はっきり断られたら、その説明を返す。
    /// 返事がないときは、変わったかどうかわからないのでエラーにする。
    fn write(&self, feature: Feature, function: u8, args: &[u8]) -> Result<Option<String>, String> {
        // 切り替えの命令には、オンかオフの番号だけを付ける
        let wrong_mode = feature.code == ONBOARD && !matches!(args, [ONBOARD_ON] | [ONBOARD_OFF]);
        if !WRITES.contains(&(feature.code, function)) || wrong_mode {
            return Err("このアプリで許可していない命令です".to_owned());
        }
        let reply = self.call(feature.index, function, args)?;
        std::thread::sleep(SETTLE);
        match reply {
            Reply::Done(_) => Ok(None),
            Reply::Refused(code) => {
                let hint = if matches!(self.onboard(), Ok(Some(ONBOARD_ON))) {
                    "。今は、本体に保存した設定で動いています。\
                     このアプリかG HUBで「オンボードメモリー」をオフにすると、変えられることがあります"
                } else {
                    ""
                };
                Ok(Some(format!(
                    "機器が、この変更を断りました（番号 {code}）{hint}"
                )))
            }
            Reply::Unclear => {
                Err("変更を送りましたが、機器から正しい返事がありませんでした".to_owned())
            }
        }
    }

    /// 本体に保存した設定で動いているか（`ONBOARD_ON` か `ONBOARD_OFF`）。機能がなければ `None`。
    fn onboard(&self) -> Result<Option<u8>, String> {
        let Some(feature) = self.feature(ONBOARD)? else {
            return Ok(None);
        };
        let reply = self.ask(feature, 2, 0)?;
        Ok(reply
            .map(|r| r[0])
            .filter(|mode| matches!(*mode, ONBOARD_ON | ONBOARD_OFF)))
    }

    fn onboard_command(&self, mode: u16) -> Result<Ready, String> {
        let missing = "オンボードメモリーを切り替える機能がありません";
        let feature = self.feature(ONBOARD)?.ok_or(missing)?;
        let mode = u8::try_from(mode).map_err(|_| "オンボードメモリーの値が正しくありません")?;
        Ok((feature, 1, vec![mode]))
    }

    /// 機器が答えた、選べるDPI。そこに `dpi` があるか確かめる。
    fn check_dpi(&self, feature: Feature, dpi: u16) -> Result<(), String> {
        let mut bytes = Vec::new();
        if feature.code == DPI {
            bytes.extend(self.ask(feature, 1, 0)?.unwrap_or_default().iter().skip(1));
        } else {
            for page in 0..32 {
                let Some(reply) = self.ask_page(feature, 2, 0, page)? else {
                    break;
                };
                bytes.extend(&reply[3..]);
                if bytes.windows(2).any(|w| w == [0, 0]) {
                    break;
                }
            }
        }
        if dpi_is_listed(&bytes, dpi) {
            Ok(())
        } else {
            Err(format!("このマウスでは選べないDPIです（{dpi}）"))
        }
    }

    /// DPIを書く命令を用意する。選べない値なら、何も書かずにエラーにする。
    fn dpi_command(&self, dpi: u16) -> Result<Ready, String> {
        let [high, low] = dpi.to_be_bytes();
        if let Some(feature) = self.feature(NEW_DPI)? {
            self.check_dpi(feature, dpi)?;
            let missing = "マウスから返事がありませんでした";
            let flags = self.ask(feature, 1, 0)?.ok_or(missing)?[2];
            let now = self.ask(feature, 5, 0)?.ok_or(missing)?;
            // 縦を別に変えられない機種では、縦は0にする。持ち上げたときの設定は、今のまま送る
            let [y_high, y_low] = if flags & 1 != 0 { [high, low] } else { [0, 0] };
            let lift = if flags & 2 != 0 { now[9] } else { 0 };
            return Ok((feature, 6, vec![0, high, low, y_high, y_low, lift]));
        }
        let feature = self.feature(DPI)?.ok_or("DPIを変える機能がありません")?;
        self.check_dpi(feature, dpi)?;
        Ok((feature, 3, vec![0, high, low]))
    }

    fn rate_command(&self, rate: u16) -> Result<Ready, String> {
        let refused = || format!("この機器では選べないポーリングレートです（{rate} Hz）");
        if let Some(feature) = self.feature(NEW_RATE)? {
            let wireless = u8::from(self.number != DIRECT);
            let code = RATES.iter().position(|r| *r == rate).ok_or_else(refused)?;
            let list = self.ask(feature, 1, wireless)?.ok_or_else(refused)?;
            if u16::from_be_bytes([list[0], list[1]]) >> code & 1 == 0 {
                return Err(refused());
            }
            return Ok((feature, 3, vec![code as u8]));
        }
        let feature = self.feature(RATE)?.ok_or_else(refused)?;
        let list = self.ask(feature, 0, 0)?.ok_or_else(refused)?[0];
        let interval = (1..=8).find(|ms| ms * rate == 1000).ok_or_else(refused)?;
        if list >> (interval - 1) & 1 == 0 {
            return Err(refused());
        }
        Ok((feature, 2, vec![interval as u8]))
    }

    fn name(&self) -> Result<String, String> {
        let Some(feature) = self.feature(NAME)? else {
            return Ok(String::new());
        };
        let len = self.ask(feature, 0, 0)?.map_or(0, |r| r[0]);
        let mut name = Vec::new();
        while name.len() < usize::from(len).min(mouse::NAME_SIZE) {
            let Some(part) = self.ask(feature, 1, name.len() as u8)? else {
                break;
            };
            name.extend(part);
        }
        name.truncate(len.into());
        Ok(String::from_utf8_lossy(&name)
            .trim_end_matches('\0')
            .to_owned())
    }

    fn rate(&self) -> Result<Option<u16>, String> {
        if let Some(feature) = self.feature(NEW_RATE)? {
            let wireless = self.number != DIRECT;
            let reply = self.ask(feature, 2, wireless.into())?;
            return Ok(reply.and_then(|r| RATES.get(usize::from(r[0])).copied()));
        }
        let Some(feature) = self.feature(RATE)? else {
            return Ok(None);
        };
        // 古い機種は、何ミリ秒ごとに送るかで答える
        let reply = self.ask(feature, 1, 0)?;
        Ok(reply.and_then(|r| 1000u16.checked_div(r[0].into())))
    }

    /// 今のDPI。DPIの機能がない機器（キーボードなど）では `None`。
    fn dpi(&self) -> Result<Option<(u16, u16)>, String> {
        let word = |r: &[u8], at: usize| u16::from_be_bytes([r[at], r[at + 1]]);
        if let Some(feature) = self.feature(NEW_DPI)? {
            let reply = self.ask(feature, 5, 0)?;
            return Ok(reply.map(|r| {
                let (x, y) = (word(&r, 1), word(&r, 5));
                // 縦を別に変えられない機種では、縦が0になる
                (x, if y == 0 { x } else { y })
            }));
        }
        let Some(feature) = self.feature(DPI)? else {
            return Ok(None);
        };
        let reply = self.ask(feature, 2, 0)?;
        Ok(reply.map(|r| (word(&r, 1), word(&r, 1))))
    }
}

/// 選べるDPIの一覧に `dpi` があるか。上の3桁が1の数は、前後の値の間の刻みを表す。
fn dpi_is_listed(bytes: &[u8], dpi: u16) -> bool {
    let list = bytes.as_chunks::<2>().0.iter();
    let list: Vec<u16> = list
        .map(|b| u16::from_be_bytes(*b))
        .take_while(|v| *v != 0)
        .collect();
    let is_step = |v: u16| v >> 13 == 0b111;
    list.contains(&dpi) && !is_step(dpi)
        || list.windows(3).any(|w| {
            let step = w[1] & 0x1FFF;
            is_step(w[1])
                && step != 0
                && (w[0]..=w[2]).contains(&dpi)
                && (dpi - w[0]).is_multiple_of(step)
        })
}

fn no_answer(receiver: bool) -> String {
    if receiver {
        link::NOT_CONNECTED.to_owned()
    } else {
        "機器から返事がありませんでした。G HUBが動いていたら、終了してから試してください".to_owned()
    }
}

pub struct LogitechMouse {
    pub receiver: bool,
}

impl LogitechMouse {
    /// マウスと、その今のDPIを探す。
    fn find<'a>(&self, port: &'a dyn Port) -> Result<(Device<'a>, (u16, u16)), String> {
        let numbers: &[u8] = if self.receiver {
            &[1, 2, 3, 4, 5, 6]
        } else {
            &[DIRECT, 1]
        };
        for number in numbers {
            let device = Device {
                port,
                number: *number,
            };
            // DPIの機能があるものを、マウスとみなす
            if let Some(now) = device.dpi()? {
                return Ok((device, now));
            }
        }
        Err(no_answer(self.receiver))
    }
}

/// 変えた内容を取り出す。オンボードメモリーの切り替えと、そのほかに分ける。
fn onboard_edits(old: &[u8], new: &[u8]) -> Result<(Option<u16>, mouse::Edits), String> {
    let mut rest = new.to_vec();
    if old.len() != new.len() {
        return Err("設定データの長さが正しくありません".to_owned());
    }
    let (from, to) = (mouse::model(old), mouse::model(new));
    if from == to {
        return Ok((None, mouse::edits(old, new)?));
    }
    let known = |mode: Option<u16>| {
        mode.is_some_and(|m| [ONBOARD_ON, ONBOARD_OFF].map(u16::from).contains(&m))
    };
    if !known(from) || !known(to) {
        return Err("オンボードメモリーの値が正しくありません".to_owned());
    }
    mouse::set_model(&mut rest, from);
    Ok((to, mouse::edits(old, &rest)?))
}

/// どちらの機器も、変えたあとの設定をそのまま渡す。送る直前に、機器が選べる値かを確かめる。
impl Driver for LogitechMouse {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let (device, now) = self.find(port)?;
        Ok(Mouse {
            now: Some(now),
            rate: device.rate()?,
            model: device.onboard()?.map(u16::from),
            name: device.name()?,
            ..Mouse::default()
        }
        .into_data())
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        onboard_edits(old, new)?;
        Ok(vec![new.to_vec()])
    }

    fn send(&self, port: &dyn Port, target: &[u8]) -> Result<(), String> {
        let (onboard, edits) = onboard_edits(&self.read(port)?, target)?;
        let (device, _) = self.find(port)?;
        let dpi = edits.now.map(|dpi| device.dpi_command(dpi));
        let rate = edits.rate.map(|rate| device.rate_command(rate));
        // オンの間はほかの変更を断られるので、オフにするのは最初、オンにするのは最後
        let switch = onboard.map(|mode| device.onboard_command(mode));
        let (first, last) = if onboard == Some(ONBOARD_OFF.into()) {
            (switch, None)
        } else {
            (None, switch)
        };
        let commands = first.into_iter().chain(dpi).chain(rate).chain(last);
        device.write_all(commands.collect())
    }
}

/// G600。ほかの機種とは違う、古い方式。
///
/// 「Feature」の口を読むだけで、機器には何も送らない。
pub struct LogitechG600;

impl Reader for LogitechG600 {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let now = port.receive_feature_from(0xF0, 4)?;
        let wrong = || "マウスの返事が、思っていた形と違いました".to_owned();
        let state = *now.get(1).ok_or_else(wrong)?;
        let (selected, profile) = (state >> 1 & 3, state >> 4);
        // 3つあるプロファイルのうち、使用中のもの
        let id = [0xF3, 0xF4, 0xF5]
            .get(usize::from(profile))
            .ok_or_else(wrong)?;
        let r = port.receive_feature_from(*id, 154)?;
        if r.len() < 154 || r[0] != *id {
            return Err(wrong());
        }
        // 0の段階は使わない
        let levels: Vec<_> = r[14..18].iter().map(|d| u16::from(*d) * 50).collect();
        let used = |i: usize| levels[i] != 0;
        let before = (0..usize::from(selected)).filter(|i| used(*i)).count();
        Ok(Mouse {
            selected: used(selected.into()).then_some(before as u8),
            levels: levels
                .iter()
                .filter(|d| **d != 0)
                .map(|d| (*d, *d))
                .collect(),
            rate: Some(1000 / (u16::from(r[11]) + 1)),
            ..Mouse::default()
        }
        .into_data())
    }
}

/// キーボードの並び。順に、レートと明るさ（％）
pub struct LogitechKeyboard;

/// 明るさの最大。0から最大までの数で表す
fn max_brightness(device: &Device, feature: Feature) -> Result<Option<u16>, String> {
    let info = device.ask(feature, 0, 0)?;
    Ok(info.map(|r| u16::from_be_bytes([r[0], r[1]])))
}

impl Driver for LogitechKeyboard {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        let device = Device {
            port,
            number: DIRECT,
        };
        let rate = device.rate()?;
        let brightness = match device.feature(BRIGHTNESS)? {
            Some(feature) => {
                let max = max_brightness(&device, feature)?;
                let now = device.ask(feature, 1, 0)?;
                max.zip(now).and_then(|(max, now)| {
                    let (max, now) = (
                        u32::from(max),
                        u32::from(u16::from_be_bytes([now[0], now[1]])),
                    );
                    let percent = (now * 100 + max / 2).checked_div(max)?;
                    u16::try_from(percent).ok()
                })
            }
            None => None,
        };
        if rate.is_none() && brightness.is_none() {
            return Err(no_answer(false));
        }
        let mut data = vec![0; 4];
        mouse::put(&mut data, 0, rate);
        mouse::put(&mut data, 2, brightness);
        Ok(data)
    }

    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        mouse::keyboard_edits(old, new)?;
        Ok(vec![new.to_vec()])
    }

    fn send(&self, port: &dyn Port, target: &[u8]) -> Result<(), String> {
        let (rate, percent) = mouse::keyboard_edits(&self.read(port)?, target)?;
        let device = Device {
            port,
            number: DIRECT,
        };
        let brightness = percent.map(|percent| {
            let missing = "明るさを変える機能がありません";
            let feature = device.feature(BRIGHTNESS)?.ok_or(missing)?;
            let max = max_brightness(&device, feature)?.ok_or(missing)?;
            let value = (u32::from(max) * u32::from(percent) + 50) / 100;
            Ok((feature, 2, (value as u16).to_be_bytes().to_vec()))
        });
        let rate = rate.map(|rate| device.rate_command(rate));
        device.write_all(brightness.into_iter().chain(rate).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::link::fake::FakePort;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// `number` 番の本体が、`features` の機能を持つ偽の機器。機能の場所は並びの順に1から
    fn device(number: u8, features: &'static [u16]) -> FakePort {
        FakePort::new(move |sent| {
            assert_eq!((sent.len(), sent[0]), (SIZE, LONG));
            let mut reply = sent.to_vec();
            if sent[1] != number {
                // 何もつながっていない番号には、受信機がエラーを返す
                return vec![vec![0x10, sent[1], 0x8F, sent[2], sent[3], 8, 0]];
            }
            let args = &sent[4..6];
            let function = sent[3] >> 4;
            let body: Vec<u8> = if sent[2] == 0 {
                let code = u16::from_be_bytes([args[0], args[1]]);
                let found = features.iter().position(|f| *f == code);
                vec![found.map_or(0, |i| i as u8 + 1)]
            } else {
                match (features[usize::from(sent[2]) - 1], function) {
                    (NAME, 0) => vec![19],
                    (NAME, 1) => {
                        let name = b"PRO X 2 SUPERSTRIKE";
                        name[args[0].into()..].iter().take(16).copied().collect()
                    }
                    (NEW_DPI, 5) => vec![0, 3, 0x20, 3, 0x20, 6, 0x40, 3, 0x20],
                    (DPI, 2) => vec![0, 3, 0x20],
                    (NEW_RATE, 2) => vec![if args[0] == 1 { 6 } else { 3 }],
                    (RATE, 0) => vec![0b1000_1011],
                    (RATE, 1) => vec![2],
                    // 400から25600まで、50刻み
                    (DPI, 1) => vec![0, 1, 0x90, 0xE0, 50, 0x64, 0],
                    (BRIGHTNESS, 0) => vec![0, 200],
                    (BRIGHTNESS, 1) => vec![0, 100],
                    other => panic!("許可していない命令：{other:?}"),
                }
            };
            reply[4..].fill(0);
            reply[4..4 + body.len()].copy_from_slice(&body);
            vec![reply]
        })
    }

    #[test]
    fn finds_the_mouse_behind_a_receiver() {
        let port = device(2, &[NAME, NEW_DPI, NEW_RATE]);
        let expected = Mouse {
            rate: Some(8000),
            now: Some((800, 1600)),
            name: "PRO X 2 SUPERSTRIKE".to_owned(),
            ..Mouse::default()
        };
        let data = LogitechMouse { receiver: true }.read(&port);
        assert_eq!(data.unwrap(), expected.into_data());
    }

    #[test]
    fn reads_older_mice() {
        let port = device(DIRECT, &[DPI, RATE]);
        let expected = Mouse {
            rate: Some(500),
            now: Some((800, 800)),
            ..Mouse::default()
        };
        let data = LogitechMouse { receiver: false }.read(&port);
        assert_eq!(data.unwrap(), expected.into_data());
    }

    /// 断られたのか、返事がないのか、途中まで書いたのかを区別して伝えること
    #[test]
    fn refused_changes_are_explained() {
        let target = |now, rate| {
            Mouse {
                now: Some((now, now)),
                rate: Some(rate),
                ..Mouse::default()
            }
            .into_data()
        };
        // 1番目の機能がDPI、2番目がレート
        let send = |target: &[u8], on_write: fn(&[u8]) -> Vec<Vec<u8>>| {
            let inner = device(1, &[DPI, RATE]);
            let port = FakePort::new(move |sent| {
                if matches!((sent[2], sent[3] >> 4), (1, 3) | (2, 2)) {
                    return on_write(sent);
                }
                inner.send(sent).unwrap();
                inner.receive(Duration::ZERO).unwrap().into_iter().collect()
            });
            LogitechMouse { receiver: true }.send(&port, target)
        };
        fn refuse(sent: &[u8]) -> Vec<Vec<u8>> {
            let mut reply = vec![0; SIZE];
            reply[..6].copy_from_slice(&[LONG, sent[1], 0xFF, sent[2], sent[3], 9]);
            vec![reply]
        }
        fn accept_dpi(sent: &[u8]) -> Vec<Vec<u8>> {
            if sent[2] == 1 {
                vec![sent.to_vec()]
            } else {
                refuse(sent)
            }
        }

        let error = send(&target(800, 1000), refuse).unwrap_err();
        assert!(error.contains("断りました（番号 9）") && link::is_not_written(&error));
        // DPIは変わったあとなので、「書き込んでいない」とは言わない
        let error = send(&target(400, 1000), accept_dpi).unwrap_err();
        assert!(error.contains("断りました") && !link::is_not_written(&error));
        let error = send(&target(800, 1000), |_| Vec::new()).unwrap_err();
        assert!(error.contains("返事がありません") && !link::is_not_written(&error));
        send(&target(400, 1000), |sent| vec![sent.to_vec()]).unwrap();
    }

    /// 本体に保存した設定で動いている間は、変更を断る機種。書き込みの命令を順に残す
    fn onboard_mouse(mode: u8) -> (FakePort, Rc<RefCell<Vec<Vec<u8>>>>) {
        let inner = device(1, &[DPI, RATE, ONBOARD]);
        let writes = Rc::new(RefCell::new(Vec::new()));
        let log = writes.clone();
        let mut mode = mode;
        let port = FakePort::new(move |sent| {
            let mut reply = sent.to_vec();
            match (sent[2], sent[3] >> 4) {
                (3, 2) => reply[4] = mode,
                (3, 1) => {
                    log.borrow_mut().push(sent[2..].to_vec());
                    mode = sent[4];
                }
                (3, _) => panic!("保存した中身に触る命令は送らないこと"),
                (1, 3) | (2, 2) => {
                    log.borrow_mut().push(sent[2..].to_vec());
                    if mode == ONBOARD_ON {
                        reply[2..6].copy_from_slice(&[0xFF, sent[2], sent[3], 9]);
                    }
                }
                _ => {
                    inner.send(sent).unwrap();
                    return inner.receive(Duration::ZERO).unwrap().into_iter().collect();
                }
            }
            vec![reply]
        });
        (port, writes)
    }

    fn with_mode(mode: u8, rate: u16) -> Vec<u8> {
        Mouse {
            now: Some((800, 800)),
            rate: Some(rate),
            model: Some(mode.into()),
            ..Mouse::default()
        }
        .into_data()
    }

    #[test]
    fn onboard_memory_can_be_switched() {
        let driver = LogitechMouse { receiver: true };
        let sent = |from, target: &[u8]| {
            let (port, writes) = onboard_mouse(from);
            assert_eq!(driver.read(&port).unwrap(), with_mode(from, 500));
            driver.send(&port, target).unwrap();
            let writes = writes.borrow().clone();
            let places = writes.iter().map(|w| (w[0], w[1] >> 4, w[2]));
            places.collect::<Vec<_>>()
        };
        assert_eq!(sent(ONBOARD_ON, &with_mode(ONBOARD_OFF, 500)), [(3, 1, 2)]);
        // オフにしてから変える。オンにするときは、変えてから
        assert_eq!(
            sent(ONBOARD_ON, &with_mode(ONBOARD_OFF, 1000)),
            [(3, 1, 2), (2, 2, 1)]
        );
        assert_eq!(
            sent(ONBOARD_OFF, &with_mode(ONBOARD_ON, 1000)),
            [(2, 2, 1), (3, 1, 1)]
        );
    }

    #[test]
    fn refusal_mentions_onboard_memory_only_when_it_is_on() {
        let driver = LogitechMouse { receiver: true };
        let (port, writes) = onboard_mouse(ONBOARD_ON);
        let error = driver
            .send(&port, &with_mode(ONBOARD_ON, 1000))
            .unwrap_err();
        assert!(error.contains("オンボードメモリー") && link::is_not_written(&error));
        assert_eq!(writes.borrow().len(), 1, "勝手に切り替えないこと");
    }

    /// 切り替え以外の、本体に保存した中身を変える命令は、どうやっても送れないこと
    #[test]
    fn saved_profiles_cannot_be_touched() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        let device = Device {
            port: &port,
            number: 1,
        };
        let feature = Feature {
            code: ONBOARD,
            index: 3,
        };
        for function in 0..16 {
            if function != 1 {
                assert!(device.write(feature, function, &[ONBOARD_OFF]).is_err());
            }
            if function != 2 {
                assert!(device.ask(feature, function, 0).is_err());
            }
        }
        for args in [&[][..], &[0], &[3], &[0xFF], &[1, 0], &[2, 1]] {
            assert!(device.write(feature, 1, args).is_err());
        }
        // 読めなかったときや、知らない値には切り替えない
        let known = with_mode(ONBOARD_ON, 500);
        let mut unread = known.clone();
        mouse::set_model(&mut unread, None);
        for (old, new) in [
            (&unread, &known),
            (&known, &unread),
            (&known, &with_mode(3, 500)),
        ] {
            assert!(onboard_edits(old, new).is_err());
        }
    }

    #[test]
    fn missing_mouse_is_explained() {
        // 受信機に、キーボードだけがつながっている
        let port = device(1, &[NAME, NEW_RATE]);
        let error = LogitechMouse { receiver: true }.read(&port);
        assert_eq!(error.unwrap_err(), link::NOT_CONNECTED);
        let silent = FakePort::new(|_| Vec::new());
        let error = LogitechMouse { receiver: false }.read(&silent);
        assert!(error.unwrap_err().contains("G HUB"));
        assert!(LogitechKeyboard.read(&silent).is_err());
    }

    #[test]
    fn reads_keyboards() {
        let port = device(DIRECT, &[NEW_RATE, BRIGHTNESS]);
        assert_eq!(LogitechKeyboard.read(&port).unwrap(), [0xE8, 3, 50, 0]);
        let port = device(DIRECT, &[NEW_RATE]);
        assert_eq!(LogitechKeyboard.read(&port).unwrap(), [0xE8, 3, 255, 255]);
    }

    #[test]
    fn reads_the_g600_without_sending() {
        let device = |state: u8| {
            FakePort::new(move |asked| {
                let mut reply = vec![asked[0], state, 0, 0];
                if asked != [0xF0] {
                    assert_eq!(asked, [0xF4]);
                    reply.resize(154, 0);
                    reply[11..18].copy_from_slice(&[1, 0, 1, 8, 0, 16, 164]);
                }
                vec![reply]
            })
        };
        // 2番目のプロファイルの、3番目の段階。2番目の段階は使わない
        let port = device(0x14);
        let expected = Mouse {
            selected: Some(1),
            levels: vec![(400, 400), (800, 800), (8200, 8200)],
            rate: Some(500),
            ..Mouse::default()
        };
        assert_eq!(
            Reader::read(&LogitechG600, &port).unwrap(),
            expected.into_data()
        );
        assert!(port.sent.borrow().is_empty());
        assert!(Reader::read(&LogitechG600, &device(0x30)).is_err());
        assert!(Reader::read(&LogitechG600, &FakePort::new(|_| Vec::new())).is_err());
    }

    /// 設定を変える命令は送れないこと
    #[test]
    fn other_commands_are_refused() {
        let port = FakePort::new(|_| panic!("送らないこと"));
        let device = Device {
            port: &port,
            number: 1,
        };
        for (code, function) in [
            (DPI, 3),
            (NEW_DPI, 6),
            (RATE, 2),
            (NEW_RATE, 3),
            (BRIGHTNESS, 2),
            (NAME, 2),
            (0x8100, 1),
            (0x00C2, 0),
        ] {
            assert!(device.ask(Feature { code, index: 1 }, function, 0).is_err());
        }
    }
}
