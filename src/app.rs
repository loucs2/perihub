//! 画面全体の組み立て。

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, CentralPanel, Frame, Layout, Margin, Panel, ScrollArea, Ui};

use crate::backup::{self, Backup};
use crate::color::{self, Format, Hsv};
use crate::definition::{
    self, Definition, DpiRange, Field, Kind, Part, Permission, Setting, UNREAD,
};
use crate::key_test::KeyTest;
use crate::keyboard::Limits;
use crate::latest::{self, Check};
use crate::pad_view::PadView;
use crate::theme::{self, Theme, bold};
use crate::value::LevelState;
use crate::{
    button, edit, gamesir, hid, keys_view, link, pad_input, pad_keys, pad_mapping, pad_view,
    protocol, update, value, widgets,
};

/// 機器の抜き差しを確かめる間隔
const WATCH_INTERVAL: Duration = Duration::from_secs(1);

/// 本体の電源が入ったかを、受信機にもう一度聞くまでの間隔
const RETRY_INTERVAL: Duration = Duration::from_secs(5);

/// コントローラーの絵を、入力に合わせて描き直す間隔
const INPUT_INTERVAL: Duration = Duration::from_millis(16);

/// VIDとPIDの組。機種を見分けるのに使う。
type DeviceId = (u16, u16);

/// バックアップの違いを、最初から見せる数。残りは、開くと見られる
const SHOWN_DIFFERENCES: usize = 3;

const OTHER_BODY: &str = "注意：同じ受信機につないだ、別の本体の設定です";

/// 画面に出す、バックアップの説明。作り直しが要るかを、元にした設定で見分ける。
struct BackupNotes {
    id: DeviceId,
    now: Vec<u8>,
    backups: Vec<Backup>,
    /// バックアップごとの、今の設定と違うところ
    lines: Vec<Vec<String>>,
}

/// 裏側の処理が、結果を返さずに終わったときの説明
const STOPPED: &str = "処理が途中で止まりました";

/// 裏側で行っている処理の結果待ち。
struct Task<T>(Receiver<Result<T, String>>);

impl<T: Send + 'static> Task<T> {
    /// 画面が固まらないよう、機器とのやり取りは裏側で行う。
    fn start(
        ctx: &egui::Context,
        work: impl FnOnce() -> Result<T, String> + Send + 'static,
    ) -> Self {
        let (sender, receiver) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // アプリが先に閉じられた場合は送れないが、問題ない
            let _ = sender.send(work());
            ctx.request_repaint();
        });
        Self(receiver)
    }

    fn poll(&self) -> Option<Result<T, String>> {
        match self.0.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(STOPPED.to_owned())),
        }
    }
}

pub struct App {
    theme: Theme,
    definitions: Vec<Arc<Definition>>,
    /// PCにつながっている機器すべて
    connected: Vec<hid::Device>,
    /// 一覧に出す機器
    devices: Vec<hid::Device>,
    /// 受信機だけでなく、本体ともつながっているとわかった機器
    awake: HashSet<DeviceId>,
    scan_error: Option<String>,
    scanning: Option<Task<Vec<hid::Device>>>,
    selected: Option<DeviceId>,
    /// 利用者が最後に選んだ機器。抜かれても、つなぎ直したら選び直す。
    wanted: Option<DeviceId>,
    tab: usize,
    /// 機器から読み取った設定データ
    settings: HashMap<DeviceId, Result<Vec<u8>, String>>,
    reading: Option<(DeviceId, Task<Vec<u8>>)>,
    /// 選んでいない機器を、裏で読み取っている処理
    checking: Option<(DeviceId, Task<Vec<u8>>)>,
    /// 機器が答えた、ファームウェアの番号
    versions: Arc<Mutex<HashMap<DeviceId, [u16; 2]>>>,
    /// 公式サイトの番号と比べた結果
    latest: HashMap<DeviceId, Result<Check, String>>,
    looking: Option<(DeviceId, Task<Check>)>,
    /// 新しいファームウェアを自動で調べるか
    look_for_updates: bool,
    /// 本体とつながっていない受信機に、次に聞く時刻。
    /// 機器ごとに分けないと、本体のない受信機が、ほかの受信機の順番を取り続けてしまう。
    retries: HashMap<DeviceId, Instant>,
    /// 起動してから、すべての機器を1回は調べ終わったか
    started: bool,
    /// 画面で変えたが、まだ機器に送っていない設定データ
    drafts: HashMap<DeviceId, Vec<u8>>,
    /// 画面で選んでいるキー
    keys: HashMap<DeviceId, BTreeSet<usize>>,
    /// キーの入力テスト。その画面を開いている間だけ動かす。
    key_test: Option<(DeviceId, KeyTest)>,
    /// コントローラーの絵で選んでいる場所
    part: Option<Part>,
    pad_reader: pad_input::Reader,
    /// 振動を試しているか
    vibrating: bool,
    /// 書き込みの許可を聞いている機器
    confirming: Option<DeviceId>,
    writing: Option<(DeviceId, Task<Vec<u8>>)>,
    /// 最後の書き込みの結果
    /// 成功したときは、機器が自動で変えた項目の説明（なければ空）
    written: HashMap<DeviceId, Result<String, String>>,
    /// 書き込む前の設定を保存する場所。見本を見ているときは使わない
    backup_folder: Option<PathBuf>,
    /// 保存してある、書き込む前の設定。新しい順
    backups: HashMap<DeviceId, Vec<Backup>>,
    backup_notes: Option<BackupNotes>,
    /// バックアップから作った変更。画面で変えたら、ふつうの変更として扱う
    restoring: Option<(DeviceId, Vec<u8>)>,
    /// バックアップを使おうとしたときの説明
    restore_note: Option<(DeviceId, String)>,
    /// 実機で確かめていない機種への書き込みに、同意したか
    agreed: bool,
    /// このPCで書き込みに成功したことがある機器の一覧（`backup::tested`）
    tested: HashMap<DeviceId, String>,
    /// 実機とやり取りせず、見本データを表示しているか
    demo: bool,
    /// 抜き差しに気づいたり、選んだ機器を読み取ったりを自動でするか
    automatic: bool,
    marks: Vec<isize>,
    /// 抜き差しがあり、落ち着くのを待っているか
    unsettled: bool,
    next_watch: Instant,
    /// 書き込みが終わったら、アプリを閉じるか
    closing: bool,
}

/// 保存は成功したが、機器がほかの値も変えていたときの説明。
fn adjusted_note(definition: &Definition, sent: &[u8], result: &[u8]) -> String {
    let changes = edit::adjusted(definition, sent, result);
    let list: Vec<_> = changes
        .iter()
        .take(2)
        .map(|c| format!("「{}」は {}", c.label, c.to))
        .collect();
    match (list.is_empty(), changes.len() > 2) {
        (true, _) => String::new(),
        (_, more) => format!(
            "　今の{}{}になっています",
            list.join("、"),
            if more { " など" } else { " " }
        ),
    }
}

impl App {
    pub fn new(ctx: &egui::Context, demo: bool) -> Self {
        let mut app = Self::empty(ctx);
        app.demo = demo;
        if !demo {
            app.backup_folder = backup::folder();
            app.look_for_updates = app.data_folder().is_some_and(latest::is_enabled);
        }
        app.automatic = true;
        app.marks = hid::connected_marks();
        app.start_scan(ctx);
        app
    }

    fn empty(ctx: &egui::Context) -> Self {
        theme::install_fonts(ctx);
        theme::DARK.apply(ctx);
        Self {
            theme: theme::DARK,
            definitions: definition::load_all().into_iter().map(Arc::new).collect(),
            connected: Vec::new(),
            devices: Vec::new(),
            awake: HashSet::new(),
            scan_error: None,
            scanning: None,
            selected: None,
            wanted: None,
            tab: 0,
            settings: HashMap::new(),
            reading: None,
            checking: None,
            versions: Arc::default(),
            latest: HashMap::new(),
            looking: None,
            look_for_updates: false,
            retries: HashMap::new(),
            started: false,
            drafts: HashMap::new(),
            keys: HashMap::new(),
            key_test: None,
            part: None,
            pad_reader: pad_input::Reader::new(),
            vibrating: false,
            confirming: None,
            writing: None,
            written: HashMap::new(),
            backup_folder: None,
            backups: HashMap::new(),
            backup_notes: None,
            restoring: None,
            restore_note: None,
            agreed: false,
            tested: HashMap::new(),
            demo: false,
            automatic: false,
            marks: Vec::new(),
            unsettled: false,
            next_watch: Instant::now(),
            closing: false,
        }
    }

    fn start_scan(&mut self, ctx: &egui::Context) {
        self.scanning = Some(Task::start(ctx, hid::scan));
    }

    /// 起動したときと抜き差しがあったときに一覧を調べ直し、まだの機器の設定を読み取る。
    fn work_automatically(&mut self, ctx: &egui::Context) {
        // ゲーム中など、ほかの画面を使っている間は何もしない。
        // 起動したときの1回だけは、前面にならなくても最後まで調べる。
        let focused = ctx.input(|i| i.focused);
        if !self.automatic || (!focused && self.started) {
            return;
        }
        if focused {
            ctx.request_repaint_after(WATCH_INTERVAL);
            self.watch_connections(ctx);
        }
        if self.is_busy() || self.unsettled || self.scanning.is_some() || self.checking.is_some() {
            return;
        }

        // 選んでいる機器を先に読み取り、残りは画面を止めずに裏で読み取る
        let selected = self.selected.filter(|id| self.is_unread(*id));
        if let Some(definition) = selected.and_then(|id| self.definition(id)).cloned() {
            self.start_reading(ctx, &definition);
            return;
        }
        let next = (self.connected.iter().map(hid::Device::id)).find(|id| self.is_unread(*id));
        if let Some(definition) = next.and_then(|id| self.definition(id)).cloned() {
            let id = (definition.vendor_id, definition.product_id);
            self.checking = Some((id, self.read_task(ctx, &definition)));
        } else {
            self.started = true;
            self.look_for_firmware(ctx);
        }
    }

    /// 設定などを保存する場所
    fn data_folder(&self) -> Option<&Path> {
        self.backup_folder.as_deref().and_then(Path::parent)
    }

    /// 新しいファームウェアを知らせるかを変えて、次に起動したときのために残す。
    fn set_look_for_updates(&mut self, look: bool) {
        self.look_for_updates = look;
        self.latest.clear();
        // 残せなければ、次に起動したときは元の設定になるだけ
        if let Some(folder) = self.data_folder() {
            let _ = latest::set_enabled(folder, look);
        }
    }

