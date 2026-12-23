//! キーが反応するかを確かめる画面。機器の設定は読まず、何も送らない。

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, FontId, Layout, Rect, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo,
    pos2, vec2,
};

use crate::definition::{Definition, Field, Key};
use crate::key_input::{Event, Listener};
use crate::theme::{Theme, bold, bold_font};
use crate::widgets;

/// 最近の入力として残す数
const HISTORY: usize = 8;

#[derive(Default)]
struct Results {
    /// 押している間のキーと、押し始めた時刻
    pressed: HashMap<u16, Instant>,
    counts: HashMap<u16, u32>,
    /// 離したキーと、押していた時間。新しい順。
    history: VecDeque<(u16, Duration)>,
}

impl Results {
    fn apply(&mut self, event: Event) {
        if event.down {
            // 押しっぱなしの間は、同じ合図が何度も届く
            if self.pressed.contains_key(&event.scan) {
                return;
            }
            self.pressed.insert(event.scan, event.at);
            *self.counts.entry(event.scan).or_default() += 1;
        } else if let Some(start) = self.pressed.remove(&event.scan) {
            let time = event.at.saturating_duration_since(start);
            self.history.push_front((event.scan, time));
            self.history.truncate(HISTORY);
        }
    }
}

/// 入力テストの画面を開いている間だけ持つ。
pub struct KeyTest {
    /// 見本を出しているときは `None`
    listener: Option<Result<Listener, String>>,
    results: Results,
}

impl KeyTest {
    pub fn start(ctx: &egui::Context, definition: &Definition) -> Self {
        let listener = Listener::start(ctx, definition.vendor_id, definition.product_id);
        Self {
            listener: Some(listener),
            ..Self::silent()
        }
    }

    /// 実際の入力は受け取らない。
    pub fn silent() -> Self {
        Self {
            listener: None,
            results: Results::default(),
        }
    }

    #[cfg(test)]
    pub fn apply(&mut self, event: Event) {
        self.results.apply(event);
    }

    pub fn show(&mut self, ui: &mut Ui, theme: &Theme, definition: &Definition) {
        match &self.listener {
            Some(Ok(listener)) => {
                for event in listener.events() {
                    self.results.apply(event);
                }
            }
            Some(Err(message)) => {
                ui.colored_label(theme.danger, message);
                return;
            }
            None => {}
        }
        if !ui.input(|i| i.focused) {
            self.results.pressed.clear();
        }
        let keys = definition.settings().find_map(|s| match &s.field {
            Field::Keys { keys, .. } => Some(keys.as_slice()),
            _ => None,
        });
        let Some(keys) = keys else {
            return;
        };

        let results = &self.results;
        let total = keys.iter().filter(|k| k.scan.is_some()).count();
        let is_done = |k: &&Key| k.scan.is_some_and(|s| results.counts.contains_key(&s));
        let done = keys.iter().filter(is_done).count();
        ui.label("キーボードのキーを押してください。反応したキーに色がつきます。");
        let mut reset = false;
        ui.horizontal(|ui| {
            ui.label(bold(format!("反応したキー {done} / {total}"), 16.0));
            if done == total {
                ui.label(bold("全部のキーが反応しました", 14.0).color(theme.accent));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                reset = widgets::plain_button(ui, theme, "最初からやり直す", done > 0).clicked();
            });
        });
        ui.add_space(4.0);
        picture(ui, theme, keys, results);
        ui.label(theme.weak(
            "濃い色は今押しているキー、薄い色は1回以上反応したキー、下の数字は反応した回数です。",
        ));
        ui.add_space(8.0);

        ui.label("最近の入力（新しい順）");
        if results.history.is_empty() {
            ui.label(theme.weak("キーを押して離すと、押していた時間が出ます。"));
        }
        ui.horizontal_wrapped(|ui| {
            for (scan, time) in &results.history {
                let name = keys.iter().find(|k| k.scan == Some(*scan));
                let name = name.map_or_else(
                    || format!("絵にないキー（番号 {scan:04X}）"),
                    |k| k.name.clone(),
                );
                let time = format!("{:.1} ms", time.as_secs_f64() * 1000.0);
                history_box(ui, theme, name, time);
            }
        });
        ui.add_space(8.0);
        ui.label(theme.weak("Fnキーは、単独ではPCに何も送らないため調べられません。Windowsキーを押すと、スタートメニューが開きます。"));
        ui.label(theme.weak("公式ツールでキーの役割を変えている場合は、変えた先のキーに色がつきます。設定は変わりません。"));
        if reset {
            self.results = Results::default();
        }
    }
}

