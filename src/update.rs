//! ファームウェアの更新の案内と、公式ページを開く処理。
//!
//! このアプリは更新をしない。公式ページをブラウザで開くだけ。

use std::sync::LazyLock;

use eframe::egui::Ui;
use serde::Deserialize;

use crate::definition::{Definition, Software};
use crate::latest::Check;
use crate::theme::Theme;
use crate::{hid, widgets};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Makers {
    makers: Vec<Maker>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Maker {
    name: String,
    /// 公式ページ
    url: String,
    /// 公式ページに書かれている、特に大事な注意
    caution: Option<String>,
}

static MAKERS: LazyLock<Vec<Maker>> = LazyLock::new(|| {
    toml::from_str::<Makers>(include_str!("../definitions/official/makers.toml"))
        .expect("組み込みの一覧が正しいこと（テストで確認）")
        .makers
});

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        window: *const std::ffi::c_void,
        operation: *const u16,
        file: *const u16,
        parameters: *const u16,
        folder: *const u16,
        show: i32,
    ) -> isize;
}

/// いつものブラウザで開く。開くのは、アプリに組み込んだ公式ページだけ。
fn open(url: &str) {
    const SHOW_NORMAL: i32 = 1;

    if !url.starts_with("https://") {
        return;
    }
    let text = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (operation, file) = (text("open"), text(url));
    // SAFETY: どちらの文字も0で終わっていて、呼び出しが終わるまで残っている。
    // 開けなくても、画面に出しているアドレスから自分で開ける
    unsafe {
        ShellExecuteW(
            std::ptr::null(),
            operation.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SHOW_NORMAL,
        )
    };
}

fn link(ui: &mut Ui, theme: &Theme, text: &str, url: &str) {
    ui.add_space(4.0);
    if widgets::primary_button(ui, theme, text, true).clicked() {
        open(url);
    }
    ui.label(theme.weak(url));
}

/// 設定の読み書きに必要な、公式ソフトの案内。
pub fn required_software(ui: &mut Ui, theme: &Theme, software: &Software) {
    ui.label(format!(
        "この機種の設定には、メーカーの公式ソフト「{}」が必要です。消さずに残しておいてください。",
        software.name
    ));
    ui.label(theme.weak(format!(
        "動きを確かめたのは、バージョン{}です。ほかのバージョンでは使えないことがあります。",
        software.version
    )));
    link(ui, theme, "公式ソフトのページを開く", &software.url);
}

/// 今の番号と、公式の最新の番号。
fn show_version(
    ui: &mut Ui,
    theme: &Theme,
    device: &hid::Device,
    definition: &Definition,
    check: Option<&Result<Check, String>>,
    look: bool,
) {
    if let Some(Ok(check)) = check {
        ui.label(format!("今のバージョン番号：{}", check.current));
        ui.label(format!("公式の最新の番号：{}", check.latest));
        if check.newer {
            ui.colored_label(theme.accent, "新しいファームウェアが出ています");
        } else {
            ui.label("最新です");
        }
        return;
    }
    ui.label(format!("今のバージョン番号：{}", device.release_text()));
    let text = match (&definition.latest, check) {
        (None, _) => {
            "この機種が最新かどうかは、自動では調べられません。公式ページの番号と比べてください（番号の付け方が違うこともあります）。"
        }
        (_, Some(Err(message))) => message,
        (_, _) if look => "公式の最新の番号を、まだ調べていません。",
        (_, _) => "公式の最新の番号は、調べない設定になっています。",
    };
    ui.label(theme.weak(text));
}

/// お知らせの中で押されたボタン
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Notice {
    Open,
    /// 今後は知らせない
    Stop,
}

/// 新しいファームウェアが出ているというお知らせ。
pub fn notice(ui: &mut Ui, theme: &Theme, check: &Check) -> Option<Notice> {
    let title = "新しいファームウェアが出ています";
    let clicked = widgets::card_marked(ui, theme, title, true, |ui| {
        ui.label(format!(
            "今は {}、公式の最新は {} です。",
            check.current, check.latest
        ));
        ui.label(theme.weak("困っていなければ、更新しなくても大丈夫です。"));
        let mut clicked = None;
        ui.horizontal(|ui| {
            for (text, notice) in [
                ("更新の案内を見る", Notice::Open),
                ("今後は知らせない", Notice::Stop),
            ] {
                if widgets::plain_button(ui, theme, text, true).clicked() {
                    clicked = Some(notice);
                }
            }
        });
        ui.label(theme.weak("知らせるかどうかは、「更新」のタブでいつでも変えられます。"));
        clicked
    });
    ui.add_space(8.0);
    clicked
}

/// 「更新」のタブの中身。`software` は、設定の読み書きに必要な公式ソフト。
pub fn show(
    ui: &mut Ui,
    theme: &Theme,
    device: &hid::Device,
    definition: &Definition,
    software: Option<&Software>,
    check: Option<&Result<Check, String>>,
    look: &mut bool,
) {
    let Some(maker) = MAKERS.iter().find(|m| m.name == definition.maker) else {
        return;
    };
    widgets::card(
        ui,
        theme,
        "ファームウェア（機器の中のプログラム）の更新",
        |ui| {
            show_version(ui, theme, device, definition, check, *look);
            link(
                ui,
                theme,
                &format!("{}の公式ページを開く", definition.maker),
                definition.latest.as_ref().map_or(&maker.url, |s| &s.page),
            );
            ui.label(theme.weak("ブラウザで開きます。更新は、公式ページの方法で行ってください。"));
            if definition.latest.is_some() {
                ui.add_space(4.0);
                ui.checkbox(look, "新しいファームウェアが出たら知らせる");
                ui.label(theme.weak(
                    "起動したときや挿し直したときに、公式サイトを1回読みます。機器の設定は送りません。勝手に更新することもありません。",
                ));
            }
        },
    );
    ui.add_space(8.0);
    widgets::card(ui, theme, "更新する前に読んでください", |ui| {
        if let Some(caution) = &maker.caution {
            ui.colored_label(theme.danger, caution);
        }
        for text in [
            "困っていなければ、更新しなくても大丈夫です。",
            "機種とレシーバーに合うものだけを使ってください。間違えると、動かなくなることがあります。",
            "更新が終わるまで、ケーブルを抜いたり、電源を切ったりしないでください。",
            "更新すると、機器の設定が消えたり、このアプリで設定を変えられなくなったりすることがあります。",
        ] {
            ui.label(format!("・{text}"));
        }
    });
    if let Some(software) = software {
        ui.add_space(8.0);
        widgets::card(ui, theme, "必要な公式ソフト", |ui| {
            required_software(ui, theme, software);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::load_all;

    #[test]
    fn every_maker_has_an_official_page() {
        let definitions = load_all();
        for d in &definitions {
            let count = MAKERS.iter().filter(|m| m.name == d.maker).count();
            assert_eq!(count, 1, "{}", d.maker);
        }
        for maker in MAKERS.iter() {
            assert!(definitions.iter().any(|d| d.maker == maker.name));
        }
        let software = definitions.iter().filter_map(|d| d.requires.as_ref());
        let urls = MAKERS
            .iter()
            .map(|m| &m.url)
            .chain(software.map(|s| &s.url));
        for url in urls {
            assert!(url.starts_with("https://") && !url.contains(char::is_whitespace));
        }
    }
}