    /// 書き込みの途中で閉じると、設定が半分だけ変わるおそれがあるので、終わるまで待つ。
    fn guard_closing(&mut self, ctx: &egui::Context) {
        if self.writing.is_some() {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.closing = true;
            }
        } else if std::mem::take(&mut self.closing) && !self.written.values().any(Result::is_err) {
            // 失敗したときは、説明と元に戻すボタンを見せるために閉じない
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// 公式サイトに新しいファームウェアが出ていないか、機種ごとに1回だけ調べる。
    fn look_for_firmware(&mut self, ctx: &egui::Context) {
        if !self.look_for_updates || self.looking.is_some() {
            return;
        }
        let next = self.connected.iter().find_map(|device| {
            let id = device.id();
            let source = self.definition(id)?.latest.clone()?;
            let ready = matches!(self.settings.get(&id), Some(Ok(_)));
            (ready && !self.latest.contains_key(&id)).then_some((id, device.release, source))
        });
        if let Some((id, release, source)) = next {
            let parts = self.versions.lock().ok().and_then(|v| v.get(&id).copied());
            let work = move || latest::check(&source, release, parts);
            self.looking = Some((id, Task::start(ctx, work)));
        }
    }

    /// 抜き差しがあれば、一覧を調べ直す。
    fn watch_connections(&mut self, ctx: &egui::Context) {
        if Instant::now() < self.next_watch {
            return;
        }
        self.next_watch = Instant::now() + WATCH_INTERVAL;
        let marks = hid::connected_marks();
        if marks != self.marks {
            // つないだ直後は少しずつ現れるので、変化が止まるまで待つ
            self.marks = marks;
            self.unsettled = true;
        } else if self.unsettled && self.scanning.is_none() && !self.is_busy() {
            self.unsettled = false;
            self.retries.clear();
            self.start_scan(ctx);
        }
    }

    /// 設定を読み取れる機種で、まだ読み取っていないか。
    fn is_unread(&self, id: DeviceId) -> bool {
        let done = self.settings.contains_key(&id);
        let known = |d: &Arc<Definition>| {
            // 本体とつながっていない受信機には、間をあけて聞く
            let waiting = self.retries.get(&id).is_some_and(|t| Instant::now() < *t);
            d.connection.is_some() && !d.hidden && !waiting
        };
        !done && self.definition(id).is_some_and(known)
    }

    /// 機器に「今の設定を返して」と頼む。設定は変わらない。
    fn start_reading(&mut self, ctx: &egui::Context, definition: &Arc<Definition>) {
        let id = (definition.vendor_id, definition.product_id);
        // 裏で同じ機器を読み取っている途中なら、その結果を待つ
        self.reading = match self.checking.take_if(|(checking, _)| *checking == id) {
            Some(checking) => Some(checking),
            None => Some((id, self.read_task(ctx, definition))),
        };
    }

    fn read_task(&self, ctx: &egui::Context, definition: &Arc<Definition>) -> Task<Vec<u8>> {
        let definition = definition.clone();
        #[cfg(any(test, debug_assertions))]
        if self.demo {
            return Task::start(ctx, move || Ok(protocol::sample(&definition)));
        }
        let versions = self.versions.clone();
        Task::start(ctx, move || {
            let data = protocol::read(&definition)?;
            if let Some(version) = protocol::firmware(&definition)
                && let Ok(mut versions) = versions.lock()
            {
                versions.insert((definition.vendor_id, definition.product_id), version);
            }
            Ok(data)
        })
    }

    /// 読み取りの結果を受け取る。
    fn finish_reading(&mut self, id: DeviceId, result: Result<Vec<u8>, String>) {
        self.drafts.remove(&id);
        let wireless = self.definition(id).is_some_and(|d| d.wireless);
        if wireless && result.as_ref().is_err_and(|e| e == link::NOT_CONNECTED) {
            // 受信機だけが刺さっているので、本体とつながるまで一覧から隠す
            self.settings.remove(&id);
            self.awake.remove(&id);
            self.retries.insert(id, Instant::now() + RETRY_INTERVAL);
        } else {
            self.settings.insert(id, result);
            self.awake.insert(id);
            self.retries.remove(&id);
        }
        self.update_list();
    }

    /// 変更を機器に書き込む。確認画面で許可されたときだけ呼ぶ。
    fn start_writing(&mut self, ctx: &egui::Context, definition: &Arc<Definition>) {
        let id = (definition.vendor_id, definition.product_id);
        let (Some(Ok(old)), Some(new)) = (self.settings.get(&id), self.drafts.get(&id)) else {
            return;
        };
        let (old, new, definition) = (old.clone(), new.clone(), definition.clone());
        self.written.remove(&id);
        #[cfg(any(test, debug_assertions))]
        if self.demo {
            self.writing = Some((id, Task::start(ctx, || Ok(new))));
            return;
        }
        let release = self.release(id);
        let folder = self.backup_folder.clone();
        let write = move || {
            // 元に戻せるように保存できなければ、書き込まない
            let folder = folder.ok_or("バックアップを保存する場所が見つかりません");
            let folder = folder.map_err(|e| link::not_written(e.to_owned()))?;
            backup::save(&folder, &definition, release, &old).map_err(link::not_written)?;
            let result = protocol::write(&definition, &old, &new)?;
            backup::mark_tested(&folder, &definition, release, &result);
            Ok(result)
        };
        self.writing = Some((id, Task::start(ctx, write)));
    }

    fn is_busy(&self) -> bool {
        self.reading.is_some() || self.writing.is_some()
    }

    fn receive_results(&mut self) {
        if let Some(result) = self.scanning.as_ref().and_then(Task::poll) {
            self.scanning = None;
            match result {
                Ok(devices) => self.set_devices(devices),
                Err(message) => self.scan_error = Some(message),
            }
        }
        if let Some((id, task)) = &self.reading
            && let Some(result) = task.poll()
        {
            let id = *id;
            self.reading = None;
            self.finish_reading(id, result);
        }
        if let Some((id, task)) = &self.checking
            && let Some(result) = task.poll()
        {
            let id = *id;
            self.checking = None;
            // 読み取っている間に抜かれていたら、結果は使わない
            if self.connected.iter().any(|d| d.id() == id) {
                self.finish_reading(id, result);
            }
        }
        if let Some((id, task)) = &self.looking
            && let Some(result) = task.poll()
        {
            // 調べている間に「知らせない」にされたら、結果は使わない
            if self.look_for_updates {
                self.latest.insert(*id, result);
            }
            self.looking = None;
        }
        if let Some((id, task)) = &self.writing
            && let Some(result) = task.poll()
        {
            let sent = self.drafts.remove(id);
            self.backups.remove(id);
            self.tested.remove(id);
            self.restore_note = None;
            let definition = self
                .definitions
                .iter()
                .find(|d| (d.vendor_id, d.product_id) == *id);
            let result = match result {
                Ok(data) => {
                    let note = definition
                        .zip(sent)
                        .map(|(d, sent)| adjusted_note(d, &sent, &data));
                    self.settings.insert(*id, Ok(data));
                    Ok(note.unwrap_or_default())
                }
                Err(message) => {
                    // 機器の今の設定がわからないので、読み直すまで値を出さない。
                    // このあと自動で読み直す（書き込みの説明は残す）。
                    self.settings.remove(id);
                    Err(if message == STOPPED {
                        link::unsure(message)
                    } else {
                        message
                    })
                }
            };
            self.written.insert(*id, result);
            self.writing = None;
        }
    }

    /// 調べ直した結果を受け取る。
    fn set_devices(&mut self, devices: Vec<hid::Device>) {
        self.scan_error = None;
        self.connected = devices;
        // 抜かれた機器の古い値は残さない
        let ids: HashSet<_> = self.connected.iter().map(hid::Device::id).collect();
        self.awake.retain(|id| ids.contains(id));
        self.settings.retain(|id, _| ids.contains(id));
        // 更新したあとに挿し直されたら、もう一度調べる
        self.latest.retain(|id, _| ids.contains(id));
        self.drafts.retain(|id, _| ids.contains(id));
        self.keys.retain(|id, _| ids.contains(id));
        // 失敗の説明と元に戻すボタンは、案内どおりに挿し直しても残す
        self.written
            .retain(|id, result| result.is_err() || ids.contains(id));
        // 更新で機器のバージョンが変わっていることがあるので、選び直す
        self.backups.clear();
        self.update_list();
    }

    /// 一覧に出す機器を決める。使えない状態の機器は出さない。
    fn update_list(&mut self) {
        let mut devices = self.connected.clone();
        devices.retain(|d| match self.definition(d.id()) {
            Some(def) => !def.hidden && (!def.wireless || self.awake.contains(&d.id())),
            None => true,
        });
        // 設定に対応した機種、名前を知っている機種、その他の順に並べる
        devices.sort_by_key(|d| match self.definition(d.id()) {
            Some(def) if def.connection.is_some() => 0,
            Some(_) => 1,
            None => 2,
        });
        self.devices = devices;

        let listed = |id: &DeviceId| self.devices.iter().any(|d| d.id() == *id);
        self.confirming = self.confirming.filter(listed);
        let editing = self
            .selected
            .is_some_and(|id| self.drafts.contains_key(&id));
        if self.selected.is_some_and(|id| listed(&id)) && (editing || self.selected == self.wanted)
        {
            return;
        }
        let next = (self.wanted.filter(listed))
            .or(self.selected.filter(listed))
            .or_else(|| self.devices.first().map(hid::Device::id));
        if next != self.selected {
            self.selected = next;
            self.tab = 0;
            self.part = None;
        }
    }

    fn definition(&self, id: DeviceId) -> Option<&Arc<Definition>> {
        self.definitions
            .iter()
            .find(|d| (d.vendor_id, d.product_id) == id)
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let theme = self.theme;
        ui.label(theme.weak("設定できる機器"));
        ui.add_space(4.0);
        if let Some(message) = &self.scan_error {
            ui.colored_label(
                theme.danger,
                format!("一覧を取得できませんでした：{message}"),
            );
        } else if self.devices.is_empty() && self.scanning.is_none() {
            ui.label("機器が見つかりません。接続を確認して「再読み込み」を押してください。");
        }

        let mut clicked = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let mut others = false;
            for device in &self.devices {
                let id = device.id();
                let definition = self.definition(id);
                if !others && definition.is_none_or(|d| d.connection.is_none()) {
                    others = true;
                    ui.add_space(8.0);
                    ui.label(theme.weak("そのほかの機器"));
                }
                let name = definition.map_or(device.display_name(), |d| &d.name);
                let status = match definition {
                    Some(d) if can_write(device, d) => "設定を変更できます",
                    Some(d) if d.connection.is_some() => "設定を読み取れます",
                    Some(_) => "設定は未対応",
                    None => "情報の表示だけ",
                };
                let kind = definition.map(|d| d.kind);
                let selected = self.selected == Some(id);
                if widgets::device_entry(ui, &theme, kind, name, status, selected).clicked() {
                    clicked = Some(id);
                }
            }
        });
        if clicked.is_some() {
            self.wanted = clicked;
            if clicked != self.selected {
                self.selected = clicked;
                self.tab = 0;
                self.part = None;
            }
        }
    }

    fn header(&mut self, ui: &mut Ui, title: &str) {
        let theme = self.theme;
        ui.horizontal(|ui| {
            ui.label(bold(title, 20.0));
            if self.demo {
                ui.label(theme::bold("見本データ", 12.0).color(theme.danger));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let scanning = self.scanning.is_some();
                let text = if scanning {
                    "検索中…"
                } else {
                    "再読み込み"
                };
                if widgets::plain_button(ui, &theme, text, !scanning).clicked() {
                    self.start_scan(ui.ctx());
                    self.retries.clear();
                    // 変更の途中の機器以外は、設定も読み直す
                    if !self.is_busy() {
                        self.settings.retain(|id, _| self.drafts.contains_key(id));
                        self.written.clear();
                        self.latest.clear();
                    }
                }
                let text = if theme.dark {
                    "明るい表示にする"
                } else {
                    "暗い表示にする"
                };
                if widgets::plain_button(ui, &theme, text, true).clicked() {
                    self.theme = if theme.dark {
                        theme::LIGHT
                    } else {
                        theme::DARK
                    };
                    self.theme.apply(ui.ctx());
                }
            });
        });
    }

    fn footer(&mut self, ui: &mut Ui, id: DeviceId, definition: Option<&Arc<Definition>>) {
        let theme = self.theme;
        let readable = definition.filter(|d| d.connection.is_some());
        let busy = self.is_busy();
        let changes = self.changes(id, definition);
        let noun = definition.map_or("機器", |d| d.kind.noun());
        ui.horizontal_centered(|ui| {
            let status = match (readable, self.settings.get(&id)) {
                (None, _) => "この機種の設定は、まだ読み取れません".to_owned(),
                _ if self.writing.is_some() && self.closing => {
                    format!("書き込み中… 終わったら閉じます。{noun}を抜かないでください")
                }
                _ if self.writing.is_some() => format!("書き込み中… {noun}を抜かないでください"),
                _ if busy => "読み取り中…".to_owned(),
                (_, None) => "まだ設定を読み取っていません".to_owned(),
                (_, Some(Err(_))) => "設定を読み取れませんでした".to_owned(),
                (_, Some(Ok(_))) if self.drafts.contains_key(&id) => match &changes {
                    Ok(c) => format!("変更 {}件（まだ{noun}には送っていません）", c.len()),
                    Err(message) => message.clone(),
                },
                (_, Some(Ok(_))) => match self.written.get(&id) {
                    Some(Ok(note)) => format!("{noun}に保存しました（読み直して確認済み）{note}"),
                    _ => "設定を読み取りました".to_owned(),
                },
            };
            ui.label(status);
            let Some(definition) = readable else {
                return;
            };
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.drafts.contains_key(&id) {
                    let ready = !busy && changes.is_ok();
                    if widgets::primary_button(ui, &theme, "適用", ready).clicked() {
                        self.confirming = Some(id);
                        self.agreed = false;
                    }
                    if widgets::plain_button(ui, &theme, "元に戻す", !busy).clicked() {
                        self.drafts.remove(&id);
                    }
                    return;
                }
                let button = if matches!(self.settings.get(&id), Some(Ok(_))) {
                    widgets::plain_button(ui, &theme, "もう一度読み取る", !busy)
                } else {
                    widgets::primary_button(ui, &theme, "設定を読み取る", !busy)
                };
                if button.clicked() {
                    self.written.remove(&id);
                    self.start_reading(ui.ctx(), definition);
                }
            });
        });
    }

    fn release(&self, id: DeviceId) -> u16 {
        let device = self.connected.iter().find(|d| d.id() == id);
        device.map_or(0, |d| d.release)
    }

    fn permission(&self, id: DeviceId, definition: &Definition) -> Permission {
        let connection = definition.connection.as_ref();
        connection.map_or(Permission::No, |c| c.permission(self.release(id)))
    }

    /// 実機で確かめていない機種で、このPCでも、まだ書き込みに成功したことがないか。
    fn is_first_try(&mut self, id: DeviceId, definition: &Definition) -> bool {
        if self.permission(id, definition) != Permission::Trial {
            return false;
        }
        let (Some(folder), Some(Ok(data))) = (&self.backup_folder, self.settings.get(&id)) else {
            return true;
        };
        let list = (self.tested.entry(id)).or_insert_with(|| backup::tested(folder, definition));
        let release = self.connected.iter().find(|d| d.id() == id);
        !backup::is_tested(list, definition, release.map_or(0, |d| d.release), data)
    }

    /// 今の機器に戻せるバックアップを、まだなら読み込む。
    fn load_backups(&mut self, id: DeviceId, definition: &Definition) {
        if let Some(folder) = &self.backup_folder
            && !self.backups.contains_key(&id)
        {
            let list = backup::list(folder, definition, self.release(id));
            self.backups.insert(id, list);
        }
    }

    /// バックアップの内容に戻す変更を作り、確認画面を出す。まだ機器には送らない。
    fn prepare_restore(&mut self, id: DeviceId, definition: &Definition, backup: &Backup) {
        let Some(Ok(now)) = self.settings.get(&id) else {
            return;
        };
        let (draft, failed) = edit::restored(definition, now, backup.data());
        let mut note = String::new();
        if !failed.is_empty() {
            note = format!(
                "次の項目は、公式ツールで選べない値なので戻せません：{}",
                failed.join("、")
            );
        } else if draft == *now {
            note = "今の設定は、このバックアップと同じです。".to_owned();
        }
        self.restore_note = (!note.is_empty()).then_some((id, note));
        if draft != *now {
            self.restoring = Some((id, draft.clone()));
            self.drafts.insert(id, draft);
            self.confirming = Some(id);
            self.agreed = false;
        }
    }

    /// バックアップごとの、今の設定と違うところ。設定を読み取れていなければ `None`。
    fn backup_lines(
        &mut self,
        id: DeviceId,
        definition: &Definition,
        backups: &[Backup],
    ) -> Option<Vec<Vec<String>>> {
        let Some(Ok(now)) = self.settings.get(&id) else {
            return None;
        };
        let fresh = |n: &&BackupNotes| n.id == id && n.now == *now && n.backups == backups;
        if let Some(notes) = self.backup_notes.as_ref().filter(fresh) {
            return Some(notes.lines.clone());
        }
        let describe = |b: &Backup| {
            let mut lines = edit::describe(definition, now, b.data());
            if !lines.is_empty() && !backup::is_same_body(definition, now, b.data()) {
                lines.insert(0, OTHER_BODY.to_owned());
            }
            lines
        };
        let lines: Vec<_> = backups.iter().map(describe).collect();
        self.backup_notes = Some(BackupNotes {
            id,
            now: now.clone(),
            backups: backups.to_vec(),
            lines: lines.clone(),
        });
        Some(lines)
    }

    fn backup_card(&mut self, ui: &mut Ui, id: DeviceId, definition: &Definition) {
        if self.permission(id, definition) == Permission::No {
            return;
        }
        self.load_backups(id, definition);
        let theme = self.theme;
        let ready = matches!(self.settings.get(&id), Some(Ok(_))) && !self.is_busy();
        let backups = self.backups.get(&id).cloned().unwrap_or_default();
        let notes = self.backup_lines(id, definition, &backups);
        let mut chosen = None;
        widgets::card(ui, &theme, "設定のバックアップ", |ui| {
            ui.label("書き込む前の設定を、このPCに自動で保存しています。選ぶと、確認画面を出してから、その設定に戻します。");
            ui.label(theme.weak("戻せるのは、このアプリで変えられる項目です。機器が動かなくなったときは、公式ツールを使ってください。"));
            if let Some((_, note)) = self.restore_note.as_ref().filter(|(of, _)| *of == id) {
                ui.label(note);
            }
            ui.add_space(4.0);
            if ready && widgets::plain_button(ui, &theme, "今の設定を保存する", true).clicked()
            {
                chosen = Some(None);
            }
            if backups.is_empty() {
                ui.label(theme.weak("まだありません。"));
            } else if notes.is_some() {
                ui.label(theme.weak(
                    "そのときの設定のうち、今と違うところを出しています。ほかは今と同じです。",
                ));
            } else {
                ui.label(theme.weak("設定を読み取ると、そのときの設定がどう違うかを出します。"));
            }
            for (i, backup) in backups.iter().enumerate() {
                let lines = notes.as_ref().map(|n| n[i].as_slice());
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let first = if i + 1 == backups.len() {
                        "（一番古い設定）"
                    } else {
                        ""
                    };
                    ui.label(format!("{}{first}", backup.time));
                    if lines.is_some_and(<[_]>::is_empty) {
                        ui.label(theme.weak("今の設定と同じです"));
                    } else if widgets::plain_button(ui, &theme, "この設定に戻す", ready).clicked()
                    {
                        chosen = Some(Some(backup.clone()));
                    }
                });
                let lines = lines.unwrap_or_default();
                let (shown, rest) = lines.split_at(lines.len().min(SHOWN_DIFFERENCES));
                for line in shown {
                    ui.label(line);
                }
                if !rest.is_empty() {
                    egui::CollapsingHeader::new(format!("ほか{}件を見る", rest.len()))
                        .id_salt(("backup", &backup.time, i))
                        .show(ui, |ui| {
                            for line in rest {
                                ui.label(line);
                            }
                        });
                }
            }
        });
        match chosen {
            Some(Some(backup)) => self.prepare_restore(id, definition, &backup),
            Some(None) => self.save_now(id, definition),
            None => {}
        }
    }

    fn save_now(&mut self, id: DeviceId, definition: &Definition) {
        let (Some(folder), Some(Ok(data))) = (&self.backup_folder, self.settings.get(&id)) else {
            return;
        };
        let result = backup::save(folder, definition, self.release(id), data);
        let note = result.map_or_else(|e| e, |()| "今の設定を保存しました。".to_owned());
        self.restore_note = Some((id, note));
        self.backups.remove(&id);
    }

    /// 書き込みに失敗したときの説明と、元に戻すボタン。
    fn failure_card(&mut self, ui: &mut Ui, id: DeviceId, definition: &Definition) {
        let Some(Err(message)) = self.written.get(&id).cloned() else {
            return;
        };
        self.load_backups(id, definition);
        let theme = self.theme;
        // 何も書き込んでいないなら、戻すものはない（一番新しいバックアップは、もっと前の設定かもしれない）
        let backup = (self.backups.get(&id).and_then(|b| b.first()))
            .filter(|_| !link::is_not_written(&message))
            .cloned();
        let ready = matches!(self.settings.get(&id), Some(Ok(_))) && !self.is_busy();
        let mut restore = false;
        widgets::card(ui, &theme, "書き込みは完了していません", |ui| {
            ui.colored_label(theme.danger, message);
            if backup.is_none() {
                return;
            }
            ui.add_space(4.0);
            let text = "書き込む前の設定に戻す";
            restore = widgets::primary_button(ui, &theme, text, ready).clicked();
            if !ready {
                ui.label(theme.weak("設定を読み取れると、押せるようになります。読み取れないときは、機器を挿し直してください。"));
            }
            if let Some((_, note)) = self.restore_note.as_ref().filter(|(of, _)| *of == id) {
                ui.label(note);
            }
        });
        ui.add_space(8.0);
        if let Some(backup) = backup.filter(|_| restore) {
            self.prepare_restore(id, definition, &backup);
        }
    }

    /// まだ機器に送っていない変更点。
    fn changes(
        &self,
        id: DeviceId,
        definition: Option<&Arc<Definition>>,
    ) -> Result<Vec<edit::Change>, String> {
        match (definition, self.settings.get(&id), self.drafts.get(&id)) {
            (Some(definition), Some(Ok(old)), Some(new)) => edit::changes(definition, old, new),
            _ => Ok(Vec::new()),
        }
    }

    /// 連射など、ゲームのルールで禁止されていることがある割り当てを、新しく書き込むか
    fn adds_automatic_keys(&self, id: DeviceId, definition: &Definition) -> bool {
        let (Some(Ok(old)), Some(new)) = (self.settings.get(&id), self.drafts.get(&id)) else {
            return false;
        };
        definition.settings().any(|s| match &s.field {
            Field::PadButtons {
                offset, buttons, ..
            } => (0..buttons.len()).any(|i| {
                let key = pad_keys::get(new, *offset, i);
                key != pad_keys::get(old, *offset, i) && value::is_automatic(&key)
            }),
            _ => false,
        })
    }

    /// 機器に書き込む前に、変更内容を見せて許可を取る。
    fn confirm(&mut self, ctx: &egui::Context, id: DeviceId, definition: &Arc<Definition>) {
        if self.confirming != Some(id) {
            return;
        }
        let theme = self.theme;
        let changes = match self.changes(id, Some(definition)) {
            Ok(changes) if !changes.is_empty() => changes,
            _ => {
                self.confirming = None;
                return;
            }
        };
        let first = self.is_first_try(id, definition);
        let restoring = self
            .restoring
            .as_ref()
            .is_some_and(|(of, draft)| *of == id && self.drafts.get(&id) == Some(draft));
        // 初めて書き込む機種では、おかしくなったときに原因がわかるように、少しずつ試す
        let too_many = first && !restoring && changes.len() > FIRST_CHANGES;
        let noun = definition.kind.noun();
        let automatic = self.adds_automatic_keys(id, definition);
        let others = match (self.settings.get(&id), self.drafts.get(&id)) {
            (Some(Ok(old)), Some(new)) => edit::mode_note(definition, old, new),
            _ => None,
        }
        .unwrap_or("ほかの設定は変わりません。");
        let modal = egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(bold(format!("この内容を{noun}に書き込みますか？"), 17.0));
            ui.add_space(8.0);
            ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                for change in &changes {
                    ui.label(theme.weak(&change.label));
                    ui.label(bold(format!("{} → {}", change.from, change.to), 15.0));
                    ui.add_space(4.0);
                }
            });
            ui.add_space(4.0);
            if automatic {
                ui.label(format!("注意：{}", value::RULES));
                ui.add_space(4.0);
            }
            let temporary = definition.connection.as_ref().is_some_and(|c| c.temporary);
            ui.label(if temporary {
                format!("この変更は、{noun}の電源を切ったり、USBを抜き差ししたりすると、元に戻ることがあります。{others}")
            } else {
                format!("{noun}本体に保存され、このアプリを閉じても残ります。{others}")
            });
            ui.label(theme.weak(format!(
                "公式ツールを開いているときは、先に閉じてください。書き込み中は{noun}を抜かないでください。",
            )));
            if first {
                ui.add_space(6.0);
                ui.label(bold("実機ではまだ確認していない機種です", 14.0));
                ui.label("公開資料をもとに作りました。設定がおかしくなったり、機器が動かなくなったりする可能性があるので、使うかどうかは自分で決めてください。今の設定は先に保存するので、このアプリで変えた項目は「この設定に戻す」で戻せます（機器が動かなくなったときは戻せません）。");
                ui.checkbox(&mut self.agreed, "読みました。自分の判断で使います");
            } else {
                ui.label(theme.weak("変える前の設定は、自動で保存します。"));
            }
            if too_many {
                ui.label(bold(format!("最初は、変更を{FIRST_CHANGES}件までにしてください。うまくいけば、次からはまとめて変えられます。"), 14.0));
            }
            ui.add_space(10.0);
            let ready = (!first || self.agreed) && !too_many;
            ui.horizontal(|ui| {
                let write = widgets::primary_button(ui, &theme, "書き込む", ready).clicked();
                let cancel = widgets::plain_button(ui, &theme, "やめる", true).clicked();
                (write, cancel)
            })
            .inner
        });
        let (write, cancel) = modal.inner;
        if write {
            self.start_writing(ctx, definition);
        }
        if write || cancel || modal.should_close() {
            self.agreed = false;
            self.confirming = None;
        }
    }

    fn content(&mut self, ui: &mut Ui, device: &hid::Device, definition: Option<&Definition>) {
        let theme = &self.theme.clone();
        let id = device.id();
        let tab = definition.and_then(|d| d.tabs.get(self.tab));
        if let Some(definition) = definition.filter(|d| self.tab > d.tabs.len()) {
            self.failure_card(ui, id, definition);
            // 補助プログラムのない配布版では、公式ソフトを入れても使えない
            let unsupported =
                matches!(self.settings.get(&id), Some(Err(e)) if e == gamesir::NO_HELPER);
            let software = definition.requires.as_ref().filter(|_| !unsupported);
            let check = self.latest.get(&id);
            let mut look = self.look_for_updates;
            update::show(ui, theme, device, definition, software, check, &mut look);
            if look != self.look_for_updates {
                self.set_look_for_updates(look);
            }
            return;
        }
        let Some((definition, tab)) = definition.zip(tab) else {
            if let Some(note) = definition.and_then(|d| d.note.as_ref()) {
                widgets::card(ui, theme, "設定を変えられない理由", |ui| {
                    ui.label(note);
                });
                ui.add_space(8.0);
            }
            if let Some(definition) = definition {
                self.failure_card(ui, id, definition);
            }
            device_info(ui, theme, device);
            if let Some(definition) = definition {
                ui.add_space(8.0);
                self.backup_card(ui, id, definition);
            }
            return;
        };
        if is_key_test(tab) {
            // 設定は使わないので、読み取れていなくても出せる
            let real = self.automatic && !self.demo;
            let (_, test) = self.key_test.get_or_insert_with(|| {
                let test = if real {
                    KeyTest::start(ui.ctx(), definition)
                } else {
                    KeyTest::silent()
                };
                (id, test)
            });
            widgets::card(ui, theme, &tab.cards[0].title, |ui| {
                test.show(ui, theme, definition);
            });
            return;
        }
        let noun = definition.kind.noun();

        self.failure_card(ui, id, definition);
        let first = self.is_first_try(id, definition);
        let newer = self.latest.get(&id).and_then(|c| c.as_ref().ok());
        match newer
            .filter(|c| c.newer)
            .and_then(|c| update::notice(ui, theme, c))
        {
            Some(update::Notice::Open) => self.tab = definition.tabs.len() + 1,
            Some(update::Notice::Stop) => self.set_look_for_updates(false),
            None => {}
        }
        let data = match self.settings.get(&id) {
            Some(Ok(data)) => Some(data.as_slice()),
            Some(Err(message)) => {
                widgets::card(ui, theme, "設定を読み取れませんでした", |ui| {
                    ui.colored_label(theme.danger, message);
                    ui.label(format!("{noun}の設定は変わっていません。"));
                    if let Some(software) = &definition.requires
                        && message != gamesir::NO_HELPER
                    {
                        ui.add_space(4.0);
                        update::required_software(ui, theme, software);
                    }
                });
                None
            }
            None => None,
        };

        let shown = self.drafts.get(&id).map(Vec::as_slice).or(data);
        mouse_picture(ui, theme, definition, shown);
        let input = self.pad_input(ui, definition);
        self.test_vibration(definition, input.as_ref());
        let mapping = tab.cards.iter().flat_map(|c| &c.settings).find_map(|s| {
            let Field::PadButtons {
                offset, buttons, ..
            } = &s.field
            else {
                return None;
            };
            Some((*offset, buttons.as_slice()))
        });
        if let Some((_, buttons)) = mapping
            && !buttons.iter().any(|b| Some(b.part) == self.part)
        {
            // 最初は、背面のボタンを選んでおく
            self.part = buttons.get(pad_keys::TARGETS).map(|b| b.part);
        }
        let pad_view = |editable| PadView {
            theme,
            definition,
            selected: self.part,
            editable,
            input: input.as_ref(),
            mapping: mapping.map(|(offset, buttons)| pad_view::Mapping { offset, buttons }),
        };
        let data = self.settings.get(&id).and_then(|d| d.as_deref().ok());
        let Some(data) = data else {
            if definition.kind == Kind::Gamepad {
                pad_view(false).show(ui, None);
                ui.add_space(8.0);
            }
            if self.reading.is_some() {
                ui.label(theme.weak("設定を読み取っています…"));
                return;
            }
            widgets::card(ui, theme, "設定を読み取る前に", |ui| {
                ui.label(format!("右下の「設定を読み取る」を押すと、{noun}に「今の設定を教えて」という命令を送ります。"));
                ui.label("読み取るだけなら、設定は変わりません。");
            });
            return;
        };

        let writable = can_write(device, definition);
        if first {
            widgets::card(
                ui,
                theme,
                "実機ではまだ確認していない機種です",
                |ui| {
                    ui.label(format!(
                    "公開資料をもとに対応しました。見るだけなら、設定は変わりません。{noun}の設定を変えるときは、出ている値が公式ツールと同じかを先に見てください。違っていたら、変えないでください。"
                ));
                },
            );
            ui.add_space(8.0);
        }
        if !writable {
            widgets::card(ui, theme, "今は見るだけです", |ui| {
                ui.label(format!(
                    "この{noun}は、安全に設定を変える方法を確かめられていません。確認できるまで、変更はできないようにしています。"
                ));
            });
            ui.add_space(8.0);
        }
        let editable = writable && !self.is_busy();
        let mut draft = self.drafts.get(&id).map_or(data, Vec::as_slice).to_vec();

        let mut chosen = None;
        if definition.kind == Kind::Gamepad {
            chosen = pad_view(editable).show(ui, Some(draft.as_mut_slice()));
            ui.add_space(4.0);
            let help = if mapping.is_some() {
                "絵のボタンか、まわりの名前を押すと、下で割り当てを変えられます。押しているボタンは緑になります（撮影・L4・R4は、割り当てた先のボタンが光ります）。"
            } else {
                "絵の部分を押すと、その設定が下に出ます。白いつまみは、つかんで動かせます。緑の点と線は、今の入力です。"
            };
            ui.label(theme.weak(help));
            ui.add_space(4.0);
        }

        let selected_keys = self.keys.entry(id).or_default();
        let part = self.part;

        // 画面が広ければ2列に並べる
        let columns = if ui.available_width() >= 680.0 {
            tab.cards.len().clamp(1, 2)
        } else {
            1
        };
        ui.columns(columns, |ui| {
            for (i, card) in tab.cards.iter().enumerate() {
                let ui = &mut ui[i % columns];
                let marked = card.part.is_some() && card.part == part;
                widgets::card_marked(ui, theme, &card.title, marked, |ui| {
                    let supported = card.settings.iter().filter(|s| edit::is_supported(data, s));
                    for (i, setting) in supported.enumerate() {
                        if !edit::is_shown(&draft, setting) {
                            continue;
                        }
                        if i > 0 {
                            ui.add_space(10.0);
                        }
                        show_setting(
                            ui,
                            theme,
                            setting,
                            &mut draft,
                            selected_keys,
                            part,
                            editable,
                        );
                    }
                });
            }
        });

        if tab.cards.iter().any(|c| c.part == Some(Part::Grips)) {
            ui.add_space(8.0);
            widgets::card(ui, theme, "振動を試す", |ui| {
                ui.horizontal(|ui| {
                    let ready = input.is_some();
                    let on = self.vibrating && ready;
                    if widgets::switch(ui, theme, "振動を試す", on, ready).clicked() {
                        self.vibrating = !on;
                    }
                    ui.label("LTを引くと左、RTを引くと右のグリップが振動します。");
                });
                ui.label(theme.weak(
                    "設定は変わりません。強さは、今コントローラーに保存されている設定になります。",
                ));
            });
        } else {
            self.vibrating = false;
        }

        let before = self.drafts.get(&id).map_or(data, Vec::as_slice);
        edit::follow_modes(definition, data, before, &mut draft);
        if draft == data {
            self.drafts.remove(&id);
        } else {
            self.drafts.insert(id, draft);
            self.written.remove(&id);
        }
        if let Some(part) = chosen {
            // 押した場所の項目があるタブに切り替える
            let mapped = |t: &definition::Tab| {
                t.cards.iter().flat_map(|c| &c.settings).any(|s| {
                    matches!(&s.field, Field::PadButtons { buttons, .. }
                        if buttons.iter().any(|b| b.part == part))
                })
            };
            let has_card = |t: &definition::Tab| t.cards.iter().any(|c| c.part == Some(part));
            let tabs = &definition.tabs;
            if !mapped(tab) {
                self.tab = (tabs.iter().position(has_card))
                    .or_else(|| tabs.iter().position(mapped))
                    .unwrap_or(self.tab);
            }
            self.part = Some(part);
        }
    }

    /// コントローラーの今の入力。アプリが前面にあるときだけ読む。
    fn pad_input(&mut self, ui: &Ui, definition: &Definition) -> Option<pad_input::Input> {
        let watching = self.automatic && !self.demo && ui.input(|i| i.focused);
        if definition.kind != Kind::Gamepad || !watching {
            return None;
        }
        let input = self.pad_reader.read();
        if input.is_some() {
            ui.ctx().request_repaint_after(INPUT_INTERVAL);
        }
        input
    }

    /// 試している間は、トリガーを引いた強さで振動させる。それ以外では止める。
    fn test_vibration(&mut self, definition: &Definition, input: Option<&pad_input::Input>) {
        let on = self.vibrating && definition.kind == Kind::Gamepad;
        let strength = input.filter(|_| on).map_or([0.0; 2], |i| i.triggers);
        self.pad_reader.vibrate(strength);
    }
}

