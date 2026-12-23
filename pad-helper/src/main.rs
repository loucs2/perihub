//! GameSirの公式ソフトに入っている部品（DLL）を通して、コントローラーの設定を読み書きする補助プログラム。
//!
//! 使い方:
//!   perihub-pad <DLLの場所>                        読み取るだけ
//!   perihub-pad <DLLの場所> <今の値> <新しい値>    設定を変える（値の並びは `change::Values`）
//!
//! 更新、初期化、ペアリングの関数は、ここに書かない。
//! 結果は「項目名 16進数」の形で1行ずつ出し、最後に「done」を出す。
//! 途中でうまくいかなければ「error 理由」を出して終わる。
//! 書き込みの直前には「writing」を出す。これがなければ、何も書き込んでいない。

mod change;
#[allow(dead_code, reason = "本体のアプリだけが使うものもある")]
mod keys;

use std::ffi::{CString, c_char, c_int, c_void};
use std::os::windows::ffi::OsStrExt;
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use change::{Pad, Raw, Record, Values};

/// 全体の制限時間。部品の中で止まってしまっても、必ず終わるようにする。
const TIME_LIMIT: Duration = Duration::from_secs(12);
/// コントローラーが見つかるまで待つ時間
const CONNECT_WAIT: Duration = Duration::from_secs(5);
/// 公式ソフトと同じ待ち時間（接続の知らせ→確認、確認→読み取り）
const SETTLE: Duration = Duration::from_millis(50);
const BEFORE_READ: Duration = Duration::from_millis(200);
/// 書き込んでから読み直すまでの時間
const AFTER_WRITE: Duration = Duration::from_millis(500);

const VENDOR: u16 = 0x3537;
const PRODUCT: u16 = 0x1098;
/// 書き込みの手順を確かめた、受信機の内部バージョン（公式ソフトの表示では2700）
const WRITABLE_FIRMWARE: [u8; 2] = [0x27, 0x00];

const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 8;
const SEM_QUIET: u32 = 0x0001 | 0x0002 | 0x8000;

type Handle = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(path: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(module: Handle, name: *const c_char) -> *mut c_void;
    fn SetErrorMode(mode: u32) -> u32;
}

#[repr(C)]
struct Attributes {
    size: u32,
    name: *const u16,
    vendors: [u16; 16],
    products: [u16; 16],
    on_update: extern "C" fn(Handle, u32, c_int, Handle),
    on_change: extern "C" fn(Handle, c_int, c_int, Handle),
    on_state: *const c_void,
    context: Handle,
}

struct Device(Handle);
// 部品が作った番地を、知らせを受けたスレッドから本体へ渡すだけ。
unsafe impl Send for Device {}

static FOUND: Mutex<Option<Sender<Device>>> = Mutex::new(None);

extern "C" fn on_update(_: Handle, _: u32, _: c_int, _: Handle) {}

/// この部品では、機器の番地はいつも0（公式ソフトの記録でも同じ）。
extern "C" fn on_change(device: Handle, status: c_int, _id: c_int, _: Handle) {
    if status == 1
        && let Ok(found) = FOUND.lock()
        && let Some(sender) = found.as_ref()
    {
        let _ = sender.send(Device(device));
    }
}

struct Library(Handle);

impl Library {
    fn open(path: &std::ffi::OsStr) -> Result<Self, String> {
        let wide: Vec<u16> = path.encode_wide().chain([0]).collect();
        let module = unsafe {
            SetErrorMode(SEM_QUIET);
            LoadLibraryExW(wide.as_ptr(), null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH)
        };
        if module.is_null() {
            return Err(format!("library {}", std::io::Error::last_os_error()));
        }
        Ok(Self(module))
    }

    /// `F` は、公式ソフトの使い方で確かめた関数の形にすること。
    fn get<F: Copy>(&self, name: &str) -> Result<F, String> {
        assert_eq!(size_of::<F>(), size_of::<*mut c_void>());
        let text = CString::new(name).map_err(|e| e.to_string())?;
        let address = unsafe { GetProcAddress(self.0, text.as_ptr()) };
        if address.is_null() {
            return Err(format!("missing {name}"));
        }
        Ok(unsafe { std::mem::transmute_copy(&address) })
    }
}

