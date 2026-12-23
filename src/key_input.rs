//! キーの入力テストのために、キーボードから届いた入力を見る部分。
//!
//! Windowsの標準機能（Raw Input）で、決めた機種のキーが押されたことを知るだけで、入力は変えない。
//! 入力テストの画面を開いている間だけ動かす。ほかのアプリを使っている間に押したキーは受け取らない。

use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::Instant;

use eframe::egui;

type Handle = *mut c_void;

const WM_QUIT: u32 = 0x0012;
const WM_INPUT: u32 = 0x00FF;
/// 画面に出ない、メッセージを受け取るためだけの窓
const HWND_MESSAGE: Handle = -3isize as Handle;
const RID_INPUT: u32 = 0x1000_0003;
const RIDI_DEVICENAME: u32 = 0x2000_0007;
const RIDEV_REMOVE: u32 = 0x0001;
const RIDEV_INPUTSINK: u32 = 0x0100;
const TYPE_KEYBOARD: u32 = 1;

#[repr(C)]
struct Message {
    window: Handle,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    point: [i32; 2],
    private: u32,
}

#[repr(C)]
struct RawInputDevice {
    usage_page: u16,
    usage: u16,
    flags: u32,
    target: Handle,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Header {
    kind: u32,
    size: u32,
    device: Handle,
    wparam: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RawKeyboard {
    header: Header,
    code: u16,
    flags: u16,
    reserved: u16,
    virtual_key: u16,
    message: u32,
    extra: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExW(
        extended: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Handle,
        menu: Handle,
        instance: Handle,
        parameter: *const c_void,
    ) -> Handle;
    fn DestroyWindow(window: Handle) -> i32;
    fn GetMessageW(message: *mut Message, window: Handle, min: u32, max: u32) -> i32;
    fn DispatchMessageW(message: *const Message) -> isize;
    fn PostThreadMessageW(thread: u32, message: u32, wparam: usize, lparam: isize) -> i32;
    fn RegisterRawInputDevices(devices: *const RawInputDevice, count: u32, size: u32) -> i32;
    fn GetRawInputData(
        input: isize,
        command: u32,
        data: *mut c_void,
        size: *mut u32,
        header: u32,
    ) -> u32;
    fn GetRawInputDeviceInfoW(
        device: Handle,
        command: u32,
        data: *mut c_void,
        size: *mut u32,
    ) -> u32;
    fn GetForegroundWindow() -> Handle;
    fn GetWindowThreadProcessId(window: Handle, process: *mut u32) -> u32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentThreadId() -> u32;
}

/// キーが押された、または離された
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    /// キーの場所を表す番号（スキャンコード）。`E0`や`E1`が付くキーは上の桁に入れる。
    pub scan: u16,
    pub down: bool,
    pub at: Instant,
}

/// PrtScの、Windowsでの種類の番号と、標準のスキャンコード
const VK_SNAPSHOT: u16 = 0x2C;
const PRINT_SCREEN: u16 = 0xE037;
/// 昔のキーボードに合わせるためにWindowsが足す、実際には押していないキーの印
const VK_NONE: u16 = 0xFF;

/// 届いたデータを、キーの番号と、押したか離したかに直す。
fn decode(code: u16, flags: u16, virtual_key: u16) -> Option<(u16, bool)> {
    // PrtScは、環境によって違うスキャンコードで届く
    if virtual_key == VK_SNAPSHOT {
        return Some((PRINT_SCREEN, flags & 1 == 0));
    }
    // 同時に押しすぎたときの合図は、キーではない
    if code == 0 || code >= 0x80 {
        return None;
    }
    let prefix = match flags & 0b110 {
        0 => 0,
        0b010 => 0xE000,
        _ => 0xE100,
    };
    let scan = prefix | code;
    // PrtScなどの前に付くShiftと、Pauseの後半
    if virtual_key == VK_NONE && matches!(scan, 0xE02A | 0xE036 | 0x45) {
        return None;
    }
    Some((scan, flags & 1 == 0))
}

/// 決めた機種のキー入力を受け取る。捨てると止まる。
pub struct Listener {
    events: Receiver<Event>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    pub fn start(ctx: &egui::Context, vendor_id: u16, product_id: u16) -> Result<Self, String> {
        let (sender, events) = mpsc::channel();
        let (ready_sender, ready) = mpsc::channel();
        let ctx = ctx.clone();
        let id = format!("VID_{vendor_id:04X}&PID_{product_id:04X}");
        let thread = std::thread::spawn(move || listen(&ctx, &id, &sender, &ready_sender));
        match ready.recv() {
            Ok(Some(thread_id)) => Ok(Self {
                events,
                thread_id,
                thread: Some(thread),
            }),
            _ => Err("キーボードの入力を受け取る準備ができませんでした".to_owned()),
        }
    }

