//! GameSirのコントローラーの設定を読み書きする部分。
//!
//! 命令の形がわからないので、利用者が入れた公式ソフト（GameSir Connect）の部品を使う。
//! 部品は32ビットなので、32ビットの補助プログラム（`pad-helper`）に頼み、
//! 結果を文字で受け取る。部品はこのアプリには同梱しない。
//!
//! 変えられるのは、公式ソフトのこの機種の画面で変えられる項目だけ。

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::definition::Definition;
use crate::{edit, link, pad_keys, value};

/// 動きを確かめた部品。名前と大きさが同じものだけを使う。
const LIBRARY: &str = r"Programs\GameSir Connect\resources\dfu\sapjoyuniapis_t4n2_x86_v2606151.dll";
const LIBRARY_SIZE: u64 = 1_862_144;
const HELPER: &str = "perihub-pad.exe";
/// 補助プログラムを入れずに配った版では、公式ソフトがあっても使えない
pub const NO_HELPER: &str = "この配布版は、GameSirのコントローラーに対応していません（補助プログラム perihub-pad.exe が入っていないため）";
/// 黒い画面を出さない
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

// 設定データの並び。定義ファイルの offset は、ここの番号を指す。
/// 残量（%）。充電中は255。
const BATTERY: usize = 0;
/// 分。255分以上は255にする。
const SLEEP: usize = 1;
/// 左右の振動の強さ（%）
const VIBRATION: usize = 2;
/// 左右のトリガー
const TRIGGERS: usize = 4;
/// ヘアトリガー、デッドゾーンの始まりと終わり
const TRIGGER_SIZE: usize = 3;
/// 左右のスティック
const STICKS: usize = TRIGGERS + TRIGGER_SIZE * 2;
/// 軌道、デッドゾーンの始まりと終わり、アンチデッドゾーンの始まりと終わり、
/// カーブの種類と強さ、カーブの最初の点と最後の点の横・縦
const STICK_SIZE: usize = 11;
/// 自動でのオン・オフ
const AUTO: usize = STICKS + STICK_SIZE * 2;
/// ホームのライトの色相（2バイト）、彩度、明るさ
const LIGHT: usize = AUTO + 1;
/// ボタンの割り当て（並びは `pad_keys`）
const KEYS: usize = LIGHT + 4;
const LEN: usize = KEYS + pad_keys::SIZE * pad_keys::BUTTONS.len();

/// 今の設定を読み取る。設定は変わらない。
pub fn read() -> Result<Vec<u8>, String> {
    parse(&run_helper(&[])?)
}

/// 設定を `old` から `new` に変える。
///
/// 利用者が変更内容を見て許可したときだけ呼ぶこと。
/// 成功したら、読み直したデータを返す。
pub fn write(definition: &Definition, old: &[u8], new: &[u8]) -> Result<Vec<u8>, String> {
    if edit::changes(definition, old, new)
        .map_err(link::not_written)?
        .is_empty()
    {
        return Err(link::not_written("変更がありません".to_owned()));
    }
    link::check_writable(definition)?;
    let current = read().map_err(link::not_written)?;
    let new = &link::rebase(definition, old, new, &current)?;
    let old = &current;
    // 補助プログラムの側でも、今の値と範囲をもう一度確かめる
    let text = run_helper(&[values(old), values(new)]).map_err(link::unsure)?;
    check_written(definition, &text, old, new, read)
}

fn check_written(
    definition: &Definition,
    text: &str,
    old: &[u8],
    new: &[u8],
    again: impl Fn() -> Result<Vec<u8>, String>,
) -> Result<Vec<u8>, String> {
    let started = text.lines().any(|l| l == "writing");
    let result = parse(text).map_err(if started {
        link::unsure
    } else {
        link::not_written
    })?;
    if !started {
        return Err(link::not_written(
            "補助プログラムが書き込みませんでした".to_owned(),
        ));
    }
    let expected = |result: &[u8]| {
        let mut expected = new.to_vec();
        expected[BATTERY] = result[BATTERY];
        if same_color(result, new) {
            // 色の数字の小さなずれは、違いに数えない
            expected[LIGHT..KEYS].copy_from_slice(&result[LIGHT..KEYS]);
        }
        expected
    };
    // 最初は、補助プログラムが読み直した結果を使う
    let mut first = Some(result);
    link::confirm(definition, old, new, expected, || {
        first.take().map_or_else(&again, Ok)
    })
}

