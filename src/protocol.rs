//! 定義ファイルに書かれた通信方法に合わせて、機種ごとの処理へ振り分ける部分。

use crate::definition::{Definition, Protocol};
use crate::link::{self, Driver};
use crate::lock::Lock;
use crate::{
    asus, atk_keyboard, aurora, compx, corsair, gamesir, glorious, hyperx, keychron, lamzu,
    logitech, op1, pulsar, pulsar_xs1, razer, scyrox_dongle, scyrox_v12, steelseries, storia,
    vaxee, wooting,
};
#[cfg(any(test, debug_assertions))]
use crate::{definition::Field, mouse};

/// 機種ごとの通信のしかた
enum Route {
    /// 設定をまとめて1回で送る
    Op1,
    /// 公式ソフトの部品を使う
    Gamesir,
    Common(Box<dyn Driver>),
}

fn route(definition: &Definition) -> Result<Route, String> {
    let connection = definition
        .connection
        .as_ref()
        .ok_or("この機種との通信方法は未確認です")?;
    let details = connection.details.clone();
    let receiver = details.receiver;
    let aurora = |maker| Box::new(aurora::Aurora { maker, receiver });
    let compx = |maker| {
        Box::new(compx::Compx {
            maker,
            details: details.clone(),
        })
    };
    let driver: Box<dyn Driver> = match connection.protocol {
        Protocol::EndgameGearOp1 => return Ok(Route::Op1),
        Protocol::GamesirT4n2 => return Ok(Route::Gamesir),
        Protocol::PulsarNkey => Box::new(pulsar::Pulsar),
        Protocol::ScyroxV12 => Box::new(scyrox_v12::ScyroxV12),
        Protocol::ScyroxDongle => Box::new(scyrox_dongle::ScyroxDongle),
        Protocol::LamzuAurora => Box::new(lamzu::Lamzu),
        Protocol::StoriaMercury => Box::new(storia::Storia),
        Protocol::Aurora => aurora(aurora::Maker::Lamzu),
        Protocol::WlmouseAurora => aurora(aurora::Maker::Wlmouse),
        Protocol::GwolvesXvi => aurora(aurora::Maker::Gwolves),
        Protocol::CompxScyrox => compx(compx::Maker::Scyrox),
        Protocol::CompxHitscan => compx(compx::Maker::Hitscan),
        Protocol::CompxVgn => compx(compx::Maker::Vgn),
        Protocol::CompxPulsar => compx(compx::Maker::Pulsar),
        Protocol::CompxGwolves => compx(compx::Maker::Gwolves),
        Protocol::CompxAtk => compx(compx::Maker::Atk),
        Protocol::PulsarXs1 => Box::new(pulsar_xs1::PulsarXs1 { receiver }),
        Protocol::RazerMouse => Box::new(razer::RazerMouse(details)),
        Protocol::RazerKeyboard => Box::new(razer::RazerKeyboard(details)),
        Protocol::LogitechMouse => Box::new(logitech::LogitechMouse { receiver }),
        Protocol::LogitechKeyboard => Box::new(logitech::LogitechKeyboard),
        Protocol::LogitechG600 => Box::new(logitech::LogitechG600),
        Protocol::Asus => Box::new(asus::Asus(details)),
        Protocol::HyperxHaste => Box::new(hyperx::Haste { receiver }),
        Protocol::HyperxHaste2 => Box::new(hyperx::Haste2 { receiver }),
        Protocol::CorsairMouse => Box::new(corsair::CorsairMouse { receiver }),
        Protocol::CorsairKeyboard => Box::new(corsair::CorsairKeyboard),
        Protocol::Glorious => Box::new(glorious::Glorious),
        Protocol::Vaxee => Box::new(vaxee::Vaxee { receiver }),
        Protocol::Wooting => Box::new(wooting::Wooting),
        Protocol::AtkKeyboard => Box::new(atk_keyboard::AtkKeyboard { has_keys: false }),
        Protocol::Mad68 => Box::new(atk_keyboard::AtkKeyboard { has_keys: true }),
        Protocol::SteelseriesApex => Box::new(steelseries::SteelSeries),
        Protocol::KeychronHe => Box::new(keychron::Keychron),
    };
    Ok(Route::Common(driver))
}

