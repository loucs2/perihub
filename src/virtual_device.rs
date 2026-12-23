//! テスト専用。書き込まれた内容を覚える、偽の機器。
//!
//! 仮想のUSB機器は作らず、テストの中だけで動く。返事の並びは、各機種の資料に合わせてある。
//! 知らない命令や、決めた場所の外への書き込みが届いたら、その場でテストを失敗させる。

use std::cell::RefCell;
use std::rc::Rc;

use crate::definition::{Brightness, Definition, Details, DpiFormat, Protocol};
use crate::link::fake::FakePort;
use crate::scyrox_dongle as base;

pub type Memory = Rc<RefCell<Vec<u8>>>;
type Reply = Vec<Vec<u8>>;
type Device = (Vec<u8>, Box<dyn Fn(&mut Vec<u8>, &[u8]) -> Reply>);

/// 機器の壊れ方
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    None,
    /// 成功の返事をするが、何も変わらない
    Ignores,
    /// 1つ目の変更のあと、返事をしなくなる
    Stops,
}

/// 段階ごとのDPIの、最初の値
const DPI: [u16; 4] = [400, 800, 1600, 3200];

/// 機種に合わせた偽の機器につなぐ。書き込めない機種では `None`。
/// `variant` は、同じ機種の中での種類の違い（0か1）
pub fn connect(
    definition: &Definition,
    variant: usize,
    fault: Fault,
) -> Option<(FakePort, Memory)> {
    let connection = definition.connection.as_ref()?;
    let details = connection.details.clone();
    let (memory, answer) = match connection.protocol {
        Protocol::CompxScyrox
        | Protocol::CompxHitscan
        | Protocol::CompxVgn
        | Protocol::CompxPulsar
        | Protocol::CompxGwolves
        | Protocol::CompxAtk => compx(connection.protocol, &details, variant),
        Protocol::Aurora
        | Protocol::WlmouseAurora
        | Protocol::GwolvesXvi
        | Protocol::LamzuAurora => aurora(connection.protocol, &details),
        Protocol::StoriaMercury => storia(),
        Protocol::Vaxee => vaxee(),
        Protocol::PulsarXs1 => pulsar_xs1(),
        Protocol::RazerMouse | Protocol::RazerKeyboard => razer(details),
        Protocol::Asus => asus(details),
        Protocol::HyperxHaste => haste(),
        Protocol::HyperxHaste2 => haste_2(),
        Protocol::Glorious => glorious(variant),
        Protocol::LogitechMouse => logitech(variant, false, details.receiver),
        Protocol::LogitechKeyboard => logitech(variant, true, false),
        Protocol::CorsairMouse => corsair(),
        Protocol::AtkKeyboard | Protocol::Mad68 => atk_keyboard(),
        _ => return None,
    };
    let memory = Rc::new(RefCell::new(memory));
    let shared = memory.clone();
    let mut stopped = false;
    let port = FakePort::new(move |sent| {
        if stopped {
            return Vec::new();
        }
        let mut memory = shared.borrow_mut();
        let before = memory.clone();
        let reply = answer(&mut memory, sent);
        if *memory != before {
            match fault {
                Fault::None => {}
                Fault::Ignores => *memory = before,
                Fault::Stops => {
                    stopped = true;
                    return Vec::new();
                }
            }
        }
        reply
    });
    Some((port, memory))
}

fn put(memory: &mut [u8], at: usize, bytes: &[u8]) {
    memory[at..at + bytes.len()].copy_from_slice(bytes);
}

fn unknown(sent: &[u8]) -> ! {
    panic!("許可していない命令：{sent:?}")
}

/// `from` より後ろが、すべて0であること
fn assert_empty(sent: &[u8], from: usize) {
    assert!(sent[from..].iter().all(|b| *b == 0), "{sent:?}");
}