/// 同じ色とみなす、赤・緑・青それぞれの差。
/// 色相、彩度、明るさが1ずつ切り捨てられたときの差が入る大きさにしている。
const COLOR_ERROR: f32 = 10.0;

/// ライトが同じ色か。
///
/// コントローラーは色を赤・緑・青の量に直して保存するので、読み直すと数字が少しずれる
/// （公式ソフトの記録でも、明るさ17を書いたあとに16と読めている）。
fn same_color(a: &[u8], b: &[u8]) -> bool {
    let [a, b] = [a, b].map(|data| {
        let (hue, saturation, brightness) = value::color(data, LIGHT);
        let value = f32::from(brightness) / 100.0 * 255.0;
        let depth = value * f32::from(saturation) / 100.0;
        // 赤、緑、青は、色相の輪の上で120度ずつ離れている
        [5.0, 3.0, 1.0].map(|start| {
            let k = (start + f32::from(hue) / 60.0) % 6.0;
            value - depth * k.min(4.0 - k).clamp(0.0, 1.0)
        })
    });
    a.iter().zip(b).all(|(a, b)| (a - b).abs() <= COLOR_ERROR)
}

/// 補助プログラムに渡す形。電池の残量より後ろを、並びのまま渡す。
fn values(data: &[u8]) -> String {
    let list: Vec<_> = data[SLEEP..].iter().map(u8::to_string).collect();
    list.join(",")
}