fn is_key_test(tab: &definition::Tab) -> bool {
    let mut settings = tab.cards.iter().flat_map(|c| &c.settings);
    settings.any(|s| matches!(s.field, Field::KeyTest {}))
}

/// 初めて書き込む機種で、一度に変えてよい数
const FIRST_CHANGES: usize = 2;

/// 書き込みを確かめたバージョンの機器か。
fn can_write(device: &hid::Device, definition: &Definition) -> bool {
    definition
        .connection
        .as_ref()
        .is_some_and(|c| c.permission(device.release) != Permission::No)
}

impl eframe::App for App {
    /// 入力テストの間は、押したキーで画面のボタンなどが動かないようにする。
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if self.key_test.is_some() && self.confirming.is_none() {
            input.events.retain(|e| {
                use egui::Event::{Copy, Cut, Ime, Key, Paste, Text};
                !matches!(e, Copy | Cut | Ime(_) | Key { .. } | Paste(_) | Text(_))
            });
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.receive_results();
        self.guard_closing(ui.ctx());
        self.work_automatically(ui.ctx());
        let testing = self.selected.filter(|id| {
            let tab = self.definition(*id).and_then(|d| d.tabs.get(self.tab));
            tab.is_some_and(is_key_test)
        });
        if self.key_test.as_ref().map(|(id, _)| *id) != testing {
            self.key_test = None;
        }
        let theme = self.theme;
        let panel = |x, y| {
            Frame::new()
                .fill(theme.background)
                .inner_margin(Margin::symmetric(x, y))
        };

        Panel::left("devices")
            .resizable(false)
            .exact_size(220.0)
            .frame(panel(14, 18))
            .show(ui, |ui| self.sidebar(ui));

        let device = self
            .devices
            .iter()
            .find(|d| Some(d.id()) == self.selected)
            .cloned();
        let Some(device) = device else {
            CentralPanel::default().frame(panel(24, 18)).show(ui, |ui| {
                self.header(ui, "perihub");
            });
            return;
        };
        let definition = self.definition(device.id()).cloned();

        Panel::bottom("status")
            .resizable(false)
            .exact_size(60.0)
            .frame(panel(24, 8))
            .show(ui, |ui| self.footer(ui, device.id(), definition.as_ref()));

        CentralPanel::default().frame(panel(24, 18)).show(ui, |ui| {
            let title = match &definition {
                Some(d) => format!("{} {}", d.maker, d.name),
                None => device.display_name().to_owned(),
            };
            self.header(ui, &title);

            let tabs = definition
                .iter()
                .flat_map(|d| &d.tabs)
                .map(|t| t.name.as_str());
            let update = definition.as_ref().map(|_| "更新");
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                for (i, name) in tabs.chain(["本体情報"]).chain(update).enumerate() {
                    if widgets::tab(ui, &theme, name, self.tab == i).clicked() {
                        self.tab = i;
                        self.part = None;
                    }
                }
            });
            ui.separator();

            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                self.content(ui, &device, definition.as_deref());
            });
        });

        if let Some(definition) = &definition {
            self.confirm(ui.ctx(), device.id(), definition);
        }
    }
}

