//! 機器との通信口を開き、設定を書き込むときの共通の手順をまとめた部分。
//!
//! 機種ごとの命令は、それぞれの `Driver` が決まったものだけを作る。

use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::definition::{Connection, Definition, Permission};
use crate::edit;

/// 機器との通信口。テストでは偽物に差し替える。
pub trait Port {
    /// 1バイト目は通信口の番号（report ID）
    fn send(&self, report: &[u8]) -> Result<(), String>;
    /// 時間内に届いたデータを返す。届かなければ `None`。
    fn receive(&self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
    /// 「Feature」という、別の受け渡し口に送る。1バイト目は通信口の番号
    fn send_feature(&self, report: &[u8]) -> Result<(), String>;
    /// 「Feature」の受け渡し口から、今のデータを受け取る。1バイト目は通信口の番号
    fn receive_feature(&self, size: usize) -> Result<Vec<u8>, String> {
        self.receive_feature_from(0, size)
    }
    /// 番号が `id` の「Feature」の口から、今のデータを受け取る。何も送らない
    fn receive_feature_from(&self, id: u8, size: usize) -> Result<Vec<u8>, String>;
}

impl Port for HidDevice {
    fn send(&self, report: &[u8]) -> Result<(), String> {
        self.write(report)
            .map(drop)
            .map_err(|e| format!("機器に命令を送れませんでした（{e}）"))
    }
    fn receive(&self, timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        let mut buf = [0u8; 256];
        let millis = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
        let len = self
            .read_timeout(&mut buf, millis)
            .map_err(|e| format!("機器の返事を受け取れませんでした（{e}）"))?;
        Ok((len > 0).then(|| buf[..len].to_vec()))
    }
    fn send_feature(&self, report: &[u8]) -> Result<(), String> {
        self.send_feature_report(report)
            .map_err(|e| format!("機器に命令を送れませんでした（{e}）"))
    }
    fn receive_feature_from(&self, id: u8, size: usize) -> Result<Vec<u8>, String> {
        let mut buf = vec![0; size];
        buf[0] = id;
        let len = self
            .get_feature_report(&mut buf)
            .map_err(|e| format!("機器の返事を受け取れませんでした（{e}）"))?;
        buf.truncate(len);
        Ok(buf)
    }
}

/// 機種ごとの通信のしかた。
pub trait Driver {
    /// 今の設定を、定義ファイルと同じ並びのデータにして返す。
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String>;
    /// 変更に必要な命令を、送る前に全部作る。
    fn plan(&self, old: &[u8], new: &[u8]) -> Result<Vec<Vec<u8>>, String>;
    /// `plan` で作った命令を1つ送り、機器が受け取ったことを確かめる。
    fn send(&self, port: &dyn Port, command: &[u8]) -> Result<(), String>;
    /// 保存後に読み直した `result` と比べる内容。
    /// 機器が値を丸めて保存する項目では、丸めた分のずれを `sent` に反映する。
    fn expected(&self, sent: &[u8], _result: &[u8]) -> Vec<u8> {
        sent.to_vec()
    }
    /// 機器のファームウェアの番号。USBの情報でわからない機種だけが答える。
    fn firmware(&self, _port: &dyn Port) -> Option<[u16; 2]> {
        None
    }
}

/// `matches` に合う返事が届くまで待つ。関係のない通知は読み飛ばす。
pub fn wait_for(
    port: &dyn Port,
    timeout: Duration,
    matches: impl Fn(&[u8]) -> bool,
) -> Result<Option<Vec<u8>>, String> {
    let deadline = Instant::now() + timeout;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match port.receive(left)? {
            Some(data) if matches(&data) => return Ok(Some(data)),
            Some(_) if !left.is_zero() => {}
            _ => return Ok(None),
        }
    }
}

/// 前に届いて残っているデータを捨てる。
pub fn discard_old(port: &dyn Port) -> Result<(), String> {
    for _ in 0..200 {
        if port.receive(Duration::ZERO)?.is_none() {
            break;
        }
    }
    Ok(())
}

/// 設定用の通信口を開く。機器のバージョン番号も返す。
pub fn open(definition: &Definition) -> Result<(HidDevice, u16), String> {
    let Some(connection) = &definition.connection else {
        return Err("この機種との通信方法は未確認です".to_owned());
    };
    let api = HidApi::new().map_err(|e| format!("HID機器を調べられませんでした（{e}）"))?;
    let port = find(&api, definition, connection)?;
    let device = port.open_device(&api).map_err(|e| {
        format!("設定用の通信口を開けませんでした。公式ツールが開いていたら閉じてください（{e}）")
    })?;
    Ok((device, port.release_number()))
}