/// 入力1件。先に大きさを決めて、行に入りきらないときは次の行に送る。
fn history_box(ui: &mut Ui, theme: &Theme, name: String, time: String) {
    let painter = ui.painter().clone();
    let name = painter.layout_no_wrap(name, bold_font(14.0), theme.text);
    let time = painter.layout_no_wrap(time, FontId::proportional(12.0), theme.weak);
    let size = vec2(name.size().x + time.size().x + 28.0, 32.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let stroke = Stroke::new(1.0, theme.border);
    painter.rect_stroke(rect, 8, stroke, StrokeKind::Inside);
    let y = |height: f32| rect.center().y - height / 2.0;
    let right = rect.right() - 10.0 - time.size().x;
    painter.galley(pos2(rect.left() + 10.0, y(name.size().y)), name, theme.text);
    painter.galley(pos2(right, y(time.size().y)), time, theme.weak);
}

fn picture(ui: &mut Ui, theme: &Theme, keys: &[Key], results: &Results) {
    let columns = keys.iter().map(|k| k.x + k.w).fold(1.0, f32::max);
    let rows = keys.iter().map(|k| k.y + k.h).fold(1.0, f32::max);
    let unit = (ui.available_width() / columns).min(52.0);
    let (area, _) = ui.allocate_exact_size(vec2(columns * unit, rows * unit), Sense::hover());
    for key in keys {
        let rect = Rect::from_min_size(
            pos2(area.left() + key.x * unit, area.top() + key.y * unit),
            vec2(key.w * unit, key.h * unit),
        )
        .shrink(1.5);
        let count = key.scan.and_then(|s| results.counts.get(&s)).copied();
        let pressed = key.scan.is_some_and(|s| results.pressed.contains_key(&s));
        let (fill, border, text) = match (pressed, count) {
            (true, _) => (theme.accent, theme.accent, theme.on_accent),
            (_, Some(_)) => (theme.accent_soft, theme.accent, theme.text),
            _ if key.scan.is_none() => (theme.background, theme.border, theme.weak),
            _ => (theme.background, theme.border, theme.text),
        };
        let painter = ui.painter_at(rect);
        painter.rect(rect, 5, fill, Stroke::new(1.0, border), StrokeKind::Inside);
        painter.text(
            rect.center() - vec2(0.0, unit * 0.15),
            Align2::CENTER_CENTER,
            &key.name,
            bold_font((unit * 0.26).min(12.0)),
            text,
        );
        let below = match count {
            Some(count) => count.to_string(),
            None if key.scan.is_none() => "対象外".to_owned(),
            None => String::new(),
        };
        painter.text(
            rect.center() + vec2(0.0, unit * 0.2),
            Align2::CENTER_CENTER,
            &below,
            FontId::proportional((unit * 0.22).min(11.0)),
            if pressed { theme.on_accent } else { theme.weak },
        );
        let label = format!("{} {}回", key.name, count.unwrap_or(0));
        let response = ui.interact(
            rect,
            ui.scope_id().with(("test", key.index)),
            Sense::hover(),
        );
        response.widget_info(move || WidgetInfo::labeled(Role::Label, true, &label));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presses_are_counted_once() {
        let mut results = Results::default();
        let start = Instant::now();
        let mut send = |scan, down, millis| {
            let at = start + Duration::from_millis(millis);
            results.apply(Event { scan, down, at });
        };
        send(30, true, 0);
        send(30, true, 500); // 押しっぱなし
        send(31, true, 510);
        send(30, false, 600);
        send(30, true, 700);
        send(30, false, 735);
        send(48, false, 800); // 押したところを見ていないキー
        assert_eq!(results.counts, HashMap::from([(30, 2), (31, 1)]));
        assert_eq!(results.pressed.keys().collect::<Vec<_>>(), [&31]);
        let history: Vec<_> = (results.history.iter())
            .map(|(scan, time)| (*scan, time.as_millis()))
            .collect();
        assert_eq!(history, [(30, 35), (30, 600)]);
    }
}
