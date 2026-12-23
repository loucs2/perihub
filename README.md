# 周辺機器マネージャー（perihub）

マウス、キーボード、コントローラーの設定を、1つのアプリで見たり変えたりするWindows用ツール。USB DACは、今は情報の表示だけ。

個人が作っているもので、メーカーの公式ソフトではない。機種名やメーカー名は、それぞれの会社の商標。

## ダウンロードと使い方（使うだけの人）

1. Releasesから `perihub-1.0.0.zip` をダウンロードして、右クリックの「すべて展開」で開く
2. 公式の設定ソフトを閉じてから、`perihub.exe` を開く（インストールは要らない）
3. 変えたい項目を選び、「適用」→ 確認画面で内容を見て「書き込む」

- Windows 11（64ビット）で作っている。ほかのWindowsでは確かめていない
- 署名（作った人の証明）がないので、「WindowsによってPCが保護されました」と出ることがある
- やめるときは、フォルダーを消すだけ。保存した設定も消すなら `%LOCALAPPDATA%\perihub` も消す
- くわしくは、ZIPの中の `readme.txt`（[同じ内容](docs/tester-readme.txt)）

## 使う前に知っておくこと

- **「お試し」の機種は、実機での確認がまだ済んでいない。** 設定がおかしくなったり、機器が動かなくなったりする可能性がある。使うかどうかは自分で決め、心配なら見るだけにする
- 元に戻せるのは、このアプリで変えられる項目だけ
- ゲーム中は使わない。使ってよいかは、ゲームや大会のルールで確かめる
- 設定や個人の情報は送らない。通信するのは、[ファームウェアの更新の案内](#ファームウェアの更新の案内)に書いた公式サイトの確認だけ

## 今できること

| 機器 | 状態 |
|---|---|
| Endgame Gear OP1 8k v2 | 設定の表示と変更（DPI、ポーリングレート、センサー、フィルター、LED、ボタン） |
| Pulsar PCMK 2 HE TKL（日本語配列） | キーごとの表示と変更（ラピッドトリガー、反応する深さ、底打ち保護）、ライト（効果、色、明るさ、速さ、ロックとプロファイルの色）、キーの入力テスト |
| SCYROX V12M Ultra | 設定の表示と変更（DPI、ポーリングレート、センサー、デバウンス、スリープ、ボタン）。マウスの電源が入っているときだけ一覧に出る |
| SCYROX V6、V8の8Kレシーバー | お試しで変更できる（DPI、ポーリングレート、センサー、ボタンなど）。マウスとつながっているときだけ一覧に出る。V6の実機で、読み取りと、ポーリングレートを変えて戻すことだけ確認。ほかの設定とV8は未確認 |
| FiiO KA13 | 情報の表示だけ（設定を変える命令が未確認） |
| GameSir Nova 2 Lite | 設定の表示と変更（ボタンの割り当て、トリガー、スティック、振動、ライト、電源）と、今の入力の表示。電源が入っているときだけ一覧に出る。公式ソフト GameSir Connect 1.14.5 が必要 |
| LAMZU INCA 8K（無線の受信機） | お試しで変更できる（DPI、ポーリングレート）。実機では未確認 |
| STORIA Mercury 65 | お試しで変更できる（キーごとのアクチュエーションポイントとラピッドトリガー、ポーリングレート）。実機では未確認 |
| Razer、ロジクール、ASUS、Corsair、HyperX、Glorious、LAMZU、WLmouse、G-Wolves、HITSCAN、SCYROX、Pulsar、ATK、VGN、VAXEE（ZYGEN）、Endgame Gear XM2 8k v2のマウス | ほとんどがお試しで変更できる（DPI、ポーリングレート）。一部は見るだけ。実機では未確認。機種は[対応機種の一覧](docs/supported-devices.md)を参照 |
| Razer、ロジクール、Corsair、Wooting、ATK、MADLIONS、SteelSeries、Keychronのキーボード | Razer、ロジクール、ATK、MADLIONSはお試しで変更できる（明るさ、ポーリングレート）。Corsair、Wooting、SteelSeries、Keychronは見るだけ。実機では未確認。機種は[対応機種の一覧](docs/supported-devices.md)を参照 |

起動すると、つながっている機器の一覧と設定を自動で読み取る。抜き差しや電源の入り切りにも自動で気づく（アプリが前面にあるときだけ）。受信機だけが刺さっていて本体の電源が切れている機器は、一覧に出さない（実機で確かめていない機種は、つながらない理由がわかるように出す）。

変更は、確認画面で許可したときだけ機器に書き込む。書き込めるのは、次のどちらかだけ。

- 確認済み：実機で確かめ、定義ファイルの `writable_releases` に入れたバージョン
- お試し：定義ファイルに `trial = true` と書いた機種。そのPCで書き込みに成功するまでは、注意に同意しないと書き込めず、変更も2件まで。一度成功したら、短い一言だけにする（バージョンや、受信機につないだ本体が変わったら、最初に戻る）

### ファームウェアの更新の案内

このアプリは、ファームウェアの更新をしない。「更新」のタブに、今のバージョン番号と更新前の注意を出し、メーカーの公式ページをブラウザで開けるようにしている。アドレスは `definitions/official/makers.toml` にある。

次の2機種だけは、機器の番号と公式の番号の付け方が同じだと確かめたので、起動したときに公式サイトを1回読み、新しい版が出ていたら知らせる（`src/latest.rs`、定義ファイルの `[latest]`）。

| 機種 | 読む場所 | 比べ方 |
|---|---|---|
| OP1 8k v2 | 公式のダウンロードページ | 更新ファイルの名前に付いている番号 |
| SCYROX V12M Ultra | 公式ツールが使う、更新の確認先 | マウス本体の番号（レシーバーの番号は見ていない） |

読むのは公式サイトだけで、`curl.exe`（Windows付属）を使う。機器の設定は送らないが、IPアドレスと、どの機種のページを読んだかは相手に伝わる。お知らせの「今後は知らせない」か「更新」のタブで止められ、`%LOCALAPPDATA%\perihub\no-firmware-check.txt` に残る。ページの形が変わって読めなくなったら、何も知らせない。

更新すると、`writable_releases` と番号が変わり、確認済みの機種でも、確かめ直すまで見るだけになる。

### GameSirのコントローラーに必要なもの

[GameSir Connect](https://gamesir.com/pages/gamesir-connect-software) の1.14.5が必要。このアプリは、入っている公式ソフトの部品を借りて通信する（部品は同梱しない）。アンインストールすると、コントローラーの設定はできなくなる。公開用のZIPには補助プログラムを入れていないので、コントローラーは使えない。

### 失敗したときと、元に戻す機能

- 書き込む前の設定を、`%LOCALAPPDATA%\perihub\backups` に自動で保存する（機種ごとに30個まで。最初の設定は消さない）
- 書き込んだあとは、少し待ちながら最大4回読み直して確かめる。機器が値を少し丸めただけなら、エラーにせず「今の値」を知らせる
- 失敗したら「書き込む前の設定に戻す」が出る。「本体情報」のタブからは、前の設定を選んで戻せる。一覧には、そのときの設定が今とどう違うかも出す
- 戻せるのは、このアプリで変えられる項目だけ。機器が動かなくなったときは戻せないので、公式ツールを使う
- ロジクールとCorsairの変更は、電源を切ったり抜き差ししたりすると、元に戻ることがある

## 自分で作る（開発する人）

[Rust](https://rustup.rs/) が必要。フォルダーを開いて、次を実行する。

```powershell
cargo run
```

自分のPC用に作る（人に渡すときは、[配布版の作り方](docs/tester-guide.md)で作る。補助プログラム `perihub-pad.exe` は、`perihub.exe` と同じ場所に置く）：

```powershell
cargo build --release
```

```powershell
cd pad-helper; cargo build --release; copy target\i686-pc-windows-msvc\release\perihub-pad.exe ..\target\release\; cd ..
```

テスト：

```powershell
cargo test
```

つないでいる機器から設定を読み取って確かめる（書き込みはしない）：

```powershell
cargo test read_connected_devices -- --ignored --nocapture
```

画面を開かずに、見た目を画像で保存する：

```powershell
$env:PICTURES = "$env:TEMP"; cargo test save_pictures -- --ignored
```

機器に命令を送らず、見本データで画面だけを見る：

```powershell
cargo run -- --demo
```

## フォルダの中身

- `definitions`：機種ごとの定義ファイル。画面の項目はここから作られる
- `definitions/families`：同じ通信のしかたの機種を、1つにまとめた定義ファイル。`trial` がないものは見るだけ
- `docs`：対応機種の一覧、パッチノート（`releases`）、LAMZUとSTORIAの調査結果と、配布版の作り方
- `tools/post-discord.sh`：Discordへの投稿
- `src/op1.rs`：OP1との通信。送る命令は「今の設定を返して」と「この設定を保存して」だけ
- `src/key_test.rs`、`src/key_input.rs`：キーの入力テストの画面と、キー入力の受け取り（入力は変えない）
- `src/color.rs`：機種ごとに違う色のデータの変換
- `src/pulsar.rs`、`src/scyrox_v12.rs`、`src/scyrox_dongle.rs`：各機種との通信。使う命令は一覧にあるものだけ
- `src/lamzu.rs`、`src/storia.rs`：LAMZUとSTORIAとの通信
- `src/aurora.rs`、`src/compx.rs`、`src/razer.rs`、`src/logitech.rs`、`src/vaxee.rs`、`src/pulsar_xs1.rs`、`src/asus.rs`、`src/corsair.rs`（キーボードも）、`src/hyperx.rs`、`src/glorious.rs`：公開資料をもとに足したマウスとの通信。書き込めるのは、DPI・レート・使用中の段階・キーボードの明るさだけ。画面に渡すデータの並びは `src/mouse.rs`
- `src/wooting.rs`、`src/atk_keyboard.rs`、`src/steelseries.rs`、`src/keychron.rs`：公開資料をもとに足したキーボードとの通信。書き込めるのは、`atk_keyboard.rs` のレートだけ
- `src/lock.rs`：アプリを2つ開いたときに、同じ機器と同時に通信しないようにする
- `tools/licenses.sh`：使っている部品のライセンスを `docs/licenses.txt` にまとめる（部品を変えたら作り直し、ZIPに入れる）
- `src/latest.rs`：新しいファームウェアが出ているかの確認
- `src/update.rs`、`definitions/official`：更新の案内と、メーカーの公式ページの一覧
- `src/backup.rs`：書き込む前の設定の保存
- `src/virtual_device.rs`：書き込まれた内容を覚える、テスト用の偽の機器
- `src/gamesir.rs`、`pad-helper`：GameSirとの通信。公式ソフトの部品が32ビットなので、32ビットの補助プログラムを通す
- `src/link.rs`：通信口を開く処理と、書き込むときの共通の手順（読み直して確認、送信、もう一度読み直して確認）
- `src/protocol.rs`：定義ファイルに合わせて、機種ごとの通信へ振り分ける
- `src/keyboard.rs`、`src/keys_view.rs`：キーごとの設定の範囲と、キーボードの絵
- `src/pad_view.rs`、`src/pad_input.rs`：コントローラーの絵と、今の入力の表示（入力は変えない。振動を試すときだけ、一時的に振動させる）
- `src/pad_mapping.rs`、`pad-helper/src/keys.rs`：コントローラーのボタンの割り当ての画面と、選べる範囲（範囲は補助プログラムと共通）
- `src/scyrox.rs`：SCYROXの2方式で共通の、設定データの並び
- `src/button.rs`：ボタンの役割とクリック設定
- `src/edit.rs`：書き込む前に、許された変更だけかを確かめる
- `src/app.rs`、`src/widgets.rs`、`src/theme.rs`：画面
- `src/icon.rs`、`assets`、`build.rs`：アプリのアイコン
- `src/snapshot.rs`：画面を開かずに、見た目を画像にする（テスト用）

## ルール

- 公式ツールにある設定項目と値の範囲だけを扱う
- ファームウェア更新、カーネルドライバー、入力の改変はしない
- 機種ごとの違いは定義ファイルに分け、UIは定義から自動生成する
- 実機で確かめていない機種は「お試し」として、注意に同意したときだけ書き込む。安全な書き方がわからない機種は、見るだけにする
- 機器に書き込む前に、変更内容を説明して許可を取る
- 工場出荷時の状態に戻す命令とペアリングの命令は使わない

## ゲームの規約についての注意

- コントローラーの「連射」「押すたびにオン・オフ」「複数のボタンを同時に押す」は、オンラインゲームや大会で禁止のことがある。選ぶと、画面と書き込む前の確認に注意が出る
- Counter-Strike 2の公式サーバーでは、Snap Tapのような「入力の自動化」が検知されると、試合から外される（[Valveの更新履歴](https://store.steampowered.com/news/app/730/view/6500469346429600836)）。このアプリには、この機能を変える項目はない
- 仮想のUSB機器やカーネルドライバーは使わない。実機のない機種は、テストのプログラムの中だけで動く偽の機器で確かめている

## わかっている制限

- 同じ機種を2台つなぐと、一覧では1台にまとめて表示される
- HIDに対応していないUSB DACは表示されない
- ボタンに割り当てるキーに、記号のキーは選べない（キーボードの種類で文字が変わるため）
- 縦と横で違うDPIを設定した段階は、数字を変更できない（SCYROX V12M Ultraでは、1つでもあるとDPI全体を変更できない）
- キーの入力テストは、公式ツールにはない機能。画面を開いている間だけ、そのキーボードのキーを見る（ほかのアプリを使っている間は見ない。記録も保存もしない）。Fnキーは調べられない
- Pulsarは日本語配列だけに対応。使用中のプロファイルの設定だけを扱う
- コントローラーを2台以上つなぐと、今の入力の表示は最初の1台のものになる
- スティックのカーブの「カスタム」は、表示だけ（作るのは公式ソフト）
- コントローラーのマクロは作れない。マクロが入っているL4・R4は表示だけ（変えるのは公式ソフト）

## ライセンス

- このアプリ自体のライセンスは、まだ決めていない。決めるまでは、作者の許可なしにコードを使い回したり、配り直したりしないでほしい
- 使っている部品のライセンスは [docs/licenses.txt](docs/licenses.txt) にある。配布するZIPにも入れている

## 不具合を見つけたら

機種名、つなぎ方（ケーブルかレシーバーか）、「本体情報」のタブの「機器のバージョン番号」、出たエラーを書いて知らせてほしい。

## 参考

OP1の設定データの並びは [egctl](https://github.com/Creationsss/egctl)（AGPL-3.0-or-later）の解析結果を参考にし、実機のデータと公式ソフト（Configuration Tool V1.04）の画面と処理で確かめた。コードは流用せず、独自に書いている。

PulsarとSCYROXの命令、値の範囲、キーの場所は、公式のWebツール（[Bibimbap](https://bb.pulsar.gg/)、[S-center](https://www.scyrox.net/)、[S-center V12用](https://gaming.scyrox.net/)）の処理を調べて合わせた。LAMZUとSTORIAも同じ方法で、根拠は `docs` にまとめた。

公開資料をもとに足した機種は、OpenMouse（[mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol)、[keyboard-protocol](https://github.com/OpenMouse-Project/keyboard-protocol)）、[OpenRazer](https://github.com/openrazer/openrazer)、[libratbag](https://github.com/libratbag/libratbag)、[Solaar](https://github.com/pwr-Solaar/Solaar)、[ckb-next](https://github.com/ckb-next/ckb-next)、[G-Helper](https://github.com/seerge/g-helper) から、命令の番号やデータの並びなどの事実だけを参考にした。コードは流用せず、独自に書いている。
