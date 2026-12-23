//! 画面の部品。機器とのやり取りはしない。

use eframe::egui::{
    self, Align2, Button, Color32, CursorIcon, Frame, Margin, Mesh, Painter, Pos2, Rect, Response,
    RichText, Role, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

use crate::definition::{Kind, Place};
use crate::theme::{Theme, bold, bold_font};

pub fn card<R>(ui: &mut Ui, theme: &Theme, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_marked(ui, theme, title, false, add)
}

/// `marked` なら、枠を目立たせる。
pub fn card_marked<R>(
    ui: &mut Ui,
    theme: &Theme,
    title: &str,
    marked: bool,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let stroke = if marked { theme.accent } else { theme.border };
    Frame::new()
        .fill(theme.card)
        .stroke(Stroke::new(1.0, stroke))
        .corner_radius(12)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(bold(title, 15.0));
            ui.add_space(4.0);
            add(ui)
        })
        .inner
}

/// 目立たせるボタン
pub fn primary_button(ui: &mut Ui, theme: &Theme, text: &str, enabled: bool) -> Response {
    let button = Button::new(bold(text, 14.0).color(theme.on_accent))
        .fill(theme.accent)
        .stroke(Stroke::NONE)
        .corner_radius(8);
    ui.add_enabled(enabled, button)
}

pub fn plain_button(ui: &mut Ui, theme: &Theme, text: &str, enabled: bool) -> Response {
    let button = Button::new(text)
        .fill(theme.card)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(8);
    ui.add_enabled(enabled, button)
}

/// 下線つきのタブ
pub fn tab(ui: &mut Ui, theme: &Theme, text: &str, selected: bool) -> Response {
    let color = if selected { theme.text } else { theme.weak };
    let label = if selected {
        bold(text, 14.0)
    } else {
        RichText::new(text)
    };
    let button = Button::new(label.color(color))
        .frame(false)
        .min_size(vec2(0.0, 34.0));
    let response = ui.add(button);
    if selected {
        let r = response.rect;
        let line = Rect::from_min_max(pos2(r.left(), r.bottom() - 2.0), r.max);
        ui.painter().rect_filled(line, 1, theme.accent);
    }
    let text = text.to_owned();
    response.widget_info(move || WidgetInfo::selected(Role::Button, true, selected, &text));
    response
}

/// 横に並べる候補の幅。少し縮めれば1行に収まるときは縮める。
pub fn option_width<'a>(ui: &Ui, labels: impl Iterator<Item = &'a str> + Clone) -> f32 {
    const NORMAL: f32 = 88.0;
    let count = labels.clone().count().max(1) as f32;
    let gaps = ui.spacing().item_spacing.x * (count - 1.0);
    let fit = ((ui.available_width() - gaps) / count).floor();
    let text = labels
        .map(|l| {
            let font = bold_font(14.0);
            ui.painter()
                .layout_no_wrap(l.to_owned(), font, Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    let needed = text + 16.0;
    if fit >= needed {
        fit.min(NORMAL.max(needed))
    } else {
        NORMAL.max(needed)
    }
}

/// 候補の1つ。`enabled` がfalseなら表示だけで、押しても変わらない。
pub fn option_box(
    ui: &mut Ui,
    theme: &Theme,
    text: &str,
    selected: bool,
    enabled: bool,
) -> Response {
    option_box_sized(ui, theme, text, selected, enabled, vec2(88.0, 36.0))
}

pub fn option_box_sized(
    ui: &mut Ui,
    theme: &Theme,
    text: &str,
    selected: bool,
    enabled: bool,
    size: egui::Vec2,
) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let active = enabled && (response.hovered() || response.has_focus());
    let (fill, stroke) = if selected {
        (theme.accent_soft, theme.accent)
    } else if active {
        (theme.background, theme.text)
    } else {
        (theme.background, theme.border)
    };
    ui.painter()
        .rect(rect, 8, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    let (font, color) = if selected {
        (bold_font(14.0), theme.text)
    } else if enabled {
        (egui::FontId::proportional(14.0), theme.text)
    } else {
        (egui::FontId::proportional(14.0), theme.weak)
    };
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, font, color);
    let text = text.to_owned();
    response.widget_info(move || WidgetInfo::selected(Role::RadioButton, enabled, selected, &text));
    response
}

/// オン・オフのスイッチ。`enabled` がfalseなら表示だけで、押しても変わらない。
pub fn switch(ui: &mut Ui, theme: &Theme, label: &str, on: bool, enabled: bool) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(38.0, 20.0), sense);
    let (fill, knob_x, knob) = if on {
        (theme.accent, rect.right() - 10.0, Color32::WHITE)
    } else {
        (theme.border, rect.left() + 10.0, theme.weak)
    };
    ui.painter().rect_filled(rect, 10, fill);
    ui.painter()
        .circle_filled(pos2(knob_x, rect.center().y), 7.0, knob);
    if enabled && (response.hovered() || response.has_focus()) {
        let stroke = Stroke::new(1.0, theme.text);
        ui.painter()
            .rect_stroke(rect, 10, stroke, StrokeKind::Outside);
    }
    let label = label.to_owned();
    response.widget_info(move || WidgetInfo::selected(Role::CheckBox, enabled, on, &label));
    response
}

