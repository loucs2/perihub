//! コントローラーの絵。部分を押して選び、デッドゾーンは絵の上で直接動かせる。
//!
//! 部品の配置は、公式ソフトのこの機種の画面に合わせている（絵は自前で描く）。
//! ここで変わるのは画面の内容だけで、機器には何も送らない。

use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontId, Id, Mesh, Painter, Pos2, Rect, Response, Role,
    Sense, Shape, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob, vec2,
};

use crate::definition::{Definition, Field, PadButton, Part, Range};
use crate::edit::{self, End};
use crate::pad_input::{Button, Input};
use crate::theme::{Theme, bold_font};
use crate::{pad_keys, value, widgets};

/// つまみから、これだけ離れていてもつかめる
const GRAB: f32 = 16.0;
/// 左右に置く、図や割り当ての幅
const SIDE: f32 = 200.0;
const DIAL: f32 = 78.0;
/// 絵の元の大きさ。上の70は、トリガーを出す場所。
const PAD: Vec2 = vec2(881.0, 670.0);
const TOP: f32 = 70.0;
/// 割り当ての表示1つ分の高さ
const CHIP: f32 = 34.0;

/// 今の割り当てを、絵のまわりに出すときの情報
pub struct Mapping<'a> {
    pub offset: usize,
    pub buttons: &'a [PadButton],
}

pub struct PadView<'a> {
    pub theme: &'a Theme,
    pub definition: &'a Definition,
    pub selected: Option<Part>,
    pub editable: bool,
    pub input: Option<&'a Input>,
    pub mapping: Option<Mapping<'a>>,
}

impl PadView<'_> {
    /// 絵を描く。押された部分があれば返す。
    pub fn show(&self, ui: &mut Ui, mut data: Option<&mut [u8]>) -> Option<Part> {
        let width = ui.available_width();
        // 狭い画面では、左右の図は出さない（下の項目で変えられる）
        let with_sides = width >= SIDE * 2.0 + 300.0;
        let side = if with_sides { SIDE + 16.0 } else { 0.0 };
        let scale = ((width - side * 2.0) / PAD.x).clamp(0.3, 0.56);
        let chips = with_sides && self.mapping.is_some();
        let above = if chips { CHIP + 10.0 } else { 0.0 };
        let height = (PAD.y * scale).max(if with_sides { 276.0 } else { 0.0 }) + above;
        let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let center = area.center() + vec2(0.0, above / 2.0);
        let picture = Picture {
            view: self,
            area: Rect::from_center_size(center, PAD * scale),
            scale,
        };

        let mut clicked = picture.show(ui, data.as_deref());
        if chips {
            return clicked.or(picture.chips(ui, area, data.as_deref()));
        }
        if !with_sides || self.mapping.is_some() {
            return clicked;
        }
        for (i, trigger, stick) in [
            (0, Part::LeftTrigger, Part::LeftStick),
            (1, Part::RightTrigger, Part::RightStick),
        ] {
            let left = if i == 0 {
                area.left()
            } else {
                area.right() - SIDE
            };
            let side = SideView {
                theme: self.theme,
                column: Rect::from_min_size(pos2(left, area.top()), vec2(SIDE, height)),
                right: i == 1,
                pad: picture.area,
                scale,
                selected: self.selected,
                editable: self.editable,
            };
            let level = self.input.map(|v| v.triggers[i]);
            let range = range_of(self.definition, trigger);
            if side.gauge(ui, trigger, range, &mut data, level) {
                clicked = Some(trigger);
            }
            let position = self.input.map(|v| v.sticks[i]);
            let range = range_of(self.definition, stick);
            if side.dial(ui, stick, range, &mut data, position) {
                clicked = Some(stick);
            }
        }
        clicked
    }
}

/// その場所のカードにある、最初の「始まりと終わり」の項目（デッドゾーン）
fn range_of(definition: &Definition, part: Part) -> Option<&Range> {
    let mut cards = definition.tabs.iter().flat_map(|t| &t.cards);
    let card = cards.find(|c| c.part == Some(part))?;
    card.settings.iter().find_map(|s| match &s.field {
        Field::Range(range) => Some(range),
        _ => None,
    })
}

fn part_name(part: Part) -> &'static str {
    match part {
        Part::LeftTrigger => "左トリガー（LT）",
        Part::RightTrigger => "右トリガー（RT）",
        Part::LeftStick => "左スティック",
        Part::RightStick => "右スティック",
        Part::Grips => "振動",
        Part::Home => "ホームボタンのライト",
        Part::A => "A",
        Part::B => "B",
        Part::X => "X",
        Part::Y => "Y",
        Part::LeftBumper => "LB",
        Part::RightBumper => "RB",
        Part::Up => "十字キーの上",
        Part::Down => "十字キーの下",
        Part::Left => "十字キーの左",
        Part::Right => "十字キーの右",
        Part::View => "Viewボタン",
        Part::Menu => "Menuボタン",
        Part::Capture => "撮影ボタン",
        Part::L4 => "L4（背面の左）",
        Part::R4 => "R4（背面の右）",
    }
}

