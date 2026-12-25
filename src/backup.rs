//! 書き込む前の設定を、PCに自動で保存しておく部分。
//!
//! 機器とはやり取りしない。戻すときも、ふつうの変更と同じ確認画面と手順を通す。

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::definition::{Definition, Field};
use crate::value;

/// 残しておく数。一番古いもの（最初の設定）は、数を超えても消さない
const KEEP: usize = 30;
const TESTED: &str = "tested.txt";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Backup {
    /// 保存した日時。この順に並べる
    pub time: String,
    pub name: String,
    /// 機器のバージョン番号
    release: u16,
    /// データの並びが同じ版かを見分ける印
    layout: String,
    data: Vec<u8>,
}

impl Backup {
    pub fn data(&self) -> &[u8] {
        &self.data
    }
}

/// 保存する場所。見つからなければ `None`
pub fn folder() -> Option<PathBuf> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(base.join("perihub").join("backups"))
}

fn device_folder(folder: &Path, definition: &Definition) -> PathBuf {
    let (vendor, product) = (definition.vendor_id, definition.product_id);
    folder.join(format!("{vendor:04X}-{product:04X}"))
}

fn layout(definition: &Definition) -> String {
    let protocol = definition.connection.as_ref().map(|c| c.protocol);
    protocol.map_or_else(String::new, |p| format!("{p:?}"))
}

/// 設定を保存する。最後に保存したものと同じなら、新しくは作らない。
/// 読み直して同じ内容になることまで確かめる。
pub fn save(
    folder: &Path,
    definition: &Definition,
    release: u16,
    data: &[u8],
) -> Result<(), String> {
    let error = |e: String| format!("元に戻すためのバックアップを保存できませんでした（{e}）");
    let files = files(folder, definition);
    let last = files.last().and_then(|p| load(p));
    if last.is_some_and(|b| b.release == release && b.data == data) {
        return Ok(());
    }
    let folder = device_folder(folder, definition);
    fs::create_dir_all(&folder).map_err(|e| error(e.to_string()))?;
    let backup = Backup {
        time: now(),
        name: format!("{} {}", definition.maker, definition.name),
        release,
        layout: layout(definition),
        data: data.to_vec(),
    };
    let text = toml::to_string(&backup).map_err(|e| error(e.to_string()))?;
    let path = folder.join(next_name(&backup.time, files.last()));
    fs::write(&path, text).map_err(|e| error(e.to_string()))?;
    if load(&path).as_ref() != Some(&backup) {
        return Err(error("保存した内容を読み直せません".to_owned()));
    }
    // 2番目に古いものから消す
    let extra = (files.len() + 1).saturating_sub(KEEP);
    for old in files.iter().skip(1).take(extra) {
        let _ = fs::remove_file(old);
    }
    Ok(())
}

/// 新しいファイルの名前。並べたときに、必ず `last` より後ろになるようにする
/// （同じ秒に2回保存したときや、PCの時計が戻ったときのため）。
fn next_name(time: &str, last: Option<&PathBuf>) -> String {
    let stamp: String = time.chars().filter(char::is_ascii_digit).collect();
    let last = last.and_then(|p| p.file_stem()?.to_str()?.split_once('-'));
    match last {
        Some((before, number)) if before >= stamp.as_str() => {
            let number = number.parse().unwrap_or(0_u32) + 1;
            format!("{before}-{number:06}.toml")
        }
        _ => format!("{stamp}-{:06}.toml", 0),
    }
}

/// 保存してあるファイル。古い順
fn files(folder: &Path, definition: &Definition) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(device_folder(folder, definition)) else {
        return Vec::new();
    };
    let mut files: Vec<_> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    files
}

