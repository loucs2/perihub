//! 公式サイトに出ている、最新のファームウェアの番号を調べる。
//!
//! 調べるのは、機器の番号と公式の番号の付け方が同じだと確かめた機種だけ。
//! 公式ページを1回読むだけで、更新はしない。機器の情報や設定は送らない。

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

/// この名前のファイルがあれば、調べない
const OFF: &str = "no-firmware-check.txt";
/// 黒い画面を出さない
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 最新の番号の調べ方。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// 番号が載っている場所
    pub url: String,
    /// 更新の方法が載っている、人が見るページ
    pub page: String,
    pub format: Format,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// `prefix` で始まるZIPファイルの名前に、番号が付いている
    FileName(String),
    /// SCYROXの公式ツールと同じ返事。中の数字は、マウスの製品ID
    Scyrox(u16),
}

/// 調べた結果。番号は、画面に出す形にしてある。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub current: String,
    pub latest: String,
    pub newer: bool,
}

/// 今の番号と公式の番号を比べる。`parts` は、機器が答えた部品ごとの番号。
pub fn check(source: &Source, release: u16, parts: Option<[u16; 2]>) -> Result<Check, String> {
    compare(source, &download(&source.url)?, release, parts)
}

/// Windowsに入っている `curl.exe` で読む。別の場所に移されたら、追わずにやめる。
fn download(url: &str) -> Result<String, String> {
    let windows = std::env::var_os("SystemRoot").ok_or("Windowsの場所がわかりません")?;
    let output = Command::new(PathBuf::from(windows).join(r"System32\curl.exe"))
        // 1つ目は、利用者が作ったcurlの設定ファイルを使わない指定
        .args(["--disable", "--silent", "--fail", "--proto", "=https"])
        .args(["--max-time", "15", "--max-filesize", "3000000"])
        .args(["--user-agent", "firmware-check", url])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("公式ページを読めませんでした（{e}）"))?;
    if !output.status.success() {
        return Err("公式ページを読めませんでした".to_owned());
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// 少しでも思っていた形と違えば、番号を出さずにエラーにする。
fn compare(
    source: &Source,
    text: &str,
    release: u16,
    parts: Option<[u16; 2]>,
) -> Result<Check, String> {
    let changed = "公式ページの形が変わったため、最新の番号を読めませんでした";
    match &source.format {
        Format::FileName(prefix) => {
            let latest = file_version(text, prefix).ok_or(changed)?;
            let current = [release >> 8, release & 0xFF].map(|n| format!("{n:X}").parse::<u16>());
            let [Ok(major), Ok(minor)] = current else {
                return Err("機器の番号を読めませんでした".to_owned());
            };
            Ok(Check {
                current: format!("{major}.{minor:02}"),
                latest: format!("{}.{:02}", latest[0], latest[1]),
                newer: latest > [major, minor],
            })
        }
        Format::Scyrox(product) => {
            let current = parts.ok_or("機器の番号を読めませんでした")?;
            let latest = scyrox_versions(text, *product).ok_or(changed)?;
            Ok(Check {
                current: current[0].to_string(),
                latest: latest[0].1.to_string(),
                newer: latest.iter().any(|(slot, v)| *v > current[*slot]),
            })
        }
    }
}

/// ファイルの名前 `<prefix>1.10.zip` の番号。違う番号がいくつもあれば `None`
fn file_version(text: &str, prefix: &str) -> Option<[u16; 2]> {
    let mut found = None;
    for (at, _) in text.match_indices(prefix) {
        let rest = &text[at + prefix.len()..];
        let (major, rest) = rest.split_once('.')?;
        let (minor, _) = rest.split_once(".zip")?;
        // 「1.1」と「1.10」を取り違えないよう、小数点の下は2けただけを受け付ける
        if minor.len() != 2 {
            return None;
        }
        let version = [number(major)?, number(minor)?];
        if found.is_some_and(|f| f != version) {
            return None;
        }
        found = Some(version);
    }
    found
}

/// マウス本体の、部品の場所と番号。最初は必ず0番の部品。
fn scyrox_versions(text: &str, product: u16) -> Option<Vec<(usize, u16)>> {
    let (_, mouse) = text.split_once(r#""mouse":{"#)?;
    let (head, parts) = mouse.split_once(r#""parts":["#)?;
    if head.contains('{') || !head.contains(&format!(r#""pid":{product},"#)) {
        return None;
    }
    let (parts, _) = parts.split_once(']')?;
    let field = |part: &str, name: &str| {
        let (_, rest) = part.split_once(name)?;
        let end = rest.find(|c: char| !c.is_ascii_digit())?;
        number(&rest[..end])
    };
    let list: Option<Vec<_>> = (parts.split('}').filter(|p| !p.is_empty()))
        .map(|p| {
            let slot = usize::from(field(p, r#""slot":"#)?);
            Some((slot, field(p, r#""version":"#)?))
        })
        .collect();
    list.filter(|l| l.first().is_some_and(|p| p.0 == 0) && l.iter().all(|p| p.0 < 2))
}

fn number(text: &str) -> Option<u16> {
    let digits = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| text.parse().ok()).flatten()
}

/// 自動で調べてよいか。
pub fn is_enabled(folder: &Path) -> bool {
    !folder.join(OFF).exists()
}

pub fn set_enabled(folder: &Path, enabled: bool) -> std::io::Result<()> {
    if enabled {
        std::fs::remove_file(folder.join(OFF))
    } else {
        std::fs::create_dir_all(folder)?;
        std::fs::write(
            folder.join(OFF),
            "このファイルがある間は、新しいファームウェアを調べません。\n",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::load_all;

    fn source_of(name: &str) -> Source {
        let mut all = load_all().into_iter();
        all.find(|d| d.name == name).unwrap().latest.unwrap()
    }

    const PAGE: &str = r#"<a href="//img.example/Endgame_Gear_OP1_8k_v2_Configuration_Tool_v1.07.zip">
        <a href="https://img.example/Endgame_Gear_OP1_8k_v2_Firmware_Updater_1.10.zip">"#;

    #[test]
    fn op1_is_compared_with_the_file_name() {
        let source = source_of("OP1 8k v2");
        let check = |release| compare(&source, PAGE, release, None).unwrap();
        let old = check(0x0107);
        assert_eq!(
            (old.current.as_str(), old.latest.as_str()),
            ("1.07", "1.10")
        );
        assert!(old.newer);
        assert!(!check(0x0110).newer && !check(0x0111).newer && !check(0x0200).newer);
    }

    /// 読み間違えるくらいなら、何も知らせない。
    #[test]
    fn unexpected_pages_are_errors() {
        let source = source_of("OP1 8k v2");
        for page in [
            String::new(),
            PAGE.replace("1.10", "1.1"),
            PAGE.replace("1.10", "new"),
            format!("{PAGE}{}", PAGE.replace("1.10", "1.11")),
        ] {
            assert!(compare(&source, &page, 0x0107, None).is_err(), "{page}");
        }
        assert!(compare(&source, PAGE, 0x010A, None).is_err());

        let source = source_of("V12M Ultra");
        for page in [
            String::new(),
            REPLY.replace(r#""pid":9"#, r#""pid":7"#),
            REPLY.replace(r#""slot":0"#, r#""slot":5"#),
            REPLY.replace(r#""version":24"#, r#""version":"x""#),
        ] {
            assert!(
                compare(&source, &page, 10, Some([20, 0])).is_err(),
                "{page}"
            );
        }
        assert!(compare(&source, REPLY, 10, None).is_err());
    }

    /// 公式の返事と同じ形。
    const REPLY: &str = r#"{"vid":14682,"pid":10,"release":{"mousePid":9,"mouse":{"fileName":"a.bin","vid":14682,"pid":9,"project":"x","parts":[{"slot":0,"chip":"Nordic","version":24,"size":1}],"force":true},"receiver":{"vid":14682,"pid":10,"parts":[{"slot":0,"version":99}]}}}"#;

    #[test]
    fn v12m_is_compared_with_the_mouse_part() {
        let source = source_of("V12M Ultra");
        let check = |parts| compare(&source, REPLY, 10, Some(parts)).unwrap();
        assert_eq!(
            check([23, 0]),
            Check {
                current: "23".to_owned(),
                latest: "24".to_owned(),
                newer: true
            }
        );
        assert!(!check([24, 0]).newer && !check([25, 0]).newer);
    }

    #[test]
    fn checking_can_be_turned_off() {
        let folder = std::env::temp_dir().join(format!("perihub-latest-{}", std::process::id()));
        assert!(is_enabled(&folder));
        set_enabled(&folder, false).unwrap();
        assert!(!is_enabled(&folder));
        set_enabled(&folder, true).unwrap();
        assert!(is_enabled(&folder));
        std::fs::remove_dir(&folder).unwrap();
    }

    /// 番号の付け方を確かめた機種だけにする。増やすときは、ここも直す。
    #[test]
    fn only_verified_models_are_checked() {
        let all = load_all();
        let found: Vec<_> = all.iter().filter(|d| d.latest.is_some()).collect();
        let names: Vec<_> = found.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["OP1 8k v2", "V12M Ultra"]);
        for source in found.iter().filter_map(|d| d.latest.as_ref()) {
            assert!(source.url.starts_with("https://") && source.page.starts_with("https://"));
        }
    }

    #[test]
    #[ignore = "ネットにつなぐ"]
    fn reads_official_pages() {
        println!(
            "{:?}",
            check(&source_of("OP1 8k v2"), 0x0107, None).unwrap()
        );
        println!(
            "{:?}",
            check(&source_of("V12M Ultra"), 10, Some([1, 0])).unwrap()
        );
    }
}