/// 左側の一覧に出す機器
pub fn device_entry(
    ui: &mut Ui,
    theme: &Theme,
    kind: Option<Kind>,
    name: &str,
    status: &str,
    selected: bool,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::click());
    let hovered = response.hovered() || response.has_focus();
    let (fill, stroke) = if selected {
        (theme.accent_soft, theme.accent)
    } else if hovered {
        (theme.card, theme.weak)
    } else {
        (theme.card, theme.border)
    };
    ui.painter()
        .rect(rect, 8, fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
    icon(
        ui.painter(),
        rect.left_center() + vec2(22.0, 0.0),
        kind,
        theme.weak,
    );

    let painter = ui.painter_at(rect.shrink(8.0));
    let left = rect.left() + 44.0;
    painter.text(
        pos2(left, rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        name,
        bold_font(14.0),
        theme.text,
    );
    painter.text(
        pos2(left, rect.center().y + 11.0),
        Align2::LEFT_CENTER,
        status,
        egui::FontId::proportional(12.0),
        theme.weak,
    );
    let text = format!("{name}、{status}");
    response.widget_info(move || WidgetInfo::selected(Role::Button, true, selected, &text));
    // 長い名前は途中で切れるので、マウスを載せると全体を出す
    response.on_hover_text(name)
}

fn icon(painter: &Painter, c: Pos2, kind: Option<Kind>, color: Color32) {
    let stroke = Stroke::new(1.5, color);
    let outline = |size, radius: u8| {
        painter.rect_stroke(
            Rect::from_center_size(c, size),
            radius,
            stroke,
            StrokeKind::Middle,
        );
    };
    match kind {
        Some(Kind::Mouse) => {
            outline(vec2(12.0, 18.0), 6);
            painter.line_segment([c - vec2(0.0, 6.0), c - vec2(0.0, 2.0)], stroke);
        }
        Some(Kind::Keyboard) => {
            outline(vec2(20.0, 13.0), 3);
            for x in [-6.0, -2.0, 2.0, 6.0] {
                painter.circle_filled(c + vec2(x, -2.5), 1.0, color);
            }
            painter.line_segment([c + vec2(-4.0, 2.5), c + vec2(4.0, 2.5)], stroke);
        }
        Some(Kind::Dac) => {
            outline(vec2(10.0, 18.0), 3);
            painter.circle_stroke(c + vec2(0.0, 3.0), 2.5, stroke);
            painter.circle_filled(c - vec2(0.0, 5.0), 1.2, color);
        }
        Some(Kind::Gamepad) => {
            outline(vec2(22.0, 13.0), 6);
            painter.line_segment([c - vec2(7.5, 0.0), c - vec2(2.5, 0.0)], stroke);
            painter.line_segment([c - vec2(5.0, 2.5), c - vec2(5.0, -2.5)], stroke);
            painter.circle_filled(c + vec2(4.0, 1.5), 1.2, color);
            painter.circle_filled(c + vec2(7.0, -1.5), 1.2, color);
        }
        None => {
            outline(vec2(14.0, 14.0), 4);
            painter.circle_filled(c, 2.0, color);
        }
    }
}

/// マウスの絵と、各ボタンの今の役割。
pub fn mouse_picture(ui: &mut Ui, theme: &Theme, labels: &[(Place, String, String)]) {
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 240.0), Sense::hover());
    let painter = ui.painter_at(area);
    let body = Rect::from_center_size(area.center(), vec2(124.0, 220.0));
    let line = Stroke::new(1.5, theme.background);
    let round = egui::CornerRadius {
        nw: 52,
        ne: 52,
        sw: 60,
        se: 60,
    };
    painter.rect_filled(body, round, theme.accent.gamma_multiply(0.85));

    // 左右ボタンの境目
    let split = body.top() + 96.0;
    painter.line_segment([pos2(body.left(), split), pos2(body.right(), split)], line);
    painter.line_segment([body.center_top(), pos2(body.center().x, split)], line);
    let wheel = Rect::from_center_size(pos2(body.center().x, body.top() + 48.0), vec2(16.0, 40.0));
    painter.rect(wheel, 8, theme.text, line, StrokeKind::Outside);
    let side =
        |y: f32| Rect::from_min_size(pos2(body.left() - 5.0, body.top() + y), vec2(11.0, 30.0));
    let (front, back) = (side(84.0), side(120.0));
    for r in [front, back] {
        painter.rect(r, 4, theme.text, line, StrokeKind::Outside);
    }

    for (place, name, action) in labels {
        // 絵の中の位置、文字の高さ、右側に書くか
        let (from, y, right) = match place {
            Place::Left => (pos2(body.left() + 30.0, body.top() + 40.0), 30.0, false),
            Place::SideFront => (front.left_center(), 99.0, false),
            Place::SideBack => (back.left_center(), 150.0, false),
            Place::Right => (pos2(body.right() - 30.0, body.top() + 40.0), 30.0, true),
            Place::Wheel => (wheel.center(), 99.0, true),
        };
        let direction = if right { 1.0 } else { -1.0 };
        let to = pos2(area.center().x + direction * 120.0, body.top() + y);
        let elbow = pos2(area.center().x + direction * 88.0, to.y);
        let stroke = Stroke::new(1.0, theme.weak);
        painter.line_segment([from, elbow], stroke);
        painter.line_segment([elbow, to], stroke);
        painter.circle_filled(from, 3.0, theme.weak);

        let align = if right {
            Align2::LEFT_CENTER
        } else {
            Align2::RIGHT_CENTER
        };
        let text_x = to.x + direction * 8.0;
        let small = egui::FontId::proportional(12.0);
        painter.text(pos2(text_x, to.y - 9.0), align, name, small, theme.weak);
        painter.text(
            pos2(text_x, to.y + 9.0),
            align,
            action,
            bold_font(14.0),
            theme.text,
        );
    }
}

