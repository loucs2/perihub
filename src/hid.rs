//! 接続中のHID機器を調べる部分。
//!
//! 名前とIDを読み取るだけで、機器の設定を変える処理は一切持たない。

use std::collections::BTreeMap;

use hidapi::HidApi;

/// 機器が持つ「窓口」1つ分。1台の機器が複数の窓口を持つことが多い。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Endpoint {
    pub interface_number: i32,
    pub usage_page: u16,
    pub usage: u16,
}

impl Endpoint {
    /// 窓口の種類を、わかりやすい日本語にする。
    pub fn kind(&self) -> &'static str {
        match (self.usage_page, self.usage) {
            (0x01, 0x01 | 0x02) => "マウス",
            (0x01, 0x04 | 0x05) => "ゲームコントローラー",
            (0x01, 0x06) => "キーボード",
            (0x01, 0x07) => "テンキー",
            (0x01, 0x80) => "電源・スリープ操作",
            (0x0B, _) => "通話操作",
            (0x0C, _) => "音量・メディア操作",
            (0xFF00..=0xFFFF, _) => "メーカー独自",
            _ => "その他",
        }
    }
}

/// 画面に1行で表示する機器。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub vendor_id: u16,
    pub product_id: u16,
    /// 機器のバージョン番号（USBの情報）
    pub release: u16,
    pub manufacturer: String,
    pub product: String,
    pub endpoints: Vec<Endpoint>,
}

impl Device {
    /// 機器のバージョン番号
    pub fn release_text(&self) -> String {
        format!("{:X}.{:02X}", self.release >> 8, self.release & 0xFF)
    }

    pub fn id(&self) -> (u16, u16) {
        (self.vendor_id, self.product_id)
    }

    pub fn display_name(&self) -> &str {
        if self.product.is_empty() {
            "（名前なし）"
        } else {
            &self.product
        }
    }

    /// 重複を除いた窓口の種類。
    pub fn kinds(&self) -> Vec<&'static str> {
        let mut kinds = Vec::new();
        for endpoint in &self.endpoints {
            let kind = endpoint.kind();
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        kinds
    }
}

/// Windowsから届く、まとめる前の情報。
struct Entry {
    vendor_id: u16,
    product_id: u16,
    release: u16,
    manufacturer: String,
    product: String,
    endpoint: Endpoint,
}

/// 接続中のHID機器を調べる。
pub fn scan() -> Result<Vec<Device>, String> {
    let api = HidApi::new().map_err(|e| e.to_string())?;

    let entries = api.device_list().map(|info| Entry {
        vendor_id: info.vendor_id(),
        product_id: info.product_id(),
        release: info.release_number(),
        manufacturer: clean(info.manufacturer_string()),
        product: clean(info.product_string()),
        endpoint: Endpoint {
            interface_number: info.interface_number(),
            usage_page: info.usage_page(),
            usage: info.usage(),
        },
    });
    Ok(group(entries))
}

#[repr(C)]
struct RawInputDevice {
    handle: isize,
    kind: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetRawInputDeviceList(list: *mut RawInputDevice, count: *mut u32, size: u32) -> u32;
}

/// 接続中の機器の目印。抜き差しで変わる。
///
/// Windowsが持っている一覧を見るだけで、機器とはやり取りしないので軽い。
pub fn connected_marks() -> Vec<isize> {
    let size = size_of::<RawInputDevice>() as u32;
    let mut count = 0;
    unsafe { GetRawInputDeviceList(std::ptr::null_mut(), &mut count, size) };
    // 数えたあとに増えても入るように、少し余らせる
    count += 16;
    let mut list = Vec::<RawInputDevice>::with_capacity(count as usize);
    let written = unsafe { GetRawInputDeviceList(list.as_mut_ptr(), &mut count, size) };
    if written == u32::MAX {
        return Vec::new();
    }
    unsafe { list.set_len(written as usize) };
    let mut marks: Vec<_> = list.iter().map(|d| d.handle).collect();
    marks.sort_unstable();
    marks
}

fn clean(text: Option<&str>) -> String {
    text.unwrap_or_default().trim().to_owned()
}

/// 同じID（VIDとPID）の窓口を1台の機器にまとめる。
///
/// 同じ機種を2台つないだ場合も1行になる。
fn group(entries: impl IntoIterator<Item = Entry>) -> Vec<Device> {
    let mut devices: BTreeMap<(u16, u16), Device> = BTreeMap::new();
    for entry in entries {
        let device = devices
            .entry((entry.vendor_id, entry.product_id))
            .or_insert_with(|| Device {
                vendor_id: entry.vendor_id,
                product_id: entry.product_id,
                release: entry.release,
                manufacturer: String::new(),
                product: String::new(),
                endpoints: Vec::new(),
            });
        // 名前を返さない窓口もあるので、最初に見つかった名前を使う
        if device.manufacturer.is_empty() {
            device.manufacturer = entry.manufacturer;
        }
        if device.product.is_empty() {
            device.product = entry.product;
        }
        device.endpoints.push(entry.endpoint);
    }

    let mut devices: Vec<Device> = devices.into_values().collect();
    for device in &mut devices {
        device.endpoints.sort();
    }
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(vendor_id: u16, product_id: u16, product: &str, usage_page: u16, usage: u16) -> Entry {
        Entry {
            vendor_id,
            product_id,
            release: 0,
            manufacturer: String::new(),
            product: product.to_owned(),
            endpoint: Endpoint {
                interface_number: 0,
                usage_page,
                usage,
            },
        }
    }

    #[test]
    fn same_id_becomes_one_device() {
        let devices = group([
            entry(0x1234, 0x0001, "", 0xFF00, 1),
            entry(0x1234, 0x0002, "Keyboard", 0x01, 0x06),
            entry(0x1234, 0x0001, "Mouse", 0x01, 0x02),
        ]);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].product, "Mouse");
        assert_eq!(devices[0].kinds(), ["マウス", "メーカー独自"]);
        assert_eq!(devices[1].product, "Keyboard");
    }

    #[test]
    fn repeated_kinds_are_shown_once() {
        let devices = group([entry(1, 1, "", 0xFF01, 1), entry(1, 1, "", 0xFF02, 1)]);
        assert_eq!(devices[0].endpoints.len(), 2);
        assert_eq!(devices[0].kinds(), ["メーカー独自"]);
    }

    #[test]
    #[ignore = "接続中の実機が必要"]
    fn marks_are_quick_and_stable() {
        let start = std::time::Instant::now();
        let marks = connected_marks();
        println!("{}個、{:?}", marks.len(), start.elapsed());
        assert!(!marks.is_empty());
        assert_eq!(marks, connected_marks());
    }

    /// 実機の一覧を文字で出す確認用。
    /// `cargo test -- --ignored --nocapture` で実行する。
    #[test]
    #[ignore = "接続中の実機が必要"]
    fn print_connected_devices() {
        let start = std::time::Instant::now();
        let devices = scan().expect("一覧を取得できること");
        for d in &devices {
            println!(
                "{:04X}:{:04X} | 版{:04X} | {} | {} | {} | 窓口{}",
                d.vendor_id,
                d.product_id,
                d.release,
                d.manufacturer,
                d.product,
                d.kinds().join("、"),
                d.endpoints.len(),
            );
        }
        println!("{}台、{:?}", devices.len(), start.elapsed());
        assert!(!devices.is_empty());
    }
}
