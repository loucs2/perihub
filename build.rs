//! アイコンをexeに入れる。
//!
//! Windows SDKの `rc.exe` を使う。なければ、アイコンなしのexeを作る。

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if let Err(reason) = add_icon() {
        println!("cargo:warning=exeにアイコンを入れられませんでした：{reason}");
    }
}

fn add_icon() -> Result<(), String> {
    let out = PathBuf::from(std::env::var_os("OUT_DIR").ok_or("OUT_DIRがありません")?);
    let text = |e: std::io::Error| e.to_string();
    std::fs::copy("assets/icon.ico", out.join("icon.ico")).map_err(text)?;
    std::fs::write(out.join("icon.rc"), "1 ICON \"icon.ico\"\n").map_err(text)?;
    let status = Command::new(find_rc().ok_or("rc.exeが見つかりません")?)
        .args(["/nologo", "/fo", "icon.res", "icon.rc"])
        .current_dir(&out)
        .status()
        .map_err(text)?;
    if !status.success() {
        return Err("rc.exeが失敗しました".to_owned());
    }
    println!(
        "cargo:rustc-link-arg-bins={}",
        out.join("icon.res").display()
    );
    Ok(())
}

/// 一番新しいWindows SDKの `rc.exe`
fn find_rc() -> Option<PathBuf> {
    let programs = PathBuf::from(std::env::var_os("ProgramFiles(x86)")?);
    let versions = std::fs::read_dir(programs.join(r"Windows Kits\10\bin")).ok()?;
    versions
        .flatten()
        .map(|v| v.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .max()
}