    pub fn events(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        // 次に始めるときと重ならないよう、終わるまで待つ
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn register(flags: u32, target: Handle) -> bool {
    let device = RawInputDevice {
        usage_page: 1,
        usage: 6,
        flags,
        target,
    };
    unsafe { RegisterRawInputDevices(&device, 1, size_of::<RawInputDevice>() as u32) != 0 }
}

fn listen(ctx: &egui::Context, id: &str, sender: &Sender<Event>, ready: &Sender<Option<u32>>) {
    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let none = null_mut();
    let window = unsafe {
        CreateWindowExW(
            0,
            class.as_ptr(),
            class.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            none,
            none,
            none,
        )
    };
    if window.is_null() || !register(RIDEV_INPUTSINK, window) {
        let _ = ready.send(None);
        return;
    }
    let _ = ready.send(Some(unsafe { GetCurrentThreadId() }));

    // 機器ごとに、調べたい機種かどうかを覚えておく
    let mut devices: HashMap<isize, bool> = HashMap::new();
    let mut message: Message = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut message, null_mut(), 0, 0) } > 0 {
        if message.message == WM_INPUT
            && let Some(raw) = read(message.lparam)
            && *devices
                .entry(raw.header.device as isize)
                .or_insert_with(|| device_name(raw.header.device).to_uppercase().contains(id))
            && let Some((scan, down)) = decode(raw.code, raw.flags, raw.virtual_key)
            // 離したことだけは、前面でなくても受け取る（押したままの表示を残さないため）
            && (!down || is_foreground())
        {
            let at = Instant::now();
            let _ = sender.send(Event { scan, down, at });
            ctx.request_repaint();
        }
        unsafe { DispatchMessageW(&message) };
    }
    register(RIDEV_REMOVE, null_mut());
    unsafe { DestroyWindow(window) };
}

fn read(input: isize) -> Option<RawKeyboard> {
    let mut raw: RawKeyboard = unsafe { std::mem::zeroed() };
    let mut size = size_of::<RawKeyboard>() as u32;
    let read = unsafe {
        GetRawInputData(
            input,
            RID_INPUT,
            (&raw mut raw).cast(),
            &mut size,
            size_of::<Header>() as u32,
        )
    };
    // 失敗したときは、u32の一番大きい値が返る
    (read != 0 && read != u32::MAX && raw.header.kind == TYPE_KEYBOARD).then_some(raw)
}

fn device_name(device: Handle) -> String {
    let mut name = [0u16; 512];
    let mut size = name.len() as u32;
    let length = unsafe {
        GetRawInputDeviceInfoW(device, RIDI_DEVICENAME, name.as_mut_ptr().cast(), &mut size)
    };
    let length = if length == u32::MAX { 0 } else { length };
    String::from_utf16_lossy(&name[..length as usize])
}

fn is_foreground() -> bool {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_codes_are_decoded() {
        assert_eq!(decode(0x1E, 0, 0x41), Some((0x1E, true)));
        assert_eq!(decode(0x1E, 1, 0x41), Some((0x1E, false)));
        assert_eq!(decode(0x1D, 2, 0xA3), Some((0xE01D, true)));
        assert_eq!(decode(0x1D, 4 | 1, 0x13), Some((0xE11D, false)));
        assert_eq!(decode(0xFF, 0, 0xFF), None);
        assert_eq!(decode(0, 0, 0), None);
        for (code, flags) in [(0x37, 2), (0x54, 0), (0, 0)] {
            assert_eq!(decode(code, flags, 0x2C), Some((0xE037, true)));
        }
        assert_eq!(decode(0x2A, 2, 0xFF), None);
        assert_eq!(decode(0x45, 0, 0xFF), None);
        // 知らないキーは、番号を画面に出せるように残す
        assert_eq!(decode(0x54, 0, 0xFF), Some((0x54, true)));
    }

    #[test]
    fn sizes_match_windows() {
        assert_eq!(size_of::<RawInputDevice>(), 16);
        assert_eq!(size_of::<Header>(), 24);
        assert_eq!(size_of::<RawKeyboard>(), 40);
        assert_eq!(size_of::<Message>(), 48);
    }

    /// 画面を出さずに、始めて止めることを繰り返せること
    #[test]
    fn listening_can_be_restarted() {
        let ctx = egui::Context::default();
        for _ in 0..3 {
            let listener = Listener::start(&ctx, 0, 0).unwrap();
            assert_eq!(listener.events().count(), 0);
        }
    }
}