/// Windowsに届く入力のうち、この場所のもの。撮影と背面のボタンは届かない。
fn input_button(part: Part) -> Option<Button> {
    Some(match part {
        Part::A => Button::A,
        Part::B => Button::B,
        Part::X => Button::X,
        Part::Y => Button::Y,
        Part::LeftBumper => Button::LeftBumper,
        Part::RightBumper => Button::RightBumper,
        Part::Up => Button::Up,
        Part::Down => Button::Down,
        Part::Left => Button::Left,
        Part::Right => Button::Right,
        Part::View => Button::View,
        Part::Menu => Button::Menu,
        Part::LeftStick => Button::LeftStick,
        Part::RightStick => Button::RightStick,
        _ => return None,
    })
}

/// 本体の中の位置
const fn at(x: f32, y: f32) -> Pos2 {
    pos2(x, y + TOP)
}

fn mirror(r: Rect) -> Rect {
    Rect::from_min_max(
        pos2(PAD.x - r.right(), r.top()),
        pos2(PAD.x - r.left(), r.bottom()),
    )
}

/// 十字キーの中心と、丸い台の半径
const CROSS: Pos2 = at(327.0, 307.0);
const CROSS_RADIUS: f32 = 74.0;
/// 十字キーの腕の太さと長さ
const ARM: Vec2 = vec2(46.0, 43.0);

/// 絵の中の位置と大きさ
fn part_rect(part: Part) -> Rect {
    let around = |c: Pos2, w: f32, h: f32| Rect::from_center_size(c, vec2(w, h));
    let arm = |x: f32, y: f32| {
        let offset = vec2(x, y) * (ARM.x + ARM.y) / 2.0;
        let size = if x == 0.0 { ARM } else { vec2(ARM.y, ARM.x) };
        Rect::from_center_size(CROSS + offset, size)
    };
    let back = Rect::from_min_size(at(281.0, 440.0), vec2(114.0, 80.0));
    match part {
        Part::LeftTrigger => Rect::from_min_max(at(166.0, -66.0), at(268.0, 0.0)),
        Part::RightTrigger => mirror(part_rect(Part::LeftTrigger)),
        Part::LeftBumper => Rect::from_min_max(at(158.0, -4.0), at(274.0, 46.0)),
        Part::RightBumper => mirror(part_rect(Part::LeftBumper)),
        Part::LeftStick => around(at(209.0, 189.0), 124.0, 124.0),
        Part::RightStick => around(at(554.0, 307.0), 124.0, 124.0),
        Part::Grips => around(at(92.0, 495.0), 118.0, 64.0),
        Part::Home => around(at(441.0, 90.0), 60.0, 60.0),
        Part::View => around(at(355.0, 110.0), 46.0, 60.0),
        Part::Menu => mirror(part_rect(Part::View)),
        Part::Capture => around(at(441.0, 154.0), 54.0, 27.0),
        Part::Y => around(at(670.0, 135.0), 57.0, 57.0),
        Part::X => around(at(613.0, 192.0), 57.0, 57.0),
        Part::B => around(at(727.0, 192.0), 57.0, 57.0),
        Part::A => around(at(670.0, 249.0), 57.0, 57.0),
        Part::Up => arm(0.0, -1.0),
        Part::Down => arm(0.0, 1.0),
        Part::Left => arm(-1.0, 0.0),
        Part::Right => arm(1.0, 0.0),
        Part::L4 => back,
        Part::R4 => mirror(back),
    }
}

/// 本体の左半分の輪郭。右半分は鏡写しにする。
const UPPER: [(f32, f32); 15] = [
    (0.0, 450.0),
    (5.0, 408.0),
    (14.0, 366.0),
    (28.0, 314.0),
    (42.0, 262.0),
    (56.0, 214.0),
    (70.0, 172.0),
    (84.0, 135.0),
    (98.0, 105.0),
    (112.0, 82.0),
    (126.0, 64.0),
    (142.0, 50.0),
    (164.0, 39.0),
    (275.0, 20.0),
    (440.5, 16.0),
];
const LOWER: [(f32, f32); 16] = [
    (0.0, 456.0),
    (5.0, 503.0),
    (14.0, 533.0),
    (28.0, 556.0),
    (42.0, 571.0),
    (56.0, 581.0),
    (72.0, 589.0),
    (92.0, 592.0),
    (112.0, 588.0),
    (127.0, 578.0),
    (141.0, 565.0),
    (224.0, 464.0),
    (250.0, 436.0),
    (270.0, 423.0),
    (292.0, 418.0),
    (440.5, 418.0),
];