/// 設定用の通信口を探す。まだ開かない。
fn find<'a>(
    api: &'a HidApi,
    definition: &Definition,
    connection: &Connection,
) -> Result<&'a DeviceInfo, String> {
    let noun = definition.kind.noun();
    let missing = || format!("設定用の通信口が見つかりません。{noun}の接続を確認してください");
    if let Some(size) = connection.feature_size {
        return find_by_feature(api, definition, connection, 0, size)?.ok_or_else(missing);
    }
    if let Some(id) = connection.feature_id {
        return find_by_feature(api, definition, connection, id, 1)?.ok_or_else(missing);
    }
    let mut ports = api.device_list().filter(|d| {
        d.vendor_id() == definition.vendor_id
            && d.product_id() == definition.product_id
            && d.usage_page() == connection.usage_page
            && d.usage() == connection.usage
    });
    let port = ports.next().ok_or_else(missing)?;
    if ports.next().is_some() {
        return Err(TWO_DEVICES.to_owned());
    }
    Ok(port)
}

const TWO_DEVICES: &str = "同じ機種が2台つながっています。1台だけにしてください";

/// 番号が `id` の「Feature」を持つ通信口を探す。番号なし（0）では、長さが `size` のものだけ。
///
/// Windowsが持っている説明を見るだけで、機器には何も送らない。
fn find_by_feature<'a>(
    api: &'a HidApi,
    definition: &Definition,
    connection: &Connection,
    id: u8,
    size: usize,
) -> Result<Option<&'a DeviceInfo>, String> {
    let mut found: Vec<&DeviceInfo> = api
        .device_list()
        .filter(|d| {
            d.vendor_id() == definition.vendor_id && d.product_id() == definition.product_id
        })
        .filter(|d| {
            let Ok(device) = d.open_device(api) else {
                return false;
            };
            let mut description = [0; hidapi::MAX_REPORT_DESCRIPTOR_SIZE];
            device
                .get_report_descriptor(&mut description)
                .is_ok_and(|len| {
                    let found = feature_size(&description[..len], id);
                    if id == 0 {
                        found == size
                    } else {
                        found >= size
                    }
                })
        })
        .collect();
    let numbers: Vec<_> = found.iter().map(|d| d.interface_number()).collect();
    let index = choose(&numbers, connection.details.interface)?;
    Ok(index.map(|i| found.swap_remove(i)))
}

/// 使う通信口が何番目かを返す。`wanted` があればその番号、なければ一番小さい番号を使う。
fn choose(numbers: &[i32], wanted: Option<i32>) -> Result<Option<usize>, String> {
    let number = match wanted {
        Some(wanted) if numbers.contains(&wanted) => wanted,
        // 通信口が1つの機器では、番号が付かないことがある
        Some(_) => -1,
        None => numbers.iter().copied().min().unwrap_or(-1),
    };
    let mut places = (0..numbers.len()).filter(|i| numbers[*i] == number);
    let first = places.next();
    if places.next().is_some() {
        return Err(TWO_DEVICES.to_owned());
    }
    Ok(first)
}

/// 通信口の説明（HIDレポート記述子）から、番号が `wanted` の「Feature」の長さをバイト数で返す。
/// 番号なしは0で表す。
fn feature_size(description: &[u8], wanted: u8) -> usize {
    let (mut size, mut count, mut id, mut bits) = (0, 0, 0, 0);
    let mut rest = description;
    while let Some((&head, tail)) = rest.split_first() {
        // 0xFEは長い項目の印。続く2バイトが、長さと種類
        let (skip, len) = match (head, head & 3) {
            (0xFE, _) => (2, tail.first().map_or(0, |l| usize::from(*l))),
            (_, 3) => (0, 4),
            (_, len) => (0, usize::from(len)),
        };
        let Some(data) = tail.get(skip..skip + len) else {
            break;
        };
        let value = || data.iter().rev().fold(0, |v, b| v << 8 | usize::from(*b));
        match head & 0xFC {
            0x74 => size = value(),
            0x94 => count = value(),
            0x84 => id = value(),
            0xB0 if id == usize::from(wanted) => bits += size * count,
            _ => {}
        }
        rest = &tail[skip + len..];
    }
    bits / 8
}

/// 書き込みを確かめたバージョンか調べてから、通信口を開く。
pub fn open_writable(definition: &Definition) -> Result<HidDevice, String> {
    let (device, release) = open(definition).map_err(not_written)?;
    check_release(definition, release)?;
    Ok(device)
}

