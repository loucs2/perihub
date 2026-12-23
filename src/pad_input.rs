//! ゲームに届いているコントローラーの入力を見る部分。
//!
//! Windowsの標準機能（XInput）で値を読むだけで、入力は変えない。
//! 振動を試すときだけ、ゲームと同じ方法で一時的に振動させる（設定は変わらない）。

use std::time::{Duration, Instant};

/// つながっていないときに、もう一度探すまでの間隔。探すのは少し重い。
const SEARCH_INTERVAL: Duration = Duration::from_secs(1);

#[repr(C)]
#[derive(Default)]
struct State {
    packet: u32,
    buttons: u16,
    triggers: [u8; 2],
    /// 左の横・縦、右の横・縦
    sticks: [i16; 4],
}

#[link(name = "xinput1_4", kind = "raw-dylib")]
unsafe extern "system" {
    fn XInputGetState(slot: u32, state: *mut State) -> u32;
    /// `strength` は、左右の振動の強さ
    fn XInputSetState(slot: u32, strength: *const [u16; 2]) -> u32;
}

/// 押されているボタン
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Up = 0x0001,
    Down = 0x0002,
    Left = 0x0004,
    Right = 0x0008,
    Menu = 0x0010,
    View = 0x0020,
    LeftStick = 0x0040,
    RightStick = 0x0080,
    LeftBumper = 0x0100,
    RightBumper = 0x0200,
    A = 0x1000,
    B = 0x2000,
    X = 0x4000,
    Y = 0x8000,
}

/// 今の入力。0〜1（スティックは -1〜1、上と右がプラス）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    pub buttons: u16,
    pub triggers: [f32; 2],
    pub sticks: [[f32; 2]; 2],
}

impl Input {
    pub fn is_pressed(&self, button: Button) -> bool {
        self.buttons & button as u16 != 0
    }

    fn from_state(state: &State) -> Self {
        let [lx, ly, rx, ry] = state.sticks.map(|v| f32::from(v).max(-32767.0) / 32767.0);
        Self {
            buttons: state.buttons,
            triggers: state.triggers.map(|v| f32::from(v) / 255.0),
            sticks: [[lx, ly], [rx, ry]],
        }
    }
}

/// 最初に見つかったコントローラーの入力を読む。
pub struct Reader {
    slot: Option<u32>,
    /// 振動させているときの強さ
    vibration: [u16; 2],
    next_search: Instant,
}

impl Reader {
    pub fn new() -> Self {
        Self {
            slot: None,
            vibration: [0; 2],
            next_search: Instant::now(),
        }
    }

    pub fn read(&mut self) -> Option<Input> {
        if self.slot.is_none() && Instant::now() >= self.next_search {
            self.next_search = Instant::now() + SEARCH_INTERVAL;
            self.slot = (0..4).find(|slot| read_slot(*slot).is_some());
        }
        let input = read_slot(self.slot?);
        if input.is_none() {
            self.slot = None;
            self.vibration = [0; 2];
        }
        input
    }

    /// 左右を、この強さ（0〜1）で振動させる。0で止まる。
    pub fn vibrate(&mut self, strength: [f32; 2]) {
        let strength = strength.map(|v| (v.clamp(0.0, 1.0) * 65535.0) as u16);
        if let Some(slot) = self.slot
            && strength != self.vibration
        {
            unsafe { XInputSetState(slot, &strength) };
            self.vibration = strength;
        }
    }
}

impl Drop for Reader {
    /// アプリを閉じたあとに、振動が残らないようにする。
    fn drop(&mut self) {
        self.vibrate([0.0; 2]);
    }
}

fn read_slot(slot: u32) -> Option<Input> {
    let mut state = State::default();
    let status = unsafe { XInputGetState(slot, &mut state) };
    (status == 0).then(|| Input::from_state(&state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_converted() {
        assert_eq!(size_of::<State>(), 16);
        let input = Input::from_state(&State {
            packet: 1,
            buttons: 0x1100,
            triggers: [0, 255],
            sticks: [i16::MIN, i16::MAX, 0, 0],
        });
        assert_eq!(input.triggers, [0.0, 1.0]);
        assert_eq!(input.sticks, [[-1.0, 1.0], [0.0, 0.0]]);
        assert!(input.is_pressed(Button::A) && input.is_pressed(Button::LeftBumper));
        assert!(!input.is_pressed(Button::B));
    }

    /// つながっていなくても、止まらずにすぐ終わること
    #[test]
    fn reading_never_blocks() {
        let mut reader = Reader::new();
        let start = Instant::now();
        for _ in 0..10 {
            reader.read();
        }
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
