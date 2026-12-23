# 対応機種の一覧（2026-12-23に追加した分）

[mouselog.jp](https://mouselog.jp/) のレビュー件数が多い機種から足し、そのあと、プロの使用率が高い機種とAmazonでよく売れている機種を足した。件数は2026-12-23に数えたもの。

**追加した機種は、読み取りも書き込みも、実機ではまだ確かめていない**（SCYROX V6の8Kレシーバーと、下に書いたロジクール PRO X Wirelessだけは、一部を確かめた）。 公開資料に合わせて作り、テストの中だけで動く偽の機器で確かめた。

| 種類 | 意味 |
|---|---|
| 確認済み | 実機で書き込みを確かめた。OP1 8k v2、PCMK 2 HE TKL、SCYROX V12M Ultra、GameSir Nova 2 Liteだけ |
| お試し | 書き込めるが、実機での確認がまだ済んでいない。そのPCで一度書き込みに成功するまでは、注意に同意しないと書き込めず、変更も2件まで |
| 見るだけ | 安全な書き方を確かめられないので、変更できない |

書き込む前の設定は、PCに自動で保存する。設定がおかしくなったら「この設定に戻す」で戻せる。ただし、戻せるのはこのアプリで変えられる項目だけで、機器が動かなくなったときは戻せない。

見るだけにした理由：

| 機種 | 理由 |
|---|---|
| Wooting | 保存するまでの手順の一部しか、資料で確かめられない |
| SteelSeries Apex | 書く前に今の設定を消す手順なので、途中で失敗すると設定が壊れる |
| Keychron HE | 選べる範囲が資料になく、書き込みも確かめられていない |
| ロジクール G600 | プロファイル全体を書き直す必要があり、ほかの設定を壊すおそれがある |
| Corsairのキーボードと、SCIMITAR以外のマウス | 書き方が機種で違い、資料で確かめられない |
| ATK A9 Ultimate、R1（ケーブル） | 保存の手順がほかの機種と違う |
| Endgame Gear XM2 8k v2 | OP1 8k v2と同じ並びだが、実機の版の番号がわからない |

- 表の「お試しで変えられる設定」は、マウスかキーボードが対応しているものだけ画面に出る。DPIは26000まで

- 登録したUSBの番号：マウス 468個（XM2 8k v2を除く）、キーボード 496個。1つの機種が、ケーブルと受信機で別の番号を持つことが多い
- Pulsar、ATKなどは、受信機が共用なので、つながっている本体の名前も表示する
- 受信機の種類によっては読めないことがある（公開資料に番号がある受信機だけに対応）
- ロジクールのPRO X Wireless（LIGHTSPEEDレシーバー）は、2026-12-23に実機で読み取れた。ポーリングレートの変更は、マウスに断られた（設定は変わっていない）。本体に保存した設定（オンボードメモリー）で動いていたため。0.9.3で切り替えられるようにし、実機でオン・オフの切り替えと、オフの間のレートの変更（1000→500→125→1000 Hz）を確かめた。DPIの変更は未確認。0.9.4から、オンのままDPIやレートを変えると、一緒にオフにする（これも実機で確かめた）。本体に保存した中身は、読み書きしない
- ロジクールのG703は、2026-12-23に、友達のPCで動いたと報告があった。つなぎ方はケーブルで、エラーは出なかった。使ったアプリの版と、読み取りだけか変更もできたかは、まだ聞いていない。「お試し」のまま
- 表の「CL」はCrazyLight、「HE」「TMR」は磁気式の略

## ランキング上位のマウス（レビュー2件以上）

| 件数 | 機種 | 見られる設定 |
|---:|---|---|
| 26 | Razer Viper V3 Pro | DPI、ポーリングレート |
| 23 | ロジクール PRO X2 SUPERSTRIKE | 今のDPI、ポーリングレート |
| 20 | LAMZU MAYA X | DPI、ポーリングレート |
| 17 | Endgame Gear OP1 8k v2 | **前から対応**（表示と変更） |
| 17 | SCYROX V6 | DPI、ポーリングレート |
| 16 | ロジクール PRO X SUPERLIGHT 2c | 今のDPI、ポーリングレート（受信機の番号が資料になく、ほかの機種と共通なら読める） |
| 15 | Razer Viper V4 Pro | DPI、ポーリングレート |
| 14 | Pulsar X2N CrazyLight Mini | DPI、ポーリングレート |
| 14 | ロジクール PRO X SUPERLIGHT | 今のDPI、ポーリングレート |
| 13 | ロジクール PRO X SUPERLIGHT 2 DEX | 今のDPI、ポーリングレート |
| 13 | Razer DeathAdder V4 Pro | DPI、ポーリングレート |
| 12 | ロジクール PRO X SUPERLIGHT 2 | 今のDPI、ポーリングレート |
| 12 | Razer DeathAdder V3 Pro | DPI、ポーリングレート |
| 10 | HITSCAN HYPERLIGHT | DPI、ポーリングレート |
| 10 | Pulsar eS FS-1 | DPI、ポーリングレート |
| 10 | ZYGEN（VAXEE）NP-01S Ergo | DPI、ポーリングレート |
| 10 | ZYGEN（VAXEE）NP-01S V2 | DPI、ポーリングレート |
| 9 | VAXEE E1 | DPI、ポーリングレート |
| 8 | WLmouse BEAST X MINI | DPI、ポーリングレート |
| 7 | LAMZU INCA | DPI、ポーリングレート |
| 6 | Pulsar X2 CrazyLight Mini | DPI、ポーリングレート |
| 6 | G-Wolves HTS Ultra 8K | DPI、ポーリングレート |
| 6 | Razer Viper Mini Signature Edition | DPI、ポーリングレート |
| 6 | G-Wolves HTS Plus 4K | DPI、ポーリングレート |
| 6 | VAXEE XE | DPI、ポーリングレート |
| 6 | WLmouse HUAN | DPI、ポーリングレート |
| 5 | G-Wolves LYCAN 8K | DPI、ポーリングレート |
| 5 | VAXEE NP-01S V3 | DPI、ポーリングレート |
| 5 | Razer DeathAdder V3 HyperSpeed | DPI、ポーリングレート |
| 5 | SCYROX V8 | DPI、ポーリングレート |
| 4 | VAXEE NP-01 Ergo、ZYGEN NP-01 | DPI、ポーリングレート |
| 4 | Pulsar X2N CrazyLight Medium、BUZZ-X、Susanto-X | DPI、ポーリングレート |
| 4 | ATK F1 Extreme | DPI、ポーリングレート |
| 4 | G-Wolves HTR、VUK | DPI、ポーリングレート |
| 4 | WLmouse BEAST X MAX | DPI、ポーリングレート |
| 4 | Razer DeathAdder V3 | DPI、ポーリングレート |
| 3 | G-Wolves HTS Plus Pro 8K、HTS Plus 8K、HTX Mini 8K、HTX 4K | DPI、ポーリングレート |
| 3 | LAMZU PARO、THORN V2 | DPI、ポーリングレート |
| 3 | Pulsar ZywOo Gen.2、TenZ、X2H Mini、X2H CrazyLight Mini、VSPO! | DPI、ポーリングレート |
| 3 | VAXEE XE-S、ZYGEN NP-01S | DPI、ポーリングレート |
| 3 | WLmouse YING、BEAST G、BEAST X | DPI、ポーリングレート |
| 3 | ロジクール G703 | 今のDPI、ポーリングレート |
| 2 | G-Wolves Fenrir Pro 8K、Fenrir Max 8K | DPI、ポーリングレート |
| 2 | Pulsar X2H CrazyLight Medium、X2F、Jinggg-X | DPI、ポーリングレート |
| 2 | ロジクール PRO X3 SUPERSTRIKE | 今のDPI、ポーリングレート |
| 2 | Razer Cobra Pro、Viper V3 HyperSpeed | DPI、ポーリングレート |
| 2 | ATK Z1 Pro Max | DPI、ポーリングレート |
| 2 | WLmouse BEAST X MINI PRO | DPI、ポーリングレート |

「今のDPI」は、段階の一覧ではなく、今使っている1つの値だけを表す。

ランキングの3件にある「XM2 8k」とは別の、XM2 8k **v2** も、OP1 8k v2と同じ並びなので、見るだけで足した。

## 対応できなかった機種

| 機種 | 最も多い件数 | 理由 |
|---|---:|---|
| ZOWIE（ZA13-C、EC1-DW、ZA12-Cなど） | 8 | PCで変える設定がない（本体のボタンで変える） |
| Ninjutso Sora V2、V3 | 6 | 公開資料に、実機で確かめた記録がない |
| SyLical HELIX、Sprime PM1、AIM1（VELA、時雨）、CRDRAKO KO-ONE、OUTSET AX、Waizowl、Pwnage、Xtrfy、MelGeek、Orbital Works、INZONE、ELECOM | 6 | 通信のしかたの公開資料が見つからない |
| Darmoshark M5、M9、Attack Shark R6、VGN Dragonfly Y2 Master+、Keychron M4 | 5 | 通信のしかたの公開資料が見つからない |
| Finalmouse 各種 | 4 | 公開資料に、実機で確かめた記録がない |
| WALLHACK M-001、MCHOSE A5 | 3 | 公開資料に、実機で確かめた記録がない |
| Endgame Gear OP1w 4k（v2も）、XM2 8k（v2ではないもの）、XM1r | 3 | OP1 8k v2とは設定の並びが違い、今回は後回しにした |
| Pulsar Xlite v4 | 2 | 機種の番号が資料にない |
| REALFORCE、DrunkDeerなどのキーボード | — | 通信のしかたの公開資料が見つからない |

## プロの使用率が高い機種、Amazonでよく売れている機種

プロの使用率は [prosettings.net](https://prosettings.net/guides/gaming-mouse/)（[キーボード](https://prosettings.net/guides/gaming-keyboard/)）、Amazonの売れ筋は [ねとらぼの紹介記事](https://nlab.itmedia.co.jp/fav/articles/3930370/)（[キーボード](https://nlab.itmedia.co.jp/fav/articles/3930902/)）などを2026-12-23に見て選んだ。順位の表は写していない。

| 選んだ理由 | 機種 | 見られる設定 |
|---|---|---|
| プロ | ロジクール PRO X SUPERLIGHT、2、2 DEX、SUPERSTRIKE | 今のDPI、ポーリングレート |
| プロ | Razer Viper V3 Pro、Viper V4 Pro、DeathAdder V4 Pro | DPI、ポーリングレート |
| プロ | Wooting 60HE+、60HE v2、80HE、80HE+ | 作動点、ラピッドトリガー、感度 |
| プロ | Razer Huntsman V3 Pro TKL（**今回追加**）、Huntsman V3 Pro Mini | 明るさ |
| プロ、Amazon | ロジクール PRO X TKL RAPID | ポーリングレート、明るさ（ある機種だけ） |
| Amazon | ロジクール G304 / G305、G703、G203、G102、G403、G502 | 今のDPI、ポーリングレート |
| Amazon | ロジクール G600（**今回追加**） | DPI、ポーリングレート |
| Amazon | Razer Cobra、Basilisk V3 | DPI、ポーリングレート |
| Amazon | Razer DeathAdder Essential（**今回追加**） | 今のDPI、ポーリングレート |
| Amazon | Razer Tartarus V2（**今回追加**） | 明るさ |
| Amazon | Pulsar PCMK 2 HE TKL | **前から対応**（表示と変更） |

有名なメーカーのうち、ASUS、Corsair、HyperX、Gloriousの機種も足した（下の表）。

### 対応できなかった機種

| 機種 | 理由 |
|---|---|
| ASUS ROG Falchion Ace 75 HE、MonsGeek FUN60 Pro、AIM1のキーボード、ロジクール G PRO（G-PKB-002）・G213・G231r、AULA F75・F99、iClever、e元素、Redragon、HyperX Alloy Core | 通信のしかたの公開資料が見つからないか、設定を読む方法が載っていない |
| SteelSeries Rival、Aerox | 設定を書くことしかできず、今の値を読めない |
| Attack Shark X3、X11 | USBの番号をほかのメーカーと共用していて、機種を見分けられない |
| Glorious Model O Wirelessなどの古い無線 | 今の値を読めない |
| ASUSの「Omni」受信機 | 読み方の資料はあるが、今回は後回しにした。ケーブルでつなげば読める機種がある |
| ASUS ROG Chakram X、Strix Impact II、TUF M4 Air など | 資料どうしでDPIの計算が食い違い、間違った値を出すおそれがある |

## 追加したマウスのすべて

| メーカー | 機種 | 見られる設定 | お試しで変えられる設定 |
|---|---|---|---|
| Razer | Viper V4 Pro、Viper V3 Pro、Viper V3 Pro SE、Viper V3 HyperSpeed、Viper V2 Pro、Viper Mini SE、Viper、Viper Ultimate、Viper Mini、Viper 8KHz、DeathAdder V4 Pro、DeathAdder V4 Pro カーボン版、DeathAdder V3、DeathAdder V3 Pro、DeathAdder V3 Pro（新しい版）、DeathAdder V3 HyperSpeed、DeathAdder V2 Pro、DeathAdder V2 Mini、DeathAdder V2 X HyperSpeed、Cobra Pro、Cobra HyperSpeed、Cobra、Basilisk V3、Basilisk V3 Pro、Basilisk V3 35K、Basilisk V3 Pro 35K、Basilisk V3 Pro 35K Phantom Green、Basilisk V3 X HyperSpeed、Naga Pro、Naga V2 Pro、Naga V2 HyperSpeed、Naga V3 Pro、Orochi V2、HyperPolling Wireless Dongle、Pro Click、Pro Click Mini、Pro Click V2、Pro Click V2 Vertical、Orochi V2 2026、Basilisk Mobile、Naga X、DeathAdder V2 Lite、Atheris、Basilisk Essential、Lancehead、Lancehead TE、Lancehead Wireless、Basilisk X HyperSpeed、DeathAdder V2、DeathAdder Elite、Basilisk、Naga Hex V2、Mamba Wireless、Basilisk V2、Naga Left-Handed、DeathAdder Essential、DeathAdder Chroma、DeathAdder 3500、Naga Trinity、Naga Chroma、Abyssus Essential、Abyssus V2、Diamondback Chroma、Mamba、Mamba TE、Basilisk Ultimate、Mamba Elite | DPI、ポーリングレート（古い機種は、今のDPIだけ） | DPI、使用中の段階、ポーリングレート |
| ロジクール | PRO X SUPERLIGHT、PRO X SUPERLIGHT 2、PRO X SUPERLIGHT 2 DEX、PRO X2 SUPERSTRIKE、PRO 2、PRO Wireless、PRO、PRO HERO、G203 PRODIGY、G203 LIGHTSYNC、G102、G502、G502 Proteus Spectrum、G502 HERO、G502 LIGHTSPEED、G502 X、G502 X LIGHTSPEED、G502 X PLUS、G402、G302、G303、G303 Shroud Edition、G403、G403 LIGHTSPEED、G403 HERO、G703、G703 HERO、G705、G900、G903、G903 HERO、MX518、LIGHTSPEEDレシーバー、PRO X3 SUPERSTRIKE、Logi Boltレシーバー | 今のDPI、ポーリングレート | 今のDPI、ポーリングレート（電源を切ったり抜き差しすると戻ることがある） |
| ロジクール | G600 | DPI、ポーリングレート | **見るだけ** |
| ASUS | ROG Harpe Ace Aim Lab Edition、ROG Harpe Ace Mini、ROG Keris Wireless AimPoint、ROG Keris Wireless、ROG Keris、ROG Gladius III Wireless AimPoint、ROG Gladius II、ROG Gladius II Origin、ROG Chakram、ROG Chakram Core、ROG Spatha X、ROG Strix Impact III、ROG Strix Impact、ROG Pugio、TUF GAMING M3、TUF GAMING M3 Gen II、TUF GAMING M5 | DPI、ポーリングレート | DPIの段階、ポーリングレート、使用中の段階（Keris、Chakram、TUF M3 Gen IIは不可） |
| Corsair | IRONCLAW RGB WIRELESS、SCIMITAR RGB ELITE、SCIMITAR ELITE WIRELESS SE、SLIPSTREAM WIRELESS | 今のDPI、ポーリングレート | SCIMITAR RGB ELITEだけ、今のDPI（抜き差しすると戻る）。ほかは**見るだけ** |
| HyperX | Pulsefire Haste | DPI | DPIの段階、使用中の段階 |
| HyperX | Pulsefire Haste 2 Wireless | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| HyperX | Pulsefire Haste 2 S | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| Glorious | Model O / O-、Model D / D-、Model O Eternal | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| LAMZU | MAYA X、TACHI、INCA、MAYA、PARO、THORN、THORN V2、TACHI LITE、MAYA X V2、ATLANTIS OG CHAMPION、ATLANTIS MINI、MAYA M、MAYA M / THORN V2（54H20）、THORN V2（54H20）、DM198、DM198 / MAYA / ORCUS、MAYA X（54H20）、MAYA（54H20）、ORCUS、MAYA X（LM20）、LM20の機種（MAYA X、MAYA、INCA V2など）、MAYA M（LM20）、MAYA（LM20）、ORCUS V2、LX11、INCA V2、MINI（LM20） | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| WLmouse | BEAST X V2、BEAST G、HUAN、BEAST MIAO、BEAST MINI PRO、BEAST X PRO、STRIDER、YING、SWORD X、BEAST X MAX、BEAST X、BEAST X MINI、1Kレシーバー | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| G-Wolves | VUK、HTS Ultra、HTR、HTR Pro、Fenrir、Fenrir Max、HTX Mini、HT-S2、HT-S2 Pro、HTS Plus、HTX、HSK Pro、HSK Plus、HSK Lite、HSK Pro ACE、HTS Plus ACE、HTX ACE、HSK Plus ACE、HT-S ACE | DPI、ポーリングレート | DPIの段階、ポーリングレート |
| G-Wolves | 8Kレシーバー、HTX Ultra、HTS Plus Pro、HTS Plus、Lycan、Fenrir Pro、HTX Mini、WARG、HTX Mini Asym、Fenrir Asym | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| HITSCAN | HYPERLIGHT | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| HITSCAN | HYPERLIGHT X、HYPERLIGHT N | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| SCYROX | V6 / V8、V8S | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| Pulsar | CrazyLight 8Kドングル、X2 / Xlite など、受信機で使う本体：X2 CL Mini、TenZ Signature Edition、TenZ、X VSPO! Aizawa Ema、X2 CL Mini T1 Edition、X2 CL Mini PRX Edition、X2 CL Mini Boardzy Edition、X2 CL Mini Randomfrankp Edition、Xlite CL Mini、X3 CL Mini、X3 LHD CL Mini、X2H CL Mini、X2N CL Mini、X2 CL Medium、X2 Mini Pulsar By You XS-1、X2H CL Medium、X2H Medium Pulsar By You XS-1、X2A Medium Pulsar By You XS-1、X2A Mini Pulsar By You XS-1、Xlite Mini Pulsar By You XS-1、Xlite CL Medium、Xlite Large Pulsar By You XS-1、Lab. X2F、TenZ Signature RED、JV-X Pro Series、Susanto-X Pro Series、X2 CL 5th Anniversary Edition、X2 CL WildScape Desert Edition、X2 CL Mini Forest、X2 CL Mini WildScape Ocean Edition、X VSPO! Asumi Sena、X VSPO! Hanabusa Lisa、X VSPO! Ichinose Uruha、X VSPO! Kaga Sumire、X VSPO! Kisaragi Ren、X VSPO! Kogara Toto、X VSPO! Komori Met、X VSPO! Kurumi Noah、X VSPO! Kaga Nazuna、X VSPO! Nekota Tsuna、X VSPO! Kaminari Qpi、X VSPO! Sendo Yuuhi、X VSPO! Shinomiya Runa、X VSPO! Shiranami Ramune、X VSPO! Tachibana Hinano、X VSPO! Tosaki Mimi、X VSPO! Tsumugi Kokage、X VSPO! Yakumo Beni、X VSPO! Yano Kuromu、X VSPO! Yumeno Akari、X VSPO! Amayui Moka、X VSPO! Choya Hanabi、Lab. X2F 5th Anniversary Edition、ZywOo The Chosen Mouse Gen.2、X3 CL Medium、X3 LHD CL Medium、X2N CL Medium、X2 CL Medium The Finals Edition、X2 CL Medium THE GRAND MAJOR 2025 Edition、X2 CL Medium Bruce Lee 85th Edition、X2 CL Mini Bruce Lee 85th Edition、X2 CL Medium PRX Pacific Gold Edition、X2 CL Medium Pokemon Pikachu Edition、X2 CL Mini Pokemon Pikachu Edition、X2 CL Mini Pokemon Mew-Two FF Edition、X2 CL Medium BlueArchive Hoshino Edition、X2 CL Medium BlueArchive Shiroko Edition、X2 CL Medium BlueArchive Nonomi Edition、X2 CL Medium BlueArchive Hoshino FF Edition、eS FS-1 Medium、BUZZ-X Pro Series - MOON GRAY、STA-X Pro Series - STEALTH BLACK、CARPE-X Pro Series - CARP ORANGE、X2 CL Mini PRX Pacific Gold Edition、X2H CL Mini BadSeedTech Edition、X2H CL Medium BadSeedTech Edition、Jinggg-X Pro Series、Feinmann F01 Noctua Edition、X3 CL Desert、X3 CL Medium Desert、X3 LHD CL Medium Desert、X2N CL Mini Ocean、X2N CL Medium Ocean、TenZ 2.0 Mini Misty Blue、X2 CL Medium Forest、TenZ Signature Edition 2.0 Mini、Susanto-X 2.0 Large Black、Xlite CL Rock、X2H CL Volcano、Xlite CL Medium Rock、X2H CL Medium Volcano、Susanto-X 2.0 Large Phantom Jungle、TenZ Signature Edition 2.0 Medium、TenZ 2.0 Medium Misty Blue、Susanto-X 2.0 Medium Phantom Jungle、Susanto-X 2.0 Medium Black、X2F CL Black、eS FS-1 GT Silver、eS FS-1 Tournament Red、eS FS-1 Tournament Blue、X2 CL Mini Shibuki、X2 CL Mini Yuni、X2 CL Mini Mashiro、ZywOo The Chosen Mouse Gen.3 Mini、ZywOo The Chosen Mouse Gen.3 Medium、X2 CL 2 Mini 2026 PRX Edition、X2 CL 2 Medium 2026 PRX Edition、Xlite Wireless、Xlite Mini、X2 Mini、X2 Mini Bruce Lee、X2 Bruce Lee、Xlite V3、X2A、X2A Mini、X2V2、X2V2 Mini、X2H、X2H Mini、Xlite V3 Mini、Xlite V3 Large、Xlite V3 Custom Optical、Xlite V3 Custom Mech、X2 Custom Optical、X2 Custom Mech | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| Pulsar | X2A v3、XS-1のマウス、X3 M、8Kドングル | 今のDPI、ポーリングレート | 今のDPI |
| ATK | A9 Air、A9 Air +、A9 MAG、A9 Mini、A9 Mini +、A9 Mini SPRIGATITO Edition、A9 NB ULTRA、A9 NB ULTRA +、A9 Plus NK、A9 Pro Max、A9 Ultimate、A9 Ultimate +、A9 Ultimate Silent、A9 Ultra、A9 Ultra Max 2.0、A9 Ultra Max 2.0 Tri-Mode、A9 Wireless Charging、DRAGONFLY F1 V2 PRO MAX、DRAGONFLY F1 V2 Plus NK、Duckbill EXTREME、Duckbill Ultra、F1 EXTREME、F1 EXTREME 2.0、F1 LEVIATAN、F1 LEVIATAN 2.0、F1 PRO、F1 PRO MAX、F1 Ultimate、F1 Ultimate 2.0、F1 Ultimate 2.0 +、F1 Ultra、F1 Ultra Max 2.0、F1 V3 EXTREME +、F1 V3 LEVIATAN +、F1 V3 PIKACHU Edition、F1 V3 ULTIMATE、F1 V3 ULTIMATE +、FIERCE X、Flow 7、Ghost EXTREME、Ghost EXTREME +、Ghost Ultimate、Ghost Ultimate +、MAD R、MAD R +、MAD R MAJOR、MAD R MAJOR+、PHANTOM ULTIMATE、VXE R1、VXE R1 PRO、VXE R1 PRO MAX / R1 PRO、VXE R1 PRO MAX、VXE R1 Ultra、VXE R1SE+、VXE R1SE+ Silent、U2 MINI、U2 Mini 2.0、U2 Mini 2.0 +、U2 Plus NK、U2 Pro Max、U2 Ultimate、U2 Ultimate 2.0、U2 Ultimate 2.0 +、U2 Ultra、U2 Ultra Max 2.0、X EXTREME、X1 Air +、X1 EXTREME、X1 EXTREME 2.0、X1 EXTREME 2.0 +、X1 EXTREME GT、X1 Lite、X1 MAG、X1 PRO、X1 PRO MAX、X1 S NK、X1 Ultimate、X1 Ultimate 2.0、X1 Ultimate 2.0 +、X1 Ultimate 2.0 Silent、X1 Ultra、X1 Ultra Max 2.0、Y9 PRO MAX、Y9 Plus NK、Y9 Ultimate、Y9 Ultimate +、Z1 PRO、Z1 PRO MAX、Z1 Ultimate 2.0、Z1 Ultimate 2.0 +、Z1 Ultra、ZERO、ZERO EX、ZERO EX +、8Kレシーバー、MAD、1Kレシーバー、VXE R1 / R1 Pro | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート。A9 UltimateとR1（ケーブル）は**見るだけ**。R1系の1Kレシーバーは、本体の種類によって不可 |
| VGN | Dragonfly F2 Master+ | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| VAXEE | レシーバー、XE、NP-01S、AX、NP-01、XE-S、XE-S-L、Ninjutso Sora（共作）、E1、NP-01S V2、XE V2、NP-01S Ergo、NP-01S V3、NP-01 Ergo | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート（500 Hzと1000 Hz） |
| Endgame Gear | XM2 8k v2 | OP1 8k v2と同じ項目 | **見るだけ** |
| LAMZU | INCA 8K（無線レシーバー） | DPI、ポーリングレート | DPIの段階、使用中の段階、ポーリングレート |
| SCYROX | V6、V8（8Kレシーバー） | DPI、ポーリングレート、センサー、ボタンなど | 左と同じ |

## 追加したキーボードのすべて

| メーカー | 機種 | 見られる設定 | お試しで変えられる設定 |
|---|---|---|---|
| Razer | Huntsman V2 Analog、Huntsman Mini Analog、Huntsman V3 Pro、Huntsman V3 Pro Mini、Huntsman V3 Pro 8KHz、Huntsman V3 HE Magnetic TKL、Huntsman V3 Pro TKL、Tartarus V2、Tartarus Pro、Huntsman V2、Huntsman V2 TKL、BlackWidow V4、BlackWidow V4 Pro、BlackWidow V4 75%、BlackWidow V4 TKL HyperSpeed、BlackWidow V4 Low Profile TKL HyperSpeed、BlackWidow Elite、Cynosa V2、Ornata V2、Ornata V3、Ornata V3 X、Ornata V3 TKL、BlackWidow V3 Mini、BlackWidow V4 Mini、BlackWidow V4 X、Joro、Reclusa X Mini 65%、BlackWidow Lite、Huntsman Elite、Huntsman TE、Huntsman Mini、BlackWidow (2019)、Huntsman、BlackWidow Essential、Cynosa Chroma、Cynosa Lite、BlackWidow V3、BlackWidow V3 TKL、BlackWidow V3 Pro、DeathStalker V2、Huntsman Mini JP、Cynosa Chroma Pro、Ornata Chroma、Ornata、DeathStalker V2 Pro、DeathStalker V2 Pro TKL | 明るさ（一部はポーリングレートも） | 明るさ（速いレートの機種はポーリングレートも） |
| ロジクール | PRO X TKL RAPID、PRO X TKL、PRO X 60、G515 LIGHTSPEED TKL、G515 TKL、G515 RAPID TKL、G915、G915 X、G915 X LIGHTSPEED、G915 X LIGHTSPEED TKL、G713、G715、G316、G316 X、G517 | ポーリングレート、明るさ（ある機種だけ） | ポーリングレート、明るさ（電源を切ったり抜き差しすると戻ることがある） |
| Corsair | K100 RGB、K95 RGB PLATINUM XT、K70 RGB PRO、K70 RGB TKL、K70 CORE RGB、K65 RGB MINI、K60 RGB PRO、K60 PRO、K60 PRO TKL、K57 RGB WIRELESS、K55 RGB PRO、K55 RGB PRO XT | ポーリングレート、明るさ | **見るだけ** |
| Wooting | Two HE（ARM）、60HE（ARM）、60HE+、60HE v2、80HE、80HE+、UwU、UwU RGB | 作動点、ラピッドトリガー、感度 | **見るだけ** |
| ATK | RS7、ATK68 V2 Pro、EDGE 60HE ULTIMATE、EDGE75、RS6 Ultra、ATK68 V3、A87 PRO、EDGE 63HE ULTIMATE、A98、RS7 V2 Ultra、ATK68 RX、ATK60 RX、RS6 Air、RS7 Turbo、RS6 +、RS7 Air、RS8 Air、RS8 TURBO、A87 Ultra、A87 Ultra 2.4G、A98 Ultra、A98 Ultra 2.4G、V75X Ultra、V75X Ultra 2.4G、RS8 Neo、RS8 Neo 2.4G、RS6 Cube、VELOTA FUZZY 60 V2、RS 63 Air、VELOTA FUZZY 63、ATK Keyboard | ポーリングレート、ライトが消える時間、反応しない範囲 | ポーリングレート |
| MADLIONS | MAD68 HE | ポーリングレート、ライトが消える時間、反応しない範囲、作動点、ラピッドトリガー | ポーリングレート |
| SteelSeries | Apex Pro TKL (2023) | 作動点、ラピッドトリガーがオンのキーの数 | **見るだけ** |
| Keychron | P1 HE DAYZ、J3 HE ANSI、J2 HE 8K ANSI、J8 HE 8K ANSI、J8 HE 8K ISO、J8 HE 8K JIS、J14 HE ANSI、J12 HE ANSI、J5 HE ANSI KNOB、J4 HE ANSI、J15 HE ANSI、V1 HE ANSI Knob、C3 Pro HE ANSI RGB、V6 HE ANSI KNOB、J5 TMR ANSI KNOB、J5 HE 8K ISO、J2 TMR、C100 HE 8K ANSI、T2 HE、J2 TMR ANSI KNOB、eX75 HE 8K ANSI、eX67 HE 8K ANSI、eX99 HE 8K ANSI、J3 TMR ANSI、J3 TMR ANSI Silent、C75 TMR 8K JIS、F4 HE 8K、Carbon 60 HE 8K、Carbon 68 HE 8K、F6 HE 8K、C65 HE 8K ANSI、C6 HE 8K ANSI、Q17 HE Knob、C75 HE ANSI WHITE、EX75 HE Lite ANSE Red、Carbon0 HE 8K、C75 HE 1K ANSI WHITE、Z2-60 HE 8K、K18 HE ANSI Knob、Q17 HE ANSI Knob、Carbon 75 HE 8K、J5 HE 8K、K20 HE 8K、C100 HE 8K ISO、Carbon 87 HE 8K ANSI、Carbon 108 HE 8K ANSI、J3 HE ANSI SILENT Knob、V1 8K、J3 HE ANSI Knob、Lemokey L1 HE ISO、Q0 HE Knob、Q0 HE V2 Knob、Q1 HE ANSI Knob、Q1 HE ISO Knob、Q1 HE JIS Knob、Q1 HE DAYZ、Q2 HE ANSI Knob、Q3 HE ANSI Knob、Q3 HE ISO Knob、Q3 HE JIS Knob、Q4 HE ANSI、Q5 HE ANSI Knob、Q5 HE ISO Knob、Q5 HE JIS Knob、Q5 HE V2 ANSI Knob、Q6 HE ANSI Knob、Q6 HE ISO Knob、Q6 HE JIS Knob、Q6 HE Version 2 ANSI Knob、Q6 HE Version 3 ANSI Knob、Q10 HE ANSI knob、Q11 HE ANSI Knob、Q12 HE ANSI Knob、Q12 HE ISO Knob、K2 HE ANSI RGB、K2 HE ISO RGB、K2 HE JIS RGB、K2 HE BR RGB、K2 HE ANSI、K2 HE V2 ISO、K2 HE V3 ISO、K3 HE ANSI、K3 HE ISO、K3 HE JIS RGB、K4 HE ANSI、K4 HE ISO、K4 HE JIS、K4 HE ABNT2、K4 HE ISO V2、K6 HE ANSI、K6 HE ISO、K8 HE、K8 HE ISO、K8 HE JIS、K8 HE ANSI、K10 HE ANSI RGB、K10 HE ISO RGB、K10 HE JIS、K10 HE V2 ANSI RGB、K10 HE ABNT2、K12 HE ANSI RGB、Q18 HE 8K ANSI、Q20 HE 8K ANSI、Q19 HE 8K、Q1 HE 8K ANSI、Q1 HE 8K ISO、Q1 HE 8K JIS、Q1 HE 8K ABNT2、Q1 HE Marble 8K ANSI、Q1 SE 8K ANSI、Q2 HE 8K ANSI、Q2 HE 8K ANSI V2、Q3 HE 8K ANSI、Q3 HE 8K ISO、Q3 HE 8K JIS、Q5 HE 8K ANSI、Q6 HE 8K ANSI、Q6 HE 8K ISO、Q6 HE 8K JIS、Q6 HE 8K、Q16 HE 8K ANSI、Q16 HE 8K ISO、C0 HE 8K、C3 HE 8K JIS、C3 HE ANSI、C4 HE 8K ANSI、V1 HE 8K SE ANSI、V1 HE 8K、J2 HE ANSI RGB、Antec WH1 ANSI、K004 ISO Knob、Secret Gear × Keychron KX100 Magnetic、V4 HE 8K、V12 HE 8K、V15 HE 8K、V6 ULTRA HE ANSI ENCODER | 反応のしかた、作動点、ラピッドトリガーの感度（全体の設定） | **見るだけ** |
| STORIA | Mercury 65 | 反応の深さ、ラピッドトリガー、ポーリングレート | 左と同じ |

Razerとロジクールのラピッドトリガー（Huntsman V3 Pro、PRO X TKL RAPIDなど）は、読み方の資料がないので表示しない。

## 参考にした公開資料

番号や並びなどの事実だけを参考にし、プログラムは写さずに書いた。

- OpenMouseの [mouse-protocol](https://github.com/OpenMouse-Project/mouse-protocol) と [keyboard-protocol](https://github.com/OpenMouse-Project/keyboard-protocol)
- [OpenRazer](https://github.com/openrazer/openrazer)、[ckb-next](https://github.com/ckb-next/ckb-next)、[G-Helper](https://github.com/seerge/g-helper)
- [libratbag](https://github.com/libratbag/libratbag)、[Solaar](https://github.com/pwr-Solaar/Solaar)