fn height_at(line: &[(f32, f32)], x: f32) -> f32 {
    let x = x.min(PAD.x - x);
    let i = line.partition_point(|p| p.0 < x).clamp(1, line.len() - 1);
    let ((x0, y0), (x1, y1)) = (line[i - 1], line[i]);
    egui::lerp(y0..=y1, ((x - x0) / (x1 - x0)).clamp(0.0, 1.0))
}

/// 絵のまわりに出す割り当て。上から順。
const LEFT_CHIPS: [Part; 7] = [
    Part::LeftTrigger,
    Part::LeftBumper,
    Part::LeftStick,
    Part::Up,
    Part::Left,
    Part::Down,
    Part::Right,
];
const RIGHT_CHIPS: [Part; 7] = [
    Part::RightTrigger,
    Part::RightBumper,
    Part::Y,
    Part::B,
    Part::A,
    Part::X,
    Part::RightStick,
];

/// 画面の上に置いた絵
struct Picture<'a> {
    view: &'a PadView<'a>,
    area: Rect,
    scale: f32,
}

/// 押せる部分の色
struct Look {
    fill: Color32,
    stroke: Stroke,
    text: Color32,
}

impl Picture<'_> {
    fn point(&self, p: Pos2) -> Pos2 {
        self.area.min + p.to_vec2() * self.scale
    }

    fn place(&self, r: Rect) -> Rect {
        Rect::from_min_max(self.point(r.min), self.point(r.max))
    }

    fn edge(&self) -> Color32 {
        self.view
            .theme
            .border
            .lerp_to_gamma(self.view.theme.weak, 0.55)
    }

    /// 画面に出す名前。割り当ての画面では、今の割り当ても出す。
    fn label(&self, part: Part, data: Option<&[u8]>) -> String {
        match self.assignment(part, data) {
            Some((name, text, _)) => format!("{name}：{text}"),
            None => part_name(part).to_owned(),
        }
    }

    /// ボタンの名前、今の割り当て、元の役割から変わっているか
    fn assignment(&self, part: Part, data: Option<&[u8]>) -> Option<(&str, String, bool)> {
        let mapping = self.view.mapping.as_ref()?;
        let i = mapping.buttons.iter().position(|b| b.part == part)?;
        let name = mapping.buttons[i].name.as_str();
        let Some(data) = data else {
            return Some((name, "―".to_owned(), false));
        };
        let key = pad_keys::get(data, mapping.offset, i);
        let changed = key != pad_keys::pad(pad_keys::BUTTONS[i], &[]);
        Some((name, value::pad_key(mapping.buttons, i, &key), changed))
    }

    /// 押せる部分を調べて、色を決める。押されていれば `clicked` に入れる。
    fn look(
        &self,
        ui: &Ui,
        part: Part,
        area: Rect,
        label: &str,
        clicked: &mut Option<Part>,
    ) -> Look {
        let theme = self.view.theme;
        let id = ui.scope_id().with(("pad", part, area.left() as i32));
        let response = ui.interact(area, id, Sense::click());
        let active = self.view.selected == Some(part);
        let text = label.to_owned();
        response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, &text));
        let focus = response.hovered() || response.has_focus();
        if response
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(label)
            .clicked()
        {
            *clicked = Some(part);
        }
        let pressed = input_button(part)
            .is_some_and(|b| self.view.input.is_some_and(|input| input.is_pressed(b)));
        let stroke = match (active, focus) {
            (true, _) => Stroke::new(2.0, theme.accent),
            (_, true) => Stroke::new(1.5, theme.text),
            _ => Stroke::new(1.0, self.edge()),
        };
        let (fill, text) = match (pressed, active, focus) {
            (true, ..) => (theme.accent, theme.on_accent),
            (_, true, _) => (theme.accent_soft, theme.text),
            (_, _, true) => (theme.card, theme.text),
            _ => (theme.background, theme.weak),
        };
        Look { fill, stroke, text }
    }

    fn show(&self, ui: &Ui, data: Option<&[u8]>) -> Option<Part> {
        let theme = self.view.theme;
        let painter = ui.painter().clone();
        let mut clicked = None;
        let mut look = |part: Part| {
            let area = self.place(part_rect(part));
            let label = self.label(part, data);
            (area, self.look(ui, part, area, &label, &mut clicked))
        };
        let small = |size: f32| bold_font((size * self.scale).max(9.0));

        // 本体の後ろにあるもの：トリガー、LB・RB、背面のボタン
        for (i, part) in [Part::LeftTrigger, Part::RightTrigger]
            .into_iter()
            .enumerate()
        {
            let (r, look) = look(part);
            let round = egui::CornerRadius {
                nw: 14,
                ne: 14,
                sw: 2,
                se: 2,
            };
            painter.rect(r, round, look.fill, look.stroke, StrokeKind::Inside);
            // 押した分だけ下から色がつく
            let level = self.view.input.map_or(0.0, |v| v.triggers[i]);
            if level > 0.0 {
                let top = r.bottom() - r.height() * level;
                let filled = Rect::from_min_max(pos2(r.left(), top), r.max);
                let clip = painter.with_clip_rect(filled.intersect(painter.clip_rect()));
                clip.rect_filled(r.shrink(2.0), round, theme.accent.gamma_multiply(0.6));
            }
            let name = ["LT", "RT"][i];
            painter.text(
                r.center() - vec2(0.0, 2.0),
                Align2::CENTER_CENTER,
                name,
                small(24.0),
                theme.text,
            );
        }
        for (part, name) in [(Part::LeftBumper, "LB"), (Part::RightBumper, "RB")] {
            let (r, look) = look(part);
            painter.rect(r, 8, look.fill, look.stroke, StrokeKind::Inside);
            let text = r.center_top() + vec2(0.0, 13.0 * self.scale);
            painter.text(text, Align2::CENTER_CENTER, name, small(17.0), look.text);
        }
        self.back_buttons(&painter, &mut look);
        self.body(&painter);

        // スティック。倒した方向に動く。
        for (i, part) in [Part::LeftStick, Part::RightStick].into_iter().enumerate() {
            let (r, look) = look(part);
            painter.circle(r.center(), r.width() / 2.0, theme.background, look.stroke);
            let [x, y] = self.view.input.map_or([0.0; 2], |v| v.sticks[i]);
            let knob = r.center() + vec2(x, -y) * 16.0 * self.scale;
            let edge = Stroke::new(1.0, self.edge());
            let top = if look.fill == theme.background {
                theme.border
            } else {
                look.fill
            };
            painter.circle(knob, 46.0 * self.scale, top, edge);
            painter.circle_stroke(knob, 32.0 * self.scale, edge);
        }

        // 十字キー。丸い台の上に乗っている。
        let cross = self.point(CROSS);
        let edge = Stroke::new(1.0, self.edge());
        let radius = CROSS_RADIUS * self.scale;
        painter.circle(cross, radius, theme.background, edge);
        for (part, direction) in [
            (Part::Up, vec2(0.0, -1.0)),
            (Part::Down, vec2(0.0, 1.0)),
            (Part::Left, vec2(-1.0, 0.0)),
            (Part::Right, vec2(1.0, 0.0)),
        ] {
            let (r, look) = look(part);
            let fill = if look.fill == theme.background {
                theme.border
            } else {
                look.fill
            };
            painter.rect(r, 3, fill, look.stroke, StrokeKind::Inside);
            // 向きを表す三角
            let (c, side) = (r.center(), direction.rot90());
            let size = 7.0 * self.scale;
            let points = vec![
                c + direction * size,
                c - direction * size * 0.6 + side * size,
                c - direction * size * 0.6 - side * size,
            ];
            painter.add(Shape::convex_polygon(points, look.text, Stroke::NONE));
        }
        let middle = Rect::from_center_size(cross, Vec2::splat(ARM.x * self.scale));
        painter.rect_filled(middle, 0, theme.border);

        // A・B・X・Y
        for (part, name) in [
            (Part::A, "A"),
            (Part::B, "B"),
            (Part::X, "X"),
            (Part::Y, "Y"),
        ] {
            let (r, look) = look(part);
            painter.circle(r.center(), r.width() / 2.0, look.fill, look.stroke);
            painter.text(
                r.center(),
                Align2::CENTER_CENTER,
                name,
                small(28.0),
                look.text,
            );
        }

        // View・Menu（斜めの細長いボタン）
        for (part, lean) in [(Part::View, 1.0), (Part::Menu, -1.0)] {
            let (r, look) = look(part);
            let c = r.center();
            let ends = vec2(6.5 * lean, 16.0) * self.scale;
            let radius = 11.5 * self.scale;
            let width = look.stroke.width;
            capsule(
                &painter,
                c - ends,
                c + ends,
                radius + width,
                look.stroke.color,
            );
            capsule(&painter, c - ends, c + ends, radius, look.fill);
            let mark = Stroke::new(1.2, look.text);
            let unit = self.scale;
            if part == Part::View {
                for offset in [vec2(-3.0, 2.0), vec2(3.0, -3.0)] {
                    let square = Rect::from_center_size(c + offset * unit, Vec2::splat(8.0 * unit));
                    painter.rect(square, 1, look.fill, mark, StrokeKind::Middle);
                }
            } else {
                for x in [-5.0, 0.0, 5.0] {
                    let line = vec2(2.0, -6.0) * unit;
                    let c = c + vec2(x, 0.0) * unit;
                    painter.line_segment([c - line, c + line], mark);
                }
            }
        }

        // 撮影ボタン
        let (r, capture) = look(Part::Capture);
        painter.rect(
            r,
            r.height() / 2.0,
            capture.fill,
            capture.stroke,
            StrokeKind::Inside,
        );
        painter.circle_filled(r.center(), 6.0 * self.scale, capture.text);

        // ホームボタン。輪が、今のライトの色で光る。
        let (r, home) = look(Part::Home);
        let light = self.light(data);
        let radius = r.width() / 2.0;
        painter.circle_filled(r.center(), radius + 4.0, light.gamma_multiply(0.25));
        painter.circle(r.center(), radius, home.fill, Stroke::new(2.5, light));
        if self.view.selected == Some(Part::Home) {
            painter.circle_stroke(r.center(), radius + 4.0, home.stroke);
        }
        home_mark(&painter, r.center(), radius * 0.5, home.text);

        // Mボタン。公式ソフトでも役割は変えられない。
        let r = self.place(Rect::from_center_size(at(441.0, 366.0), vec2(54.0, 27.0)));
        painter.rect(
            r,
            r.height() / 2.0,
            theme.background,
            edge,
            StrokeKind::Inside,
        );
        let color = theme.weak;
        painter.text(r.center(), Align2::CENTER_CENTER, "M", small(18.0), color);
        ui.interact(r, ui.scope_id().with("pad-m"), Sense::hover())
            .on_hover_text("Mボタン（公式ソフトでも役割は変えられません）");

        // 振動（左右の持ち手）
        if self.view.mapping.is_none() {
            let left = part_rect(Part::Grips);
            for (r, label) in [
                (left, "左グリップの振動"),
                (mirror(left), "右グリップの振動"),
            ] {
                let r = self.place(r);
                let look = self.look(ui, Part::Grips, r, label, &mut clicked);
                painter.rect(r, 10, look.fill, look.stroke, StrokeKind::Inside);
                let font = FontId::proportional(12.0);
                painter.text(r.center(), Align2::CENTER_CENTER, "振動", font, theme.text);
            }
        }
        clicked
    }

    fn body(&self, painter: &Painter) {
        let color = self
            .view
            .theme
            .border
            .lerp_to_gamma(self.view.theme.card, 0.35);
        // 上と下の輪郭の、折れ目ごとに縦に区切って塗る
        let half = UPPER.iter().chain(&LOWER).map(|p| p.0);
        let mut xs: Vec<f32> = half.flat_map(|x| [x, PAD.x - x]).collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup();
        let edge = |line: &[(f32, f32)]| -> Vec<Pos2> {
            let points = xs.iter().map(|x| at(*x, height_at(line, *x)));
            points.map(|p| self.point(p)).collect()
        };
        let (upper, lower) = (edge(&UPPER), edge(&LOWER));
        let mut mesh = Mesh::default();
        for (up, down) in upper.iter().zip(&lower) {
            let i = mesh.vertices.len() as u32;
            mesh.colored_vertex(*up, color);
            mesh.colored_vertex(*down, color);
            if i > 0 {
                mesh.add_triangle(i - 2, i - 1, i);
                mesh.add_triangle(i - 1, i + 1, i);
            }
        }
        painter.add(mesh);
        let outline = upper.into_iter().chain(lower.into_iter().rev()).collect();
        let stroke = Stroke::new(1.2, self.edge());
        painter.add(Shape::closed_line(outline, stroke));
    }

    /// 背面のボタン。正面の絵の下に、つなぎ目と一緒に出す。
    fn back_buttons(&self, painter: &Painter, look: &mut impl FnMut(Part) -> (Rect, Look)) {
        let bridge = Rect::from_center_size(at(440.5, 475.0), vec2(110.0, 30.0));
        let edge = Stroke::new(1.0, self.edge());
        let color = self.view.theme.border;
        painter.rect(self.place(bridge), 0, color, edge, StrokeKind::Inside);
        for (part, name) in [(Part::L4, "L4"), (Part::R4, "R4")] {
            let (r, look) = look(part);
            let points = [
                (0.0, 0.0),
                (0.9, 0.0),
                (1.0, 0.2),
                (1.0, 0.68),
                (0.88, 1.0),
                (0.46, 1.0),
            ];
            let points = points.map(|(x, y)| {
                let x = if part == Part::L4 { x } else { 1.0 - x };
                r.lerp_inside(vec2(x, y))
            });
            painter.add(Shape::convex_polygon(
                points.to_vec(),
                look.fill,
                look.stroke,
            ));
            let x = if part == Part::L4 { 0.62 } else { 0.38 };
            let center = r.lerp_inside(vec2(x, 0.48));
            let font = bold_font((24.0 * self.scale).max(9.0));
            painter.text(center, Align2::CENTER_CENTER, name, font, look.text);
        }
    }

    /// 今のライトの色。暗い設定でも色がわかるように、少し明るく見せる。
    fn light(&self, data: Option<&[u8]>) -> Color32 {
        let offset = self.view.definition.settings().find_map(|s| match s.field {
            Field::Color { offset, .. } => Some(offset),
            _ => None,
        });
        match data.zip(offset).map(|(d, o)| value::color(d, o)) {
            Some((hue, saturation, brightness)) if brightness > 0 => {
                let shown = 0.45 + 0.55 * f32::from(brightness) / 100.0;
                widgets::hsv(f32::from(hue), f32::from(saturation) / 100.0, shown)
            }
            _ => self.edge(),
        }
    }

    /// 絵のまわりに、ボタンごとの今の割り当てを出す。
    fn chips(&self, ui: &Ui, area: Rect, data: Option<&[u8]>) -> Option<Part> {
        let mut clicked = None;
        let step = area.height() / LEFT_CHIPS.len() as f32;
        for (parts, left) in [
            (LEFT_CHIPS, area.left()),
            (RIGHT_CHIPS, area.right() - SIDE),
        ] {
            for (i, part) in parts.into_iter().enumerate() {
                let y = area.top() + step * (i as f32 + 0.5);
                let r = Rect::from_min_size(pos2(left, y - CHIP / 2.0), vec2(SIDE, CHIP));
                self.chip(ui, part, r, data, &mut clicked);
            }
        }
        let middle = self.area.center().x;
        let top = area.top() + CHIP / 2.0;
        for (part, x) in [(Part::View, -1.0), (Part::Capture, 0.0), (Part::Menu, 1.0)] {
            let center = pos2(middle + x * 148.0, top);
            let r = Rect::from_center_size(center, vec2(142.0, CHIP));
            self.chip(ui, part, r, data, &mut clicked);
        }
        let bottom = self.point(at(0.0, 566.0)).y;
        for (part, x) in [(Part::L4, -1.0), (Part::R4, 1.0)] {
            let center = pos2(middle + x * 70.0, bottom);
            let r = Rect::from_center_size(center, vec2(134.0, CHIP));
            self.chip(ui, part, r, data, &mut clicked);
        }
        clicked
    }

    fn chip(&self, ui: &Ui, part: Part, r: Rect, data: Option<&[u8]>, clicked: &mut Option<Part>) {
        let theme = self.view.theme;
        let Some((name, text, changed)) = self.assignment(part, data) else {
            return;
        };
        let look = self.look(ui, part, r, &format!("{name}：{text}"), clicked);
        let painter = ui.painter();

        // 絵の中のボタンと線で結ぶ
        let target = self.place(part_rect(part));
        let to = match part {
            Part::L4 | Part::R4 => target.center_bottom(),
            // 上のボタンの線は、間にある部品をよける
            Part::View => target.left_top() + target.size() * vec2(0.25, 0.1),
            Part::Menu => target.right_top() + target.size() * vec2(-0.25, 0.1),
            Part::Capture => target.center_top(),
            _ if r.center().x < target.center().x => target.left_center(),
            _ => target.right_center(),
        };
        let from = if r.bottom() < to.y && r.x_range().contains(to.x) {
            pos2(to.x, r.bottom())
        } else if r.top() > to.y && r.x_range().contains(to.x) {
            pos2(to.x, r.top())
        } else if r.center().x < to.x {
            r.right_center()
        } else {
            r.left_center()
        };
        let strong = self.view.selected == Some(part);
        let color = if strong { theme.accent } else { self.edge() };
        let line = Stroke::new(if strong { 1.6 } else { 1.0 }, color);
        // ホームボタンの下にある撮影ボタンだけは、線が重なるので結ばない
        if part != Part::Capture {
            painter.line_segment([from, to], line);
            painter.circle_filled(to, 2.5, color);
        }

        painter.rect(r, 8, look.fill, look.stroke, StrokeKind::Inside);
        let name_width = painter
            .text(
                r.left_center() + vec2(10.0, 0.0),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.0),
                theme.weak,
            )
            .width();
        let color = if changed { theme.accent } else { theme.weak };
        let mut job = LayoutJob::simple_singleline(text, bold_font(13.0), color);
        job.wrap.max_width = r.width() - name_width - 28.0;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        let galley = painter.layout_job(job);
        let corner = pos2(
            r.right() - 10.0 - galley.size().x,
            r.center().y - galley.size().y / 2.0,
        );
        painter.galley(corner, galley, color);
    }
}