fn run_helper(arguments: &[String]) -> Result<String, String> {
    let helper = std::env::current_exe()
        .map_err(|e| format!("アプリの場所を調べられませんでした（{e}）"))?
        .with_file_name(HELPER);
    if !helper.is_file() {
        return Err(NO_HELPER.to_owned());
    }
    let library = std::env::var_os("LOCALAPPDATA")
        .map(|folder| PathBuf::from(folder).join(LIBRARY))
        .ok_or("公式ソフトの場所を調べられませんでした")?;
    check_library(&library)?;
    // 補助プログラムは、自分で制限時間（12秒）を決めて終わる
    let output = Command::new(helper)
        .arg(library)
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("補助プログラムを動かせませんでした（{e}）"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn check_library(path: &Path) -> Result<(), String> {
    match std::fs::metadata(path) {
        Ok(info) if info.len() == LIBRARY_SIZE => Ok(()),
        Ok(_) => Err("公式ソフト「GameSir Connect」のバージョンが、確かめた1.14.5と違うようです。安全のため、部品を使いません".to_owned()),
        Err(_) => Err(
            "公式ソフト「GameSir Connect」1.14.5の部品が見つかりません。読み取りにはこのソフトが必要です"
                .to_owned(),
        ),
    }
}

/// 補助プログラムの出力を、定義ファイルと同じ並びにする。
fn parse(text: &str) -> Result<Vec<u8>, String> {
    if let Some(reason) = text.lines().find_map(|l| l.strip_prefix("error ")) {
        return Err(match reason {
            "not-connected" => link::NOT_CONNECTED.to_owned(),
            "changed-since-reading" => "読み取ったあとに、機器の設定が変わっていました".to_owned(),
            "firmware" => "このバージョンの機器では、書き込みを確認していません".to_owned(),
            "timeout" => "時間内に終わりませんでした".to_owned(),
            _ => format!("公式ソフトの部品でうまくいきませんでした（{reason}）"),
        });
    }
    if text.lines().next_back() != Some("done") {
        return Err("補助プログラムが途中で止まりました".to_owned());
    }

    let mut data = vec![0; LEN];
    data[BATTERY] = match field::<11>(text, "info")?[9] {
        255 => 255,
        level => level.min(100),
    };
    let params = field::<3>(text, "params")?;
    data[SLEEP] = u16::from_le_bytes([params[0], params[1]]).min(255) as u8;
    data[VIBRATION..VIBRATION + 2].copy_from_slice(&field::<6>(text, "vibrate")?[..2]);
    for side in 0..2 {
        let raw = field::<16>(text, &format!("trigger{side}"))?;
        // トリガーの終わりだけは、端からの距離で入っている（公式ソフトと同じ直し方）
        let end = 100u8.checked_sub(raw[12]).ok_or_else(broken)?;
        let start = TRIGGERS + side * TRIGGER_SIZE;
        data[start..start + TRIGGER_SIZE].copy_from_slice(&[raw[1], raw[4], end]);
    }
    for side in 0..2 {
        let raw = field::<22>(text, &format!("stick{side}"))?;
        let start = STICKS + side * STICK_SIZE;
        // 並びは STICK_SIZE の説明のとおり
        let places = [8, 10, 18, 11, 19, 20, 21, 12, 13, 16, 17];
        for (i, place) in places.into_iter().enumerate() {
            data[start + i] = raw[place];
        }
    }
    // どれも%なので、100を超えたら並びを読み違えている
    if data[VIBRATION..AUTO].iter().any(|v| *v > 100) {
        return Err(broken());
    }
    data[AUTO] = params[2];
    let light = field::<17>(text, "light")?;
    data[LIGHT..KEYS].copy_from_slice(&light[1..5]);
    if u16::from_le_bytes([light[1], light[2]]) > 360 || light[3] > 100 || light[4] > 100 {
        return Err(broken());
    }
    for (i, own) in pad_keys::BUTTONS.into_iter().enumerate() {
        let raw = field(text, &format!("key{i}"))?;
        // マクロを入れられるのは、最後の2つ（L4とR4）だけ
        let macro_step = match i.checked_sub(pad_keys::TARGETS) {
            Some(side) => Some(field(text, &format!("macro{side}"))?),
            None => None,
        };
        let key = pad_keys::from_raw(own, &raw, macro_step.as_ref()).ok_or_else(broken)?;
        pad_keys::set(&mut data, KEYS, i, key);
    }
    Ok(data)
}

fn broken() -> String {
    "読み取った値が、公式ソフトの範囲に入っていません".to_owned()
}

fn field<const N: usize>(text: &str, name: &str) -> Result<[u8; N], String> {
    text.lines()
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(' '))
        .and_then(decode)
        .ok_or_else(|| format!("補助プログラムの返事を読めませんでした（{name}）"))
}

fn decode<const N: usize>(hex: &str) -> Option<[u8; N]> {
    if hex.len() != N * 2 || !hex.is_ascii() {
        return None;
    }
    let mut bytes = [0; N];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(bytes)
}

/// 動作確認用の見本データ。2026-12-22に実機から読んだ値。
#[cfg(any(test, debug_assertions))]
pub fn sample() -> Vec<u8> {
    let trigger = [1, 5, 95];
    let stick = [0, 5, 100, 0, 100, 0, 100, 25, 25, 75, 75];
    let light = [1, 0, 0, 100, 16];
    let keys = pad_keys::BUTTONS
        .map(|own| pad_keys::pad(own, &[]))
        .concat();
    [
        &[15, 10, 75, 75][..],
        &trigger,
        &trigger,
        &stick,
        &stick,
        &light,
        &keys,
    ]
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実機の返事。値は公式ソフトの記録（2026-08-30）とも合う。機器固有の番号は0にした。
    const FIRST: &str = "hardware 0 3537 1098\r\n\
        info 0027000000000000000f00\r\n\
        params 0a0001\r\n\
        vibrate 4b4b00000000\r\n\
        trigger0 00010000050000000000000005000000\r\n\
        trigger1 00010000050000000000000005000000\r\n\
        stick0 000000000000000000000500191932324b4b64640064\r\n\
        stick1 000000000000000000000500191932324b4b64640064\r\n\
        macro0 24000101000000000000000000000000\r\n\
        macro1 25000101000000000000000000000000\r\n\
        light 0000006410000000000000000000000000\r\n";

    fn reply() -> String {
        let mut text = FIRST.to_owned();
        for (i, own) in pad_keys::BUTTONS.into_iter().enumerate() {
            text += &format!("key{i} 00000000000000{own:02x}00000001000000000000000000\r\n");
        }
        text + "done\r\n"
    }

    #[test]
    fn reads_real_reply() {
        assert_eq!(parse(&reply()).unwrap(), sample());
    }

    #[test]
    fn strange_replies_are_refused() {
        for (from, to) in [
            ("done", ""),
            ("vibrate 4b", "vibrate 65"),
            ("vibrate 4b", "vibrate zz"),
            ("vibrate 4b", "vibrate "),
            ("0000000005000000\r\nstick0", "0000000065000000\r\nstick0"),
            ("light 000000", "light 00ff01"),
            ("light 000000", "light 006901"),
            ("key3 0000000000000002", "key3 0000000000000004"),
            ("key18", "other"),
            ("macro1", "other"),
            ("params", "other"),
        ] {
            let changed = reply().replacen(from, to, 1);
            assert_ne!(changed, reply(), "{from}");
            assert!(parse(&changed).is_err(), "{from} → {to}");
        }
    }

    #[test]
    fn write_result_is_checked() {
        let definition = definition();
        // 読み直しても、返事と同じ内容が届く
        let check_written = |text: &str, new: &[u8]| {
            check_written(&definition, text, &sample(), new, || parse(&reply()))
        };
        let mut new = sample();
        assert!(
            check_written(&reply(), &new)
                .unwrap_err()
                .contains("書き込んでいません")
        );

        let reply = format!("writing\r\n{}", reply());
        new[BATTERY] = 14;
        assert_eq!(
            check_written(&reply, &new).unwrap(),
            sample(),
            "残量の違いは無視する"
        );
        new[VIBRATION] = 50;
        let different = check_written(&reply, &new).unwrap_err();
        assert!(different.starts_with(link::DIFFERENT), "{different}");
        assert!(
            different.contains("左グリップの振動：送った値は 50%、今の値は 75%"),
            "{different}"
        );

        let refused = check_written("error changed-since-reading\r\n", &new).unwrap_err();
        assert!(refused.contains("書き込んでいません"), "{refused}");
        let stopped = check_written("writing\r\nerror timeout\r\n", &new).unwrap_err();
        assert!(
            stopped.contains("保存できていないかもしれません"),
            "{stopped}"
        );
    }

    fn definition() -> Definition {
        let mut list = crate::definition::load_all().into_iter();
        list.find(|d| d.product_id == 0x1098).unwrap()
    }

    /// 赤・緑・青に直して保存されたあとの、数字の小さなずれは許す。
    #[test]
    fn rounded_colors_count_as_saved() {
        let with = |hue: u16, saturation: u8, brightness: u8| {
            let mut data = sample();
            let [low, high] = hue.to_le_bytes();
            data[LIGHT..KEYS].copy_from_slice(&[low, high, saturation, brightness]);
            data
        };
        for (sent, read) in [
            // 公式ソフトの記録と、実機で見つかったずれ
            ((0, 100, 17), (0, 100, 16)),
            ((0, 100, 15), (0, 100, 14)),
            ((360, 100, 50), (0, 100, 49)),
            ((200, 80, 100), (199, 79, 99)),
            // 消すと、色と鮮やかさの数字はなくなる
            ((200, 80, 0), (0, 0, 0)),
        ] {
            let (sent, read) = (with(sent.0, sent.1, sent.2), with(read.0, read.1, read.2));
            assert!(same_color(&sent, &read));
        }
        for (sent, read) in [
            ((120, 100, 50), (0, 100, 50)),
            ((240, 100, 50), (120, 100, 50)),
            ((0, 100, 80), (0, 100, 16)),
            ((0, 10, 80), (0, 100, 80)),
        ] {
            let (sent, read) = (with(sent.0, sent.1, sent.2), with(read.0, read.1, read.2));
            assert!(!same_color(&sent, &read));
        }

        // 保存できたら、画面には実際に読めた値を出す
        let again = || parse(&self::reply());
        let reply = format!("writing\r\n{}", reply());
        let result = check_written(&definition(), &reply, &sample(), &with(0, 100, 17), again);
        assert_eq!(result.unwrap(), sample());
        let result = check_written(&definition(), &reply, &sample(), &with(120, 100, 80), again);
        assert!(result.unwrap_err().contains("色相120度"));
    }

    #[test]
    fn only_official_values_can_be_set() {
        let definition = definition();
        let old = sample();
        // 補助プログラムのテスト（values_follow_the_app_layout）と同じ並び
        assert!(values(&old).starts_with("10,75,75,1,5,95,1,5,95,0,5,100,0,100,0,100,25,25,75,75,0,5,100,0,100,0,100,25,25,75,75,1,0,0,100,16,1,0,0,0,0,0,0,0,"));
        for i in 0..LEN {
            for value in 0..=255u8 {
                let mut new = old.clone();
                new[i] = value;
                let place = match i {
                    0..STICKS | AUTO.. => i,
                    // 右のスティックも、左と同じ範囲
                    _ => STICKS + (i - STICKS) % STICK_SIZE,
                };
                let allowed = match place {
                    SLEEP => [0, 1, 5, 10, 20].contains(&value),
                    2 | 3 => [0, 25, 50, 75, 100].contains(&value),
                    4 | 7 | 10 => value <= 1,
                    5 | 8 => value < 95,
                    6 | 9 => (6..=100).contains(&value),
                    // カーブの点（25と75）は追い越せない
                    11 | 13 => value < 25,
                    12 | 14 => (76..=100).contains(&value),
                    15 => value <= 2,
                    AUTO => value <= 1,
                    // 今の色相は0なので、上の桁は1（256）まで
                    33 => true,
                    34 => value <= 1,
                    35 => (1..=100).contains(&value),
                    36 => value <= 100,
                    KEYS.. => {
                        let index = (i - KEYS) / pad_keys::SIZE;
                        let key = pad_keys::get(&new, KEYS, index);
                        value == old[i] || pad_keys::is_valid(pad_keys::BUTTONS[index], &key)
                    }
                    // 直線のときのカーブの強さと、カーブの点は変えられない
                    _ => value == old[i],
                };
                let result = edit::changes(&definition, &old, &new);
                assert_eq!(result.is_ok(), allowed, "{i} → {value}");
            }
        }

        // カーブを選ぶと、強さも変えられる
        let mut new = old.clone();
        (new[15], new[16]) = (1, 40);
        assert_eq!(edit::changes(&definition, &old, &new).unwrap().len(), 2);
        new[16] = 101;
        assert!(edit::changes(&definition, &old, &new).is_err());
        // 直線に戻すと、強さも元に戻る
        let mut back = new.clone();
        back[15] = 0;
        edit::follow_modes(&definition, &old, &new, &mut back);
        assert_eq!(back, old);
    }

    #[test]
    fn dragging_stays_inside_the_official_range() {
        use edit::{End, set_range};
        let mut data = sample();
        let range =
            |start, end, below: Option<usize>, above: Option<usize>| crate::definition::Range {
                editable: true,
                start,
                end,
                start_below: below,
                end_above: above,
            };
        let trigger = range(5, 6, None, None);
        set_range(&mut data, &trigger, End::Start, 255);
        assert_eq!(data[5..7], [94, 95]);
        set_range(&mut data, &trigger, End::End, 0);
        assert_eq!(data[5..7], [94, 95]);
        let stick = range(11, 12, Some(17), Some(19));
        set_range(&mut data, &stick, End::Start, 60);
        set_range(&mut data, &stick, End::End, 10);
        assert_eq!(data[11..13], [24, 76]);
    }

    #[test]
    fn failures_are_explained() {
        assert!(
            parse("error not-connected\r\n")
                .unwrap_err()
                .contains("電源")
        );
        assert!(parse("error timeout\r\n").unwrap_err().contains("時間"));
        assert!(parse("").is_err());
    }
}