fn compx(protocol: Protocol, details: &Details, variant: usize) -> Device {
    let models: Vec<u16> = if details.writable_models.is_empty() {
        let all = details.models.iter().flat_map(|m| m.numbers.clone());
        // A9 Ultimateは、書き込めない機種
        all.filter(|m| *m != 0x0103).collect()
    } else {
        details.writable_models.clone()
    };
    let atk = if variant == 0 {
        models.first()
    } else {
        models.last()
    };
    let atk = atk.copied().unwrap_or(0);
    let format = match protocol {
        Protocol::CompxScyrox if variant == 0 => DpiFormat::Step50,
        Protocol::CompxScyrox => DpiFormat::Step1,
        Protocol::CompxAtk if atk != 0 => {
            let found = details.models.iter().find(|m| m.numbers.contains(&atk));
            found.unwrap().dpi
        }
        _ => details.dpi,
    };
    let info = match protocol {
        Protocol::CompxScyrox => [base::SCYROX, if variant == 0 { 1 } else { 7 }],
        _ => [0, 1],
    };
    let (start, size) = if format == DpiFormat::Step1 {
        (6912, 6)
    } else {
        (12, 4)
    };
    let mut memory = vec![0; 7000];
    // 1000 Hz、4段階、2番目。それぞれの次は、合わせて85になる確認用の数
    put(&mut memory, 0, &[1, 84, 4, 81, 1, 84]);
    // 触ってはいけない場所に、印を入れておく
    memory[6..12].fill(0x5A);
    memory[60..200].fill(0x5A);
    for (i, dpi) in DPI.into_iter().enumerate() {
        let bytes = if format == DpiFormat::Step10 {
            let [low, high] = (dpi / 10 - 1).to_le_bytes();
            let bytes = [low, low, high << 2 | high << 6];
            let sum = bytes.iter().fold(0_u8, |sum, b| sum.wrapping_add(*b));
            [&bytes[..], &[85_u8.wrapping_sub(sum)]].concat()
        } else {
            base::encode_dpi(dpi, format == DpiFormat::Step1)
        };
        put(&mut memory, start + i * size, &bytes);
    }
    let answer = move |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0]), (17, 8));
        assert_eq!(sent[16], base::complement(&sent[..16]));
        let mut reply = sent.to_vec();
        let at = usize::from(u16::from_be_bytes([sent[3], sent[4]]));
        let len = usize::from(sent[5]);
        match sent[1] {
            1 => put(&mut reply, 10, &info),
            3 => reply[6] = 1,
            8 => put(&mut reply, 6, &memory[at..at + len]),
            16 => {
                reply[5] = 2;
                put(&mut reply, 6, &atk.to_be_bytes());
            }
            7 => {
                assert!(at + len <= 10 || at >= start && at + len <= start + 8 * size);
                put(memory, at, &sent[6..6 + len]);
                for pair in memory[..6].as_chunks::<2>().0 {
                    assert_eq!(pair[0].wrapping_add(pair[1]), 85, "{sent:?}");
                }
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    (memory, Box::new(answer))
}

fn aurora(protocol: Protocol, details: &Details) -> Device {
    let gwolves = matches!(protocol, Protocol::GwolvesXvi);
    let receiver = details.receiver;
    // 順に、レート、使用中の段階、段階の数、段階ごとのDPI（使わない段階にも値がある）
    let mut memory = vec![1, 2, 4];
    for dpi in DPI.into_iter().chain([6400, 12_800, 25_600]) {
        memory.extend([dpi.to_be_bytes(), dpi.to_be_bytes()].concat());
    }
    let answer = move |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0]), (65, 0));
        let body = &sent[1..];
        let mut reply = body.to_vec();
        reply[0] = 0xA1;
        match body[..6] {
            [0, 2, 130, _, 0, 0] if gwolves => {
                // ケーブルでは、1000 Hzが64と届く
                reply[4] = match memory[0] {
                    1 if !receiver => 64,
                    code => code,
                };
            }
            [0, 2, 2, r, code, 0] if gwolves => {
                assert_eq!(r, u8::from(receiver));
                memory[0] = code;
            }
            [0, 0, 0, 16, 0, 129] => {}
            [0, 0, 1, 6, 0, 139] => put(&mut reply, 8, &[0x37, 0xB0, 0, 9]),
            [0, 0, 2, 1, 0, 133] => reply[6] = 1,
            [0, 0, 2, 1, 1, 143] => reply[6] = 2,
            [0, 0, 2, 2, 1, 128] => reply[7] = memory[0],
            [0, 0, 2, 2, 1, 130] => reply[7] = memory[1],
            [0, 0, 2, _, 1, 129] => put(&mut reply, 7, &memory[2..31]),
            [0, 0, 2, 2, 1, 0] if !gwolves => {
                assert_eq!(body[6], 1);
                memory[0] = body[7];
            }
            [0, 0, 2, 2, 1, 2] if !gwolves => {
                assert_eq!(body[6], 1);
                memory[1] = body[7];
            }
            [0, 0, 2, len, 1, 1] => {
                let end = 6 + usize::from(len);
                assert_eq!(body[6], 1);
                assert_empty(body, end);
                put(memory, 2, &body[7..end]);
            }
            _ => unknown(sent),
        }
        vec![[&[0][..], &reply].concat()]
    };
    (memory, Box::new(answer))
}