/// 通信口を自分で開かない機種で、書き込んでよいバージョンかを調べる。
pub fn check_writable(definition: &Definition) -> Result<(), String> {
    let connection = definition
        .connection
        .as_ref()
        .ok_or_else(|| not_written("この機種との通信方法は未確認です".to_owned()))?;
    let api =
        HidApi::new().map_err(|e| not_written(format!("HID機器を調べられませんでした（{e}）")))?;
    let port = find(&api, definition, connection).map_err(not_written)?;
    check_release(definition, port.release_number())
}

pub fn check_release(definition: &Definition, release: u16) -> Result<(), String> {
    let writable = definition
        .connection
        .as_ref()
        .is_some_and(|c| c.permission(release) != Permission::No);
    if writable {
        Ok(())
    } else {
        Err(not_written(
            "このバージョンの機器では、書き込みを確認していません".to_owned(),
        ))
    }
}

pub fn not_written(reason: String) -> String {
    format!("{reason}。機器には書き込んでいません。")
}

pub fn unsure(reason: String) -> String {
    format!(
        "{reason}。全部は保存できていないかもしれません。設定を読み取り直して、値を確かめてください。"
    )
}

/// 「何も書き込んでいない」とわかっているエラーか。
pub fn is_not_written(message: &str) -> bool {
    message.ends_with(&not_written(String::new()))
}

/// 命令を送っている途中のエラー。1つ目の命令で、書く前にやめたとわかっているときは、
/// その説明をそのまま使う。
fn stopped(reason: String, first: bool) -> String {
    if first && is_not_written(&reason) {
        reason
    } else {
        unsure(reason)
    }
}

/// 受信機は刺さっているが、本体とはつながっていないときの説明
pub const NOT_CONNECTED: &str =
    "本体が受信機につながっていません。電源を入れ、少し動かしてからもう一度読み取ってください";

pub const DIFFERENT: &str =
    "保存後に読み直すと、送った内容と違っていました。今の値を確かめてください。";

/// 保存後に読み直した `result` が、送った内容と違ったときの説明。違う項目がわかれば一緒に出す。
pub fn different(definition: &Definition, result: &[u8], sent: &[u8]) -> String {
    let list: Vec<_> = edit::changes(definition, result, sent)
        .unwrap_or_default()
        .iter()
        .map(|c| format!("\n{}：送った値は {}、今の値は {}", c.label, c.to, c.from))
        .collect();
    format!("{DIFFERENT}{}", list.concat())
}

/// 書いたあとに読み直す間隔。書いた直後は、まだ前の値を答えたり、
/// つながり直している途中だったりする機器がある
const CHECKS: [u64; 4] = [0, 200, 600, 1500];

/// 書いたあとに読み直して、頼んだ変更が入ったか確かめる。命令は送り直さない。
///
/// 頼んだ変更が全部入っていれば、機器がほかの値を自動で調整していても成功とする。
pub fn confirm(
    definition: &Definition,
    old: &[u8],
    new: &[u8],
    expected: impl Fn(&[u8]) -> Vec<u8>,
    mut read: impl FnMut() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let mut last = Err(String::new());
    for wait in CHECKS {
        std::thread::sleep(Duration::from_millis(if cfg!(test) { 0 } else { wait }));
        last = read();
        if last.as_ref().is_ok_and(|r| *r == expected(r)) {
            return last;
        }
    }
    let result = last.map_err(unsure)?;
    let expected = expected(&result);
    if edit::is_applied(definition, old, new, &expected, &result) {
        Ok(result)
    } else {
        Err(different(definition, &result, &expected))
    }
}

/// 書く直前に読んだ `current` に、頼んだ変更を合わせる。
pub fn rebase(
    definition: &Definition,
    old: &[u8],
    new: &[u8],
    current: &[u8],
) -> Result<Vec<u8>, String> {
    edit::rebased(definition, old, new, current).ok_or_else(|| {
        not_written(
            "読み取ったあとに、変えたい項目が機器の側で変わっていました。\
             今の値を読み直したので、もう一度変えてください"
                .to_owned(),
        )
    })
}

