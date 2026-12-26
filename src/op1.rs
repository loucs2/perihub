//! Endgame Gear OP1 8k v2 との通信。
//!
//! 送る命令は「今の設定を返して」と「この設定を保存して」の2種類だけ。
//! 初期化やファームウェア更新の命令は、このプログラムのどこにも用意していない。
//! 保存の手順は、公式ソフト（Configuration Tool V1.04）と同じにしている。

use std::ops::Range;
use std::thread;
use std::time::Duration;

use hidapi::HidDevice;

use crate::definition::Definition;
use crate::edit;
use crate::link::{self, not_written};

/// 今の設定を返すよう求める命令。1バイト目が通信口の番号、2バイト目が命令の番号。
///
/// 注意：2バイト目が0x13だと工場出荷時に戻す命令になる。絶対に書き換えないこと。
const READ_SETTINGS: [u8; 2] = [0xA1, 0x12];
/// 設定を保存する命令。後ろに設定データ全体を付けて送る。
const WRITE_SETTINGS: [u8; 2] = [0xA0, 0x11];
/// 送るデータのうち、設定が入る範囲。残りは0で送る。
const SETTINGS_RANGE: Range<usize> = 16..131;
/// 保存が終わるまで待つ時間（公式ソフトと同じ）
const SAVE_WAIT: Duration = Duration::from_millis(300);
const COMMAND_SIZE: usize = 64;
const REPORT_SIZE: usize = 1041;
/// マウスが返事を用意するまで待つ時間
const WAIT: Duration = Duration::from_millis(80);
pub const MAX_ATTEMPTS: usize = 5;

/// DPIの段階数の位置。必ず1〜4になるので、返事が正しいかの判定に使う。
const DPI_COUNT_OFFSET: usize = 30;

/// 機器との通信口。テストでは偽物に差し替える。
trait Port {
    fn send(&self, data: &[u8]) -> Result<(), String>;
    fn receive(&self, buf: &mut [u8]) -> Result<usize, String>;
}

impl Port for HidDevice {
    fn send(&self, data: &[u8]) -> Result<(), String> {
        self.send_feature_report(data)
            .map_err(|e| format!("マウスに命令を送れませんでした（{e}）"))
    }
    fn receive(&self, buf: &mut [u8]) -> Result<usize, String> {
        self.get_feature_report(buf)
            .map_err(|e| format!("マウスの返事を受け取れませんでした（{e}）"))
    }
}

/// マウスから今の設定データを読み取る。
pub fn read(definition: &Definition) -> Result<Vec<u8>, String> {
    let (device, _) = link::open(definition)?;
    read_from(&device, definition.required_len(), WAIT)
}

/// 設定を `old` から `new` に変えて、マウス本体に保存する。
///
/// 利用者が変更内容を見て許可したときだけ呼ぶこと。
/// 成功したら、保存後に読み直したデータを返す。
pub fn write(definition: &Definition, old: &[u8], new: &[u8]) -> Result<Vec<u8>, String> {
    let device = link::open_writable(definition)?;
    write_to(&device, definition, old, new, WAIT, SAVE_WAIT)
}

fn write_to(
    port: &impl Port,
    definition: &Definition,
    old: &[u8],
    new: &[u8],
    wait: Duration,
    save_wait: Duration,
) -> Result<Vec<u8>, String> {
    if edit::changes(definition, old, new)
        .map_err(not_written)?
        .is_empty()
    {
        return Err(not_written("変更がありません".to_owned()));
    }
    // 許可を取ったときの内容と、今のマウスの設定が同じか確かめる
    let required_len = definition.required_len();
    let current = read_from(port, required_len, wait).map_err(not_written)?;
    let new = &link::rebase(definition, old, new, &current)?;
    // 公式ソフトが0で送る場所に値があれば、知らない設定を消すおそれがある
    let is_known = |i| SETTINGS_RANGE.contains(&i) && !(17..21).contains(&i);
    if current.len() < SETTINGS_RANGE.end
        || (SETTINGS_RANGE.start..current.len()).any(|i| !is_known(i) && current[i] != 0)
    {
        return Err(not_written(
            "設定データに、知らない値が入っていました".to_owned(),
        ));
    }

    let mut report = vec![0u8; REPORT_SIZE];
    report[..2].copy_from_slice(&WRITE_SETTINGS);
    report[SETTINGS_RANGE].copy_from_slice(&new[SETTINGS_RANGE]);
    let unsure = |reason: String| {
        format!(
            "{reason}。保存できたか確認できていません。設定を読み取り直して、値を確かめてください。"
        )
    };
    port.send(&report).map_err(unsure)?;
    thread::sleep(save_wait);

    // 「保存した」という返事を待つ。保存の命令は送り直さない
    let mut saved = false;
    for _ in 0..MAX_ATTEMPTS {
        let mut response = vec![0u8; REPORT_SIZE];
        response[0] = READ_SETTINGS[0];
        receive(port, &mut response).map_err(unsure)?;
        saved = response[..2] == [READ_SETTINGS[0], 1];
        if saved {
            break;
        }
        thread::sleep(wait);
    }
    if !saved {
        return Err(unsure(
            "マウスから、保存したという返事がありませんでした".to_owned(),
        ));
    }
    // 設定の前にある、返事の印だけは比べない
    let expected = |result: &[u8]| {
        let start = SETTINGS_RANGE.start.min(result.len());
        [&result[..start], &new[start..]].concat()
    };
    link::confirm(definition, &current, new, expected, || {
        read_from(port, required_len, wait)
    })
}