/// キー1つ分は、モードと、深さ、押す距離、戻す距離（目盛りの数）
fn storia() -> Device {
    const KEY: usize = 7;
    let mut memory = vec![1];
    for code in 0..22 * 6 {
        let wasd = [46, 68, 69, 70].contains(&code);
        memory.push(if wasd { 13 } else { 0 });
        let depth = if wasd { 5 } else { 20_u16 };
        for value in [depth, 3, if wasd { 2 } else { 3 }] {
            memory.extend(value.to_be_bytes());
        }
    }
    let answer = |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0]), (64, 1));
        let body = &sent[1..];
        let mut reply = vec![0; 63];
        reply[0] = body[0];
        reply[5] = body[5];
        match (body[0], body[4], body[5]) {
            (13, 0, 0) => {
                let text = b"a,b,c,d,KG648UHERGB,V1_13_15\0";
                reply[4] = text.len() as u8;
                put(&mut reply, 5, text);
            }
            (1, 0, 0) => reply[17] = 8,
            (33, 24, 4) => put(&mut reply, 6, &[40, 10, 0, 0, 1]),
            (33, 1, 9) => reply[6] = memory[0],
            (33, 0, 9) => {
                assert_eq!(body[6], 1);
                memory[0] = body[7];
            }
            (33, 24, 5) => {
                let code = usize::from(body[6]) * 22 + usize::from(body[7]);
                let key = &memory[1 + code * KEY..][..KEY];
                reply[6] = key[0];
                let values = [
                    (7, key[2]),
                    (9, key[4]),
                    (10, key[6]),
                    (11, key[1]),
                    (13, key[3]),
                    (14, key[5]),
                ];
                for (at, value) in values {
                    reply[at] = value;
                }
            }
            (33, 24, 0 | 12 | 13) => {
                assert_empty(body, 36);
                for code in 0..22 * 6 {
                    if body[6 + code % 22] >> (code / 22) & 1 == 0 {
                        continue;
                    }
                    let key = [
                        body[5], body[32], body[28], body[34], body[30], body[35], body[31],
                    ];
                    put(memory, 1 + code * KEY, &key);
                }
            }
            _ => unknown(sent),
        }
        vec![[&[1][..], &reply].concat()]
    };
    (memory, Box::new(answer))
}

/// 順に、使用中の段階、レート、段階ごとのDPI
fn vaxee() -> Device {
    let mut memory = vec![2, 2];
    memory.extend(DPI.into_iter().flat_map(u16::to_le_bytes));
    let answer = |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), &sent[..2]), (64, &[14, 0xA5][..]));
        let mut reply = sent.to_vec();
        let at = 2 * usize::from(sent[5]);
        match (sent[2], sent[3], sent[4]) {
            (2, 1, 1) => reply[5] = memory[0],
            (7, 1, 1) => reply[5] = memory[1],
            (10, 1, 2) => reply[5] = 1,
            (4, 1, 3) => put(&mut reply, 6, &memory[at..at + 2]),
            (2, 2, 1) => memory[0] = sent[5],
            (7, 2, 1) => memory[1] = sent[5],
            (4, 2, 3) => put(memory, at, &sent[6..8]),
            _ => unknown(sent),
        }
        vec![reply]
    };
    (memory, Box::new(answer))
}

