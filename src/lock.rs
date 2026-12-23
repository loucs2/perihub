//! このアプリを2つ開いたときに、同じ機器と同時に通信しないようにする部分。
//!
//! 同時に通信すると、相手あての返事を自分のものと取り違えるおそれがある。

use std::ffi::c_void;
use std::time::Duration;

/// 相手の通信が終わるまで待つ時間
const TIMEOUT: Duration = Duration::from_secs(15);
const WAIT_OBJECT_0: u32 = 0;
/// 前に使っていたアプリが、返さずに終わっていた。使ってよい
const WAIT_ABANDONED: u32 = 0x80;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateMutexW(security: *const c_void, owned: i32, name: *const u16) -> *mut c_void;
    fn WaitForSingleObject(handle: *mut c_void, milliseconds: u32) -> u32;
    fn ReleaseMutex(handle: *mut c_void) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

/// 機器1台分の「使用中」の札。捨てると、次の人が使える。
pub struct Lock(*mut c_void);

impl Lock {
    pub fn take(vendor: u16, product: u16) -> Result<Self, String> {
        Self::take_within(vendor, product, TIMEOUT)
    }

    fn take_within(vendor: u16, product: u16, timeout: Duration) -> Result<Self, String> {
        let name = format!(r"Local\perihub-{vendor:04X}-{product:04X}");
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: 名前は0で終わっていて、呼び出しが終わるまで残っている
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err("機器を使う準備ができませんでした".to_owned());
        }
        // SAFETY: 上で作れたことを確かめた札を渡している
        match unsafe { WaitForSingleObject(handle, timeout.as_millis() as u32) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(handle)),
            _ => {
                // SAFETY: 同上。このあとは使わない
                unsafe { CloseHandle(handle) };
                Err(
                    "もう1つ開いているこのアプリが、同じ機器と通信しています。片方を閉じてください"
                        .to_owned(),
                )
            }
        }
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // SAFETY: `take_within` で受け取った札を、1回だけ返して閉じる
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 実在しない機器の番号で確かめる。
    #[test]
    fn only_one_can_talk_to_a_device() {
        let try_take = |product| {
            let work = move || Lock::take_within(1, product, Duration::ZERO).is_ok();
            std::thread::spawn(work).join().unwrap()
        };
        let lock = Lock::take(1, 1).unwrap();
        assert!(!try_take(1));
        assert!(try_take(2));
        drop(lock);
        assert!(try_take(1));
    }
}