/// 定義に「絵の中の場所」が書かれたボタンがあれば、マウスの絵を出す。
fn mouse_picture(ui: &mut Ui, theme: &Theme, definition: &Definition, data: Option<&[u8]>) {
    let found = definition.settings().find_map(|s| match &s.field {
        Field::Buttons {
            offset, buttons, ..
        } => Some((*offset, buttons)),
        _ => None,
    });
    let Some((offset, buttons)) = found else {
        return;
    };
    let labels: Vec<_> = buttons
        .iter()
        .enumerate()
        .filter_map(|(i, b)| {
            let action = data.map_or("―".to_owned(), |d| value::button(d, offset, i).action);
            Some((b.place?, b.name.clone(), action))
        })
        .collect();
    widgets::mouse_picture(ui, theme, &labels);
    ui.add_space(8.0);
}

/// 定義に書かれた項目を1つ表示する。`editable` なら、選んだ内容を `data` に反映する。
fn show_setting(
    ui: &mut Ui,
    theme: &Theme,
    setting: &Setting,
    data: &mut [u8],
    selected_keys: &mut BTreeSet<usize>,
    part: Option<Part>,
    device_editable: bool,
) {
    if let Field::PadButtons {
        editable,
        offset,
        buttons,
    } = &setting.field
    {
        let editable = device_editable && *editable;
        pad_mapping::show(ui, theme, *offset, buttons, part, data, editable);
        return;
    }
    // オン・オフは、名前と同じ行の右端に出す
    ui.horizontal(|ui| {
        ui.label(&setting.label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            match &setting.field {
                Field::Toggle {
                    editable,
                    offset,
                    mask,
                    inverted,
                } => {
                    let enabled = device_editable && *editable;
                    let on = edit::is_on(data, *offset, *mask, *inverted);
                    let mut clicked =
                        widgets::switch(ui, theme, &setting.label, on, enabled).clicked();
                    let text = ui.label(theme.weak(edit::on_off(on)));
                    if enabled {
                        clicked |= text.interact(egui::Sense::click()).clicked();
                    }
                    if clicked {
                        edit::set_on(data, *offset, *mask, *inverted, !on);
                    }
                }
                Field::Number {
                    editable,
                    offset,
                    min,
                    max,
                    unit,
                    ..
                } => {
                    let mut number = data[*offset].cast_signed();
                    let input = egui::DragValue::new(&mut number)
                        .range(*min..=*max)
                        .clamp_existing_to_range(false)
                        .suffix(unit)
                        .speed(0.2)
                        .update_while_editing(false);
                    let enabled = device_editable && *editable;
                    if ui.add_enabled(enabled, input).changed() {
                        data[*offset] = number.cast_unsigned();
                    }
                }
                _ => {}
            }
        });
    });
    if !setting.help.is_empty() {
        ui.add(egui::Label::new(theme.weak(&setting.help)).wrap());
    }

    match &setting.field {
        Field::Number {
            editable,
            offset,
            min,
            max,
            slider: true,
            ..
        } => {
            let mut number = data[*offset].cast_signed();
            ui.spacing_mut().slider_width = ui.available_width() - 8.0;
            let slider = egui::Slider::new(&mut number, *min..=*max)
                .show_value(false)
                .clamping(egui::SliderClamping::Never)
                .trailing_fill(true);
            let enabled = device_editable && *editable;
            if ui.add_enabled(enabled, slider).changed() {
                data[*offset] = number.cast_unsigned();
            }
        }
        Field::Toggle { .. }
        | Field::Number { .. }
        | Field::PadButtons { .. }
        | Field::KeyTest {} => {}
        Field::Value {
            offset,
            options,
            range,
            same,
            ..
        } if device_editable
            && value::word(data, *offset) != UNREAD
            && (!options.is_empty() || range.is_some()) =>
        {
            let current = value::word(data, *offset);
            let mut next = current;
            if let Some(range) = range {
                let step = range.step(next);
                let input = dpi_input(&mut next, range.min..=range.max(), step);
                ui.add(input);
                if next != current {
                    next = range.round(next);
                }
            } else {
                let mut labels = Vec::new();
                for option in options {
                    edit::set_value(data, *offset, None, *option);
                    labels.push(value::shown(data, &setting.field));
                }
                edit::set_value(data, *offset, None, current);
                if !options.contains(&current) {
                    ui.label(bold(value::shown(data, &setting.field), 14.0));
                }
                ui.horizontal_wrapped(|ui| {
                    for (option, label) in options.iter().zip(&labels) {
                        let selected = *option == current;
                        if widgets::option_box(ui, theme, label, selected, true).clicked() {
                            next = *option;
                        }
                    }
                });
            }
            if next != current {
                edit::set_value(data, *offset, *same, next);
            }
        }
        field @ (Field::Value { .. } | Field::Text { .. }) => {
            ui.label(bold(value::shown(data, field), 14.0));
        }
        Field::Color {
            editable,
            offset,
            format,
        } => {
            let enabled = device_editable && *editable;
            color_input(ui, theme, &setting.label, data, *offset, *format, enabled);
        }
        Field::Level { editable, offset } => {
            let mut percent = color::percent(data[*offset]);
            let enabled = device_editable && *editable;
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().slider_width = ui.available_width() - 84.0;
                    let slider = egui::Slider::new(&mut percent, 0..=100);
                    ui.add(slider.show_value(false).trailing_fill(true));
                    let number = egui::DragValue::new(&mut percent)
                        .range(0..=100)
                        .suffix("%")
                        .speed(0.3)
                        .update_while_editing(false);
                    ui.add_sized([68.0, 26.0], number);
                });
            });
            if percent != color::percent(data[*offset]) {
                data[*offset] = color::from_percent(percent);
            }
        }
        Field::Range(range) => range_input(ui, theme, setting, range, data, device_editable),
        Field::Choice {
            editable,
            offset,
            options,
            other,
            alternative,
            locked_by,
        } => {
            let options = edit::choices(data, options, alternative.as_ref());
            let all = options;
            let lock = locked_by.as_ref().filter(|l| data[l.offset] != 0);
            let enabled = device_editable && *editable && lock.is_none();
            let current = data[*offset];
            if !*editable {
                // 見るだけの項目は、押せない選択肢を並べずに今の値だけを出す
                let found = options.iter().find(|o| o.value == current);
                let text = found.map_or_else(
                    || value::other(other.as_deref(), current),
                    |o| o.label.clone(),
                );
                ui.label(bold(text, 14.0));
                return;
            }
            let group = choice_group(ui, theme, setting, options, current);
            let options = || options.iter().filter(|o| o.group.as_deref() == group);
            let labels = options().map(|o| o.label.as_str());
            let size = egui::vec2(widgets::option_width(ui, labels), 36.0);
            ui.horizontal_wrapped(|ui| {
                for option in options() {
                    let selected = option.value == current;
                    let label = &option.label;
                    let shown =
                        widgets::option_box_sized(ui, theme, label, selected, enabled, size);
                    if shown.clicked() {
                        data[*offset] = option.value;
                    }
                }
            });
            if options().all(|o| o.value != current) {
                let text = all.iter().find(|o| o.value == current).map_or_else(
                    || value::other(other.as_deref(), current),
                    |o| o.label.clone(),
                );
                ui.label(theme.weak(format!("今の設定：{text}")));
            }
            if let Some(lock) = lock {
                ui.label(theme.weak(&lock.reason));
            }
        }
        Field::DpiLevels {
            editable,
            count_offset,
            selected_offset,
            offset,
            levels,
            range,
            fixed_count,
            fixed_selected,
        } => {
            let can_edit = *editable && !fixed_count;
            let editable = device_editable && *editable;
            ui.horizontal(|ui| {
                ui.label(theme.weak("切り替える段階の数"));
                if !can_edit {
                    // 見るだけの機種では、押せない選択肢を並べない
                    ui.label(bold(format!("{}段階", data[*count_offset]), 14.0));
                    return;
                }
                for count in 1..=*levels as u8 {
                    let selected = data[*count_offset] == count;
                    let text = format!("{count}段階");
                    if widgets::option_box(ui, theme, &text, selected, editable).clicked() {
                        edit::set_dpi_count(data, *count_offset, *selected_offset, count);
                    }
                }
            });
            let levels = value::dpi_levels(data, *count_offset, *selected_offset, *offset, *levels);
            for (i, level) in levels.iter().enumerate() {
                // 機器が値を持っていない段階は出さない
                if level.state == LevelState::Unused && level.x == 0 {
                    continue;
                }
                let selectable = editable && !fixed_selected;
                match dpi_row(ui, theme, i, level, range, editable, selectable) {
                    Some(DpiEdit::Select) => data[*selected_offset] = i as u8,
                    Some(DpiEdit::Value(dpi)) => edit::set_dpi(data, *offset, i, range, dpi),
                    None => {}
                }
            }
            if levels.iter().all(|l| l.state != LevelState::Selected) {
                ui.colored_label(theme.danger, "今使っている段階がわかりません");
            }
        }
        Field::Buttons {
            editable,
            offset,
            click_lock,
            buttons,
        } => {
            let editable = device_editable && *editable;
            let left_handed = button::is_left_handed(data, *offset);
            ui.horizontal(|ui| {
                ui.label("左利きモード（左右のボタンを入れ替える）");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::switch(ui, theme, "左利きモード", left_handed, editable).clicked()
                    {
                        let with_click = data[*click_lock] != 0;
                        button::set_left_handed(data, *offset, !left_handed, with_click);
                    }
                    ui.label(theme.weak(edit::on_off(left_handed)));
                });
            });
            for (i, b) in buttons.iter().enumerate() {
                ui.push_id(i, |ui| {
                    row_frame(theme, false).show(ui, |ui| {
                        let assignable =
                            editable && button::is_assignable(data, *offset, i, b.role);
                        let role = button::role(data, *offset, i);
                        ui.horizontal(|ui| {
                            ui.label(theme.weak(&b.name));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if b.click {
                                    let unlocked = data[*click_lock] != 0;
                                    let click = &mut data[button::click_at(*offset, i)];
                                    if editable && unlocked {
                                        click_input(ui, click, b.gx);
                                    } else {
                                        ui.label(theme.weak(value::click(*click)));
                                    }
                                }
                                if assignable {
                                    if let Some(role) = role_input(ui, role) {
                                        button::set_role(data, *offset, i, role);
                                    }
                                } else {
                                    ui.label(bold(value::role_name(role), 14.0));
                                }
                            });
                        });
                        if assignable && let Some(role) = role_detail(ui, theme, role) {
                            button::set_role(data, *offset, i, role);
                        }
                    });
                });
            }
        }
        Field::Keys {
            editable,
            limits,
            keys,
        } => {
            let editable = device_editable && *editable;
            let limits = limits.map(|at| Limits::read(data, at));
            keys_view::show(ui, theme, keys, data, selected_keys, editable, limits);
        }
    }
}

/// 分類がある候補では、開く分類を選ばせる。最初は、今の値がある分類を開く。
fn choice_group<'a>(
    ui: &mut Ui,
    theme: &Theme,
    setting: &Setting,
    options: &'a [definition::Choice],
    current: u8,
) -> Option<&'a str> {
    let mut groups: Vec<&str> = options.iter().filter_map(|o| o.group.as_deref()).collect();
    groups.dedup();
    let first = groups.first()?;
    let id = ui.scope_id().with(("group", &setting.label));
    let opened: Option<String> = ui.data(|d| d.get_temp(id));
    let now = options.iter().find(|o| o.value == current);
    let now = now.and_then(|o| o.group.as_deref()).unwrap_or(first);
    let opened = opened.and_then(|name| groups.iter().find(|g| **g == name).copied());
    let mut group = opened.unwrap_or(now);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 16.0;
        for name in groups {
            if widgets::tab(ui, theme, name, name == group).clicked() {
                group = name;
                ui.data_mut(|d| d.insert_temp(id, name.to_owned()));
            }
        }
    });
    Some(group)
}

/// 色相、鮮やかさ、明るさを、色の帯と数字で変える。
fn color_input(
    ui: &mut Ui,
    theme: &Theme,
    label: &str,
    data: &mut [u8],
    offset: usize,
    format: Format,
    enabled: bool,
) {
    let range = offset..offset + format.size();
    // 黒や白のデータからは色相がわからなくなるので、画面で選んだ数字を覚えておく
    let id = ui.scope_id().with(("color", label));
    let old = ui
        .data(|d| d.get_temp::<(Vec<u8>, Hsv)>(id))
        .filter(|(bytes, _)| *bytes == data[range.clone()])
        .map_or_else(|| format.read(data, offset), |(_, hsv)| hsv);
    let (mut hue, mut saturation, mut brightness) = old;
    let (h, s) = (f32::from(hue), f32::from(saturation) / 100.0);
    let mut row = |label: &str,
                   value: &mut u16,
                   min: u16,
                   max: u16,
                   unit: &str,
                   color: &dyn Fn(f32) -> egui::Color32| {
        ui.horizontal(|ui| {
            ui.add_sized([44.0, 26.0], egui::Label::new(theme.weak(label)));
            let width = ui.available_width() - 76.0;
            let position = f32::from(*value) / f32::from(max);
            if let Some(to) =
                widgets::color_bar(ui, theme, label, position.min(1.0), enabled, width, color)
            {
                *value = ((to * f32::from(max)).round() as u16).max(min);
            }
            let number = egui::DragValue::new(value)
                .range(min..=max)
                .clamp_existing_to_range(false)
                .suffix(unit)
                .speed(0.5)
                .update_while_editing(false);
            ui.add_enabled_ui(enabled, |ui| ui.add_sized([68.0, 26.0], number));
        });
    };
    row("色", &mut hue, 0, format.hue_max(), "度", &|t| {
        widgets::hsv(t * 360.0, 1.0, 1.0)
    });
    let mut wide = [u16::from(saturation), u16::from(brightness)];
    let min = format.saturation_min();
    row("鮮やかさ", &mut wide[0], min.into(), 100, "%", &|t| {
        widgets::hsv(h, t, 1.0)
    });
    if format.has_brightness() {
        row("明るさ", &mut wide[1], 0, 100, "%", &|t| {
            widgets::hsv(h, s, t)
        });
    }
    // 触っていない項目は、選べない値が入っていてもそのままにする
    if wide != [u16::from(saturation), u16::from(brightness)] {
        [saturation, brightness] = wide.map(|v| v.min(100) as u8);
    }
    if (hue, saturation, brightness) != old {
        // GameSirでは消えている間は0と読めるが、公式ソフトで選べるのは1から
        let new = (hue, saturation.max(min), brightness);
        format.write(data, offset, new);
        ui.data_mut(|d| d.insert_temp(id, (data[range].to_vec(), new)));
    }
}