/// 両端が丸い太い線
fn capsule(painter: &Painter, a: Pos2, b: Pos2, radius: f32, color: Color32) {
    painter.line_segment([a, b], Stroke::new(radius * 2.0, color));
    painter.circle_filled(a, radius, color);
    painter.circle_filled(b, radius, color);
}

/// 家の形の印
fn home_mark(painter: &Painter, c: Pos2, size: f32, color: Color32) {
    let roof = [vec2(-1.0, 0.0), vec2(0.0, -0.95), vec2(1.0, 0.0)];
    let roof = roof.map(|p| c + p * size).to_vec();
    painter.add(Shape::convex_polygon(roof, color, Stroke::NONE));
    let wall = Rect::from_min_max(c + vec2(-0.65, 0.0) * size, c + vec2(0.65, 0.85) * size);
    painter.rect_filled(wall, 0, color);
}

/// 絵の左右に出す図
struct SideView<'a> {
    theme: &'a Theme,
    column: Rect,
    right: bool,
    pad: Rect,
    scale: f32,
    selected: Option<Part>,
    editable: bool,
}

impl SideView<'_> {
    /// 名前と今の値。押すと選べるように、範囲を返す。
    fn title(&self, ui: &Ui, part: Part, top: f32, value: &str) -> Color32 {
        let color = if self.selected == Some(part) {
            self.theme.accent
        } else {
            self.theme.weak
        };
        let painter = ui.painter();
        let left = pos2(self.column.left(), top);
        let small = FontId::proportional(12.0);
        painter.text(left, Align2::LEFT_TOP, part_name(part), small, color);
        let right = pos2(self.column.right(), top);
        let text = self.theme.text;
        painter.text(right, Align2::RIGHT_TOP, value, bold_font(13.0), text);
        color
    }

    /// 図と絵の部分を線で結ぶ。
    fn leader(&self, ui: &Ui, from_y: f32, part: Part, color: Color32) {
        let r = part_rect(part);
        let to = self.pad.min + r.center().to_vec2() * self.scale;
        let direction = if self.right { 1.0 } else { -1.0 };
        let to = to + vec2(direction * r.width() / 2.0 * self.scale, 0.0);
        let start_x = if self.right {
            self.column.left() - 4.0
        } else {
            self.column.right() + 4.0
        };
        let stroke = Stroke::new(1.0, color.gamma_multiply(0.7));
        let elbow = pos2(start_x - direction * 14.0, from_y);
        ui.painter()
            .line_segment([pos2(start_x, from_y), elbow], stroke);
        ui.painter().line_segment([elbow, to], stroke);
        ui.painter().circle_filled(to, 2.5, color);
    }

    fn gauge(
        &self,
        ui: &mut Ui,
        part: Part,
        range: Option<&Range>,
        data: &mut Option<&mut [u8]>,
        level: Option<f32>,
    ) -> bool {
        let Some(range) = range else { return false };
        let top = self.column.top() + 2.0;
        let value = data.as_ref().map(|d| edit::range_text(d, range));
        let color = self.title(ui, part, top, value.as_deref().unwrap_or("―"));
        let bar = Rect::from_min_size(pos2(self.column.left(), top + 22.0), vec2(SIDE, 26.0));
        self.leader(ui, bar.center().y, part, color);
        let id = ui.scope_id().with(("gauge", part));
        let response = range_bar(
            ui,
            self.theme,
            id,
            bar,
            data,
            range,
            self.editable,
            level,
            GRAB,
        );
        response.clicked() || response.drag_started()
    }

    fn dial(
        &self,
        ui: &mut Ui,
        part: Part,
        range: Option<&Range>,
        data: &mut Option<&mut [u8]>,
        position: Option<[f32; 2]>,
    ) -> bool {
        let Some(range) = range else { return false };
        let theme = self.theme;
        let top = self.column.top() + 74.0;
        let value = data.as_ref().map(|d| edit::range_text(d, range));
        let color = self.title(ui, part, top, value.as_deref().unwrap_or("―"));
        let center = pos2(self.column.center().x, top + 24.0 + DIAL + 6.0);
        let edge_x = if self.right { -DIAL } else { DIAL };
        let area = Rect::from_center_size(center, Vec2::splat(DIAL * 2.0 + 8.0));

        // 図の端から結ぶ
        let direction = if self.right { -1.0 } else { 1.0 };
        let gap = SIDE / 2.0 - DIAL;
        let line = Stroke::new(1.0, color.gamma_multiply(0.7));
        let edge = center + vec2(edge_x, 0.0);
        ui.painter()
            .line_segment([edge, edge + vec2(direction * (gap + 4.0), 0.0)], line);
        self.leader(ui, center.y, part, color);

        let id = ui.scope_id().with(("dial", part));
        let enabled = self.editable && range.editable && data.is_some();
        let distance = |p: Pos2| p.distance(center) / DIAL * 100.0;
        let response = ui.interact(area, id, Sense::click_and_drag());
        let held = drag(
            ui,
            &response,
            data,
            range,
            enabled,
            GRAB / DIAL * 100.0,
            distance,
        );

        let painter = ui.painter();
        painter.circle(
            center,
            DIAL,
            theme.background,
            Stroke::new(1.0, theme.border),
        );
        for direction in [vec2(1.0, 0.0), vec2(0.0, 1.0)] {
            let line = Stroke::new(1.0, theme.border);
            painter.line_segment([center - direction * DIAL, center + direction * DIAL], line);
        }
        if let Some(data) = data {
            let radius = |v: u8| f32::from(v) / 100.0 * DIAL;
            let (start, end) = (radius(data[range.start]), radius(data[range.end]));
            // 反応しない部分は赤っぽく、反応する部分の端はアクセント色にする
            let off = theme.danger.gamma_multiply(0.22);
            painter.circle_filled(center, start, off);
            if end < DIAL {
                painter.circle_stroke(center, (DIAL + end) / 2.0, Stroke::new(DIAL - end, off));
            }
            for (which, r) in [(End::Start, start), (End::End, end)] {
                let width = if held == Some(which) { 3.0 } else { 1.8 };
                painter.circle_stroke(center, r, Stroke::new(width, theme.accent));
                if enabled {
                    // つまみは右下の向きに置く
                    let knob = center + Vec2::splat(std::f32::consts::FRAC_1_SQRT_2) * r;
                    painter.circle(
                        knob,
                        if held == Some(which) { 7.0 } else { 5.5 },
                        theme.text,
                        Stroke::new(1.5, theme.accent),
                    );
                }
            }
        }
        if let Some([x, y]) = position {
            // 角まで倒すと円の外に出るので、円の中に収める
            let offset = vec2(x, -y);
            let offset = offset / offset.length().max(1.0) * DIAL;
            painter.line_segment([center, center + offset], Stroke::new(1.5, theme.weak));
            painter.circle_filled(center + offset, 5.0, theme.accent);
        }
        response.clicked() || response.drag_started()
    }
}

