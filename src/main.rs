//! 周辺機器一括管理ツール

// 配布用ビルドでは黒いコンソール画面を出さない
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod asus;
mod atk_keyboard;
mod aurora;
mod backup;
mod button;
mod color;
mod compx;
mod corsair;
mod definition;
mod edit;
mod gamesir;
mod glorious;
mod hid;
mod hyperx;
mod icon;
mod key_input;
mod key_test;
mod keyboard;
mod keychron;
mod keys_view;
mod lamzu;
mod latest;
mod link;
mod lock;
mod logitech;
mod mouse;
mod op1;
mod pad_input;
#[path = "../pad-helper/src/keys.rs"]
mod pad_keys;
mod pad_mapping;
mod pad_view;
mod protocol;
mod pulsar;
mod pulsar_xs1;
mod razer;
mod scyrox;
mod scyrox_dongle;
mod scyrox_v12;
#[cfg(test)]
mod snapshot;
mod steelseries;
mod storia;
mod theme;
mod update;
mod value;
mod vaxee;
#[cfg(test)]
mod virtual_device;
mod widgets;
mod wooting;

use eframe::egui;

fn main() -> eframe::Result {
    // 開発用：実機に命令を送らず、見本データで画面を確認する
    let demo = cfg!(debug_assertions) && std::env::args().any(|a| a == "--demo");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(concat!("周辺機器マネージャー ", env!("CARGO_PKG_VERSION")))
            .with_icon(icon::window())
            .with_inner_size([1160.0, 820.0])
            .with_min_inner_size([720.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "周辺機器マネージャー",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(&cc.egui_ctx, demo)))),
    )
}