/// 始まりと終わりを、数字と、つまみのついた横棒で変える。
fn range_input(
    ui: &mut Ui,
    theme: &Theme,
    setting: &Setting,
    range: &definition::Range,
    data: &mut [u8],
    device_editable: bool,
) {
    const NUMBER: f32 = 64.0;
    let editable = device_editable && range.editable;
    let size = egui::vec2(ui.available_width(), 32.0);
    let (row, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let number_size = egui::vec2(NUMBER, row.height());
    let right = egui::pos2(row.right() - NUMBER, row.top());
    for (which, offset, corner) in [
        (edit::End::Start, range.start, row.min),
        (edit::End::End, range.end, right),
    ] {
        let mut value = data[offset];
        let input = egui::DragValue::new(&mut value)
            .range(0..=100)
            .suffix("%")
            .speed(0.2)
            .update_while_editing(false);
        let place = egui::Rect::from_min_size(corner, number_size);
        let response = ui.add_enabled_ui(editable, |ui| ui.put(place, input));
        if response.inner.changed() {
            edit::set_range(data, range, which, value);
        }
    }
    let bar = row.shrink2(egui::vec2(NUMBER + 8.0, 0.0));
    let id = ui.scope_id().with(&setting.label);
    let grab = f32::INFINITY;
    pad_view::range_bar(
        ui,
        theme,
        id,
        bar,
        &mut Some(data),
        range,
        editable,
        None,
        grab,
    );
}

enum DpiEdit {
    Select,
    Value(u16),
}

/// DPIの1段階分。使っている段階は枠と色で目立たせる。
fn dpi_row(
    ui: &mut Ui,
    theme: &Theme,
    index: usize,
    level: &value::DpiLevel,
    range: &DpiRange,
    editable: bool,
    selectable: bool,
) -> Option<DpiEdit> {
    let mut result = None;
    row_frame(theme, level.state == LevelState::Selected).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(theme.weak(format!("DPI {}", index + 1)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                match level.state {
                    LevelState::Selected => {
                        ui.label(bold("使用中", 12.0).color(theme.accent));
                    }
                    LevelState::Available if selectable => {
                        if widgets::plain_button(ui, theme, "これを使う", true).clicked() {
                            result = Some(DpiEdit::Select);
                        }
                    }
                    LevelState::Available => {}
                    LevelState::Unused => {
                        ui.label(theme.weak("切り替えに使わない"));
                    }
                }
                match level.y {
                    Some(y) => {
                        ui.label(bold(format!("横 {} / 縦 {y}", level.x), 14.0));
                    }
                    None if editable => {
                        let mut dpi = level.x;
                        let step = range.step(dpi);
                        let input = dpi_input(&mut dpi, range.min..=range.max(), step);
                        if ui.add(input).changed() && dpi != level.x {
                            result = Some(DpiEdit::Value(dpi));
                        }
                    }
                    None => {
                        ui.label(bold(level.x.to_string(), 14.0));
                    }
                }
            });
        });
    });
    result
}

/// ボタンの役割を一覧から選ぶ。選ばれたら新しい役割を返す。
fn role_input(ui: &mut Ui, role: button::Role) -> Option<button::Role> {
    let mut result = None;
    egui::ComboBox::from_id_salt("role")
        .selected_text(bold(value::role_name(role), 14.0))
        .width(150.0)
        .height(520.0)
        .show_ui(ui, |ui| {
            for fixed in button::FIXED_ROLES {
                let name = value::role_name(fixed);
                if ui.selectable_label(role == fixed, name).clicked() {
                    result = Some(fixed);
                }
            }
            let is_key = button::as_key(role).is_some();
            if ui.selectable_label(is_key, "キーボードのキー").clicked() && !is_key {
                result = Some(button::key_role(0, 0x04));
            }
            let is_dpi = button::as_dpi(role).is_some();
            if ui.selectable_label(is_dpi, "DPIを固定").clicked() && !is_dpi {
                result = Some(button::dpi_role(800));
            }
        });
    result
}

/// キーやDPIの固定を選んだときの、細かい内容を選ぶ。
fn role_detail(ui: &mut Ui, theme: &Theme, role: button::Role) -> Option<button::Role> {
    let new = if let Some((mut modifiers, mut code)) = button::as_key(role) {
        ui.horizontal_wrapped(|ui| {
            ui.label(theme.weak("一緒に押すキー"));
            for (bit, name) in ["Ctrl", "Shift", "Alt", "Win"].into_iter().enumerate() {
                let mut on = modifiers & (1 << bit) != 0;
                if ui.checkbox(&mut on, name).changed() {
                    modifiers ^= 1 << bit;
                }
            }
            ui.label(theme.weak("キー"));
            egui::ComboBox::from_id_salt("key")
                .selected_text(value::key_name(code))
                .height(420.0)
                .show_ui(ui, |ui| {
                    for key in button::keys() {
                        ui.selectable_value(&mut code, key, value::key_name(key));
                    }
                });
        });
        button::key_role(modifiers, code)
    } else if let Some(mut dpi) = button::as_dpi(role) {
        ui.horizontal(|ui| {
            ui.label(theme.weak("固定するDPI"));
            let step = button::dpi_step(dpi);
            ui.add(dpi_input(&mut dpi, 10..=30_000, step));
        });
        button::dpi_role(dpi)
    } else {
        return None;
    };
    (new != role).then_some(new)
}

fn dpi_input(
    dpi: &mut u16,
    range: std::ops::RangeInclusive<u16>,
    step: u16,
) -> egui::DragValue<'_> {
    egui::DragValue::new(dpi)
        .range(range)
        // 見ただけで値が変わらないようにする
        .clamp_existing_to_range(false)
        .speed(step.max(5))
        // 打ち込んでいる途中の数字は反映しない
        .update_while_editing(false)
}

/// フィルターの強さと、GXの方式を選ぶ。
fn click_input(ui: &mut Ui, click: &mut u8, gx: bool) {
    let is_filter = *click <= button::FILTER_MAX;
    if is_filter {
        ui.add(
            egui::DragValue::new(click)
                .range(0..=button::FILTER_MAX)
                .speed(0.1)
                .update_while_editing(false),
        );
    }
    if !gx {
        ui.label("フィルター");
        return;
    }
    let text = if is_filter {
        "フィルター".to_owned()
    } else {
        value::click(*click)
    };
    egui::ComboBox::from_id_salt("click")
        .selected_text(text)
        .show_ui(ui, |ui| {
            if ui.selectable_label(is_filter, "フィルター").clicked() && !is_filter {
                *click = button::FILTER_DEFAULT;
            }
            for value in [button::GX_SPEED, button::GX_SAFE] {
                ui.selectable_value(click, value, value::click(value));
            }
        });
}

fn row_frame(theme: &Theme, selected: bool) -> Frame {
    let (fill, stroke) = if selected {
        (theme.accent_soft, theme.accent)
    } else {
        (theme.background, theme.background)
    };
    Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(12, 8))
}