/// 読み取り結果を受け取る場所。公式の構造体はどれもこれより小さい。
type Buffer = [u8; 256];
type Get = unsafe extern "C" fn(Handle, *mut Buffer) -> c_int;
type GetOne = unsafe extern "C" fn(Handle, u8, *mut Buffer) -> c_int;
type GetTwo = unsafe extern "C" fn(Handle, u8, u8, *mut Buffer) -> c_int;

type Set = unsafe extern "C" fn(Handle, *const Buffer) -> c_int;
type Create = unsafe extern "C" fn(*const Attributes, *mut Handle) -> c_int;
type HardwareId = unsafe extern "C" fn(Handle, *mut u16, *mut u16) -> c_int;

/// 公式ソフトと同じく、読めなかったときだけ読み直す。
fn read<const N: usize>(name: &str, get: impl Fn(*mut Buffer) -> c_int) -> Result<[u8; N], String> {
    let mut status = 0;
    for _ in 0..3 {
        let mut buffer: Buffer = [0; 256];
        status = get(&mut buffer);
        if status == 0 {
            let mut value = [0; N];
            value.copy_from_slice(&buffer[..N]);
            return Ok(value);
        }
    }
    Err(format!("{name} {status}"))
}

fn show(name: &str, value: &[u8]) {
    let hex: String = value.iter().map(|b| format!("{b:02x}")).collect();
    println!("{name} {hex}");
}

struct Functions {
    params: Get,
    vibration: Get,
    trigger: GetOne,
    stick: GetTwo,
    light: GetOne,
    mapping: GetTwo,
    macro_step: GetTwo,
    set_params: Set,
    set_vibration: Set,
    set_trigger: Set,
    set_stick: Set,
    set_light: Set,
    set_mapping: Set,
}

impl Functions {
    /// 設定を変える関数は、ここにあるものだけを使う。
    fn load(library: &Library) -> Result<Self, String> {
        Ok(Self {
            params: library.get("SAPJoyUniDevice_GetGamepadParam")?,
            vibration: library.get("SAPJoyUniDevice_GetVibrateLevel")?,
            trigger: library.get("SAPJoyUniDevice_GetTriggerParam")?,
            stick: library.get("SAPJoyUniDevice_GetStickCurveHSV")?,
            light: library.get("SAPJoyUniDevice_GetLightColorHSV")?,
            mapping: library.get("SAPJoyUniDevice_GetKeyMappingHSV")?,
            macro_step: library.get("SAPJoyUniDevice_GetMacroStep")?,
            set_params: library.get("SAPJoyUniDevice_SetGamepadParam")?,
            set_vibration: library.get("SAPJoyUniDevice_SetVibrateLevel")?,
            set_trigger: library.get("SAPJoyUniDevice_SetTriggerParam")?,
            set_stick: library.get("SAPJoyUniDevice_SetStickCurveHSV")?,
            set_light: library.get("SAPJoyUniDevice_SetLightColorHSV")?,
            set_mapping: library.get("SAPJoyUniDevice_SetKeyMappingHSV")?,
        })
    }
}

/// つながっているコントローラー
struct Connected {
    device: Handle,
    functions: Functions,
}

impl Pad for Connected {
    fn read(&mut self) -> Result<Raw, String> {
        let (d, f) = (self.device, &self.functions);
        let trigger = |side| read("trigger", |out| unsafe { (f.trigger)(d, side, out) });
        let stick = |side| read("stick", |out| unsafe { (f.stick)(d, side, 0, out) });
        let macro_step = |key| read("macro", |out| unsafe { (f.macro_step)(d, key, 0, out) });
        let mut keys = [[0; keys::RAW_SIZE]; keys::BUTTONS.len()];
        for (raw, key) in keys.iter_mut().zip(keys::BUTTONS) {
            *raw = read("key", |out| unsafe { (f.mapping)(d, 0, key, out) })?;
        }
        let [.., l4, r4] = keys::BUTTONS;
        Ok(Raw {
            params: read("params", |out| unsafe { (f.params)(d, out) })?,
            vibration: read("vibrate", |out| unsafe { (f.vibration)(d, out) })?,
            triggers: [trigger(0)?, trigger(1)?],
            sticks: [stick(0)?, stick(1)?],
            light: read("light", |out| unsafe { (f.light)(d, 0, out) })?,
            keys,
            macros: [macro_step(l4)?, macro_step(r4)?],
        })
    }