fn pulsar_xs1() -> Device {
    let answer = |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0], sent[1]), (65, 0, 0));
        let sum: u16 = sent[2..63].iter().map(|b| u16::from(*b)).sum();
        assert_eq!(sent[63..], sum.to_le_bytes());
        let mut reply = sent.to_vec();
        match sent[2..5] {
            [5, 130, 5] => put(&mut reply, 8, memory),
            [8, 133, 3] => reply[8] = 30,
            [5, 2, 5] => {
                assert_eq!(sent[7], 1);
                *memory = sent[8..12].to_vec();
                // 書き込みには返事をしない
                return Vec::new();
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    (vec![0x20, 3, 0x20, 3], Box::new(answer))
}

/// 順に、レート、明るさ、今のDPI、段階の表
fn razer(details: Details) -> Device {
    const NOW: usize = 2;
    const TABLE: usize = 6;
    let mut memory = vec![if details.fast_rate { 8 } else { 1 }, 128, 3, 0x20, 3, 0x20];
    // 段階の番号は、機種によって0からだったり1からだったりする
    memory.extend([1, 2, 4]);
    for (i, dpi) in DPI.into_iter().enumerate() {
        let [high, low] = dpi.to_be_bytes();
        memory.extend([i as u8 + 1, high, low, high, low, 0, 0]);
    }
    memory.resize(TABLE + 38, 0);
    let answer = move |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0], sent[1]), (91, 0, 0));
        let check = sent[3..89].iter().fold(0, |sum, b| sum ^ b);
        assert_eq!((sent[89], sent[90]), (check, 0));
        let args = &sent[9..89];
        let mut reply = sent.to_vec();
        reply[1] = 2;
        let led = match details.brightness {
            Brightness::Old | Brightness::Standard => [1, 5],
            Brightness::Keypad => [1, 0],
            Brightness::Profile => [3, 5],
        };
        let old = details.brightness == Brightness::Old;
        match [sent[7], sent[8]] {
            [0, 133] if !details.fast_rate => reply[9] = memory[0],
            [0, 192] if details.fast_rate => reply[10] = memory[0],
            [0, 5] if !details.fast_rate => memory[0] = args[0],
            [0, 0x40] if details.fast_rate => {
                assert_eq!(args[0], 0);
                memory[0] = args[1];
            }
            [5, 132] => reply[9] = 3,
            [15, 132] | [3, 131] => {
                assert_eq!((args[..2] == led, sent[7] == 3), (true, old));
                reply[11] = memory[1];
            }
            [15, 4] | [3, 3] => {
                assert_eq!((args[..2] == led, sent[7] == 3), (true, old));
                memory[1] = args[2];
            }
            [4, 133] => put(&mut reply, 10, &memory[NOW..NOW + 4]),
            [4, 5] => {
                assert!(details.no_levels && args[0] == 1);
                put(memory, NOW, &args[1..5]);
            }
            [4, 134] if !details.no_levels => put(&mut reply, 9, &memory[TABLE..TABLE + 38]),
            [4, 6] if !details.no_levels => {
                assert_eq!((args[0], args[2]), (1, 4));
                put(memory, TABLE, &args[..38]);
                // 使用中の段階が、そのまま今のDPIになる
                let row = 3 + (usize::from(args[1]) - 1) * 7;
                assert_eq!(args[row], args[1]);
                put(memory, NOW, &args[row + 1..row + 5]);
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    (memory, Box::new(answer))
}

/// 順に、保存していない印、使用中の段階、レート、段階ごとのDPI（横と縦）、ランプの色
fn asus(details: Details) -> Device {
    let count = details.levels.unwrap();
    let step = details.dpi_step.unwrap();
    let mut memory = vec![0, 2, 3];
    for dpi in &DPI[..count] {
        let raw = (dpi / step - 1).to_le_bytes();
        memory.extend([raw, raw].concat());
    }
    let colors = memory.len();
    memory.extend((1..=3 * count).map(|i| i as u8));
    let answer = move |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0]), (65, 0));
        let mut reply = sent[1..].to_vec();
        let level = |i: usize| 3 + i * 4;
        match [sent[1], sent[2], sent[3]] {
            [0x12, 0, 0] => reply[11] = memory[1],
            [0x12, 4, 0] => {
                for i in 0..count {
                    put(&mut reply, 4 + i * 2, &memory[level(i)..level(i) + 2]);
                }
                reply[4 + count * 2] = memory[2];
            }
            [0x12, 4, 2] if details.split_dpi => put(&mut reply, 4, &memory[3..colors]),
            [0x12, 4, 3] if details.dpi_colors => put(&mut reply, 4, &memory[colors..]),
            [0x50, 3, 0] => memory[0] = 0,
            [0x51, 0x31, item] => {
                let item = usize::from(item);
                assert_eq!(sent[4], 0);
                memory[0] = 1;
                if item < count {
                    let raw = [sent[5], sent[6]];
                    put(memory, level(item), &[raw, raw].concat());
                    if details.dpi_colors {
                        put(memory, colors + item * 3, &sent[7..10]);
                    } else {
                        assert_empty(sent, 7);
                    }
                } else if item == count {
                    memory[2] = sent[5];
                } else {
                    assert!(item == 9 && !details.fixed_selected);
                    memory[1] = sent[5];
                }
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    (memory, Box::new(answer))
}

/// 順に、保存していない印、使用中の段階、使う段階、段階ごとのDPI
fn haste() -> Device {
    // 3番目を使わない
    let mut memory = vec![0, 1, 0b11011];
    for dpi in [400, 800, 9900, 1600, 3200_u16] {
        memory.extend((dpi / 100).to_le_bytes());
    }
    let answer = |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0]), (65, 0));
        match sent[1..5] {
            [0x53, 0, 0, 0] => {
                let mut reply = vec![0; 64];
                reply[0] = 0x53;
                put(&mut reply, 4, &memory[1..3]);
                put(&mut reply, 12, &memory[3..]);
                return vec![reply];
            }
            [0xD3, 2, slot, 2] => {
                memory[0] = 1;
                put(memory, 3 + usize::from(slot) * 2, &sent[5..7]);
            }
            [0xD3, 0, 0, 1] => {
                memory[0] = 1;
                memory[1] = sent[5];
            }
            [0xDE, 3, 0, 0] => memory[0] = 0,
            _ => unknown(sent),
        }
        Vec::new()
    };
    (memory, Box::new(answer))
}