fn device_info(ui: &mut Ui, theme: &Theme, device: &hid::Device) {
    widgets::card(ui, theme, "本体情報", |ui| {
        let maker = if device.manufacturer.is_empty() {
            "不明"
        } else {
            &device.manufacturer
        };
        for (name, text) in [
            ("製品名", device.display_name().to_owned()),
            ("メーカー", maker.to_owned()),
            (
                "ID",
                format!(
                    "VID {:04X} / PID {:04X}",
                    device.vendor_id, device.product_id
                ),
            ),
            ("機器のバージョン番号", device.release_text()),
            ("機能", device.kinds().join("、")),
        ] {
            ui.horizontal_wrapped(|ui| {
                ui.label(theme.weak(format!("{name}：")));
                ui.label(text);
            });
        }
    });
    ui.add_space(8.0);
    widgets::card(ui, theme, "PCとの通信口（窓口）", |ui| {
        for endpoint in &device.endpoints {
            ui.label(format!(
                "窓口 {}：{}（種類コード {:04X}:{:04X}）",
                endpoint.interface_number,
                endpoint.kind(),
                endpoint.usage_page,
                endpoint.usage,
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key_input::Event;
    use crate::keyboard::{self, Param};
    use crate::op1;
    use eframe::App as _;

    const OP1: DeviceId = (0x3367, 0x1978);
    const PULSAR: DeviceId = (0x3710, 0x2402);
    const V12M: DeviceId = (0x395A, 0x000A);
    const DONGLE: DeviceId = (0x3554, 0xF5F7);
    const LAMZU: DeviceId = (0x37B0, 0x0010);
    const STORIA: DeviceId = (0x0416, 0x7372);
    /// 実機がなく、公開資料だけで足した機種。画面の作りが違うものを1つずつ
    const NEW: [(&str, DeviceId); 23] = [
        ("razer-mouse", (0x1532, 0x00C1)),
        ("razer-keyboard", (0x1532, 0x02A6)),
        ("logitech-mouse", (0x046D, 0xC54D)),
        ("lamzu-maya-x", (0x373E, 0x001E)),
        ("pulsar-mouse", (0x3710, 0x5406)),
        ("pulsar-xs1", (0x3710, 0x5403)),
        ("atk-mouse", (0x373B, 0x11D9)),
        ("wooting", (0x31E3, 0x1322)),
        ("atk-keyboard", (0x373B, 0x109C)),
        ("mad68", (0x373B, 0x105C)),
        ("steelseries", (0x1038, 0x1628)),
        ("keychron", (0x3434, 0x0B10)),
        ("razer-no-levels", (0x1532, 0x0084)),
        ("razer-profile", (0x1532, 0x02A7)),
        ("logitech-g600", (0x046D, 0xC24A)),
        ("asus-two", (0x0B05, 0x1845)),
        ("asus-four", (0x0B05, 0x1A94)),
        ("hyperx-haste", (0x0951, 0x1727)),
        ("hyperx-haste-2", (0x03F0, 0x0F98)),
        ("hyperx-haste-2s", (0x03F0, 0x0BB8)),
        ("corsair-mouse", (0x1B1C, 0x1BDC)),
        ("corsair-keyboard", (0x1B1C, 0x1BB3)),
        ("glorious", (0x258A, 0x0036)),
    ];

    fn device(id: DeviceId, product: &str) -> hid::Device {
        hid::Device {
            vendor_id: id.0,
            product_id: id.1,
            release: 0x0107,
            manufacturer: String::new(),
            product: product.to_owned(),
            endpoints: vec![hid::Endpoint {
                interface_number: 0,
                usage_page: 0x01,
                usage: 0x02,
            }],
        }
    }

    struct Screen {
        ctx: egui::Context,
        app: App,
        time: f64,
        /// 閉じるボタンが押されたことにするか
        close: bool,
        /// アプリがウィンドウに出した指示
        commands: Vec<egui::ViewportCommand>,
    }

    impl Screen {
        fn new(devices: Vec<hid::Device>) -> Self {
            let ctx = egui::Context::default();
            let mut app = App::empty(&ctx);
            app.set_devices(devices);
            Self {
                ctx,
                app,
                time: 0.0,
                close: false,
                commands: Vec::new(),
            }
        }

        /// 1コマ描画し、画面に出た文字とその位置を返す。
        fn draw(&mut self, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
            self.time += 0.1;
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1160.0, 1600.0),
                )),
                time: Some(self.time),
                events,
                ..Default::default()
            };
            if self.close {
                let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
                window.events.push(egui::ViewportEvent::Close);
            }
            let mut frame = eframe::Frame::_new_kittest();
            let mut output = self.ctx.run_ui(input, |ui| self.app.ui(ui, &mut frame));
            let window = output.viewport_output.get(&egui::ViewportId::ROOT);
            let is_close = |c: &&egui::ViewportCommand| {
                use egui::ViewportCommand::{CancelClose, Close};
                matches!(c, Close | CancelClose)
            };
            let commands = window.iter().flat_map(|w| &w.commands).filter(is_close);
            self.commands.extend(commands.cloned());
            // 実際には描画しないので、文字の画像データは捨てる
            output.textures_delta.clear();
            let mut texts = Vec::new();
            for clipped in &output.shapes {
                collect_texts(&clipped.shape, &mut texts);
            }
            texts
        }

        fn texts(&mut self) -> Vec<String> {
            self.draw(vec![]);
            self.draw(vec![])
                .into_iter()
                .map(|(text, _)| text)
                .collect()
        }

        fn click(&mut self, label: &str) {
            let texts = self.draw(vec![]);
            self.click_at(texts.iter().find(|(text, _)| text == label).expect(label).1);
        }

        fn click_last(&mut self, label: &str) {
            self.draw(vec![]);
            let texts = self.draw(vec![]);
            self.click_at(
                texts
                    .iter()
                    .rfind(|(text, _)| text == label)
                    .expect(label)
                    .1,
            );
        }

        fn click_at(&mut self, pos: egui::Pos2) {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::default(),
            };
            self.draw(vec![egui::Event::PointerMoved(pos), button(true)]);
            self.draw(vec![button(false)]);
        }
    }

    fn collect_texts(shape: &egui::Shape, texts: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(t) => {
                texts.push((
                    t.galley.text().to_owned(),
                    t.visual_bounding_rect().center(),
                ));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect_texts(s, texts)),
            _ => {}
        }
    }

    fn has(texts: &[String], text: &str) -> bool {
        texts.iter().any(|t| t == text)
    }

    #[test]
    fn supported_device_comes_first() {
        let mut screen = Screen::new(vec![device((1, 1), "Other"), device(OP1, "OP1")]);
        let texts = screen.texts();
        assert_eq!(screen.app.selected, Some(OP1));
        assert!(has(&texts, "設定を読み取る前に"));
        assert!(
            screen.app.reading.is_none(),
            "ボタンを押すまで機器に命令を送らないこと"
        );
    }

    #[test]
    fn tabs_show_values_from_definition() {
        let mut screen = Screen::new(vec![device(OP1, "OP1")]);
        screen.app.settings.insert(OP1, Ok(op1::sample()));
        let texts = screen.texts();
        assert_eq!(texts.iter().filter(|t| *t == "使用中").count(), 1);
        assert!(
            has(&texts, "800") && has(&texts, "横 400 / 縦 1600"),
            "{texts:?}"
        );

        screen.click("パフォーマンス");
        let texts = screen.texts();
        assert!(has(&texts, "8000 Hz") && has(&texts, "0.8 mm"), "{texts:?}");

        screen.click("ボタン");
        let texts = screen.texts();
        assert!(
            has(&texts, "GX Speed") && has(&texts, "Ctrl+C"),
            "{texts:?}"
        );
    }

    #[test]
    fn choices_are_kept_until_applied() {
        let mut screen = Screen::new(vec![device(OP1, "OP1")]);
        screen.app.settings.insert(OP1, Ok(op1::sample()));
        assert!(!has(&screen.texts(), "適用"));

        // 「これを使う」の1つ目は、DPI 2の行
        screen.click("これを使う");
        screen.click("パフォーマンス");
        screen.click("1000 Hz");
        let texts = screen.texts();
        assert!(
            has(&texts, "変更 2件（まだマウスには送っていません）"),
            "{texts:?}"
        );
        let draft = &screen.app.drafts[&OP1];
        assert_eq!((draft[29], draft[21]), (1, 8));
        assert_eq!(screen.app.settings[&OP1], Ok(op1::sample()));

        screen.click("元に戻す");
        assert!(screen.app.drafts.is_empty());
        assert!(screen.app.writing.is_none());
    }

    #[test]
    fn writing_needs_permission() {
        let mut screen = Screen::new(vec![device(OP1, "OP1")]);
        // 実機には送らない
        screen.app.demo = true;
        screen.app.settings.insert(OP1, Ok(op1::sample()));
        screen.click("パフォーマンス");
        screen.click("1000 Hz");

        screen.click("適用");
        let texts = screen.texts();
        assert!(has(&texts, "8000 Hz → 1000 Hz"), "{texts:?}");
        assert!(screen.app.writing.is_none(), "許可の前に書き込まないこと");
        screen.click("やめる");
        assert!(!has(&screen.texts(), "書き込む"));
        assert!(screen.app.writing.is_none());

        screen.click("適用");
        screen.click("書き込む");
        for _ in 0..100 {
            screen.draw(vec![]);
            if screen.app.writing.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let texts = screen.texts();
        assert!(
            has(&texts, "マウスに保存しました（読み直して確認済み）"),
            "{texts:?}"
        );
        assert_eq!(screen.app.settings[&OP1].as_ref().unwrap()[21], 8);
    }

    #[test]
    fn switches_can_be_clicked() {
        let mut screen = Screen::new(vec![device(OP1, "OP1")]);
        screen.app.settings.insert(OP1, Ok(op1::sample()));
        screen.click("パフォーマンス");
        // 最初の「オフ」は、Motion Syncの行
        screen.click("オフ");
        assert_eq!(screen.app.drafts[&OP1][28], 1);
        screen.click("オン");
        assert!(screen.app.drafts.is_empty());
    }

    #[test]
    fn button_role_can_be_selected() {
        let mut screen = Screen::new(vec![device(OP1, "OP1")]);
        let mut data = op1::sample();
        data.truncate(1040);
        screen.app.settings.insert(OP1, Ok(data));
        screen.click("ボタン");
        // 絵の中の文字ではなく、一覧の方を押す
        screen.click_last("Ctrl+C");
        screen.click_last("中クリック");
        let texts = screen.texts();
        assert!(
            has(&texts, "変更 1件（まだマウスには送っていません）"),
            "{texts:?}"
        );
        assert_eq!(
            button::role(&screen.app.drafts[&OP1], 71, 4),
            [0, 4, 0, 0, 0, 0]
        );
    }

    #[test]
    fn unverified_release_is_read_only() {
        let mut other = device(OP1, "OP1");
        other.release = 0x0108;
        let mut screen = Screen::new(vec![other]);
        screen.app.settings.insert(OP1, Ok(op1::sample()));
        assert!(!has(&screen.texts(), "これを使う"));
        screen.click("パフォーマンス");
        screen.click("1000 Hz");
        assert!(screen.app.drafts.is_empty());
    }

    #[test]
    fn write_error_hides_old_values() {
        let mut screen = Screen::new(vec![device(OP1, "OP1")]);
        screen.app.settings.insert(OP1, Ok(op1::sample()));
        let (sender, receiver) = mpsc::channel();
        sender.send(Err("返事なし".to_owned())).unwrap();
        screen.app.writing = Some((OP1, Task(receiver)));
        let texts = screen.texts();
        assert!(
            has(&texts, "返事なし") && has(&texts, "設定を読み取る"),
            "{texts:?}"
        );
        assert!(!has(&texts, "使用中"));
    }

    /// 書き込みに失敗したら、説明を残したまま、今の値を自動で読み直すこと
    #[test]
    fn settings_are_read_again_after_write_error() {
        let mut screen = with_sample(OP1, 0x0107);
        screen.app.automatic = true;
        screen.app.marks = hid::connected_marks();
        let (sender, receiver) = mpsc::channel();
        sender.send(Err("違っていました".to_owned())).unwrap();
        screen.app.writing = Some((OP1, Task(receiver)));
        for _ in 0..200 {
            screen.draw(vec![]);
            if screen.app.settings.contains_key(&OP1) && screen.app.reading.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let texts = screen.texts();
        assert!(has(&texts, "違っていました"), "{texts:?}");
        assert!(has(&texts, "使用中"), "今の値が出ること");
        assert!(!has(&texts, "保存しました"));
    }

    #[test]
    fn unsupported_device_cannot_be_read() {
        let mut screen = Screen::new(vec![device(OP1, "OP1"), device((1, 1), "Other")]);
        screen.click("Other");
        let texts = screen.texts();
        assert_eq!(screen.app.selected, Some((1, 1)));
        assert!(has(&texts, "VID 0001 / PID 0001"), "{texts:?}");
        assert!(!has(&texts, "設定を読み取る"));
    }

    #[test]
    fn unplugged_device_loses_old_values() {
        let mut screen = Screen::new(vec![device(OP1, "OP1"), device((1, 1), "Other")]);
        screen.app.settings.insert(OP1, Ok(op1::sample()));
        screen.app.set_devices(vec![device((1, 1), "Other")]);
        assert!(screen.app.settings.is_empty());
        assert_eq!(screen.app.selected, Some((1, 1)));
    }

    #[test]
    fn read_error_is_shown() {
        let mut screen = Screen::new(vec![device(OP1, "OP1")]);
        screen.app.settings.insert(OP1, Err("返事なし".to_owned()));
        assert!(has(&screen.texts(), "返事なし"));
    }

    /// 見本データを読み取った状態にする。
    fn with_sample(id: DeviceId, release: u16) -> Screen {
        let mut device = device(id, "");
        device.release = release;
        let mut screen = Screen::new(vec![]);
        for definition in &mut screen.app.definitions {
            Arc::get_mut(definition).unwrap().hidden = false;
        }
        screen.app.connected = vec![device.clone()];
        screen.app.awake.insert(id);
        screen.app.set_devices(vec![device]);
        // 実機には送らない
        screen.app.demo = true;
        let sample = protocol::sample(screen.app.definition(id).unwrap());
        screen.app.settings.insert(id, Ok(sample));
        screen
    }

    #[test]
    fn rapid_trigger_can_be_set_for_selected_keys() {
        let mut screen = with_sample(PULSAR, 1);
        assert!(has(&screen.texts(), "半/全"));
        screen.click("WASDを選ぶ");
        assert!(has(&screen.texts(), "4個のキーを選択中"));
        // もう一度押すと外れる
        screen.click("W");
        assert!(has(&screen.texts(), "3個のキーを選択中"));
        assert!(screen.app.drafts.is_empty(), "選ぶだけでは変わらないこと");

        screen.click_last("ラピッドトリガー");
        let draft = &screen.app.drafts[&PULSAR];
        let rapid = (0..keyboard::KEYS)
            .filter(|k| keyboard::get(draft, Param::Mode, *k) == keyboard::RAPID)
            .count();
        assert_eq!(rapid, 3);
        assert!(has(&screen.texts(), "押すときの距離"));

        screen.click("適用");
        let texts = screen.texts();
        assert!(
            has(&texts, "この内容をキーボードに書き込みますか？")
                && has(&texts, "反応のしかた（A、S、D）")
                && has(&texts, "決まった深さで反応 → ラピッドトリガー"),
            "{texts:?}"
        );
        assert!(screen.app.writing.is_none(), "許可の前に書き込まないこと");
    }

    fn keys_of(definition: &Definition) -> &[definition::Key] {
        let mut settings = definition.settings();
        settings
            .find_map(|s| match &s.field {
                Field::Keys { keys, .. } => Some(keys.as_slice()),
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn keyboard_light_can_be_changed() {
        let mut screen = with_sample(PULSAR, 1);
        screen.click("ライト");
        let texts = screen.texts();
        for text in ["単色", "ライトの色", "Caps Lockの色", "プロファイル3の色"] {
            assert!(has(&texts, text), "{text} {texts:?}");
        }
        assert!(screen.app.drafts.is_empty(), "見ただけでは変わらないこと");

        // 分類を開くだけでは変わらない
        screen.click("虹");
        assert!(has(&screen.texts(), "今の設定：単色"));
        assert!(screen.app.drafts.is_empty());
        screen.click("うずまき");
        let light = |screen: &Screen, i| screen.app.drafts[&PULSAR][keyboard::LIGHT + i];
        assert_eq!(light(&screen, 1), 19);
        // 色を選べない効果では、色の項目が消える
        assert!(!has(&screen.texts(), "ライトの色"));

        screen.click("キーボードのライト");
        let button = position(&mut screen, "キーボードのライト");
        let texts = screen.draw(vec![]);
        let on = texts
            .iter()
            .find(|(t, p)| t == "オン" && (p.y - button.y).abs() < 20.0);
        let on = on.unwrap().1;
        screen.click_at(on);
        assert_eq!(light(&screen, 5), 0);

        screen.click("適用");
        let texts = screen.texts();
        for text in ["単色 → うずまき", "オン → オフ"] {
            assert!(has(&texts, text), "{text} {texts:?}");
        }
        assert!(screen.app.writing.is_none(), "許可の前に書き込まないこと");
    }

    /// 変えた色が画面から消える効果を選んだら、色の変更は取り消すこと
    #[test]
    fn hidden_light_color_is_not_written() {
        let mut screen = with_sample(PULSAR, 1);
        screen.app.tab = 1;
        let mut draft = protocol::sample(screen.app.definition(PULSAR).unwrap());
        draft[keyboard::LIGHT + 3] = 9;
        screen.app.drafts.insert(PULSAR, draft);
        screen.click("虹");
        screen.click("風車");
        let definition = screen.app.definition(PULSAR).unwrap().clone();
        let changes = screen.app.changes(PULSAR, Some(&definition)).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].to, "風車");
    }

    #[test]
    fn pressed_keys_are_marked_in_key_test() {
        let mut screen = with_sample(PULSAR, 1);
        // 設定を読み取れていなくても使える
        screen.app.settings.clear();
        screen.click("入力テスト");
        assert!(has(&screen.texts(), "反応したキー 0 / 90"));

        // 押したキーで、画面のボタンが動かないこと
        let mut input = egui::RawInput {
            events: vec![
                egui::Event::Text("a".to_owned()),
                egui::Event::PointerMoved(egui::Pos2::ZERO),
                egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..Default::default()
        };
        let ctx = screen.ctx.clone();
        let mut filtered = input.clone();
        screen.app.raw_input_hook(&ctx, &mut filtered);
        assert_eq!(filtered.events.len(), 1);

        let (_, test) = screen.app.key_test.as_mut().unwrap();
        let at = Instant::now();
        for (scan, down, wait) in [(0x1E, true, 0), (0x1E, false, 25), (0xE048, true, 30)] {
            let at = at + Duration::from_millis(wait);
            test.apply(Event { scan, down, at });
        }
        let texts = screen.texts();
        assert!(has(&texts, "反応したキー 2 / 90"), "{texts:?}");
        assert!(has(&texts, "25.0 ms"));
        screen.click("最初からやり直す");
        assert!(has(&screen.texts(), "反応したキー 0 / 90"));

        // 画面を離れたら止まる
        screen.click("ライト");
        screen.texts();
        assert!(screen.app.key_test.is_none());
        screen.app.raw_input_hook(&ctx, &mut input);
        assert_eq!(input.events.len(), 3);
    }

    #[test]
    fn looking_at_new_devices_changes_nothing() {
        for (id, release) in [(PULSAR, 1), (V12M, 0x000A), (DONGLE, 0x0216)] {
            let mut screen = with_sample(id, release);
            if id == PULSAR {
                screen.click("全部選ぶ");
            }
            for tab in 0..4 {
                screen.app.tab = tab;
                screen.texts();
            }
            assert!(screen.app.drafts.is_empty(), "{id:04X?}");
        }
    }

    /// 公開資料だけで足した機種は、どのタブも表示でき、見ただけでは何も変わらないこと。
    /// 実機で未確認か、見るだけかが、必ず画面に出ること
    #[test]
    fn documented_devices_are_marked() {
        let read_only = ["wooting", "steelseries", "keychron", "logitech-g600"];
        let read_only = [&read_only[..], &["corsair-mouse", "corsair-keyboard"]].concat();
        for (name, id) in NEW {
            let mut screen = with_sample(id, 1);
            let tabs = screen.app.definition(id).unwrap().tabs.len();
            for tab in 0..tabs {
                screen.app.tab = tab;
                let texts = screen.texts();
                let locked = read_only.contains(&name);
                assert_eq!(has(&texts, "今は見るだけです"), locked, "{name}");
                assert_eq!(has(&texts, UNCHECKED), !locked, "{name}");
                assert!(!locked || !has(&texts, "これを使う"), "{name}");
                for problem in ["読み取れません", "わかりません", "名前がわからない"]
                {
                    assert!(!has(&texts, problem), "{name} {texts:?}");
                }
            }
            assert!(screen.app.drafts.is_empty());
        }
    }

    /// 連射などを選んだときだけ、画面と書き込み前の確認の両方に注意が出ること
    #[test]
    fn rules_are_shown_for_automatic_keys() {
        let mut turbo = pad_keys::pad(36, &[1]);
        turbo[pad_keys::TURBO] = 12;
        let mut held = pad_keys::pad(36, &[1]);
        held[pad_keys::TOGGLE] = 1;
        for (key, warned) in [
            (turbo, true),
            (held, true),
            (pad_keys::pad(36, &[1, 4]), true),
            (pad_keys::pad(36, &[1]), false),
        ] {
            let mut screen = with_sample(PAD, 0x0100);
            let mut draft = protocol::sample(screen.app.definition(PAD).unwrap());
            pad_keys::set(&mut draft, 37, 17, key);
            screen.app.drafts.insert(PAD, draft);
            screen.app.part = Some(Part::L4);
            let count = |texts: &[String]| texts.iter().filter(|t| t.contains("注意：")).count();
            assert_eq!(count(&screen.texts()), usize::from(warned), "{key:?}");
            screen.click("適用");
            let texts = screen.texts();
            assert!(
                has(&texts, "この内容をコントローラーに書き込みますか？"),
                "{texts:?}"
            );
            assert_eq!(count(&texts), 2 * usize::from(warned), "{key:?}");
        }
    }

    /// 確かめたものと違うバージョンなら、書き込みを止めておく。
    #[test]
    fn other_releases_are_read_only() {
        let mut screen = with_sample(V12M, 0x000B);
        let texts = screen.texts();
        assert!(has(&texts, "今は見るだけです"), "{texts:?}");
        assert!(!has(&texts, "これを使う"));
    }

    const AGREE: &str = "読みました。自分の判断で使います";
    const UNCHECKED: &str = "実機ではまだ確認していない機種です";

    #[test]
    fn new_firmware_is_announced() {
        let found = |newer| {
            let (current, latest) = ("1.07".to_owned(), "1.10".to_owned());
            Ok(Check {
                current,
                latest,
                newer,
            })
        };
        let title = "新しいファームウェアが出ています";
        let mut screen = with_sample(OP1, 0x0107);
        assert!(!has(&screen.texts(), title));
        // 調べられなかったときや、最新のときは、知らせない
        for result in [Err("読めませんでした".to_owned()), found(false)] {
            screen.app.latest.insert(OP1, result);
            assert!(!has(&screen.texts(), title));
        }
        screen.app.latest.insert(OP1, found(true));
        assert!(has(&screen.texts(), title));
        screen.click("更新の案内を見る");
        let texts = screen.texts();
        assert!(has(&texts, "公式の最新の番号：1.10") && has(&texts, title));
        assert!(has(
            &texts,
            "https://endgamegear.com/pages/op1-8k-v2-downloads"
        ));

        // 調べる設定は、選べる機種だけに出す
        let choice = "新しいファームウェアが出たら知らせる";
        assert!(has(&texts, choice) && !screen.app.look_for_updates);
        screen.click(choice);
        assert!(screen.app.look_for_updates && screen.app.latest.is_empty());
        let mut screen = with_sample(PULSAR, 1);
        screen.click("更新");
        assert!(!has(&screen.texts(), choice));
    }

    /// お知らせは、その場で止められて、次に起動したときも止まったままになること。
    #[test]
    fn firmware_notice_can_be_turned_off() {
        let folder = backup::tests::empty_folder("notice");
        let title = "新しいファームウェアが出ています";
        let check = || Check {
            current: "1.07".to_owned(),
            latest: "1.10".to_owned(),
            newer: true,
        };
        let mut screen = with_sample(OP1, 0x0107);
        screen.app.backup_folder = Some(folder.join("backups"));
        screen.app.look_for_updates = true;
        screen.app.latest.insert(OP1, Ok(check()));
        screen.click("今後は知らせない");
        assert!(!has(&screen.texts(), title));
        assert!(!latest::is_enabled(&folder));

        // 調べている途中で止めたときも、あとから出てこない
        let (sender, receiver) = mpsc::channel();
        screen.app.looking = Some((OP1, Task(receiver)));
        sender.send(Ok(check())).unwrap();
        assert!(!has(&screen.texts(), title));
        assert!(screen.app.looking.is_none());

        // 「更新」のタブで、また出せる
        screen.click("更新");
        screen.click("新しいファームウェアが出たら知らせる");
        assert!(screen.app.look_for_updates && latest::is_enabled(&folder));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// 書き込みの途中では閉じず、終わってから閉じる。失敗したら、説明を見せるために閉じない。
    #[test]
    fn closing_waits_for_writing() {
        use egui::ViewportCommand::{CancelClose, Close};
        for (result, closes) in [
            (Some(Ok(op1::sample())), true),
            (Some(Err("失敗".to_owned())), false),
            (None, false),
        ] {
            let mut screen = with_sample(OP1, 0x0107);
            screen.close = true;
            screen.texts();
            assert!(screen.commands.is_empty(), "ふだんは、そのまま閉じる");

            let (sender, receiver) = mpsc::channel();
            screen.app.writing = Some((OP1, Task(receiver)));
            screen.texts();
            assert!(screen.commands.contains(&CancelClose));
            screen.close = false;
            screen.commands.clear();
            screen.texts();
            assert!(screen.commands.is_empty());

            match result {
                Some(result) => sender.send(result).unwrap(),
                None => drop(sender),
            }
            screen.texts();
            assert_eq!(screen.commands.contains(&Close), closes);
            if !closes {
                assert!(has(&screen.texts(), "書き込みは完了していません"));
            }
        }
    }

    /// 何も書き込んでいないときに、もっと前の設定へ戻すボタンを出さない。
    #[test]
    fn nothing_to_restore_when_nothing_was_written() {
        let folder = backup::tests::empty_folder("not-written");
        let mut screen = with_sample(OP1, 0x0107);
        let definition = screen.app.definition(OP1).unwrap().clone();
        backup::save(&folder, &definition, 0x0107, &op1::sample()).unwrap();
        screen.app.backup_folder = Some(folder.clone());
        let restore = "書き込む前の設定に戻す";
        for (message, shown) in [
            (link::not_written("空きがありません".to_owned()), false),
            (link::unsure("返事がありません".to_owned()), true),
        ] {
            screen.app.written.insert(OP1, Err(message));
            assert_eq!(has(&screen.texts(), restore), shown);
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// 設定を読めた機種だけを、1回だけ調べる。テストではネットにつながない。
    #[test]
    fn firmware_is_not_checked_when_turned_off() {
        let mut screen = with_sample(OP1, 0x0107);
        let ctx = screen.ctx.clone();
        screen.app.look_for_firmware(&ctx);
        assert!(screen.app.looking.is_none());
        screen.app.look_for_updates = true;
        let found = Err("読めませんでした".to_owned());
        screen.app.latest.insert(OP1, found);
        screen.app.look_for_firmware(&ctx);
        assert!(screen.app.looking.is_none());
        screen.app.latest.clear();
        screen.app.settings.clear();
        screen.app.look_for_firmware(&ctx);
        assert!(screen.app.looking.is_none());
    }

    #[test]
    fn official_pages_are_shown() {
        let part = |texts: &[String], text: &str| texts.iter().any(|t| t.contains(text));
        let mut screen = with_sample(OP1, 0x0107);
        assert!(!part(&screen.texts(), "https://"));
        screen.click("更新");
        let texts = screen.texts();
        assert!(has(&texts, "今のバージョン番号：1.07"));
        assert!(has(
            &texts,
            "https://endgamegear.com/pages/op1-8k-v2-downloads"
        ));
        assert!(!has(&texts, "必要な公式ソフト"));

        // 必要な公式ソフトがないときは、入手先を出す
        let mut screen = with_sample(PAD, 0x0100);
        let missing = "部品が見つかりません".to_owned();
        screen.app.settings.insert(PAD, Err(missing));
        assert!(part(&screen.texts(), "gamesir-connect-software"));
        // 補助プログラムのない配布版では、入れても使えないので勧めない
        let unsupported = gamesir::NO_HELPER.to_owned();
        screen.app.settings.insert(PAD, Err(unsupported));
        let texts = screen.texts();
        assert!(part(&texts, "対応していません") && !part(&texts, "https://"));
        screen.click("更新");
        assert!(!part(&screen.texts(), "gamesir-connect-software"));
    }

    #[test]
    fn trial_devices_need_agreement() {
        for id in [LAMZU, DONGLE] {
            let mut screen = with_sample(id, 0x0216);
            screen.app.backup_folder = Some(backup::tests::empty_folder("agreement"));
            assert!(has(&screen.texts(), UNCHECKED));
            screen.click("これを使う");
            screen.click("適用");
            assert!(has(&screen.texts(), AGREE));
            // 同意する前は、押しても何も起きない
            screen.click("書き込む");
            assert_eq!(screen.app.confirming, Some(id));
            assert!(screen.app.writing.is_none() && screen.app.written.is_empty());
            screen.click(AGREE);
            assert!(screen.app.agreed);
            screen.click("やめる");
            assert!(!screen.app.agreed, "同意は、毎回取り直すこと");

            // 変更が多いと、同意しても書き込めない
            let definition = screen.app.definition(id).unwrap().clone();
            let old = protocol::sample(&definition);
            let mut new = old.clone();
            for setting in definition.settings() {
                if let Field::DpiLevels { offset, range, .. } = &setting.field {
                    for level in 0..4 {
                        edit::set_dpi(&mut new, *offset, level, range, 5000);
                    }
                }
            }
            screen.app.drafts.insert(id, new);
            screen.click("適用");
            screen.click(AGREE);
            screen.click("書き込む");
            assert_eq!(screen.app.confirming, Some(id));
            assert!(screen.app.writing.is_none());
        }
    }

    /// オンボードメモリーがオンのまま変えると断られるので、一緒にオフを選び、確認画面で見せること
    #[test]
    fn onboard_memory_is_turned_off_with_other_changes() {
        let id = (0x046D, 0xC54D);
        let mut screen = with_sample(id, 1);
        let old = protocol::sample(screen.app.definition(id).unwrap());
        let values = |screen: &Screen| {
            let data = screen.app.drafts.get(&id).unwrap_or(&old);
            (value::word(data, 44), value::word(data, 42))
        };
        assert_eq!(values(&screen), (1, 1000));
        screen.click("パフォーマンス");
        screen.click("500 Hz");
        assert_eq!(values(&screen), (2, 500));
        screen.click("適用");
        let texts = screen.texts();
        assert!(has(&texts, "オン → オフ") && has(&texts, "1000 Hz → 500 Hz"));
        let found = |text: &str| texts.iter().any(|t| t.contains(text));
        assert!(found("オフの間は、本体に保存した") && !found("ほかの設定は変わりません"));
        screen.click("やめる");

        // 元の値に戻すと、切り替えもなくなる
        screen.click("1000 Hz");
        assert!(!screen.app.drafts.contains_key(&id));
        // オンを選び直すと、変更のほうをやめる
        screen.click("500 Hz");
        screen.click("オン");
        assert!(!screen.app.drafts.contains_key(&id));
        // 切り替えだけでもよい
        screen.click("オフ");
        assert_eq!(values(&screen), (2, 1000));
    }

    /// このPCで一度成功した機種では、毎回の同意を求めないこと
    #[test]
    fn agreement_is_asked_only_until_the_first_success() {
        let folder = backup::tests::empty_folder("first-try");
        let mut screen = with_sample(LAMZU, 1);
        // 「書き込む」を押しても、実機とは通信しないようにする
        screen.app.demo = true;
        screen.app.backup_folder = Some(folder.clone());
        let definition = screen.app.definition(LAMZU).unwrap().clone();
        let sample = protocol::sample(&definition);
        backup::save(&folder, &definition, 1, &sample).unwrap();
        screen.click("これを使う");
        screen.click("適用");
        assert!(has(&screen.texts(), AGREE));
        screen.click("やめる");

        backup::mark_tested(&folder, &definition, 1, &sample);
        screen.app.tested.clear();
        assert!(!has(&screen.texts(), UNCHECKED));
        screen.click("適用");
        let texts = screen.texts();
        assert!(!has(&texts, AGREE) && has(&texts, "この内容をマウスに書き込みますか？"));
        assert!(texts.iter().any(|t| t.contains("自動で保存します")));
        screen.click("書き込む");
        assert!(screen.app.writing.is_some());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// 変えても残らない機種では、残ると説明しないこと
    #[test]
    fn temporary_changes_are_explained() {
        for (id, temporary) in [((0x046D, 0xC54D), true), (LAMZU, false)] {
            let mut screen = with_sample(id, 1);
            let definition = screen.app.definition(id).unwrap().clone();
            let old = protocol::sample(&definition);
            let mut new = old.clone();
            for setting in definition.settings() {
                match &setting.field {
                    Field::Value {
                        offset,
                        options,
                        same,
                        ..
                    } if !options.is_empty() => {
                        edit::set_value(&mut new, *offset, *same, options[0]);
                    }
                    Field::DpiLevels {
                        selected_offset, ..
                    } => new[*selected_offset] = 0,
                    _ => {}
                }
            }
            screen.app.drafts.insert(id, new);
            screen.click("適用");
            let texts = screen.texts();
            let found = |text: &str| texts.iter().any(|t| t.contains(text));
            assert_eq!(
                found("この変更は、マウスの電源を切ったり"),
                temporary,
                "{texts:?}"
            );
            assert_eq!(found("本体に保存され"), !temporary, "{texts:?}");
        }
    }

    /// バックアップには、日時だけでなく、どんな設定だったかも出すこと
    #[test]
    fn backups_show_what_was_different() {
        let folder = backup::tests::empty_folder("described");
        let mut screen = with_sample(LAMZU, 1);
        screen.app.demo = true;
        let definition = screen.app.definition(LAMZU).unwrap().clone();
        let now = protocol::sample(&definition);
        let mut old = now.clone();
        for setting in definition.settings() {
            if let Field::DpiLevels { offset, range, .. } = &setting.field {
                for level in 0..4 {
                    edit::set_dpi(&mut old, *offset, level, range, 5000);
                }
            }
        }
        old[1] = 3;
        for data in [&old, &now] {
            backup::save(&folder, &definition, 1, data).unwrap();
        }
        screen.app.backup_folder = Some(folder.clone());
        screen.click("本体情報");
        let texts = screen.texts();
        assert!(has(&texts, "今の設定と同じです"), "{texts:?}");
        let count = texts.iter().filter(|t| *t == "この設定に戻す").count();
        assert_eq!(count, 1, "同じ設定には、戻すボタンを出さないこと");
        let shown = texts.iter().filter(|t| t.contains("（今は ")).count();
        assert_eq!(shown, SHOWN_DIFFERENCES);
        assert!(has(&texts, "ほか2件を見る"), "{texts:?}");

        // 設定が変わったら、説明も変わる
        screen.app.settings.insert(LAMZU, Ok(old));
        assert!(screen.texts().iter().any(|t| t.contains("（今は ")));
        // 読み取れていないときは、違いがわからないと伝える
        screen.app.settings.remove(&LAMZU);
        let texts = screen.texts();
        assert!(!texts.iter().any(|t| t.contains("（今は ")));
        assert!(!has(&texts, "今の設定と同じです"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// 書き込みに失敗したら、書く前の設定に戻す確認画面を出せること
    #[test]
    fn failed_write_can_be_restored() {
        let mut screen = with_sample(LAMZU, 1);
        let folder = backup::tests::empty_folder("restore");
        let definition = screen.app.definition(LAMZU).unwrap().clone();
        let old = protocol::sample(&definition);
        backup::save(&folder, &definition, 1, &old).unwrap();
        screen.app.backup_folder = Some(folder);
        // 途中で失敗して、使用中の段階だけが変わっていた
        let mut now = old.clone();
        now[1] = 3;
        screen.app.settings.insert(LAMZU, Ok(now));
        let failed = Err("返事がありませんでした".to_owned());
        screen.app.written.insert(LAMZU, failed);
        assert!(has(&screen.texts(), "書き込みは完了していません"));
        // 案内どおりに挿し直しても、戻すボタンが残ること
        let (devices, now) = (
            screen.app.connected.clone(),
            screen.app.settings[&LAMZU].clone(),
        );
        screen.app.set_devices(Vec::new());
        screen.app.set_devices(devices);
        screen.app.settings.insert(LAMZU, now);
        screen.app.awake.insert(LAMZU);
        screen.app.update_list();
        screen.click("書き込む前の設定に戻す");
        assert_eq!(screen.app.drafts.get(&LAMZU), Some(&old));
        let texts = screen.texts();
        assert!(has(&texts, "DPI 4（3200） → DPI 2（800）"), "{texts:?}");
        assert!(has(&texts, AGREE));
        assert!(screen.app.writing.is_none(), "許可の前に書き込まないこと");
    }

    /// LAMZUとSTORIAの項目が正しく出て、見ただけでは何も変わらないこと
    #[test]
    fn lamzu_and_storia_are_shown() {
        for release in [0, 1, 0x0100, 0xFFFF] {
            let mut screen = with_sample(LAMZU, release);
            let texts = screen.texts();
            assert!(has(&texts, UNCHECKED), "{texts:?}");
            assert!(has(&texts, "使用中") && has(&texts, "これを使う"));
            assert!(!has(&texts, "DPI 5"));
            screen.click("パフォーマンス");
            let texts = screen.texts();
            assert!(has(&texts, "8000 Hz") && has(&texts, "4000 Hz"));
            assert!(has(&texts, "3950") && has(&texts, "プロファイル1"));

            let mut storia = with_sample(STORIA, release);
            assert!(has(&storia.texts(), UNCHECKED));
            storia.click("WASDを選ぶ");
            let texts = storia.texts();
            let part = |text: &str| texts.iter().any(|t| t.contains(text));
            assert!(part("0.50") && part("0.30") && part("0.20"), "{texts:?}");
            // この機種にない項目
            assert!(!part("底打ち保護") && !part("Continuous"));
            storia.click("パフォーマンス");
            assert!(has(&storia.texts(), "8000 Hz"));
            assert!(screen.app.drafts.is_empty() && storia.app.drafts.is_empty());
        }
    }

    #[test]
    fn scyrox_settings_can_be_selected_once_confirmed() {
        for (id, release) in [(V12M, 0x000A), (DONGLE, 0x0216)] {
            let mut screen = with_sample(id, release);
            for definition in &mut screen.app.definitions {
                let definition = Arc::get_mut(definition).unwrap();
                if let Some(connection) = &mut definition.connection {
                    connection.writable_releases = vec![release];
                }
            }
            screen.click("これを使う");
            screen.click("パフォーマンス");
            screen.click("8000 Hz");
            let texts = screen.texts();
            assert!(
                has(&texts, "変更 2件（まだマウスには送っていません）"),
                "{texts:?}"
            );
            screen.click("適用");
            assert!(has(&screen.texts(), "1000 Hz → 8000 Hz"));
        }
    }

    const PAD: DeviceId = (0x3537, 0x1098);

    #[test]
    fn gamepad_settings_need_permission() {
        let mut screen = with_sample(PAD, 0x0100);
        screen.click("ライト・電源");
        let texts = screen.texts();
        assert!(has(&texts, "15%") && !has(&texts, "充電中"), "{texts:?}");
        screen.click("20分");
        screen.click("トリガー");
        // 1つ目の「オフ」は左トリガー
        screen.click("オフ");
        screen.click("適用");
        let texts = screen.texts();
        assert!(has(&texts, "10分 → 20分"), "{texts:?}");
        assert!(has(&texts, "左トリガーのヘアトリガー"), "{texts:?}");
        assert!(has(&texts, "アダプティブ → オフ"), "{texts:?}");
        assert!(screen.app.writing.is_none(), "許可の前に書き込まないこと");

        // 確かめていないバージョンでは変えられない
        let mut screen = with_sample(PAD, 0x0101);
        assert!(has(&screen.texts(), "今は見るだけです"));
        screen.click("トリガー");
        screen.click("オフ");
        assert!(screen.app.drafts.is_empty());
    }

    /// 押したまま動かして離す。
    fn drag(screen: &mut Screen, from: egui::Pos2, to: egui::Pos2) {
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        screen.draw(vec![egui::Event::PointerMoved(from)]);
        screen.draw(vec![button(from, true)]);
        for i in 1..=4 {
            let pos = from + (to - from) * (i as f32 / 4.0);
            screen.draw(vec![egui::Event::PointerMoved(pos)]);
        }
        screen.draw(vec![button(to, false)]);
        screen.draw(vec![]);
    }

    fn position(screen: &mut Screen, label: &str) -> egui::Pos2 {
        screen.draw(vec![]);
        let texts = screen.draw(vec![]);
        texts.iter().find(|(t, _)| t == label).expect(label).1
    }

    #[test]
    fn gamepad_picture_selects_and_drags() {
        let mut screen = with_sample(PAD, 0x0100);
        screen.app.tab = 1;
        // 絵を押しただけでは、選ぶだけで値は変わらない
        screen.click_last("振動");
        assert_eq!((screen.app.tab, screen.app.part), (3, Some(Part::Grips)));
        screen.click("LT");
        assert_eq!(
            (screen.app.tab, screen.app.part),
            (1, Some(Part::LeftTrigger))
        );
        assert!(screen.app.drafts.is_empty());

        // 左トリガーの横棒。名前の下にあり、左右の端から8点内側が0%と100%。
        let title = position(&mut screen, "左トリガー（LT）");
        let left = title.x - 100.0;
        let y = title.y + 28.0;
        // 名前の幅から、横棒の左端を求め直す
        let start = egui::pos2(left.max(244.0) + 8.0 + 184.0 * 0.05, y);
        drag(&mut screen, start, start + egui::vec2(184.0 * 0.15, 0.0));
        let draft = &screen.app.drafts[&PAD];
        assert!((19..=21).contains(&draft[5]), "{}", draft[5]);
        assert_eq!(draft[6], 95);
        assert_eq!(
            draft[7..],
            protocol::sample(screen.app.definition(PAD).unwrap())[7..]
        );

        // カードの横棒は、離れた場所を押しても近いつまみが来る
        screen.app.drafts.clear();
        screen.app.tab = 1;
        let label = position(&mut screen, "左トリガーのデッドゾーン");
        let number = position(&mut screen, "95");
        assert!(number.y > label.y);
        let middle = egui::pos2(465.0, number.y);
        drag(
            &mut screen,
            middle - egui::vec2(40.0, 0.0),
            middle - egui::vec2(40.0, 0.0),
        );
        let draft = &screen.app.drafts[&PAD];
        assert!(
            (30..45).contains(&draft[5]) && draft[6] == 95,
            "{:?}",
            &draft[4..7]
        );

        // 右スティックの円を内側に動かす。カーブの点（75%）は追い越さない。
        let title = position(&mut screen, "右スティック");
        let center = egui::pos2(1136.0 - 100.0, title.y + 100.0);
        drag(
            &mut screen,
            center - egui::vec2(77.0, 0.0),
            center - egui::vec2(20.0, 0.0),
        );
        assert_eq!(screen.app.drafts[&PAD][23], 76);
        assert_eq!(screen.app.part, Some(Part::RightStick));
        assert!(screen.app.writing.is_none());
    }

    #[test]
    fn curve_strength_appears_only_for_curves() {
        let mut screen = with_sample(PAD, 0x0100);
        screen.click("スティック");
        assert!(!has(&screen.texts(), "左スティックのカーブの強さ"));
        screen.click("凹凸");
        assert!(has(&screen.texts(), "左スティックのカーブの強さ"));
        screen.click("直線");
        assert!(screen.app.drafts.is_empty());
    }

    fn finish(app: &mut App, id: DeviceId, result: Result<Vec<u8>, String>) {
        let (sender, receiver) = mpsc::channel();
        sender.send(result).unwrap();
        app.checking = Some((id, Task(receiver)));
        app.receive_results();
    }

    /// 受信機だけが刺さっている機器は、本体とつながるまで一覧に出さない。
    #[test]
    fn receiver_without_mouse_is_not_listed() {
        let mut screen = Screen::new(vec![device(DONGLE, "8K Dongle"), device(V12M, "V12M")]);
        assert!(screen.app.devices.is_empty() && screen.app.selected.is_none());

        finish(&mut screen.app, V12M, Err(link::NOT_CONNECTED.to_owned()));
        assert!(screen.app.devices.is_empty() && screen.app.settings.is_empty());
        assert!(!screen.app.is_unread(V12M), "すぐには聞き直さないこと");
        // 片方の受信機に本体がなくても、もう片方にはすぐ聞く
        assert!(screen.app.is_unread(DONGLE), "ほかの受信機を待たせないこと");
        screen.app.retries.clear();
        assert!(screen.app.is_unread(V12M) && screen.app.is_unread(DONGLE));

        let sample = protocol::sample(screen.app.definition(V12M).unwrap());
        finish(&mut screen.app, V12M, Ok(sample));
        assert_eq!(screen.app.devices.len(), 1);
        assert_eq!(screen.app.selected, Some(V12M));

        // 読み直したときに電源が切れていたら、また隠す
        finish(&mut screen.app, V12M, Err(link::NOT_CONNECTED.to_owned()));
        assert!(screen.app.devices.is_empty() && screen.app.selected.is_none());
        // 抜いたあとに届いた結果は使わない
        screen.app.set_devices(vec![]);
        finish(&mut screen.app, V12M, Ok(vec![]));
        assert!(screen.app.settings.is_empty());
    }

    #[test]
    fn button_can_be_mapped() {
        let mut screen = with_sample(PAD, 0x0100);
        let texts = screen.texts();
        assert!(has(&texts, "L4") && has(&texts, "未設定"), "{texts:?}");
        assert_eq!(screen.app.part, Some(Part::L4));
        assert!(screen.app.drafts.is_empty(), "見ただけでは変わらないこと");
        let key = |screen: &Screen, i| pad_keys::get(&screen.app.drafts[&PAD], 37, i);

        // 下の一覧から選ぶ
        screen.click_last("X");
        assert_eq!(key(&screen, 17), pad_keys::pad(36, &[3]));
        screen.click_last("撮影");
        assert_eq!(key(&screen, 17), pad_keys::pad(36, &[45]));
        screen.click("マウス");
        assert_eq!(
            key(&screen, 17),
            pad_keys::pad(36, &[45]),
            "ページを開くだけ"
        );
        screen.click("戻る");
        assert_eq!(key(&screen, 17), pad_keys::mouse(0, 8));

        // 別のボタンを選ぶと、そのボタンのページになる
        screen.click("RB");
        assert_eq!(screen.app.part, Some(Part::RightBumper));
        screen.click("無効");
        assert_eq!(key(&screen, 7), pad_keys::pad(7, &[255]));

        screen.click("適用");
        let texts = screen.texts();
        for text in [
            "L4の割り当て",
            "未設定 → 戻る",
            "RBの割り当て",
            "元のまま → 無効",
        ] {
            assert!(has(&texts, text), "{text} {texts:?}");
        }
        assert!(screen.app.writing.is_none(), "許可の前に書き込まないこと");
        screen.click("やめる");
        screen.click("元の役割に戻す");
        assert_eq!(key(&screen, 7), pad_keys::pad(7, &[]));
    }

    #[test]
    fn every_pad_tab_can_be_opened_without_changes() {
        let mut screen = with_sample(PAD, 0x0100);
        for tab in 0..5 {
            screen.app.tab = tab;
            screen.texts();
            assert!(screen.app.drafts.is_empty(), "{tab}");
        }
        // ホームボタンを押すと、ライトのタブが開く
        screen.app.tab = 0;
        let menu = position(&mut screen, "ライト・電源");
        screen.click_at(menu);
        assert!(has(&screen.texts(), "ホームボタンのライト"));
        assert!(has(&screen.texts(), "自動でのオン・オフ"));
    }

    /// 画面を開かずに、見た目を画像で確かめる。
    #[test]
    #[ignore = "見た目を確かめるときだけ使う"]
    fn save_pictures() {
        let folder = std::env::var("PICTURES").expect("保存先");
        let new = NEW
            .iter()
            .flat_map(|(name, id)| [0, 1].map(|tab| (format!("{name}-{tab}"), *id, 1, tab)));
        let old = [
            ("pad-mapping", PAD, 0x0100, 0),
            ("pad-trigger", PAD, 0x0100, 1),
            ("pad-stick", PAD, 0x0100, 2),
            ("pad-vibration", PAD, 0x0100, 3),
            ("pad-light", PAD, 0x0100, 4),
            ("mouse", OP1, 0x0107, 0),
            ("keyboard-keys", PULSAR, 1, 0),
            ("keyboard-light", PULSAR, 1, 1),
            ("keyboard-test", PULSAR, 1, 2),
            ("lamzu", LAMZU, 1, 0),
            ("lamzu-rate", LAMZU, 1, 1),
            ("trial-confirm", LAMZU, 1, 0),
            ("backups", OP1, 0x0107, 0),
            ("storia", STORIA, 1, 0),
            ("storia-rate", STORIA, 1, 1),
            ("mouse-update", OP1, 0x0107, 99),
            ("mouse-new", OP1, 0x0107, 0),
            ("mouse-new-update", OP1, 0x0107, 99),
            ("pad-update", PAD, 0x0100, 99),
            ("pad-error", PAD, 0x0100, 0),
        ];
        let old = old.map(|(name, id, release, tab)| (name.to_owned(), id, release, tab));
        for (name, id, release, tab) in old.into_iter().chain(new) {
            // 名前を書いたときは、その絵だけを作る
            if std::env::var("PICTURE").is_ok_and(|only| only != name) {
                continue;
            }
            let mut screen = with_sample(id, release);
            let count = screen.app.definition(id).unwrap().tabs.len();
            if tab >= count && tab != 99 {
                continue;
            }
            let tab = if tab == 99 { count + 1 } else { tab };
            if name.starts_with("mouse-new") {
                let (current, latest) = ("1.07".to_owned(), "1.10".to_owned());
                let check = Check {
                    current,
                    latest,
                    newer: true,
                };
                screen.app.latest.insert(id, Ok(check));
                screen.app.look_for_updates = true;
            }
            if name == "pad-error" {
                let missing = "公式ソフト「GameSir Connect」1.14.5の部品が見つかりません";
                screen.app.settings.insert(id, Err(missing.to_owned()));
            }
            screen.app.tab = tab;
            screen.app.part = [
                Part::L4,
                Part::LeftTrigger,
                Part::RightStick,
                Part::Grips,
                Part::Home,
            ]
            .get(tab)
            .copied();
            if tab == 0 && id == PAD {
                let mut draft = protocol::sample(screen.app.definition(PAD).unwrap());
                let mut fast = pad_keys::pad(36, &[1, 4]);
                fast[pad_keys::TURBO] = 12;
                pad_keys::set(&mut draft, 37, 17, fast);
                pad_keys::set(&mut draft, 37, 18, pad_keys::keyboard(1, 6));
                screen.app.drafts.insert(PAD, draft);
            }
            if name == "keyboard-test" {
                let definition = screen.app.definition(PULSAR).unwrap().clone();
                screen.app.key_test = Some((PULSAR, KeyTest::silent()));
                let (_, test) = screen.app.key_test.as_mut().unwrap();
                let start = Instant::now();
                // 絵にない長い名前が並んでも、行が崩れないことを見る
                for (scan, wait) in [(0x54, 90), (0x55, 91), (0x56, 92), (0x59, 93)] {
                    for (down, wait) in [(true, 0), (false, wait)] {
                        let at = start + Duration::from_millis(wait);
                        test.apply(Event { scan, down, at });
                    }
                }
                for (i, key) in keys_of(&definition).iter().take(4).enumerate() {
                    let Some(scan) = key.scan else { continue };
                    for down in [true, false] {
                        let wait = if down { 0 } else { 40 + i as u64 };
                        let at = start + Duration::from_millis(wait);
                        if down || i % 20 != 1 {
                            test.apply(Event { scan, down, at });
                        }
                    }
                }
            }
            if name == "backups" {
                // 見本の設定を少しずつ変えて、保存してあったことにする
                let folder = backup::tests::empty_folder("picture");
                let definition = screen.app.definition(id).unwrap().clone();
                let now = protocol::sample(&definition);
                let mut old = now.clone();
                old[21] = if now[21] == 4 { 1 } else { 4 };
                let mut oldest = old.clone();
                for setting in definition.settings() {
                    if let Field::DpiLevels { offset, range, .. } = &setting.field {
                        for level in 0..4 {
                            edit::set_dpi(&mut oldest, *offset, level, range, 5000);
                        }
                    }
                }
                for data in [&oldest, &old, &now] {
                    backup::save(&folder, &definition, 0x0107, data).unwrap();
                }
                screen.app.backup_folder = Some(folder);
                screen.click("本体情報");
            }
            if name == "trial-confirm" {
                screen.click("これを使う");
                screen.click("適用");
            }
            if name == "storia" {
                screen.click("WASDを選ぶ");
            }
            let path = format!("{folder}/{name}.bmp");
            let app = &mut screen.app;
            let mut frame = eframe::Frame::_new_kittest();
            let size = egui::vec2(1160.0, 980.0);
            crate::snapshot::save(&path, size, |ui| app.ui(ui, &mut frame));
        }
    }

    #[test]
    fn selected_device_is_read_once_automatically() {
        let mut screen = with_sample(OP1, 0x0107);
        screen.app.settings.clear();
        screen.app.automatic = true;
        screen.app.marks = hid::connected_marks();
        screen.draw(vec![]);
        assert!(screen.app.reading.is_some());
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(5));
            screen.draw(vec![]);
            if screen.app.settings.contains_key(&OP1) {
                break;
            }
        }
        assert!(matches!(screen.app.settings.get(&OP1), Some(Ok(_))));
        assert!(screen.app.reading.is_none() && screen.app.drafts.is_empty());

        // 失敗したら、繰り返さずに説明を出したままにする
        screen.app.settings.insert(OP1, Err("返事なし".to_owned()));
        assert!(has(&screen.texts(), "返事なし"));
        assert!(screen.app.reading.is_none());
        // 書き込みの失敗の説明は、自動で読み直しても消さない
        screen.app.settings.clear();
        screen
            .app
            .written
            .insert(OP1, Err("書き込み失敗".to_owned()));
        assert!(has(&screen.texts(), "書き込み失敗"));
    }

    #[test]
    fn nothing_happens_while_another_window_is_used() {
        let mut screen = with_sample(OP1, 0x0107);
        screen.app.settings.clear();
        screen.app.automatic = true;
        screen.app.started = true;
        let input = egui::RawInput {
            focused: false,
            ..Default::default()
        };
        let mut frame = eframe::Frame::_new_kittest();
        let mut output = screen.ctx.run_ui(input, |ui| screen.app.ui(ui, &mut frame));
        output.textures_delta.clear();
        assert!(screen.app.reading.is_none() && screen.app.scanning.is_none());
    }

    #[test]
    fn gamepad_comes_back_when_power_is_turned_on() {
        let (on, off) = ((0x3537, 0x1098), (0x3537, 0x2106));
        let mut screen = Screen::new(vec![device(OP1, "OP1"), device(on, "")]);
        screen.click("Nova 2 Lite");
        assert_eq!(screen.app.selected, Some(on));
        // 電源が切れると、一覧から消える
        screen
            .app
            .set_devices(vec![device(OP1, "OP1"), device(off, "")]);
        assert_eq!(screen.app.devices.len(), 1);
        assert_eq!(screen.app.selected, Some(OP1));
        screen
            .app
            .set_devices(vec![device(OP1, "OP1"), device(on, "")]);
        assert_eq!(screen.app.selected, Some(on));
    }

    /// 画面を開かずに、起動したときの動きを実機で確かめる。設定は変えない。
    #[test]
    #[ignore = "接続中の実機が必要"]
    fn start_with_real_devices() {
        let ctx = egui::Context::default();
        let start = Instant::now();
        let mut app = App::new(&ctx, false);
        let mut frame = eframe::Frame::_new_kittest();
        while !app.started && start.elapsed() < Duration::from_secs(30) {
            let input = egui::RawInput {
                focused: false,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.ui(ui, &mut frame));
            output.textures_delta.clear();
            std::thread::sleep(Duration::from_millis(10));
        }
        println!("{:?}で終わり", start.elapsed());
        for device in &app.devices {
            let name = app
                .definition(device.id())
                .map_or(device.display_name(), |d| &d.name);
            let read = app.settings.get(&device.id()).map(Result::is_ok);
            println!("一覧：{name}（読み取り {read:?}）");
        }
        assert!(app.started && app.drafts.is_empty() && app.writing.is_none());
    }

    /// 起動したら、前面にならなくても、つながっている機器を全部1回だけ読み取る。
    #[test]
    fn everything_is_read_once_at_startup() {
        let mut screen = Screen::new(vec![device(OP1, "OP1"), device(PULSAR, "")]);
        screen.app.demo = true;
        screen.app.automatic = true;
        let mut frame = eframe::Frame::_new_kittest();
        for _ in 0..200 {
            let input = egui::RawInput {
                focused: false,
                ..Default::default()
            };
            let mut output = screen.ctx.run_ui(input, |ui| screen.app.ui(ui, &mut frame));
            output.textures_delta.clear();
            if screen.app.started {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(screen.app.started);
        assert_eq!(screen.app.settings.len(), 2);
        assert!(screen.app.settings.values().all(Result::is_ok));
        assert!(screen.app.drafts.is_empty());
    }

    #[test]
    fn choices_fit_in_one_line() {
        let mut screen = with_sample(PAD, 0x0100);
        for (tab, first, last) in [(4, "1分", "20分"), (3, "25%", "100%")] {
            screen.app.tab = tab;
            screen.draw(vec![]);
            let texts = screen.draw(vec![]);
            let y = |label: &str| texts.iter().find(|(t, _)| t == label).unwrap().1.y;
            assert!((y(first) - y(last)).abs() < 2.0);
        }
    }

    #[test]
    fn unsupported_items_are_hidden() {
        let mut screen = with_sample(V12M, 0x000A);
        screen.app.tab = 1;
        assert!(has(&screen.texts(), "リップルコントロール"));
        if let Some(Ok(data)) = screen.app.settings.get_mut(&V12M) {
            data[crate::scyrox::RIPPLE_SUPPORTED] = 0;
        }
        assert!(!has(&screen.texts(), "リップルコントロール"));
    }

    #[test]
    fn devices_without_known_commands_explain_why() {
        let mut screen = Screen::new(vec![device((0x2972, 0x0062), "")]);
        let texts = screen.texts();
        assert!(has(&texts, "設定を変えられない理由"), "{texts:?}");
        assert!(!has(&texts, "設定を読み取る"));
    }
}