fn read_from(port: &impl Port, required_len: usize, wait: Duration) -> Result<Vec<u8>, String> {
    let mut command = [0u8; COMMAND_SIZE];
    command[..2].copy_from_slice(&READ_SETTINGS);

    let mut received = 0;
    for _ in 0..MAX_ATTEMPTS {
        port.send(&command)?;
        thread::sleep(wait);

        let mut response = vec![0u8; REPORT_SIZE];
        response[0] = READ_SETTINGS[0];
        received = receive(port, &mut response)?;
        response.truncate(received);
        if is_complete(&response, required_len) {
            return Ok(response);
        }
    }
    Err(format!(
        "マウスから正しい返事がありませんでした（{MAX_ATTEMPTS}回試行、最後の返事は{received}バイト）"
    ))
}

/// 返事を受け取り、先頭の番号をそろえる。
///
/// 中身は正しいのに、先頭の番号だけが0で届くことがある（実機で確認）。
/// 2バイト目が1（成功）のときだけ、いつもの番号として扱う。
fn receive(port: &impl Port, response: &mut [u8]) -> Result<usize, String> {
    let received = port.receive(response)?.min(response.len());
    if received > 2 && response[..2] == [0, 1] {
        response[0] = READ_SETTINGS[0];
        // 先頭が0のとき、hidapiは長さを1つ多く答える
        return Ok(received - 1);
    }
    Ok(received)
}

fn is_complete(response: &[u8], required_len: usize) -> bool {
    response.len() >= required_len
        && response.first() == Some(&READ_SETTINGS[0])
        && response
            .get(DPI_COUNT_OFFSET)
            .is_some_and(|n| (1..=4).contains(n))
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let mut data = vec![0u8; REPORT_SIZE];
    data[0] = 0xA1;
    data[21] = 1; // 8000 Hz
    data[22] = 0x01; // Slamclickフィルターだけオン
    data[25] = 1;
    data[27] = 1;
    data[30] = 3;
    data[51..56].copy_from_slice(&[0, 0x20, 0x03, 0x20, 0x03]); // 800
    data[56..61].copy_from_slice(&[1, 0x90, 0x01, 0x40, 0x06]); // X400 Y1600
    data[61..66].copy_from_slice(&[0, 0x80, 0x0C, 0x80, 0x0C]); // 3200
    data[66..71].copy_from_slice(&[0, 0x00, 0x19, 0x00, 0x19]); // 6400
    // 役割の種類1、役割の値5、クリック設定1
    let buttons: [[u8; 7]; 8] = [
        [0, 1, 0, 0, 0, 0, 0xF1],    // 左クリック、GX Speed
        [0, 2, 0, 0, 0, 0, 0xF0],    // 右クリック、GX Safe
        [0, 4, 0, 0, 0, 0, 8],       // 中クリック
        [0, 16, 0, 0, 0, 0, 8],      // 進む
        [2, 0x01, 0x06, 0, 0, 0, 8], // Ctrl+C
        [9, 0, 0, 0, 0, 0, 8],       // DPI切り替え
        [1, 1, 0, 0, 0, 0, 8],       // 上スクロール
        [0xFF, 0, 0, 0, 0, 0, 8],    // 無効
    ];
    data[71..127].copy_from_slice(buttons.as_flattened());
    data
}