/// 始まりと終わりのつまみがついた横棒。`level` は今の出力。
#[expect(clippy::too_many_arguments, reason = "部品1つ分の指定")]
pub fn range_bar(
    ui: &mut Ui,
    theme: &Theme,
    id: Id,
    area: Rect,
    data: &mut Option<&mut [u8]>,
    range: &Range,
    editable: bool,
    level: Option<f32>,
    grab: f32,
) -> Response {
    let enabled = editable && range.editable && data.is_some();
    // つまみが端からはみ出さないように、少し内側に描く
    let bar = Rect::from_center_size(area.center(), vec2(area.width() - 16.0, 8.0));
    let x = |v: f32| egui::lerp(bar.x_range(), v / 100.0);
    let response = ui.interact(area, id, Sense::click_and_drag());
    let value = |p: Pos2| (p.x - bar.left()) / bar.width() * 100.0;
    let grab = grab / bar.width() * 100.0;
    let held = drag(ui, &response, data, range, enabled, grab, value);

    let painter = ui.painter();
    painter.rect_filled(bar, 4, theme.border);
    if let Some(data) = data {
        let (start, end) = (f32::from(data[range.start]), f32::from(data[range.end]));
        let active = Rect::from_min_max(pos2(x(start), bar.top()), pos2(x(end), bar.bottom()));
        painter.rect_filled(active, 0, theme.accent.gamma_multiply(0.75));
        if enabled {
            for (which, v) in [(End::Start, start), (End::End, end)] {
                let radius = if held == Some(which) { 9.0 } else { 7.5 };
                let stroke = Stroke::new(1.5, theme.accent);
                painter.circle(pos2(x(v), bar.center().y), radius, theme.text, stroke);
            }
        }
    }
    if let Some(level) = level {
        let y = area.bottom() + 5.0;
        let line = |to, color| {
            let ends = [pos2(bar.left(), y), pos2(to, y)];
            painter.line_segment(ends, Stroke::new(3.0, color));
        };
        line(bar.right(), theme.border);
        line(x(level * 100.0), theme.accent);
    }
    response
}