/// 設定を `old` から `new` に変える。
///
/// 利用者が変更内容を見て許可したときだけ呼ぶこと。
/// 成功したら、保存後に読み直したデータを返す。
/// `reopen` は、通信口を開き直して読む方法。
pub fn write_to(
    port: &dyn Port,
    driver: &dyn Driver,
    definition: &Definition,
    old: &[u8],
    new: &[u8],
    reopen: impl Fn() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    if edit::changes(definition, old, new)
        .map_err(not_written)?
        .is_empty()
    {
        return Err(not_written("変更がありません".to_owned()));
    }
    // 許可を取った変更が、今の機器の設定でも同じ意味になるか確かめる
    let current = driver.read(port).map_err(not_written)?;
    let new = &rebase(definition, old, new, &current)?;
    let old = &current;
    let commands = driver.plan(old, new).map_err(not_written)?;
    for (i, command) in commands.iter().enumerate() {
        driver.send(port, command).map_err(|e| stopped(e, i == 0))?;
    }
    confirm(
        definition,
        old,
        new,
        |result| driver.expected(new, result),
        // USBをつなぎ直す機器では、通信口を開き直さないと読めない
        || driver.read(port).or_else(|_| reopen()),
    )
}

/// 読み取り専用の機種で、書き込もうとしたときの説明
pub const READ_ONLY: &str = "この機種は、まだ読み取り専用です";

/// 読み取り専用の機種の通信のしかた。書き込みは、どうやってもできない。
pub trait Reader {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String>;
}

impl<T: Reader> Driver for T {
    fn read(&self, port: &dyn Port) -> Result<Vec<u8>, String> {
        Reader::read(self, port)
    }

    fn plan(&self, _old: &[u8], _new: &[u8]) -> Result<Vec<Vec<u8>>, String> {
        Err(READ_ONLY.to_owned())
    }