fn load(path: &Path) -> Option<Backup> {
    toml::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// 今の機器に戻せるバックアップ。新しい順
pub fn list(folder: &Path, definition: &Definition, release: u16) -> Vec<Backup> {
    let layout = layout(definition);
    files(folder, definition)
        .iter()
        .rev()
        .filter_map(|p| load(p))
        .filter(|b| b.release == release && b.layout == layout)
        .filter(|b| b.data.len() >= definition.required_len())
        .collect()
}

/// 書き込みに成功した印。受信機は何台もの本体で使うことがあるので、本体の名前がわかれば付ける。
fn tested_line(definition: &Definition, release: u16, data: &[u8]) -> String {
    let names = definition.settings().filter_map(|s| match &s.field {
        Field::Text { .. } => Some(value::shown(data, &s.field)),
        Field::Value { names, options, .. } if !names.is_empty() && options.is_empty() => {
            Some(value::shown(data, &s.field))
        }
        _ => None,
    });
    let line = names.fold(format!("{release:04X}"), |line, name| {
        format!("{line} {name}")
    });
    line.replace(char::is_control, "").trim_end().to_owned()
}

/// 同じ受信機につないだ別の本体ではなく、同じ本体の設定か
pub fn is_same_body(definition: &Definition, a: &[u8], b: &[u8]) -> bool {
    tested_line(definition, 0, a) == tested_line(definition, 0, b)
}

/// このPCで、書き込みに成功したことがある機器の一覧
pub fn tested(folder: &Path, definition: &Definition) -> String {
    let path = device_folder(folder, definition).join(TESTED);
    fs::read_to_string(path).unwrap_or_default()
}

/// `list`（`tested` の結果）に、この機器とバージョンがあるか
pub fn is_tested(list: &str, definition: &Definition, release: u16, data: &[u8]) -> bool {
    let line = tested_line(definition, release, data);
    list.lines().any(|l| l == line)
}

pub fn mark_tested(folder: &Path, definition: &Definition, release: u16, data: &[u8]) {
    let old = tested(folder, definition);
    if is_tested(&old, definition, release, data) {
        return;
    }
    let path = device_folder(folder, definition).join(TESTED);
    let line = tested_line(definition, release, data);
    // 残せなくても、次にもう一度注意が出るだけ
    let _ = fs::write(path, format!("{old}{line}\n"));
}

#[link(name = "kernel32")]
unsafe extern "system" {
    /// 年、月、曜日、日、時、分、秒、ミリ秒
    fn GetLocalTime(time: *mut [u16; 8]);
}

fn now() -> String {
    let mut time = [0; 8];
    // SAFETY: Windowsが決めている大きさ（2バイトが8個）の場所を渡している
    unsafe { GetLocalTime(&raw mut time) };
    let [year, month, _, day, hour, minute, second, _] = time;
    format!("{year:04}/{month:02}/{day:02} {hour:02}:{minute:02}:{second:02}")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::definition::load_all;

    /// テストごとに別の、空のフォルダー
    pub fn empty_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("perihub-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    #[test]
    fn backups_are_kept_and_filtered() {
        let folder = empty_folder("backups");
        let all = load_all();
        let (op1, other) = (&all[0], &all[1]);
        let data = |first: u8| {
            let mut data = vec![7; op1.required_len()];
            data[0] = first;
            data
        };
        assert!(list(&folder, op1, 1).is_empty());
        for i in 0..40 {
            save(&folder, op1, 1, &data(i)).unwrap();
            // 同じ内容は増やさない
            save(&folder, op1, 1, &data(i)).unwrap();
        }
        let saved = list(&folder, op1, 1);
        assert_eq!(saved.len(), KEEP);
        assert_eq!(saved[0].data(), data(39));
        // 最初の設定は残る
        assert_eq!(saved[KEEP - 1].data(), data(0));
        assert_eq!(saved[KEEP - 2].data(), data(11));
        // 違うバージョンや、違う機種のものは出さない
        assert!(list(&folder, op1, 2).is_empty());
        assert!(list(&folder, other, 1).is_empty());
        // 壊れたファイルは飛ばす
        fs::write(device_folder(&folder, op1).join("9.toml"), "x").unwrap();
        assert_eq!(list(&folder, op1, 1).len(), KEEP);

        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn tested_devices_are_remembered() {
        let folder = empty_folder("tested");
        let all = load_all();
        let is_tested =
            |d, release, data: &[u8]| super::is_tested(&tested(&folder, d), d, release, data);
        let op1 = &all[0];
        let now = vec![7; op1.required_len()];
        fs::create_dir_all(device_folder(&folder, op1)).unwrap();
        assert!(!is_tested(op1, 1, &now));
        mark_tested(&folder, op1, 1, &now);
        assert!(is_tested(op1, 1, &now) && !is_tested(op1, 2, &now));

        // 同じ受信機でも、別のマウスとつながっていたら、試していない扱いにする
        let is_receiver = |d: &&Definition| (d.vendor_id, d.product_id) == (0x046D, 0xC547);
        let receiver = all.iter().find(is_receiver).unwrap();
        let mouse = |name: &str| {
            let mut mouse = crate::mouse::sample(0);
            mouse.name = name.to_owned();
            mouse.into_data()
        };
        fs::create_dir_all(device_folder(&folder, receiver)).unwrap();
        mark_tested(&folder, receiver, 1, &mouse("A\n"));
        mark_tested(&folder, receiver, 1, &mouse("C"));
        assert!(is_tested(receiver, 1, &mouse("A")) && is_tested(receiver, 1, &mouse("C")));
        assert!(!is_tested(receiver, 1, &mouse("B")));
        assert!(is_same_body(receiver, &mouse("A"), &mouse("A")));
        assert!(!is_same_body(receiver, &mouse("A"), &mouse("B")));
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn names_are_always_in_order() {
        let first = next_name("2026-12-23 10:00:00", None);
        assert_eq!(first, "20261223100000-000000.toml");
        // 同じ秒や、時計が戻ったとき
        for time in ["2026-12-23 10:00:00", "2026-12-23 09:00:00"] {
            let next = next_name(time, Some(&PathBuf::from(&first)));
            assert_eq!(next, "20261223100000-000001.toml");
        }
        let next = next_name("2026-12-23 10:00:01", Some(&PathBuf::from(&first)));
        assert!(next > first && next.ends_with("-000000.toml"));
    }

    /// 保存できない場所なら、エラーになること（そのときは書き込まない）
    #[test]
    fn failing_to_save_is_an_error() {
        let file = empty_folder("not-a-folder");
        fs::write(&file, "").unwrap();
        let definition = &load_all()[0];
        let error = save(&file, definition, 1, &[0; 200]).unwrap_err();
        assert!(error.contains("バックアップ"));
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn time_is_readable() {
        let time = now();
        assert_eq!(time.len(), 19);
        assert!(time.starts_with("20"), "{time}");
    }
}