/// 近い方のつまみをつかんで動かす。`value` は、押した場所を0〜100の値に直す。
fn drag(
    ui: &Ui,
    response: &Response,
    data: &mut Option<&mut [u8]>,
    range: &Range,
    enabled: bool,
    grab: f32,
    value: impl Fn(Pos2) -> f32,
) -> Option<End> {
    let data = data.as_mut().filter(|_| enabled)?;
    let nearest = |v: f32| {
        let start = (v - f32::from(data[range.start])).abs();
        let end = (v - f32::from(data[range.end])).abs();
        // 重なっているときは、押した側のつまみを選ぶ
        let which = if start < end || (start == end && v < f32::from(data[range.start])) {
            End::Start
        } else {
            End::End
        };
        (which, start.min(end))
    };
    if response.hovered()
        && let Some(p) = response.hover_pos()
        && nearest(value(p)).1 <= grab
    {
        ui.ctx().set_cursor_icon(CursorIcon::Grab);
    }

    // 押した時点で、どちらのつまみかを決めておく
    let held_id = response.id.with("held");
    if ui.input(|i| i.pointer.primary_pressed()) && response.is_pointer_button_down_on() {
        let origin = response.interact_pointer_pos()?;
        let (which, distance) = nearest(value(origin));
        ui.data_mut(|d| d.insert_temp(held_id, (distance <= grab).then_some(which)));
    }
    let held: End = ui.data(|d| d.get_temp::<Option<End>>(held_id))??;
    if !response.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<Option<End>>(held_id));
        return None;
    }
    if response.dragged() || grab.is_infinite() {
        let to = value(response.interact_pointer_pos()?);
        edit::set_range(data, range, held, to.round().clamp(0.0, 100.0) as u8);
    }
    ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    Some(held)
}