/// 実機（バージョン1.07、ほぼ初期設定）から届いたデータの先頭131バイト。
#[cfg(test)]
#[rustfmt::skip]
pub const REAL_DATA: [u8; 131] = [
    0xA1, 0x01, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0x00, 0x04, 0x01, 0x00, 0x01, 0x03, 0x00, 0x00, 0x00, 0x01,
    0x04, 0xFF, 0xFF, 0x00, 0x01, 0x01, 0x00, 0x00, 0xFF, 0x01,
    0x02, 0xFF, 0x00, 0x00, 0x01, 0x03, 0x00, 0xFF, 0x00, 0x01,
    0x04, 0x00, 0x90, 0x01, 0x90, 0x01, 0x00, 0x20, 0x03, 0x20,
    0x03, 0x00, 0x40, 0x06, 0x40, 0x06, 0x00, 0x80, 0x0C, 0x80,
    0x0C, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x02,
    0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x04, 0x00, 0x00, 0x00,
    0x00, 0x08, 0x00, 0x10, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00,
    0x08, 0x00, 0x00, 0x00, 0x00, 0x08, 0x09, 0xF1, 0x00, 0x00,
    0x00, 0x00, 0x08, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x08,
    0x01, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x08, 0x00, 0x00, 0x01,
    0x00,
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Fake {
        sent: RefCell<Vec<Vec<u8>>>,
        responses: RefCell<Vec<Vec<u8>>>,
    }

    impl Fake {
        fn new(responses: Vec<Vec<u8>>) -> Self {
            Self {
                sent: RefCell::default(),
                responses: RefCell::new(responses),
            }
        }
    }

    impl Port for Fake {
        fn send(&self, data: &[u8]) -> Result<(), String> {
            self.sent.borrow_mut().push(data.to_vec());
            Ok(())
        }
        fn receive(&self, buf: &mut [u8]) -> Result<usize, String> {
            let mut responses = self.responses.borrow_mut();
            let r = if responses.len() > 1 {
                responses.remove(0)
            } else {
                responses[0].clone()
            };
            buf[..r.len()].copy_from_slice(&r);
            Ok(r.len())
        }
    }

    /// 実機のデータの並びを調べるための確認用。読み取りの命令だけを送る。
    /// `cargo test print_raw -- --ignored --nocapture` で実行する。
    #[test]
    #[ignore = "OP1の実機が必要"]
    fn print_raw_settings() {
        let data = read(&crate::definition::load_all()[0]).unwrap();
        println!("{}バイト", data.len());
        for (i, row) in data[..160.min(data.len())].chunks(10).enumerate() {
            let hex: Vec<_> = row.iter().map(|b| format!("{b:02X}")).collect();
            println!("{:3}: {}", i * 10, hex.join(" "));
        }
        for (i, b) in data.iter().enumerate().skip(160).filter(|(_, b)| **b != 0) {
            println!("{i}: {b:02X}");
        }
    }

    /// 送ってよいのは「A1 12」と残り全部0の64バイトだけ。
    fn assert_only_read_command(fake: &Fake) {
        for data in fake.sent.borrow().iter() {
            assert_eq!(data.len(), 64);
            assert_eq!(data[..2], [0xA1, 0x12]);
            assert!(data[2..].iter().all(|b| *b == 0));
        }
    }

    #[test]
    fn retries_until_response_is_ready() {
        let mut not_ready = sample();
        not_ready[30] = 0;
        let fake = Fake::new(vec![not_ready, sample()]);
        assert_eq!(read_from(&fake, 130, Duration::ZERO).unwrap(), sample());
        assert_eq!(fake.sent.borrow().len(), 2);
        assert_only_read_command(&fake);
    }

    /// 実機と同じ1040バイトのデータ
    fn full(data: &[u8]) -> Vec<u8> {
        let mut data = data.to_vec();
        data.resize(1040, 0);
        data
    }

    /// 実機で見つかった、先頭の番号が0で、長さが1つ多い返事
    fn without_id(data: &[u8]) -> Vec<u8> {
        let mut data = data.to_vec();
        data[0] = 0;
        data.push(0);
        data
    }

    #[test]
    fn accepts_response_without_report_id() {
        let old = full(&REAL_DATA);
        let mut new = old.clone();
        new[29] = 2;
        let fake = Fake::new(vec![without_id(&old)]);
        assert_eq!(read_from(&fake, 130, Duration::ZERO).unwrap(), old);
        assert_only_read_command(&fake);

        let ok = without_id(&[0xA1, 1, 0]);
        let fake = Fake::new(vec![without_id(&old), ok, without_id(&new)]);
        assert_eq!(try_write(&fake, &old, &new).unwrap(), new);

        // 成功の印がない返事は使わない
        let mut failed = without_id(&old);
        failed[1] = 0;
        let fake = Fake::new(vec![failed]);
        assert!(read_from(&fake, 130, Duration::ZERO).is_err());
    }

    fn try_write(fake: &Fake, old: &[u8], new: &[u8]) -> Result<Vec<u8>, String> {
        let definition = &crate::definition::load_all()[0];
        write_to(fake, definition, old, new, Duration::ZERO, Duration::ZERO)
    }

    #[test]
    fn writes_only_what_was_approved_and_reads_it_back() {
        let old = full(&REAL_DATA);
        let mut new = old.clone();
        new[29] = 2;
        let mut busy = vec![0; 64];
        busy[0] = 0xA1;
        let mut ok = busy.clone();
        ok[1] = 1;
        let fake = Fake::new(vec![old.clone(), busy, ok, new.clone()]);
        assert_eq!(try_write(&fake, &old, &new).unwrap(), new);

        let sent = fake.sent.borrow();
        let commands: Vec<_> = sent.iter().map(|d| (d[0], d[1], d.len())).collect();
        assert_eq!(
            commands,
            [(0xA1, 0x12, 64), (0xA0, 0x11, 1041), (0xA1, 0x12, 64)]
        );
        // 命令の番号と、許可された1か所のほかは、元のデータと同じ
        let report = &sent[1];
        assert!(report[2..16].iter().all(|b| *b == 0));
        for i in 16..old.len() {
            let expected = if i == 29 { 2 } else { old[i] };
            assert_eq!(report[i], expected, "{i}");
        }
        assert_eq!(report[1040], 0);
    }

    #[test]
    fn does_not_write_when_something_is_wrong() {
        let old = full(&REAL_DATA);
        let mut new = old.clone();
        new[29] = 2;
        let mut bad_value = old.clone();
        bad_value[21] = 3;
        let mut changed_since = old.clone();
        changed_since[29] = 0;
        let mut unknown_old = old.clone();
        unknown_old[200] = 1;
        let mut unknown_new = new.clone();
        unknown_new[200] = 1;
        for (current, old, new) in [
            (&old, &old, &old),
            (&old, &old, &bad_value),
            (&changed_since, &old, &new),
            (&unknown_old, &unknown_old, &unknown_new),
        ] {
            let fake = Fake::new(vec![current.clone()]);
            let error = try_write(&fake, old, new).unwrap_err();
            assert!(error.contains("書き込んでいません"), "{error}");
            assert_only_read_command(&fake);
        }
    }

    #[test]
    fn unconfirmed_write_is_reported_and_not_repeated() {
        let old = full(&REAL_DATA);
        let mut new = old.clone();
        new[29] = 2;
        let refused = vec![0xA1, 0];
        let ok = vec![0xA1, 1];
        for responses in [
            vec![old.clone(), refused],
            vec![old.clone(), ok, old.clone()],
        ] {
            let fake = Fake::new(responses);
            let error = try_write(&fake, &old, &new).unwrap_err();
            let asked = ["読み取り直して", link::DIFFERENT].map(|t| error.contains(t));
            assert!(asked.contains(&true), "{error}");
            let sent = fake.sent.borrow();
            assert_eq!(sent.iter().filter(|d| d[0] == 0xA0).count(), 1);
        }
    }

    #[test]
    fn gives_up_on_bad_responses() {
        let mut wrong_id = sample();
        wrong_id[0] = 0xA0;
        for bad in [sample()[..64].to_vec(), wrong_id, vec![0; 1041]] {
            let fake = Fake::new(vec![bad]);
            assert!(read_from(&fake, 130, Duration::ZERO).is_err());
            assert_eq!(fake.sent.borrow().len(), MAX_ATTEMPTS);
            assert_only_read_command(&fake);
        }
    }
}
