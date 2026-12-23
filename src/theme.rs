//! 色とフォント。

use std::ffi::c_void;
use std::os::windows::io::{AsRawHandle, RawHandle};
use std::sync::Arc;

use eframe::egui::{
    self, Color32, FontData, FontDefinitions, FontFamily, FontId, RichText, Stroke, TextStyle,
};

#[derive(Clone, Copy)]
pub struct Theme {
    pub dark: bool,
    pub background: Color32,
    pub card: Color32,
    pub border: Color32,
    pub text: Color32,
    pub weak: Color32,
    pub accent: Color32,
    /// 選択中の部品の背景
    pub accent_soft: Color32,
    /// アクセント色で塗った上に載せる文字
    pub on_accent: Color32,
    pub danger: Color32,
}

pub const DARK: Theme = Theme {
    dark: true,
    background: Color32::from_rgb(0x13, 0x14, 0x16),
    card: Color32::from_rgb(0x1C, 0x1D, 0x21),
    border: Color32::from_rgb(0x2E, 0x30, 0x36),
    text: Color32::from_rgb(0xF2, 0xF3, 0xF5),
    weak: Color32::from_rgb(0x9B, 0x9E, 0xA6),
    accent: Color32::from_rgb(0x2D, 0xD4, 0xBF),
    accent_soft: Color32::from_rgb(0x17, 0x33, 0x32),
    on_accent: Color32::from_rgb(0x08, 0x2F, 0x2B),
    danger: Color32::from_rgb(0xFF, 0x8A, 0x80),
};

pub const LIGHT: Theme = Theme {
    dark: false,
    background: Color32::from_rgb(0xF4, 0xF5, 0xF7),
    card: Color32::WHITE,
    border: Color32::from_rgb(0xD5, 0xD8, 0xDE),
    text: Color32::from_rgb(0x1A, 0x1B, 0x1E),
    weak: Color32::from_rgb(0x5C, 0x60, 0x68),
    accent: Color32::from_rgb(0x0F, 0x76, 0x6E),
    accent_soft: Color32::from_rgb(0xD9, 0xF3, 0xEF),
    on_accent: Color32::WHITE,
    danger: Color32::from_rgb(0xB4, 0x23, 0x18),
};

impl Theme {
    pub fn apply(&self, ctx: &egui::Context) {
        ctx.set_theme(if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        });
        ctx.all_styles_mut(|style| {
            let v = &mut style.visuals;
            v.panel_fill = self.background;
            v.window_fill = self.card;
            v.override_text_color = Some(self.text);
            v.selection.stroke = Stroke::new(1.0, self.accent);
            v.selection.bg_fill = self.accent_soft;
            for w in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
            ] {
                w.corner_radius = 8.into();
            }
            for (name, size) in [
                (TextStyle::Body, 14.0),
                (TextStyle::Button, 14.0),
                (TextStyle::Small, 12.0),
            ] {
                style.text_styles.insert(name, FontId::proportional(size));
            }
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(14.0, 8.0);
        });
    }

    pub fn weak(&self, text: impl Into<String>) -> RichText {
        RichText::new(text).size(12.0).color(self.weak)
    }
}

pub fn bold(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text).font(bold_font(size))
}

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileMappingW(
        file: RawHandle,
        security: *const c_void,
        protect: u32,
        size_high: u32,
        size_low: u32,
        name: *const u16,
    ) -> RawHandle;
    fn MapViewOfFile(
        mapping: RawHandle,
        access: u32,
        offset_high: u32,
        offset_low: u32,
        size: usize,
    ) -> *const u8;
    fn CloseHandle(handle: RawHandle) -> i32;
}

/// ファイルを、読むだけの形でメモリに割り当てる。割り当ては、アプリを閉じるまで残す。
///
/// 日本語フォントは2つで27MBあるが、これなら使った部分だけが読み込まれ、
/// ほかのアプリとも共有される。
fn map_file(path: &str) -> Option<&'static [u8]> {
    const PAGE_READONLY: u32 = 0x02;
    const FILE_MAP_READ: u32 = 0x04;

    let file = std::fs::File::open(path).ok()?;
    let len = usize::try_from(file.metadata().ok()?.len()).ok()?;
    // SAFETY: 開いているファイルを、読むだけで割り当てる。空のファイルなら失敗し、0が返る
    let view = unsafe {
        let mapping = CreateFileMappingW(
            file.as_raw_handle(),
            std::ptr::null(),
            PAGE_READONLY,
            0,
            0,
            std::ptr::null(),
        );
        if mapping.is_null() {
            return None;
        }
        let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        // 割り当てが残っている間は、閉じても使える
        CloseHandle(mapping);
        view
    };
    // SAFETY: ファイル全体（`len`バイト）を割り当て、アプリを閉じるまで解放しない。
    // 割り当てている間、Windowsはこのファイルを短くさせない
    (!view.is_null()).then(|| unsafe { std::slice::from_raw_parts(view, len) })
}

/// Windowsに入っている日本語フォントを使う。なければ標準のフォントのまま表示する。
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let default = fonts.families[&FontFamily::Proportional].clone();

    // 数字は、1つのファイルに入っている複数のフォントのうち何番目か（1 = Yu Gothic UI）
    for (name, path, index) in [
        ("yu-regular", r"C:\Windows\Fonts\YuGothM.ttc", 1),
        ("yu-bold", r"C:\Windows\Fonts\YuGothB.ttc", 1),
    ] {
        if let Some(bytes) = map_file(path) {
            let mut data = FontData::from_static(bytes);
            data.index = index;
            fonts.font_data.insert(name.to_owned(), Arc::new(data));
        }
    }
    for (family, name) in [
        (FontFamily::Proportional, "yu-regular"),
        (FontFamily::Name("bold".into()), "yu-bold"),
    ] {
        let mut list = default.clone();
        if fonts.font_data.contains_key(name) {
            list.insert(0, name.to_owned());
        }
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
}

#[cfg(test)]
mod tests {
    #[test]
    fn mapped_file_is_the_same() {
        for path in ["Cargo.toml", r"C:\Windows\Fonts\YuGothM.ttc"] {
            if let Ok(bytes) = std::fs::read(path) {
                assert!(super::map_file(path) == Some(&bytes[..]), "{path}");
            }
        }
        assert!(super::map_file("no-such-file").is_none());
    }
}
