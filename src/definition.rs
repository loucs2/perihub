//! 機種ごとの定義ファイル（`definitions` フォルダのTOML）を読み込む部分。
//!
//! 画面の項目はすべてこの定義から作る。

use serde::Deserialize;

use crate::keyboard::{self, Limits};
use crate::{color, pad_keys};

/// アプリに組み込む定義ファイル。機種を増やすときはここに足す。
const FILES: &[&str] = &[
    include_str!("../definitions/endgame-gear-op1-8k-v2.toml"),
    include_str!("../definitions/pulsar-pcmk-2-he-tkl.toml"),
    include_str!("../definitions/scyrox-v12m-ultra.toml"),
    include_str!("../definitions/scyrox-8k-dongle.toml"),
    include_str!("../definitions/fiio-ka13.toml"),
    include_str!("../definitions/gamesir-nova-2-lite.toml"),
    include_str!("../definitions/gamesir-nova-2-lite-off.toml"),
    include_str!("../definitions/lamzu-inca-8k.toml"),
    include_str!("../definitions/storia-mercury-65.toml"),
    include_str!("../definitions/endgame-gear-xm2-8k-v2.toml"),
];

/// 同じ通信のしかたの機種を、1つにまとめた定義ファイル。
/// 実機で確かめていないので、書き込みはすべて「実機では未確認」扱い。
const FAMILIES: &[&str] = &[
    include_str!("../definitions/families/razer-mouse.toml"),
    include_str!("../definitions/families/razer-keyboard.toml"),
    include_str!("../definitions/families/logitech-mouse.toml"),
    include_str!("../definitions/families/logitech-keyboard.toml"),
    include_str!("../definitions/families/lamzu.toml"),
    include_str!("../definitions/families/wlmouse.toml"),
    include_str!("../definitions/families/g-wolves-xvi.toml"),
    include_str!("../definitions/families/g-wolves.toml"),
    include_str!("../definitions/families/hitscan.toml"),
    include_str!("../definitions/families/hitscan-xn.toml"),
    include_str!("../definitions/families/scyrox.toml"),
    include_str!("../definitions/families/pulsar.toml"),
    include_str!("../definitions/families/pulsar-xs1.toml"),
    include_str!("../definitions/families/atk-mouse.toml"),
    include_str!("../definitions/families/vgn.toml"),
    include_str!("../definitions/families/vaxee.toml"),
    include_str!("../definitions/families/wooting.toml"),
    include_str!("../definitions/families/atk-keyboard.toml"),
    include_str!("../definitions/families/madlions-mad68.toml"),
    include_str!("../definitions/families/steelseries.toml"),
    include_str!("../definitions/families/keychron-he.toml"),
    include_str!("../definitions/families/logitech-g600.toml"),
    include_str!("../definitions/families/asus.toml"),
    include_str!("../definitions/families/hyperx-haste.toml"),
    include_str!("../definitions/families/hyperx-haste-2.toml"),
    include_str!("../definitions/families/hyperx-haste-2s.toml"),
    include_str!("../definitions/families/corsair-mouse.toml"),
    include_str!("../definitions/families/corsair-keyboard.toml"),
    include_str!("../definitions/families/glorious.toml"),
];

/// 定義ファイルをまとめたもの。機種ごとに `Definition` に分けて使う。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Family {
    maker: String,
    kind: Kind,
    vendor_id: u16,
    connection: Connection,
    models: Vec<Model>,
    tabs: Vec<Tab>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Model {
    name: String,
    /// メーカー名やメーカーの番号が、まとめたファイルと違うとき
    maker: Option<String>,
    vendor_id: Option<u16>,
    products: Vec<u16>,
    /// 番号の下1桁だけが違う派生品も、同じ機種として扱うか
    #[serde(default)]
    variants: bool,
    #[serde(default)]
    with: Details,
}