/// 今の設定を読み取る。設定は変わらない。
///
/// 起動した直後などは返事が遅れることがあるので、失敗したら少し待って1回だけ読み直す。
pub fn read(definition: &Definition) -> Result<Vec<u8>, String> {
    read_once(definition).or_else(|error| {
        if error == link::NOT_CONNECTED {
            return Err(error);
        }
        std::thread::sleep(std::time::Duration::from_millis(400));
        read_once(definition)
    })
}

fn read_once(definition: &Definition) -> Result<Vec<u8>, String> {
    let route = route(definition)?;
    let _lock = Lock::take(definition.vendor_id, definition.product_id)?;
    let data = match route {
        Route::Op1 => op1::read(definition),
        Route::Gamesir => gamesir::read(),
        Route::Common(driver) => driver.read(&link::open(definition)?.0),
    }?;
    check_length(definition, data)
}

/// 足りないデータを画面に渡すと、表示するときにアプリが止まってしまう。
fn check_length(definition: &Definition, data: Vec<u8>) -> Result<Vec<u8>, String> {
    if data.len() < definition.required_len() {
        return Err("機器から届いた設定が、途中で切れていました".to_owned());
    }
    Ok(data)
}

/// 機器のファームウェアの番号。USBの情報でわかる機種では `None`
pub fn firmware(definition: &Definition) -> Option<[u16; 2]> {
    definition.latest.as_ref()?;
    let _lock = Lock::take(definition.vendor_id, definition.product_id).ok()?;
    match route(definition).ok()? {
        Route::Op1 | Route::Gamesir => None,
        Route::Common(driver) => driver.firmware(&link::open(definition).ok()?.0),
    }
}

/// 設定を書き込む。利用者が変更内容を見て許可したときだけ呼ぶこと。
pub fn write(definition: &Definition, old: &[u8], new: &[u8]) -> Result<Vec<u8>, String> {
    let route = route(definition).map_err(link::not_written)?;
    let lock = Lock::take(definition.vendor_id, definition.product_id);
    let _lock = lock.map_err(link::not_written)?;
    let data = match route {
        Route::Op1 => op1::write(definition, old, new),
        Route::Gamesir => gamesir::write(definition, old, new),
        Route::Common(driver) => {
            let device = link::open_writable(definition)?;
            link::write_to(&device, driver.as_ref(), definition, old, new, || {
                driver.read(&link::open(definition)?.0)
            })
        }
    }?;
    check_length(definition, data).map_err(link::unsure)
}