    /// 失敗しても、送り直しはしない。
    fn write(&mut self, record: &Record) -> Result<(), String> {
        let (set, value): (Set, &[u8]) = match record {
            Record::Params(v) => (self.functions.set_params, v),
            Record::Vibration(v) => (self.functions.set_vibration, v),
            Record::Trigger(v) => (self.functions.set_trigger, v),
            Record::Stick(v) => (self.functions.set_stick, v),
            Record::Light(v) => (self.functions.set_light, v),
            Record::Key(v) => (self.functions.set_mapping, v),
        };
        let mut buffer: Buffer = [0; 256];
        buffer[..value.len()].copy_from_slice(value);
        match unsafe { set(self.device, &buffer) } {
            0 => Ok(()),
            status => Err(format!("set {status}")),
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let path = args.next().ok_or("usage")?;
    let mut values = args.map(|a| a.to_str().and_then(Values::parse).ok_or("usage"));
    let change = match (values.next(), values.next(), values.next()) {
        (None, ..) => None,
        (Some(old), Some(new), None) => Some((old?, new?)),
        _ => return Err("usage".to_owned()),
    };
    let library = Library::open(&path)?;

    let create: Create = library.get("SAPJoyUni_Create")?;
    let hardware_id: HardwareId = library.get("SAPJoyUniDevice_GetHardwareID")?;
    let info: Get = library.get("SAPJoyUniDevice_GetDeviceInfo")?;
    let functions = Functions::load(&library)?;

    let (sender, receiver) = channel();
    *FOUND.lock().map_err(|e| e.to_string())? = Some(sender);

    let name: Vec<u16> = "GameSirConnect".encode_utf16().chain([0]).collect();
    let mut vendors = [0; 16];
    vendors[0] = VENDOR;
    let mut products = [0; 16];
    // 公式ソフトが渡す一覧と同じ。無線の受信機（0x1098）は部品が自分で見つける。
    products[..3].copy_from_slice(&[0x100F, 0x1141, 0x105A]);
    // 部品があとから参照しても困らないように、終わるまで残しておく。
    let attributes = Box::leak(Box::new(Attributes {
        size: size_of::<Attributes>() as u32,
        name: name.leak().as_ptr(),
        vendors,
        products,
        on_update,
        on_change,
        on_state: null(),
        context: null_mut(),
    }));
    let mut session: Handle = null_mut();
    let status = unsafe { create(attributes, &mut session) };
    if status != 0 {
        return Err(format!("create {status}"));
    }

    let device = loop {
        let Device(device) = receiver
            .recv_timeout(CONNECT_WAIT)
            .map_err(|_| "not-connected".to_string())?;
        std::thread::sleep(SETTLE);
        // 番号は、機種、メーカーの順で入る
        let (mut product, mut vendor) = (0u16, 0u16);
        let status = unsafe { hardware_id(device, &mut product, &mut vendor) };
        println!("hardware {status} {vendor:04x} {product:04x}");
        if status == 0 && (vendor, product) == (VENDOR, PRODUCT) {
            break device;
        }
    };
    std::thread::sleep(BEFORE_READ);

    let mut pad = Connected { device, functions };
    if let Some((old, new)) = change {
        let version = read::<11>("info", |out| unsafe { info(device, out) })?;
        if version[1..3] != WRITABLE_FIRMWARE {
            return Err("firmware".to_owned());
        }
        change::apply(&mut pad, old, new, || println!("writing"))?;
        std::thread::sleep(AFTER_WRITE);
    }

    let info = read::<11>("info", |out| unsafe { info(device, out) })?;
    let raw = pad.read()?;
    show("info", &info);
    show("params", &raw.params);
    show("vibrate", &raw.vibration);
    for side in 0..2 {
        show(&format!("trigger{side}"), &raw.triggers[side]);
        show(&format!("stick{side}"), &raw.sticks[side]);
        show(&format!("macro{side}"), &raw.macros[side]);
    }
    show("light", &raw.light);
    for (i, key) in raw.keys.iter().enumerate() {
        show(&format!("key{i}"), key);
    }
    Ok(())
}

fn main() {
    std::thread::spawn(|| {
        std::thread::sleep(TIME_LIMIT);
        println!("error timeout");
        std::process::exit(2);
    });
    let code = match run() {
        Ok(()) => {
            println!("done");
            0
        }
        Err(reason) => {
            println!("error {reason}");
            1
        }
    };
    std::process::exit(code);
}