/// 順に、レート、使う段階、使用中の段階、段階ごとのDPIと色
fn haste_2() -> Device {
    let mut memory = vec![8, 0b1111, 1];
    for dpi in DPI.into_iter().chain([6400]) {
        memory.extend((dpi / 50 - 1).to_le_bytes());
        memory.extend([1, 2, 3]);
    }
    let answer = |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!(sent.len(), 64);
        let mut reply = vec![0; 64];
        match sent[..4] {
            [0x52, 1, 0, 0] => put(&mut reply, 0, &[0x53, 1, 1]),
            [0x32, 2, 0, 0] => {
                put(&mut reply, 0, &[0x33, 2]);
                put(&mut reply, 2, memory);
            }
            [0x32, 1, 1, 0] => {
                assert_empty(sent, 4 + memory.len());
                *memory = sent[4..4 + memory.len()].to_vec();
                put(&mut reply, 0, &[0xFF, 1]);
                put(&mut reply, 14, &[0x33, 1, 0]);
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    (memory, Box::new(answer))
}

/// 設定の並びを、そのまま覚える。`variant` が1なら、横と縦を別々に持つ新しい版
fn glorious(variant: usize) -> Device {
    let split = variant == 1;
    let id = if split { 6 } else { 4 };
    let mut memory = vec![0x77; 131];
    put(&mut memory, 0, &[id, 0x11, 0, 0, 0, 0, 0, 0, 0, 6]);
    // 1000 Hz、使用中は2番目、下の4段階だけを使う
    let flags = if split { 0x84 } else { 0x04 };
    put(&mut memory, 10, &[flags, 0x24, 0b1111_0000]);
    for (i, dpi) in DPI.into_iter().enumerate() {
        let raw = (dpi / 100 - 1) as u8;
        if split {
            memory[13 + i * 2..15 + i * 2].fill(raw);
        } else {
            memory[13 + i] = raw;
        }
    }
    let answer = move |memory: &mut Vec<u8>, sent: &[u8]| {
        if *sent == [5, 0x11, 0, 0, 0, 0] {
            return Vec::new();
        }
        if let [wanted] = sent {
            return if *wanted == id {
                vec![memory.clone()]
            } else {
                Vec::new()
            };
        }
        assert_eq!((sent.len(), &sent[..2]), (520, &[id, 0x11][..]));
        assert_eq!(usize::from(sent[3]), memory.len() - 8);
        assert_empty(sent, memory.len());
        // 書き込みの印のほかを覚える
        *memory = sent[..memory.len()].to_vec();
        memory[3] = 0;
        Vec::new()
    };
    (memory, Box::new(answer))
}

/// 順に、レートの番号、明るさ、今のDPI、オンボードメモリーの状態。
/// `variant` が1なら、新しい形の機能を持つ機種
fn logitech(variant: usize, keyboard: bool, receiver: bool) -> Device {
    let new = variant == 1;
    let answer = move |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0]), (20, 0x11));
        let mut reply = sent.to_vec();
        // 受信機では、2番目の本体がマウス
        if sent[1] != if receiver { 2 } else { 0xFF } {
            reply[2..5].copy_from_slice(&[0xFF, sent[2], sent[3]]);
            return vec![reply];
        }
        let args = &sent[4..];
        let set = |reply: &mut Vec<u8>, bytes: &[u8]| {
            reply[4..].fill(0);
            put(reply, 4, bytes);
        };
        let refused = vec![[&[0x11, sent[1], 0xFF, sent[2], sent[3], 9][..], &[0; 14]].concat()];
        match (sent[2], sent[3] >> 4) {
            // 本体に保存した設定で動いている間は、変更を断る
            (3, 6) | (4, 3) if new && !keyboard && memory[7] == 1 => return refused,
            (0, 0) => {
                let index = match (u16::from_be_bytes([args[0], args[1]]), new) {
                    (0x0005, _) => 2,
                    (0x2201, false) | (0x2202, true) if !keyboard => 3,
                    (0x8060, false) | (0x8061, true) => 4,
                    (0x8040, _) if keyboard => 5,
                    (0x8100, true) if !keyboard => 6,
                    _ => 0,
                };
                set(&mut reply, &[index]);
            }
            (2, 0) => set(&mut reply, &[4]),
            (2, 1) => set(&mut reply, b"TEST"),
            // 選べるDPIは、100から32000まで50刻み
            (3, 1) if !new => set(&mut reply, &[0, 0, 100, 0xE0, 50, 0x7D, 0, 0, 0]),
            (3, 2) if !new => set(&mut reply, &[0, memory[2], memory[3]]),
            (3, 3) if !new => put(memory, 2, &args[1..3]),
            // 縦と、持ち上げたときの設定も持つ
            (3, 1) => set(&mut reply, &[0, 0, 3]),
            (3, 2) => set(
                &mut reply,
                &[0, 0, args[2], 0, 100, 0xE0, 50, 0x7D, 0, 0, 0],
            ),
            (3, 5) => {
                let (x, y) = ([memory[2], memory[3]], [memory[4], memory[5]]);
                set(
                    &mut reply,
                    &[0, x[0], x[1], 0, 0, y[0], y[1], 0, 0, memory[6]],
                );
            }
            (3, 6) if new => put(memory, 2, &args[1..6]),
            (4, 0) if !new => set(&mut reply, &[0b1000_1011]),
            (4, 1) if !new => set(&mut reply, &[memory[0]]),
            (4, 2) if !new => memory[0] = args[0],
            (4, 1) => set(&mut reply, &[0, 0x7F]),
            (4, 2) => set(&mut reply, &[memory[0]]),
            (4, 3) => memory[0] = args[0],
            (5, 0) => set(&mut reply, &[0, 200]),
            (5, 1) => set(&mut reply, &[0, memory[1]]),
            (5, 2) => {
                assert_eq!(args[0], 0);
                memory[1] = args[1];
            }
            (6, 2) => set(&mut reply, &[memory[7]]),
            (6, 1) => {
                assert!(matches!(args[0], 1 | 2));
                assert_empty(args, 1);
                memory[7] = args[0];
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    let memory = vec![if new { 3 } else { 1 }, 100, 3, 0x20, 3, 0x20, 1, 2];
    (memory, Box::new(answer))
}

/// 順に、横のDPI、縦のDPI
fn corsair() -> Device {
    let answer = |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), &sent[..2]), (65, &[0, 8][..]));
        let mut reply = vec![0; 64];
        reply[1] = sent[2];
        let at = usize::from(sent[3]).wrapping_sub(0x21).wrapping_mul(2);
        match (sent[2], sent[3]) {
            (2, 1) => reply[3] = 4,
            (2, 3) => reply[3] = 1,
            (2, 0x12) => put(&mut reply, 3, &[0xE3, 0x1B]),
            (2, 0x21 | 0x22) => put(&mut reply, 3, &memory[at..at + 2]),
            (1, 0x21 | 0x22) => {
                assert_eq!(sent[4], 0);
                assert_empty(sent, 7);
                put(memory, at, &sent[5..7]);
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    (vec![0x20, 3, 0x20, 3], Box::new(answer))
}

/// 順に、つながり直す印、レート
fn atk_keyboard() -> Device {
    let answer = |memory: &mut Vec<u8>, sent: &[u8]| {
        assert_eq!((sent.len(), sent[0], sent[2]), (33, 0, 0x96));
        let mut reply = sent[1..].to_vec();
        match (sent[1], sent[3]) {
            (2, 0x46) => reply[3] = memory[1],
            (2, 0x26 | 0x0B | 0x03 | 0x07) => {}
            (3, 0x4E) => {
                assert_eq!(sent[4], 1);
                memory[0] = 1;
            }
            (3, 0x46) => {
                assert_empty(sent, 5);
                // 先に印を立てていないと、変わらない
                if memory[0] == 1 {
                    *memory = vec![0, sent[4]];
                }
            }
            _ => unknown(sent),
        }
        vec![reply]
    };
    (vec![0, 3], Box::new(answer))
}