/// 動作確認用の見本データ。実機の値ではない。
#[cfg(any(test, debug_assertions))]
pub fn sample(definition: &Definition) -> Vec<u8> {
    let Some(connection) = &definition.connection else {
        return Vec::new();
    };
    let words = |list: &[u16]| list.iter().flat_map(|w| w.to_le_bytes()).collect();
    let mouse = |levels| {
        let mut mouse = mouse::sample(levels);
        // 受信機では、名前の一覧の最初の機種とつながっていることにする
        mouse.model = definition.settings().find_map(|s| match &s.field {
            Field::Value { names, .. } if connection.details.receiver => {
                names.first().map(|n| n.value)
            }
            _ => None,
        });
        mouse.into_data()
    };
    match connection.protocol {
        Protocol::EndgameGearOp1 => op1::sample(),
        Protocol::PulsarNkey => pulsar::sample(),
        Protocol::ScyroxV12 => scyrox_v12::sample(),
        Protocol::ScyroxDongle => scyrox_dongle::sample(),
        Protocol::GamesirT4n2 => gamesir::sample(),
        Protocol::LamzuAurora => lamzu::sample(),
        Protocol::StoriaMercury => storia::sample(),
        Protocol::Aurora
        | Protocol::WlmouseAurora
        | Protocol::GwolvesXvi
        | Protocol::CompxScyrox
        | Protocol::CompxHitscan
        | Protocol::CompxVgn
        | Protocol::CompxPulsar
        | Protocol::CompxGwolves
        | Protocol::CompxAtk
        | Protocol::LogitechG600
        | Protocol::HyperxHaste
        | Protocol::HyperxHaste2
        | Protocol::Glorious
        | Protocol::Vaxee => mouse(4),
        Protocol::Asus => mouse(connection.details.levels.unwrap_or(0)),
        Protocol::RazerMouse if connection.details.no_levels => mouse(0),
        Protocol::RazerMouse => mouse(5),
        Protocol::LogitechMouse | Protocol::PulsarXs1 | Protocol::CorsairMouse => mouse(0),
        Protocol::RazerKeyboard | Protocol::LogitechKeyboard | Protocol::CorsairKeyboard => {
            words(&[1000, 80])
        }
        Protocol::Wooting => words(&[1, 1500, 1, 150]),
        Protocol::AtkKeyboard => words(&[8000, 5, 16, 16]),
        Protocol::Mad68 => words(&[8000, 5, 16, 16, 150, 1200, 4, 50, 100]),
        Protocol::SteelseriesApex => words(&[200, 1800, 4]),
        Protocol::KeychronHe => words(&[1, 2, 1500, 300, 400]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::definition::Permission;
    use crate::definition::load_all;
    use crate::link::fake::FakePort;
    use crate::virtual_device::{self, Fault, Memory};
    use crate::{edit, keyboard, pad_keys, value};
    use std::collections::HashSet;

    /// 途中で切れたデータは、画面に渡さない
    #[test]
    fn short_data_is_an_error() {
        for definition in crate::definition::load_all() {
            let len = definition.required_len();
            assert!(check_length(&definition, vec![0; len]).is_ok());
            if len > 0 {
                assert!(check_length(&definition, vec![0; len - 1]).is_err());
            }
        }
    }

    /// 実機で確かめていない機種。通信のしかたが同じものは1つにまとめる
    fn unchecked() -> Vec<(Definition, Box<dyn Driver>)> {
        let mut seen = HashSet::new();
        load_all()
            .into_iter()
            .filter_map(|d| {
                let c = d.connection.as_ref()?;
                let how = format!("{:?} {:?}", c.protocol, c.details);
                if !c.writable_releases.is_empty() || !seen.insert(how) {
                    return None;
                }
                match route(&d) {
                    Ok(Route::Common(driver)) => Some((d, driver)),
                    _ => None,
                }
            })
            .collect()
    }

    /// 資料どおりに答える偽の機器。仮想のUSB機器は作らず、このテストの中だけで動く
    fn virtual_device(definition: &Definition) -> Option<FakePort> {
        let connection = definition.connection.as_ref()?;
        let details = &connection.details;
        Some(match connection.protocol {
            Protocol::RazerMouse | Protocol::RazerKeyboard => razer::tests::device(|_| {}),
            Protocol::Asus => asus::tests::device(details.levels?, |_| {}),
            Protocol::HyperxHaste => hyperx::tests::haste(),
            Protocol::HyperxHaste2 => hyperx::tests::haste_2(1),
            Protocol::CorsairMouse if details.receiver => corsair::tests::device(2, 0b100),
            Protocol::CorsairMouse | Protocol::CorsairKeyboard => corsair::tests::device(0, 0),
            Protocol::Glorious => glorious::tests::device(4, &[6, 0x04, 0x22, 0b1111_1100, 3, 7]),
            _ => return None,
        })
    }

    /// 登録した機種を1つずつ偽の機器につなぎ、定義ファイルの全部の値が読めること
    #[test]
    fn every_new_model_reads_from_a_virtual_device() {
        let mut count = 0;
        for d in load_all() {
            let Some(port) = virtual_device(&d) else {
                continue;
            };
            let Ok(Route::Common(driver)) = route(&d) else {
                panic!("{}", d.name);
            };
            let data = driver
                .read(&port)
                .unwrap_or_else(|e| panic!("{} {e}", d.name));
            assert!(data.len() >= d.required_len(), "{}", d.name);
            let shown = d
                .settings()
                .filter(|s| match s.field {
                    Field::Value { offset, .. } => data[offset..offset + 2] != [255, 255],
                    Field::DpiLevels { count_offset, .. } => data[count_offset] > 0,
                    _ => true,
                })
                .count();
            assert!(shown > 0, "{}", d.name);
            count += 1;
        }
        assert!(count > 180, "{count}");
    }

    /// 画面で変えられる値を1つずつ変えた、設定データの一覧
    fn edited(definition: &Definition, old: &[u8]) -> Vec<Vec<u8>> {
        let mut all = Vec::new();
        let mut add = |change: &dyn Fn(&mut [u8])| {
            let mut new = old.to_vec();
            change(&mut new);
            if new != old {
                all.push(new);
            }
        };
        for setting in definition.settings() {
            if !edit::is_supported(old, setting) {
                continue;
            }
            match &setting.field {
                Field::Value {
                    offset,
                    options,
                    range,
                    same,
                    ..
                } => {
                    let ends = range.iter().flat_map(|r| [r.min, r.max(), r.round(1650)]);
                    for value in options.iter().copied().chain(ends) {
                        add(&|new| edit::set_value(new, *offset, *same, value));
                    }
                }
                Field::Choice {
                    editable: true,
                    offset,
                    options,
                    ..
                } => {
                    for option in options {
                        add(&|new| new[*offset] = option.value);
                    }
                }
                Field::DpiLevels {
                    editable: true,
                    count_offset,
                    selected_offset,
                    offset,
                    range,
                    fixed_count,
                    fixed_selected,
                    ..
                } => {
                    assert!(fixed_count);
                    for level in 0..old[*count_offset] {
                        for dpi in [range.min, range.max(), 1650] {
                            add(&|new| edit::set_dpi(new, *offset, level.into(), range, dpi));
                        }
                        if !fixed_selected {
                            add(&|new| new[*selected_offset] = level);
                            // 2つの項目を、まとめて変える
                            add(&|new| {
                                new[*selected_offset] = level;
                                edit::set_dpi(new, *offset, level.into(), range, 2400);
                                edit::set_dpi(new, *offset, 0, range, 1200);
                            });
                        }
                    }
                }
                Field::Keys {
                    editable: true,
                    limits: Some(at),
                    keys,
                } => {
                    let limits = Some(keyboard::Limits::read(old, *at));
                    let keys = [&keys[..1], &keys[30..34], &keys[keys.len() - 1..]].concat();
                    for mode in [keyboard::FIXED, keyboard::RAPID] {
                        for separate in [false, true] {
                            add(&|new| {
                                for key in &keys {
                                    keyboard::set_mode(new, key.index, mode, limits);
                                    if mode == keyboard::RAPID {
                                        keyboard::set_separate(new, key.index, separate);
                                    }
                                    let param = if mode == keyboard::RAPID {
                                        keyboard::Param::Press
                                    } else {
                                        keyboard::Param::Depth
                                    };
                                    keyboard::set_distance(new, param, key.index, 70, limits);
                                }
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        all
    }

    /// 書き込める機種と、偽の機器の組を順に試す。通信のしかたが同じものは1つにまとめる
    fn for_each_writable(
        fault: Fault,
        check: impl Fn(&str, &Definition, &dyn Driver, &FakePort, &Memory),
    ) -> usize {
        let mut seen = HashSet::new();
        let mut count = 0;
        for d in load_all() {
            let Some(c) = d.connection.as_ref() else {
                continue;
            };
            let edits = format!("{:?}", d.settings().map(|s| &s.field).collect::<Vec<_>>());
            if permission(&d) != Permission::Trial
                || !seen.insert(format!("{:?} {:?} {edits}", c.protocol, c.details))
            {
                continue;
            }
            for variant in 0..2 {
                let Some((port, memory)) = virtual_device::connect(&d, variant, fault) else {
                    // 自分のテストの中に、書き込みを覚える偽の機器を持っている
                    assert!(matches!(c.protocol, Protocol::ScyroxDongle), "{}", d.name);
                    continue;
                };
                let Ok(Route::Common(driver)) = route(&d) else {
                    panic!("{}", d.name);
                };
                let name = format!("{} {}（{variant}）", d.maker, d.name);
                check(&name, &d, &*driver, &port, &memory);
                count += 1;
            }
        }
        count
    }

    fn permission(definition: &Definition) -> Permission {
        let connection = definition.connection.as_ref();
        connection.map_or(Permission::No, |c| c.permission(1))
    }

    fn none() -> Result<Vec<u8>, String> {
        Err("つなぎ直せません".to_owned())
    }

    /// 実機で未確認の、書き込める全部の機種で、選べる値を1つずつ書き、読み直し、元に戻す。
    /// 戻したあとは、偽の機器の中身が最初と1バイトも違わないこと
    #[test]
    fn every_trial_model_can_be_written_and_restored() {
        let refused = std::cell::Cell::new(0);
        let count = for_each_writable(Fault::None, |name, d, driver, port, memory| {
            let first = memory.borrow().clone();
            let old = driver.read(port).unwrap_or_else(|e| panic!("{name} {e}"));
            let edited = edited(d, &old);
            assert!(!edited.is_empty(), "{name}");
            for new in edited {
                let wanted = edit::changes(d, &old, &new).unwrap_or_else(|e| panic!("{name} {e}"));
                let result = match link::write_to(port, driver, d, &old, &new, none) {
                    Ok(result) => result,
                    // 受信機や本体が選べない値なら、何も書かずに断る
                    Err(e) if e.contains("書き込んでいません") && e.contains("選べ") => {
                        assert_eq!(*memory.borrow(), first, "{name} {wanted:?}");
                        refused.set(refused.get() + 1);
                        continue;
                    }
                    Err(e) => panic!("{name} {wanted:?} {e}"),
                };
                // 今のDPIのように、一緒に変わる見るだけの値は比べない
                let changed = edit::changes(d, &old, &edit::restored(d, &old, &result).0);
                assert_eq!(changed.as_ref(), Ok(&wanted), "{name}");
                assert_ne!(*memory.borrow(), first, "{name} {wanted:?}");

                let (back, missing) = edit::restored(d, &result, &old);
                assert!(missing.is_empty(), "{name} {missing:?}");
                let result = link::write_to(port, driver, d, &result, &back, none)
                    .unwrap_or_else(|e| panic!("{name} {wanted:?} 復元 {e}"));
                assert_eq!(result, old, "{name} {wanted:?}");
                assert_eq!(*memory.borrow(), first, "{name} {wanted:?}");
            }
        });
        assert!(count > 200, "{count}");
        assert!((1..10).contains(&refused.get()), "{}", refused.get());
    }

    /// でたらめな命令を渡されても、機器の中身を変えないこと
    #[test]
    fn unknown_commands_never_reach_the_device() {
        let mut seed = 7_u32;
        let mut noise = [0_u8; 600];
        for byte in &mut noise {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (seed >> 24) as u8;
        }
        for_each_writable(Fault::None, |name, d, driver, port, memory| {
            let first = memory.borrow().clone();
            let old = driver.read(port).unwrap();
            let commands = driver.plan(&old, &edited(d, &old)[0]).unwrap();
            for (i, len) in [2, 17, 20, 33, 64, 65, 91, 520].into_iter().enumerate() {
                let _ = driver.send(port, &noise[i..i + len]);
                let _ = driver.send(port, &vec![0; len]);
            }
            // 正しい命令でも、種類の番号が違えば通さない
            for command in commands.iter().filter(|c| **c != edited(d, &old)[0]) {
                for at in 0..3 {
                    let mut wrong = command.clone();
                    wrong[at] ^= 0x55;
                    let _ = driver.send(port, &wrong);
                }
            }
            assert_eq!(*memory.borrow(), first, "{name}");
        });
    }

    /// 変わっていないのに成功と答える機器や、途中で黙る機器では、必ずエラーになること
    #[test]
    fn failed_writes_are_always_reported() {
        for fault in [Fault::Ignores, Fault::Stops] {
            for_each_writable(fault, |name, d, driver, port, _| {
                let old = driver.read(port).unwrap();
                let new = edited(d, &old).remove(0);
                let error = link::write_to(port, driver, d, &old, &new, none);
                let error = error.expect_err(name);
                assert!(!error.contains("書き込んでいません"), "{name} {error}");
            });
        }
    }

    /// 返事がない機器や、でたらめな返事をする機器でも、止まらないこと。
    /// 読むだけのときに、設定を変える命令を送らないこと
    #[test]
    fn broken_devices_do_no_harm() {
        let mut seed = 1_u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 24) as u8
        };
        let devices = unchecked();
        assert!(devices.len() > 60, "{}", devices.len());
        for (d, driver) in &devices {
            let noise: Vec<u8> = (0..256).map(|_| random()).collect();
            for kind in 0..8_usize {
                let noise = noise.clone();
                let port = FakePort::new(move |sent| {
                    let mut echo = sent.to_vec();
                    match kind {
                        0 => return Vec::new(),
                        1 => return vec![vec![0; 90]],
                        2 => return vec![vec![255; 90]],
                        3 => return vec![vec![], vec![0], sent[..1].to_vec()],
                        4 => {}
                        // 番号と命令だけが正しい返事
                        5 => echo
                            .iter_mut()
                            .skip(4)
                            .zip(&noise)
                            .for_each(|(e, n)| *e = *n),
                        6 => echo
                            .iter_mut()
                            .skip(9)
                            .zip(&noise)
                            .for_each(|(e, n)| *e = *n),
                        _ => echo = [&sent[1..], &noise[..]].concat(),
                    }
                    vec![echo]
                });
                if let Ok(data) = driver.read(&port) {
                    assert!(data.len() >= d.required_len(), "{}", d.name);
                }
                let protocol = d.connection.as_ref().unwrap().protocol;
                for sent in port.sent.borrow().iter() {
                    assert!(only_reads(protocol, sent), "{} {sent:?}", d.name);
                }
            }
        }
    }

    /// 資料で「読み取り」とされている命令か。各機種の許可の表とは別に、二重に調べる
    fn only_reads(protocol: Protocol, sent: &[u8]) -> bool {
        match protocol {
            // Razerの読み取りは、命令の番号の一番上の桁が1
            Protocol::RazerMouse | Protocol::RazerKeyboard => sent[8] & 0x80 != 0,
            Protocol::Asus => sent[1] == 0x12,
            Protocol::HyperxHaste => sent[..2] == [0, 0x53],
            Protocol::HyperxHaste2 => [[0x32, 2], [0x52, 1]].contains(&[sent[0], sent[1]]),
            Protocol::CorsairMouse | Protocol::CorsairKeyboard => sent[1] & 8 != 0 && sent[2] == 2,
            Protocol::Glorious => *sent == [5, 0x11, 0, 0, 0, 0],
            Protocol::LogitechG600 => false,
            _ => true,
        }
    }

    /// 見るだけの機種は、書き込みを頼まれても断ること
    #[test]
    fn read_only_devices_refuse_to_write() {
        let mut count = 0;
        for d in load_all() {
            if permission(&d) != Permission::No
                || d.connection
                    .as_ref()
                    .is_some_and(|c| !c.writable_releases.is_empty())
            {
                continue;
            }
            assert!(link::check_release(&d, 1).is_err(), "{}", d.name);
            let Some(c) = d.connection.as_ref() else {
                continue;
            };
            let old = sample(&d);
            // 書き込みの部分を持たない通信方法
            let has_no_writer = matches!(
                c.protocol,
                Protocol::Wooting
                    | Protocol::SteelseriesApex
                    | Protocol::KeychronHe
                    | Protocol::LogitechG600
                    | Protocol::CorsairKeyboard
            );
            if has_no_writer {
                let Ok(Route::Common(driver)) = route(&d) else {
                    panic!("{}", d.name);
                };
                let port = FakePort::new(|_| panic!("送らないこと"));
                let mut new = old.clone();
                new[0] ^= 1;
                assert!(driver.plan(&old, &new).is_err(), "{}", d.name);
                assert!(driver.send(&port, &[0; 65]).is_err(), "{}", d.name);
            }
            count += 1;
        }
        assert!(count > 100, "{count}");
    }

    /// 設定は変えない。読み取りの命令だけを送る。
    #[test]
    #[ignore = "接続中の実機が必要"]
    fn read_connected_devices() {
        let connected = crate::hid::scan().unwrap();
        let is_connected = |d: &&Definition| {
            let id = (d.vendor_id, d.product_id);
            d.connection.is_some() && connected.iter().any(|c| c.id() == id)
        };
        for definition in load_all().iter().filter(is_connected) {
            println!("== {} {}", definition.maker, definition.name);
            let data = match read(definition) {
                Ok(data) => data,
                Err(e) => {
                    println!("  読み取れません：{e}");
                    continue;
                }
            };
            println!("  2回目も同じ：{}", read(definition).as_ref() == Ok(&data));
            for setting in definition.settings() {
                if !edit::is_supported(&data, setting) {
                    println!("  {}：非対応", setting.label);
                    continue;
                }
                let text = match &setting.field {
                    Field::Choice {
                        offset,
                        options,
                        alternative,
                        ..
                    } => {
                        let options = edit::choices(&data, options, alternative.as_ref());
                        let found = options.iter().find(|o| o.value == data[*offset]);
                        found.map_or(value::unknown(data[*offset]), |o| o.label.clone())
                    }
                    Field::Keys { keys, .. } => keys
                        .iter()
                        .map(|k| {
                            let v = keyboard::PARAMS.map(|p| keyboard::get(&data, p, k.index));
                            format!("\n    {} {v:?}", k.name)
                        })
                        .collect(),
                    Field::Range(range) => edit::range_text(&data, range),
                    Field::Toggle { offset, .. } | Field::Number { offset, .. } => {
                        data[*offset].cast_signed().to_string()
                    }
                    Field::DpiLevels { offset, levels, .. } => {
                        format!("{:?}", &data[offset - 2..offset + levels * 5])
                    }
                    Field::PadButtons {
                        offset, buttons, ..
                    } => (0..buttons.len())
                        .map(|i| {
                            let key = pad_keys::get(&data, *offset, i);
                            let text = value::pad_key(buttons, i, &key);
                            format!("\n    {} {text}", buttons[i].name)
                        })
                        .collect(),
                    Field::Color { offset, format, .. } => format.text(&data, *offset),
                    Field::Level { offset, .. } => data[*offset].to_string(),
                    Field::Value { .. } | Field::Text { .. } => value::shown(&data, &setting.field),
                    Field::KeyTest {} => continue,
                    Field::Buttons { .. } => "（省略）".to_owned(),
                };
                println!("  {}：{text}", setting.label);
            }
        }
    }
}