/// 色相（度）、彩度と明るさ（0〜1）から色を作る。
pub fn hsv(hue: f32, saturation: f32, value: f32) -> Color32 {
    egui::ecolor::Hsva::new((hue / 360.0).fract(), saturation, value, 1.0).into()
}

/// 色の帯の上で、つまみを動かして選ぶ。位置（0〜1）が変わったら返す。
pub fn color_bar(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    position: f32,
    enabled: bool,
    width: f32,
    color: impl Fn(f32) -> Color32,
) -> Option<f32> {
    const PARTS: u16 = 24;
    let sense = if enabled {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (area, response) = ui.allocate_exact_size(vec2(width, 26.0), sense);
    let text = label.to_owned();
    response.widget_info(move || WidgetInfo::slider(enabled, f64::from(position), &text));
    let bar = Rect::from_center_size(area.center(), vec2(area.width() - 18.0, 12.0));
    let mut mesh = Mesh::default();
    for i in 0..=PARTS {
        let t = f32::from(i) / f32::from(PARTS);
        let x = egui::lerp(bar.x_range(), t);
        let n = mesh.vertices.len() as u32;
        mesh.colored_vertex(pos2(x, bar.top()), color(t));
        mesh.colored_vertex(pos2(x, bar.bottom()), color(t));
        if i > 0 {
            mesh.add_triangle(n - 2, n - 1, n);
            mesh.add_triangle(n - 1, n + 1, n);
        }
    }
    ui.painter().add(mesh);
    let knob = pos2(egui::lerp(bar.x_range(), position), bar.center().y);
    let ring = if enabled { theme.text } else { theme.weak };
    ui.painter()
        .circle(knob, 8.5, color(position), Stroke::new(2.5, ring));
    if !enabled {
        return None;
    }
    let response = response.on_hover_cursor(CursorIcon::ResizeHorizontal);
    let to = response.interact_pointer_pos()?;
    Some(((to.x - bar.left()) / bar.width()).clamp(0.0, 1.0))
}
