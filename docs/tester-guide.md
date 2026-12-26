# 配布版の作り方（知り合いとDiscord）

対象：実機で確かめていない機種（[対応機種の一覧](supported-devices.md)、LAMZU INCA 8K Receiver、STORIA Mercury 65）

実機で確かめていない機種は「実機では未確認」か「見るだけ」で入っている。確かめたのは、OP1 8k v2、PCMK 2 HE TKL、SCYROX V12M Ultraだけ（SCYROX V6はポーリングレートだけ、ロジクール PRO X Wirelessはそれとオンボードメモリーの切り替えだけ確かめたので「実機では未確認」のまま。GameSirは補助プログラムを入れないので動かない）。

## 作り方

普通の作り方（`cargo build --release`）のexeは、渡さない。中にWindowsのユーザー名が残り、相手のPCに部品（VCRUNTIME140.dll）がないと起動しないため。

PowerShellで、アプリのフォルダを開いて順番に実行する。最初の1回は数分かかる。

```powershell
$env:RUSTFLAGS = "-C target-feature=+crt-static --remap-path-prefix=$env:USERPROFILE=."
```

```powershell
$env:CARGO_BUILD_BUILD_DIR = "$env:USERPROFILE\.cargo\build\perihub-test"
```

```powershell
cargo build --release --target-dir target/tester
```

できた `target/tester/release/perihub.exe` をZIPに入れて渡す。終わったら、そのPowerShellは閉じる（設定が残らないようにするため）。

- `perihub-pad.exe` はGameSirのコントローラー用なので、渡さなくてよい
- 渡す前に自分のPCで1回起動して、いつもの機器が読めるか確かめる
- 署名のないアプリなので、相手のPCで「WindowsによってPCが保護されました」と出ることがある。心配なら実行しなくてよいと伝える

## 渡す前に確かめること

`cargo test` を実行して、全部通ることを確かめる。次のことも自動で確かめている。

- 実機で確かめていない機種は、全部 `writable_releases` が空で、同意しないと書き込めない
- 実機で未確認の、書き込める全機種で、偽の機器に書いて、読み直して、元に戻せる
- 送る命令が、決めたものだけ

手で確かめること：

- [ ] OP1、Pulsar、SCYROX、GameSirが今までどおり動く

## ZIPの中身

`perihub-test` フォルダーに次の5つを入れて、ZIPにする。

- `perihub.exe`：上で作ったもの
- `readme.txt`：`docs/tester-readme.txt` と同じ内容（使い方、注意、回答用紙）
- `devices.txt`：[対応機種の一覧](supported-devices.md) の機種名だけを並べたもの
- `LICENSE.txt`：このアプリのライセンス（`LICENSE` と同じ内容）
- `licenses.txt`：`docs/licenses.txt` と同じ内容。ほかの人が作った部品を配るときに必要

文字化けしないように、`readme.txt` と `devices.txt` はBOM付きのUTF-8、改行はWindowsの形式にする。

## 「実機では未確認」から「確認済み」にする条件

次が全部そろったら、確認済みにする。

1. 回答用紙で、アプリと公式ツールの値が全部同じ
2. 機器のバージョン番号がわかり、その版だけを `writable_releases` に入れる
3. 1項目だけ変えて、公式ツールでも同じ値になり、「この設定に戻す」で元に戻った

## Discordに投稿する

1. `docs/releases` に、パッチノートを版の名前で作る（2000文字まで）
2. `bash tools/post-discord.sh docs/releases/1.0.2.md target/tester/perihub-1.0.2.zip` で確かめる（まだ送らない）
3. 文章を見て問題がなければ、同じ命令に `--send` を付けて投稿する

ウェブフックのURLは、`%USERPROFILE%\perihub-webhook.txt` に1行で保存しておく。知っている人なら誰でも投稿できるので、Gitに入れたり、ほかの人に見せたりしない。