/// 同じ通信のしかたでも、機種によって違うところ
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, default)]
pub struct Details {
    /// 無線の受信機か
    pub receiver: bool,
    /// 使う通信口（インターフェース）の番号
    pub interface: Option<i32>,
    /// Razerの命令に付ける番号。順に、DPIの段階用と、そのほか用
    pub transactions: Option<[u8; 2]>,
    /// レートの上限。書いていない機種では、1000 Hzまでしか選べない
    pub max_rate: Option<u16>,
    /// 選べるレートの下限
    pub min_rate: u16,
    /// 選べるDPIの上限
    pub max_dpi: Option<u16>,
    /// 書き方を確かめられないので、見るだけにするか
    pub read_only: bool,
    /// 書いた分だけでなく、まわりの設定も一緒に送る受信機か
    pub whole_rows: bool,
    /// 組になった本体のうち、書き込んでよい番号。空なら全部
    pub writable_models: Vec<u16>,
    /// 使用中の段階は、本体のボタンでしか変えられないか
    pub fixed_selected: bool,
    /// ASUSのマウスで、DPIと一緒にランプの色も送るか
    pub dpi_colors: bool,
    /// 1000 Hzより速いレートを読む命令を使うか
    pub fast_rate: bool,
    /// Razerの命令に付ける番号のうち、レート用だけが違うとき
    pub rate_transaction: Option<u8>,
    /// Razerのマウスで、段階ごとのDPIを読む命令を送らないか
    pub no_levels: bool,
    /// Razerのキーボードで、明るさを読む命令の形
    pub brightness: Brightness,
    /// ASUSのマウスの、DPIの段階の数と、DPIの刻み
    pub levels: Option<usize>,
    pub dpi_step: Option<u16>,
    /// ASUSのマウスで、横と縦を別々に読むか
    pub split_dpi: bool,
    /// DPIの表し方
    pub dpi: DpiFormat,
    /// 受信機と組になった本体の番号ごとの、DPIの表し方
    pub models: Vec<ModelFormat>,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Brightness {
    #[default]
    Standard,
    Old,
    /// 使用中のプロファイルごとに保存する機種
    Profile,
    /// 左手用のキーパッド
    Keypad,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DpiFormat {
    /// 50刻み
    #[default]
    Step50,
    /// 10000までは10刻み、その上は50刻み
    Step10,
    /// 1刻み（センサー3955）
    Step1,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ModelFormat {
    pub dpi: DpiFormat,
    pub numbers: Vec<u16>,
}

impl Family {
    fn into_definitions(self) -> impl Iterator<Item = Definition> {
        let (maker, kind, vendor_id) = (self.maker, self.kind, self.vendor_id);
        let (connection, tabs) = (self.connection, self.tabs);
        self.models.into_iter().flat_map(move |model| {
            let base = Definition {
                name: model.name,
                maker: model.maker.unwrap_or_else(|| maker.clone()),
                kind,
                vendor_id: model.vendor_id.unwrap_or(vendor_id),
                product_id: 0,
                connection: Some(Connection {
                    trial: connection.trial && !model.with.read_only,
                    details: model.with,
                    ..connection.clone()
                }),
                note: None,
                hidden: false,
                wireless: false,
                requires: None,
                latest: None,
                tabs: Vec::new(),
            };
            let details = base.connection.as_ref().map(|c| &c.details);
            let base = Definition {
                tabs: limited(tabs.clone(), details.unwrap_or(&Details::default())),
                ..base
            };
            let last = if model.variants { 15 } else { 0 };
            let products = model.products.into_iter();
            products
                .flat_map(move |p| p..=p + last)
                .map(move |product_id| Definition {
                    product_id,
                    ..base.clone()
                })
        })
    }
}

/// 選べるレートとDPIを、その機種の上限までに減らす。
fn limited(mut tabs: Vec<Tab>, details: &Details) -> Vec<Tab> {
    let settings = tabs.iter_mut().flat_map(|t| &mut t.cards);
    for setting in settings.flat_map(|c| &mut c.settings) {
        match &mut setting.field {
            Field::Value {
                unit,
                options,
                range,
                same,
                ..
            } => {
                if unit == " Hz" {
                    let max = details.max_rate.unwrap_or(1000);
                    options.retain(|rate| (details.min_rate..=max).contains(rate));
                }
                // Razerのマウスで段階がある機種では、段階のほうを変える
                if same.is_some() && details.transactions.is_some() && !details.no_levels {
                    *range = None;
                    *same = None;
                }
                if let (Some(range), Some(max)) = (range, details.max_dpi) {
                    range.limit(max);
                }
            }
            Field::DpiLevels {
                range,
                fixed_selected,
                ..
            } => {
                *fixed_selected |= details.fixed_selected;
                if let Some(max) = details.max_dpi {
                    range.limit(max);
                }
                if let Some(step) = details.dpi_step {
                    range.steps.iter_mut().for_each(|s| s.step = step);
                }
            }
            _ => {}
        }
    }
    tabs
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    pub name: String,
    pub maker: String,
    pub kind: Kind,
    pub vendor_id: u16,
    pub product_id: u16,
    /// 設定の読み取り方法。未確認の機種では `None`。
    pub connection: Option<Connection>,
    /// 設定に対応していない理由など、画面に出す説明
    pub note: Option<String>,
    /// 一覧に出さない機器
    #[serde(default)]
    pub hidden: bool,
    /// 受信機だけでもつながって見える機種。本体とつながるまで一覧に出さない。
    #[serde(default)]
    pub wireless: bool,
    /// 設定の読み書きに必要な、公式ソフト
    pub requires: Option<Software>,
    /// 最新のファームウェアの番号の調べ方。番号の付け方を確かめた機種だけに書く。
    pub latest: Option<crate::latest::Source>,
    #[serde(default)]
    pub tabs: Vec<Tab>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Software {
    pub name: String,
    /// 動きを確かめたバージョン
    pub version: String,
    /// 公式の案内ページ
    pub url: String,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Mouse,
    Keyboard,
    Dac,
    Gamepad,
}

impl Kind {
    /// 画面の文章で使う呼び方
    pub fn noun(self) -> &'static str {
        match self {
            Kind::Mouse => "マウス",
            Kind::Keyboard => "キーボード",
            Kind::Dac => "DAC",
            Kind::Gamepad => "コントローラー",
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    pub protocol: Protocol,
    #[serde(default)]
    pub usage_page: u16,
    #[serde(default)]
    pub usage: u16,
    /// 種類の番号が機種によって違うとき、番号なしの「Feature」の長さで通信口を探す
    pub feature_size: Option<usize>,
    /// 種類の番号が資料にないとき、この番号の「Feature」を持つ通信口を探す
    pub feature_id: Option<u8>,
    /// 書き込んでよい、機器のバージョン番号。データの並びを確かめた版だけを書く。
    #[serde(default)]
    pub writable_releases: Vec<u16>,
    /// 実機で確かめていないが、注意を見て同意すれば書き込めるか
    #[serde(default)]
    pub trial: bool,
    /// 変えた設定が、電源を切ったり抜き差ししたりすると戻る機種か
    #[serde(default)]
    pub temporary: bool,
    /// まとめた定義ファイルの機種で使う
    #[serde(skip)]
    pub details: Details,
}

/// 書き込んでよいか
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    No,
    /// 実機で確かめていないので、このPCで一度成功するまで注意を出す
    Trial,
    Checked,
}

impl Connection {
    pub fn permission(&self, release: u16) -> Permission {
        if self.writable_releases.contains(&release) {
            Permission::Checked
        } else if self.trial {
            Permission::Trial
        } else {
            Permission::No
        }
    }
}

/// 通信の手順。機器へ送る命令は定義ファイルに書かせず、プログラム側で固定する。
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Protocol {
    EndgameGearOp1,
    PulsarNkey,
    ScyroxV12,
    ScyroxDongle,
    GamesirT4n2,
    LamzuAurora,
    StoriaMercury,
    /// LAMZU、WLmouse、G-Wolves、HITSCANの64バイト方式
    Aurora,
    WlmouseAurora,
    GwolvesXvi,
    /// 16バイト方式
    CompxScyrox,
    CompxHitscan,
    CompxVgn,
    CompxPulsar,
    CompxGwolves,
    CompxAtk,
    PulsarXs1,
    RazerMouse,
    RazerKeyboard,
    LogitechMouse,
    LogitechKeyboard,
    LogitechG600,
    Asus,
    HyperxHaste,
    HyperxHaste2,
    CorsairMouse,
    CorsairKeyboard,
    Glorious,
    Vaxee,
    Wooting,
    AtkKeyboard,
    Mad68,
    SteelseriesApex,
    KeychronHe,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tab {
    pub name: String,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    pub title: String,
    /// コントローラーの絵の中で、このカードを表す場所
    pub part: Option<Part>,
    pub settings: Vec<Setting>,
}

/// コントローラーの絵の中の場所
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Part {
    LeftTrigger,
    RightTrigger,
    LeftStick,
    RightStick,
    Grips,
    Home,
    A,
    B,
    X,
    Y,
    LeftBumper,
    RightBumper,
    Up,
    Down,
    Left,
    Right,
    View,
    Menu,
    Capture,
    L4,
    R4,
}

/// 画面で `offset` の値が `values` のどれかになっている間だけ出す
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShownWhen {
    pub offset: usize,
    pub values: Vec<u8>,
}

/// 値が `on` の間、ほかの項目を変えられないモード。変えるときは、一緒に `off` にする。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Blocks {
    pub on: u16,
    pub off: u16,
    /// 変えられなくなる項目（2バイトずつ）
    pub offsets: Vec<usize>,
    /// 切り替えるときに、確認画面に出す説明
    pub note: String,
}

/// 始まりと終わりの組（0〜100%）。始まりは終わりより小さくする。
#[derive(Clone, Debug, Deserialize)]
pub struct Range {
    #[serde(default)]
    pub editable: bool,
    pub start: usize,
    pub end: usize,
    /// 始まりは、この位置の値より小さくする
    pub start_below: Option<usize>,
    /// 終わりは、この位置の値より大きくする
    pub end_above: Option<usize>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Setting {
    pub label: String,
    pub help: String,
    /// この位置が0の間は、機器が対応していないので出さない
    pub requires: Option<usize>,
    pub shown_when: Option<ShownWhen>,
    #[serde(flatten)]
    pub field: Field,
}

/// 設定項目の種類と、設定データの中での位置。
#[derive(Clone, Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Field {
    /// 決まった候補から1つ選ぶ
    Choice {
        #[serde(default)]
        editable: bool,
        offset: usize,
        options: Vec<Choice>,
        /// 候補にない値の表し方。`{}` には値が入る。
        other: Option<String>,
        /// 特定のモードの間だけ、値の意味が変わる項目で使う
        alternative: Option<Alternative>,
        /// 特定のモードの間、変更できない項目で使う
        locked_by: Option<Lock>,
    },
    /// オンかオフ
    Toggle {
        #[serde(default)]
        editable: bool,
        offset: usize,
        #[serde(default = "all_bits")]
        mask: u8,
        /// 0のときがオンの項目
        #[serde(default)]
        inverted: bool,
    },
    /// 2バイトの値。`UNREAD` は、読み取れなかったことを表す。
    /// `options` か `range` を書いた項目だけ、変えられる。
    Value {
        offset: usize,
        /// この数で割って表示する
        #[serde(default = "undivided")]
        divide: u16,
        #[serde(default)]
        unit: String,
        /// 値に付いた名前。書いた場合は、数字の代わりに名前を出す。
        #[serde(default)]
        names: Vec<ValueName>,
        /// 読み取れない機種もある項目。読み取れなければ出さない。
        #[serde(default)]
        optional: bool,
        /// 選べる値
        #[serde(default)]
        options: Vec<u16>,
        /// 選べる範囲
        range: Option<DpiRange>,
        /// 同じ値にそろえる場所。横と縦を別々に変えられない機種で使う
        same: Option<usize>,
        /// ほかの項目を変えられなくするモードで使う
        blocks: Option<Blocks>,
    },
    /// 見るだけの文字。余ったところは0で埋める。空なら出さない。
    Text { offset: usize, size: usize },
    /// マイナスも使える数字
    Number {
        #[serde(default)]
        editable: bool,
        offset: usize,
        min: i8,
        max: i8,
        #[serde(default)]
        unit: String,
        /// つまみを左右に動かして選ぶか
        #[serde(default)]
        slider: bool,
    },
    /// 始まりと終わり
    Range(Range),
    /// 感度の段階
    DpiLevels {
        #[serde(default)]
        editable: bool,
        count_offset: usize,
        /// 今選ばれている段階の番号の位置
        selected_offset: usize,
        offset: usize,
        levels: usize,
        range: DpiRange,
        /// 段階の数は変えられないか
        #[serde(default)]
        fixed_count: bool,
        /// 使用中の段階は、本体のボタンでしか変えられないか
        #[serde(default)]
        fixed_selected: bool,
    },
    /// ボタンの割り当て
    Buttons {
        #[serde(default)]
        editable: bool,
        offset: usize,
        /// この位置が0の間は、クリック設定を変更できない
        click_lock: usize,
        buttons: Vec<ButtonName>,
    },
    /// コントローラーのボタンの割り当て。並びは `pad_keys::BUTTONS` と同じにする。
    PadButtons {
        #[serde(default)]
        editable: bool,
        offset: usize,
        buttons: Vec<PadButton>,
    },
    /// 色
    Color {
        #[serde(default)]
        editable: bool,
        offset: usize,
        #[serde(default)]
        format: color::Format,
    },
    /// 強さ。0〜255の値を、画面では0〜100%で表す。
    Level {
        #[serde(default)]
        editable: bool,
        offset: usize,
    },
    /// `Keys` のキーが反応するかを確かめる画面。設定は使わない。
    KeyTest {},
    /// キーごとの反応の深さ。データの並びは `keyboard` で決めている。
    Keys {
        #[serde(default)]
        editable: bool,
        /// 選べる範囲を機器が答える機種で、その範囲がある位置（`keyboard::Limits`）。
        limits: Option<usize>,
        keys: Vec<Key>,
    },
}

fn all_bits() -> u8 {
    0xFF
}

fn undivided() -> u16 {
    1
}

/// `Field::Value` で、機器から読み取れなかったことを表す値
pub const UNREAD: u16 = 0xFFFF;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueName {
    pub value: u16,
    pub label: String,
}

/// 選べるDPIの範囲
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DpiRange {
    pub min: u16,
    /// 小さい順に並べた刻み
    pub steps: Vec<DpiStep>,
}

/// この値までの刻み
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DpiStep {
    pub until: u16,
    pub step: u16,
}

impl DpiRange {
    pub fn max(&self) -> u16 {
        self.steps.last().map_or(self.min, |s| s.until)
    }

    /// 上限を下げる。
    fn limit(&mut self, max: u16) {
        for step in &mut self.steps {
            step.until = step.until.min(max);
        }
        self.steps.dedup_by_key(|s| s.until);
    }

    pub fn step(&self, dpi: u16) -> u16 {
        self.steps
            .iter()
            .find(|s| dpi <= s.until)
            .map_or(1, |s| s.step)
    }

    /// 選べる値のうち、一番近いものに直す。
    pub fn round(&self, dpi: u16) -> u16 {
        let dpi = dpi.clamp(self.min, self.max());
        let step = self.step(dpi);
        (dpi + step / 2) / step * step
    }
}

/// キーボードの絵に出すキー。場所と大きさは、普通のキー1つ分を1とする。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub name: String,
    /// 設定データの中での番号
    pub index: usize,
    /// 押したときにPCに届く番号（スキャンコード）。届かないキーでは省略する。
    pub scan: Option<u16>,
    pub x: f32,
    pub y: f32,
    #[serde(default = "one")]
    pub w: f32,
    #[serde(default = "one")]
    pub h: f32,
}

fn one() -> f32 {
    1.0
}

/// `offset` の値が0以外の間は、候補を `options` に入れ替える
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Alternative {
    pub offset: usize,
    pub options: Vec<Choice>,
    /// モードをオンにしたときの値の置き換え。元の値の順に並べる。
    pub enter: Vec<u8>,
    /// モードをオフにしたときの値の置き換え。元の値の順に並べる。
    pub leave: Vec<u8>,
}

/// `offset` の値が0以外の間は変更できない
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lock {
    pub offset: usize,
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: u8,
    pub label: String,
    /// 候補が多いときの分類。書いた場合は、分類ごとに分けて出す。
    pub group: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PadButton {
    pub name: String,
    /// コントローラーの絵の中での場所
    pub part: Part,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ButtonName {
    pub name: String,
    /// マウスの絵の中での場所。絵に出さないボタンでは省略する。
    pub place: Option<Place>,
    /// 公式ソフトに、クリックの設定（GX・フィルター）があるか
    #[serde(default)]
    pub click: bool,
    /// GX（スイッチの読み取り方式）を選べるか
    #[serde(default)]
    pub gx: bool,
    /// 役割を変えられるか。左右ボタンは、左利きモードによって変わるので書かない。
    #[serde(default)]
    pub role: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Left,
    Right,
    Wheel,
    SideFront,
    SideBack,
}

/// DPIの1段階分のバイト数
pub const DPI_SIZE: usize = 5;
/// ボタン1個分のバイト数
pub const BUTTON_SIZE: usize = 7;

impl Field {
    /// この項目を読むのに必要な、設定データの長さ。
    fn required_len(&self) -> usize {
        match self {
            Field::Choice {
                offset,
                alternative,
                locked_by,
                ..
            } => [
                Some(*offset),
                alternative.as_ref().map(|a| a.offset),
                locked_by.as_ref().map(|l| l.offset),
            ]
            .into_iter()
            .flatten()
            .max()
            .map_or(0, |last| last + 1),
            Field::Toggle { offset, .. } | Field::Number { offset, .. } => offset + 1,
            Field::Value { offset, same, .. } => same.map_or(0, |s| s + 2).max(offset + 2),
            Field::Text { offset, size } => offset + size,
            Field::Range(r) => [Some(r.start), Some(r.end), r.start_below, r.end_above]
                .into_iter()
                .flatten()
                .max()
                .map_or(0, |last| last + 1),
            Field::DpiLevels {
                count_offset,
                selected_offset,
                offset,
                levels,
                ..
            } => (count_offset + 1)
                .max(selected_offset + 1)
                .max(offset + levels * DPI_SIZE),
            Field::Buttons {
                offset,
                click_lock,
                buttons,
                ..
            } => (offset + buttons.len() * BUTTON_SIZE).max(click_lock + 1),
            Field::PadButtons {
                offset, buttons, ..
            } => offset + buttons.len() * pad_keys::SIZE,
            Field::Color { offset, format, .. } => offset + format.size(),
            Field::Level { offset, .. } => offset + 1,
            Field::KeyTest {} => 0,
            Field::Keys { limits, .. } => limits.map_or(keyboard::LEN, |at| at + Limits::SIZE),
        }
    }
}

impl Definition {
    pub fn settings(&self) -> impl Iterator<Item = &Setting> {
        self.tabs
            .iter()
            .flat_map(|t| &t.cards)
            .flat_map(|c| &c.settings)
    }

    /// 全項目を読むのに必要な、設定データの長さ。
    pub fn required_len(&self) -> usize {
        self.settings()
            .map(|s| {
                let shown = s.shown_when.as_ref().map_or(0, |w| w.offset + 1);
                s.field.required_len().max(shown)
            })
            .max()
            .unwrap_or(0)
    }
}

/// 組み込んだ定義をすべて読み込む。
pub fn load_all() -> Vec<Definition> {
    let families = FAMILIES.iter().map(|text| parse::<Family>(text));
    let mut all: Vec<_> = FILES.iter().map(|text| parse(text)).collect();
    all.extend(families.flat_map(Family::into_definitions));
    all
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> T {
    toml::from_str(text).expect("組み込みの定義ファイルが正しいこと（テストで確認）")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_definition_loads_with_unique_id() {
        let definitions = load_all();
        let ids: HashSet<_> = definitions
            .iter()
            .map(|d| (d.vendor_id, d.product_id))
            .collect();
        assert_eq!(ids.len(), definitions.len());
        // 書き忘れ防止：フォルダにある定義がすべて組み込まれていること
        let count = |folder| {
            let files = std::fs::read_dir(folder).unwrap();
            files
                .filter(|f| f.as_ref().unwrap().path().is_file())
                .count()
        };
        assert_eq!(count("definitions"), FILES.len());
        assert_eq!(count("definitions/families"), FAMILIES.len());
    }

    #[test]
    fn devices_without_connection_explain_why() {
        for d in load_all() {
            assert_eq!(d.connection.is_some(), !d.tabs.is_empty(), "{}", d.name);
            assert_eq!(d.connection.is_some(), d.note.is_none(), "{}", d.name);
        }
    }

    #[test]
    fn only_checked_releases_are_writable() {
        let mut all = load_all();
        // まとめた定義ファイルの機種は、どれもまだ実機で確かめていない
        let families = all.split_off(FILES.len());
        assert!(families.len() > 300);
        for d in families {
            assert!(
                d.connection.unwrap().writable_releases.is_empty(),
                "{}",
                d.name
            );
        }
        let writable: Vec<_> = all
            .into_iter()
            .filter_map(|d| Some((d.product_id, d.connection?.writable_releases)))
            .collect();
        assert_eq!(
            writable,
            [
                (0x1978, vec![0x0107]),
                (0x2402, vec![0x0001]),
                (0x000A, vec![0x000A]),
                // 実機の値で読み取りを確かめるまで、空にしておく
                (0xF5F7, vec![]),
                (0x1098, vec![0x0100]),
                (0x0010, vec![]),
                (0x7372, vec![]),
                (0x1980, vec![]),
            ]
        );
        assert_eq!(load_all()[0].required_len(), 131);
    }

    /// 実機で確かめていない機種は、変えられる項目を1つも持たないこと
    #[test]
    fn only_these_makers_can_be_tried() {
        // 安全な書き方を確かめられないもの。`trial` を付けないこと
        let read_only = [
            "wooting",
            "steelseries",
            "keychron",
            "logitech-g600",
            "corsair-keyboard",
        ];
        for file in FAMILIES {
            let protocol = file.lines().find(|l| l.starts_with("protocol = "));
            let locked = read_only.iter().any(|p| protocol.unwrap().contains(p));
            assert_eq!(!locked, file.contains("\ntrial = true\n"), "{protocol:?}");
            if locked {
                assert!(!file.contains("editable") && !file.contains("options = "));
            }
        }
        let temporary: HashSet<_> = load_all()
            .into_iter()
            .filter(|d| d.connection.as_ref().is_some_and(|c| c.temporary))
            .map(|d| (d.maker, d.kind.noun()))
            .collect();
        assert_eq!(temporary.len(), 3, "{temporary:?}");
    }

    #[test]
    fn pad_buttons_match_the_numbers() {
        let definitions = load_all();
        let buttons = definitions
            .iter()
            .flat_map(Definition::settings)
            .find_map(|s| match &s.field {
                Field::PadButtons { buttons, .. } => Some(buttons),
                _ => None,
            })
            .unwrap();
        assert_eq!(buttons.len(), pad_keys::BUTTONS.len());
        let parts: HashSet<_> = buttons.iter().map(|b| b.part).collect();
        assert_eq!(parts.len(), buttons.len());
        assert_eq!(buttons[pad_keys::TARGETS].part, Part::L4);
    }

    /// 見本データの長さと並びが、定義と合っていること
    #[test]
    fn samples_match_definitions() {
        for d in load_all().iter().filter(|d| d.connection.is_some()) {
            let data = crate::protocol::sample(d);
            assert!(data.len() >= d.required_len(), "{}", d.name);
            assert_eq!(crate::edit::changes(d, &data, &data).unwrap(), []);
        }
    }

    #[test]
    fn keyboard_keys_do_not_overlap() {
        let definitions = load_all();
        let keyboards: Vec<_> = definitions
            .iter()
            .flat_map(Definition::settings)
            .filter_map(|s| match &s.field {
                Field::Keys { keys, .. } => Some(keys),
                _ => None,
            })
            .collect();
        let counts: Vec<_> = keyboards.iter().map(|k| k.len()).collect();
        assert_eq!(counts, [91, 68]);
        let keys = keyboards[0];

        // PCに届かないのはFnだけで、ほかは番号が全部違うこと
        let scans: HashSet<_> = keys.iter().filter_map(|k| k.scan).collect();
        assert_eq!(scans.len(), 90);
        assert!(keys.iter().all(|k| k.scan.is_some() != (k.name == "Fn")));
        for keys in keyboards {
            for (i, a) in keys.iter().enumerate() {
                assert!(a.index < keyboard::KEYS);
                for b in &keys[..i] {
                    assert_ne!(a.index, b.index);
                    let apart = a.x + a.w <= b.x
                        || b.x + b.w <= a.x
                        || a.y + a.h <= b.y
                        || b.y + b.h <= a.y;
                    assert!(apart, "{} {}", a.name, b.name);
                }
            }
        }
    }
}