    fn send(&self, _port: &dyn Port, _command: &[u8]) -> Result<(), String> {
        Err(READ_ONLY.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::load_all;
    use crate::lamzu;
    use std::cell::Cell;

    fn lamzu() -> Definition {
        load_all().into_iter().find(|d| d.maker == "LAMZU").unwrap()
    }

    /// 見本データの、使用中の段階（0から）と、段階の数の場所
    const SELECTED: usize = 1;
    const COUNT: usize = 2;

    fn with(changes: &[(usize, u8)]) -> Vec<u8> {
        let mut data = lamzu::sample();
        changes.iter().for_each(|(at, value)| data[*at] = *value);
        data
    }

    /// 書いた直後に読むと、前の値や、読み取りの失敗になる機器がある。待って読み直すこと
    #[test]
    fn late_changes_are_not_errors() {
        let (old, new) = (with(&[]), with(&[(SELECTED, 3)]));
        for failures in 0..CHECKS.len() {
            for broken in [false, true] {
                let count = Cell::new(0);
                let result = confirm(
                    &lamzu(),
                    &old,
                    &new,
                    |_| new.clone(),
                    || {
                        count.set(count.get() + 1);
                        match count.get() > failures {
                            true => Ok(new.clone()),
                            false if broken => Err("返事なし".to_owned()),
                            false => Ok(old.clone()),
                        }
                    },
                );
                assert_eq!(result.unwrap(), new);
                assert_eq!(count.get(), failures + 1);
            }
        }
        // 最後まで変わらなければ、失敗と伝える
        let result = confirm(&lamzu(), &old, &new, |_| new.clone(), || Ok(old.clone()));
        assert!(result.unwrap_err().starts_with(DIFFERENT));
        let result = confirm(
            &lamzu(),
            &old,
            &new,
            |_| new.clone(),
            || Err("返事なし".to_owned()),
        );
        assert!(
            result
                .unwrap_err()
                .contains("保存できていないかもしれません")
        );
    }

    /// 頼んだ変更が入っていれば、ほかの変えられる項目が動いていてもエラーにしない。
    /// 変えられない場所まで変わっていたら、エラーにする
    #[test]
    fn side_effects_are_told_apart() {
        let (old, new) = (with(&[]), with(&[(SELECTED, 3)]));
        let definition = lamzu();
        let check = |result: Vec<u8>| {
            confirm(
                &definition,
                &old,
                &new,
                |_| new.clone(),
                || Ok(result.clone()),
            )
        };
        // 一緒にレートも変わっていた
        let rate = old.len() - 2;
        let result = with(&[(SELECTED, 3), (rate, 64)]);
        assert_eq!(check(result.clone()).unwrap(), result);
        assert_eq!(edit::adjusted(&definition, &new, &result).len(), 1);
        assert!(check(with(&[(SELECTED, 2)])).is_err());
        assert!(check(with(&[(SELECTED, 3), (COUNT, 5)])).is_err());
        assert!(check(vec![0; 3]).is_err());
    }

    /// 読み取ったあとに機器の側で変わった項目は、残したまま書く
    #[test]
    fn unrelated_changes_are_kept() {
        let (old, new) = (with(&[]), with(&[(SELECTED, 3)]));
        let rate = old.len() - 2;
        let now = with(&[(rate, 64)]);
        let result = rebase(&lamzu(), &old, &new, &now).unwrap();
        assert_eq!(result, with(&[(SELECTED, 3), (rate, 64)]));
        // 変えたい項目そのものが変わっていたら、許可を取り直す
        let error = rebase(&lamzu(), &old, &new, &with(&[(SELECTED, 0)])).unwrap_err();
        assert!(error.contains("書き込んでいません"), "{error}");
    }

    /// 1つ目の命令で、書く前にやめたときだけ「書き込んでいません」と伝える
    #[test]
    fn stopping_early_is_explained() {
        let early = not_written("選べない値です".to_owned());
        assert_eq!(stopped(early.clone(), true), early);
        for reason in [stopped(early, false), stopped("返事なし".to_owned(), true)] {
            assert!(
                reason.contains("保存できていないかもしれません"),
                "{reason}"
            );
        }
    }

    #[test]
    fn finds_the_size_of_unnumbered_feature_reports() {
        // メーカー独自の種類、8ビットが64個のFeature
        let vendor = [
            0x06, 0xFF, 0xFF, 0x09, 0x00, 0xA1, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08,
            0x95, 0x40, 0x09, 0x00, 0xB1, 0x02, 0xC0,
        ];
        assert_eq!(feature_size(&vendor, 0), 64);
        assert_eq!(feature_size(&vendor, 5), 0);
        // 番号付きのFeatureと、Featureではない口は数えない
        let numbered = [0x85, 0x05, 0x75, 0x08, 0x95, 0x5A, 0xB1, 0x02];
        assert_eq!(feature_size(&numbered, 0), 0);
        assert_eq!(feature_size(&numbered, 5), 90);
        assert_eq!(feature_size(&[0x75, 0x08, 0x95, 0x40, 0x81, 0x02], 0), 0);
        // 途中で切れていても止まらない
        assert_eq!(feature_size(&[0x75], 0), 0);
        assert_eq!(feature_size(&[0xFE], 0), 0);
    }

    #[test]
    fn chooses_the_right_interface() {
        assert_eq!(choose(&[], Some(0)), Ok(None));
        assert_eq!(choose(&[1, 0], Some(0)), Ok(Some(1)));
        assert_eq!(choose(&[1, 0, 3], Some(3)), Ok(Some(2)));
        assert_eq!(choose(&[2, 1], None), Ok(Some(1)));
        assert_eq!(choose(&[-1], Some(3)), Ok(Some(0)));
        assert_eq!(choose(&[1, 2], Some(0)), Ok(None));
        assert!(choose(&[0, 0], Some(0)).is_err());
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    type Answer = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>>>;

    /// 送られた命令を記録し、`answer` が作った返事を返す偽の通信口。
    pub struct FakePort {
        pub sent: RefCell<Vec<Vec<u8>>>,
        replies: RefCell<VecDeque<Vec<u8>>>,
        answer: RefCell<Answer>,
    }

    impl FakePort {
        pub fn new(answer: impl FnMut(&[u8]) -> Vec<Vec<u8>> + 'static) -> Self {
            Self {
                sent: RefCell::default(),
                replies: RefCell::default(),
                answer: RefCell::new(Box::new(answer)),
            }
        }
    }

    impl Port for FakePort {
        fn send(&self, report: &[u8]) -> Result<(), String> {
            self.sent.borrow_mut().push(report.to_vec());
            let replies = (self.answer.borrow_mut())(report);
            self.replies.borrow_mut().extend(replies);
            Ok(())
        }
        fn receive(&self, _timeout: Duration) -> Result<Option<Vec<u8>>, String> {
            Ok(self.replies.borrow_mut().pop_front())
        }
        fn send_feature(&self, report: &[u8]) -> Result<(), String> {
            self.send(report)
        }
        fn receive_feature_from(&self, id: u8, size: usize) -> Result<Vec<u8>, String> {
            // 番号付きの口は、命令を送らなくても読めることがある。番号だけを渡して返事を作る
            if id != 0 {
                let reply = (self.answer.borrow_mut())(&[id]).pop();
                return reply.ok_or_else(|| "この番号の口はありません".to_owned());
            }
            let reply = self.replies.borrow_mut().pop_front();
            Ok(reply.unwrap_or_else(|| vec![0; size]))
        }
    }
}
