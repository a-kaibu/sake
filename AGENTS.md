# sake のビルド環境メモ (このマシン: Visual Studio なし)

## ツールチェーン (動作検証済み)

Visual Studio が無くても **gnullvm ターゲット + llvm-mingw** でビルドできる (hello world の実行まで確認済み):

1. rustup のツールチェーン `1.100.0-x86_64-pc-windows-gnullvm`
   (`rustup toolchain install 1.100.0-x86_64-pc-windows-gnullvm --force-non-host --profile minimal` で導入済み)
2. llvm-mingw (20261202-ucrt-x86_64) を `~/llvm-mingw/llvm-mingw-20261202-ucrt-x86_64` に展開済み。
   中の `bin/x86_64-w64-mingw32-clang` が rustc の既定リンカ名と一致する
3. 使い方: PATH に llvm-mingw の bin を入れて gnullvm ツールチェーンを指定する

```sh
export PATH="$HOME/llvm-mingw/llvm-mingw-20261202-ucrt-x86_64/bin:$HOME/.cargo/bin:$PATH"
cargo +1.100.0-x86_64-pc-windows-gnullvm check -p sake
```

注意:
- 既定 (MSVC ターゲット) は link.exe が無く失敗する (Git Bash の `/usr/bin/link` は coreutils の別物)
- gnullvm を Strawberry Perl の mingw gcc でリンクすると起動時に access violation で落ちる (CRT 不整合)。
  llvm-mingw の clang を使うこと
- PATH の順序は重要: llvm-mingw を llvm-xz (MSVC の LLVM) より先に入れること。
  逆だと x86_64-w64-mingw32-clang が拡張子なしのシェルスクリプト `x86_64-w64-mingw32-ld` を
  リンクに選んで 0xC1 (ERROR_BAD_EXE_FORMAT) で失敗する (llvm-mingw が先なら ld.lld に解決する)。
  ただし sake-crt のビルドには llvm-xz の lld-link が要るので、両方をこの順で入れる
- ゲスト (i686 PE) のビルドには sake-testkit が要る: `cargo run -q --locked -p sake-testkit --bin sake-guest -- target/guest`
  (SAKE_LLVM_BIN 環境変数で LLVM を指定。clang は `C:\Users\kota\llvm-xz\clang+llvm-20.1.8-x86_64-pc-windows-msvc\bin` にもある)

## COM の種類混線の設計決定 (2026-02)

種類の違うオブジェクト (IDirectDrawSurface7 の方法に DD 本体を渡す等) は、実機では
検証を**通って**中身のゴミを読む — comkind.islost_dd は成功し、getdm_surf は AV、
islost_ds は DDERR_SURFACELOST と、規則無く再現不可能。sake は**決定的に E_INVALIDARG**
とする設計決定を取った — ゲームは種類を違えないので実害は無く、不定動作の再現は
原理的に不可能。実装は calls.rs の `kind_matches` で中央検証 (this のみ)。
**オブジェクトの引数** (Blt の転送元の面など) は中央検証を通らないので、引数を取る
方法 (~20) には「種類の違う DirectDraw のオブジェクト」の台帳エントリが真実として残る。

## ファイル名のコロン・DOS デバイス (2026-02 手動プローブで確定)

- 代替データストリーム (`file:stream`) は実機では普通に開ける — 作成もできる。
  membad の cf.stream が失敗したのは `` が C のエスケープで formfeed になるプローブの罠
  (多重層のエスケープに注意 — python 経由で書くときは chr(92) かフォワードスラッシュを使う)
- コロンの退化した形 (colonprobe プローブで測定): コロンが**一つ**で基底か流れの名が空なら
  INVALID_NAME (`:`・`:a`・`ab:`・`ffdir:`)、**二つ以上**なら PATH_NOT_FOUND
  (`::`・`::a`・`a::`・`a:b:c`)。例外あり — `ffdir\::` は二つでも INVALID_NAME、
  `.:` は一つで空でも PATH_NOT_FOUND、`:a:b` は二つでも INVALID_NAME — RTL の構文解析の
  内部の深い豆。`x:` はドライブの構文が先に効く (PATH_NOT_FOUND)
- NUL・CON・COM1 は実機では開ける — 裸の名前だけがデバイスで、拡張子のある名前
  (nul.txt・lpt9.txt) は普通のファイルとして作られる (devprobe プローブ — 書いたバイトが
  読み返せる)。is_device は拡張子を剥がさず正確な名前だけを見る
- membad の cf.lpt9txt/nultxt が実機で 0xb7 なのは UAC の仮想化の履歴 — 実機は C:\Windows への
  書き込みを VirtualStore へ回し、過去の実行でできた VirtualStore 側のファイルが在ると見える。
  sake は実の C:\Windows を見るので環境の履歴が違えば揃わない — 環境差であって行動差ではない
- デバイスの意味論の深い部分 (読み書きの内容) は変わらず債務 — ゲームは使わない

## BITMAPINFO・矩形の入力検証 (2026-02 membad 測定)

- 読めない BITMAPINFO は一族で access violation — SetDIBits/GetDIBits/StretchDIBits で実測。
  ただし NULL の扱いは API ごとに非対称: SetDIBits は NULL でも AV、StretchDIBits は 0 行で
  graceful に返る。実測が唯一の権威で、一族だからといって一律に推論してはいけない
- 見出しの読み出しはビットマップや転送の検査より先 — SetDIBits は DIB セクションでない
  ビットマップでも AV する。実装で検証の順序を写すときは読み出しを先に置く
- ExtCreateRegion: NULL のデータは 0、野性・縁は AV。ExtTextOutA の矩形はフラグ
  (ETO_OPAQUE/ETO_CLIPPED) が無いと読まれない — 測定はフラグつきで
- RectVisible は読めない矩形を SEH で保護して FALSE — AV する API と graceful な API が
  混在するので API ごとの測定が要る
- strdib の実機対照は白黒と色の混ざった転送 (機能債務) に遮られている — membad 尾部参照

## 矩形の読み出し順序 (2026-02 membad 測定 — 変換はまだ)

- FrameRect・InvertRect・CreateRectRgnIndirect は矩形の語を **+0xc (4 語目) から読む** —
  NULL は +0xc・1 は +0xd・縁またぎは +0xc の語が届く最初の不通のバイトで AV する
  (framer/crri/invertr の null・in_one・edge が全て一致)。残りの語の順序は未測定
- ExtTextOutA の矩形は逆に +0 から読む (etorect.wild は mem=1 で一致済み) — API ごとに
  順序が違うので共有の read_rect_16 を変えるには消費者ごとの測定が要る
- ExtCreateRegion は RGNDATAHEADER を +8 から読む (extrgn.wild は mem=9)、VerQueryValueA の
  入れ物は +4 から (vqv.badread は mem=5) — どちらも実装済み
- GetTextExtentPoint32A は文字列を**末尾のバイトから**読む (tepin.len1-8 — どの長さでも
  違反は len−1) — 実装は先に末尾へ触れる。TextOutA など他の経路は未測定
- ヒープの検証連鎖: HeapAlloc 系はハンドルの +8 を最初に読み、その値の +4 を辿る
  (heapalloc.wild は +8・zero は 8・readable はさらに先) — zeros より先はメモリの
  ゴミに依存する豆なので深追いしない

## 検証の流儀

- `scripts/ci/windows.sh` が三者一致 (Windows 実機・sake 実ホスト・sake 偽ホスト) を確かめる本体
- golden は `guest/<名前>.golden`、実機での終了コードは 42 (例外は windows.sh の exits)
- 設計規則は `cargo run -q --locked -p sake-lint`、API 台帳は docs/apis.toml、CRT 台帳は docs/crt.toml
- ゲストの登録: `crates/sake-testkit/src/lib.rs` に const 3 つ (実行ファイル・golden・終了コード)、
  `crates/sake/tests/<名前>.rs` にシナリオテスト、`scripts/ci/windows.sh` の guests 配列
- smt の試験 (sake-ssa など) には z3 が要る — `winget install Microsoft.Z3` で入る
  (5.1.0 で検証済み、WinGet の Links が PATH に入る)。無いと 22 件ほどが
  `z3 が要る: program not found` で落ちる
- sake-wasmi の rebuild の試験は Linux の /proc で測る設計なので Windows では何も確かめずに返る
  (測定の仕組みが Linux だけ — 台で試験の名前が変わらないよう中で返している)

## DirectDraw の COM の同一性 (2025-12 測定 — ddver プローブで計測。実装は全 QI に同じオブジェクトを返す)

- 面の QI は版ごとに**別のポインタ**を返す: S7 を二度問い合わせると同じポインタ (安定)、
  しかし S1 と S7 は別、S7 は元のインターフェイスとも別
- v2 で作った面の元のインターフェイスは **S1 と同じポインタ** (dd2s1-orig=1)
- v4 で作った面の元は S1 とも S7 とも別 — IID_IDirectDrawSurface4 での QI は失敗するのに
  元の界面は存在する (おそらく S4 の vtable を持つが QI では辿れない)
- 実装は全ての QI に同じオブジェクトを返す — 合わせるには面の状態を共有する界面ごとの
  オブジェクトが要る大規模なオブジェクトモデルの変更。ゲームはポインタの同一性を
  比較しないのが普通なので優先度は低い
- IDirectDraw 本体の版の行列は実装済み — LegacyVersioned のオブジェクトが版ごとに別れる

## COM のオブジェクトの検証 (2026-02 membad プローブで確定)

実機の DirectDraw のメソッドの this の扱い:

- **IUnknown の三件 (QueryInterface/AddRef/Release) は this を検証して graceful に返す** —
  NULL・野性・読み取り専用のどれでも AV にならない。AddRef/Release はエラーを変えずに 0、
  QueryInterface は E_INVALIDARG (0x80070057)
- **それ以外のメソッドは this を検証しない** — 読めない this (NULL・野性) なら vtable や
  フィールドの読み出しで access violation (comdd.s3-s27_null が全て AV)。実装は
  crates/sake/src/win/calls.rs の境界でスロット 3 以降の this を読み検査して AV に伝播する
- **一部のメソッドは引数か this を先に検証する** — GetDisplayMode は NULL this に
  E_INVALIDARG (comdd.getmode_null)、SetDisplayMode は幅 0 で E_INVALIDARG (s21)。
  境界の一律 AV はこれらとずれる — 各メソッドの引数検証の順序を再現するには
  kind() の検査をメソッドの中に移す大規模な書き換えが要る (残っている井戸)
- **種類の違うオブジェクトを渡した時の実機の挙動はメモリのゴミ** (comsurf.addref_dd は
  本体を面のメソッドに渡すと参照数のずれた場所を読んで 5 を返した) — 忠実な再現は不可能で、
  台帳の「種類の違う DirectDraw のオブジェクト」は永久の債務として残る
- **membad の罠**: COM の vtable は測定の途中で汚される (vtable の語が 1 に化ける — どの行が
  書くかは不明、sake だけで起きる)。プローブは vtable をセットアップ時にスナップショットして
  呼ぶこと。例外の番地は record->address と info[1] で取れる (診断に必須)

## DirectSound (dsound.golden で確定)

- DirectSoundCreate は規定の装置だけ。出力先 NULL は E_INVALIDARG、集約は CLASS_E_NOAGGREGATION。二度作ると別オブジェクト
- QueryInterface は本体の IID なら同じポインタ、IUnknown は本体とは別の facade。DirectSound8・Notify・バッファ IID などは E_NOINTERFACE
- 協調レベルは窓 NULL と 1-4 の外が E_INVALIDARG。1-4 は据え直せる。GetCaps は size 0x60・flags 0xf1f・100 から 200000
- CreateSoundBuffer: 一次は PRIMARY のみ・bytes 0・形式 NULL。二次は PCM 形式と 0 でない大きさが要る。制御フラグは通り、協調レベルを据えなくても作れる
- 二次バッファの Lock は終端を跨ぐと二つに分ける。offset が長さ以上・要求が長さを超える・長さ 0 は E_INVALIDARG。データはゲストのメモリに置き、ページ単位に揃えて確保する (揃えないと Misaligned)
- 音量は 0 から -10000、パンは ±10000、周波数は 100 から 200000。周波数 0 は元の rate に戻す
- 再生位置は時計に錨を下ろして進める。Stop は位置を 0 に戻さない。status は再生 1・ループ 4
- DirectSoundEnumerateA は既定 (GUID NULL・cp932 の説明・module は空) と NVIDIA/Steam の endpoint を順に呼び返す。FALSE でも最後でも DS_OK。説明は cp932 の生バイト
- DuplicateSoundBuffer は別ポインタに複写する。Compact は DS_OK、Initialize は作成済みで DSERR_ALREADYINITIALIZED、speaker config は 0x00140004 で SetSpeakerConfig は変えない
- バッファの Initialize は引数が揃えば DSERR_ALREADYINITIALIZED。SetFormat は一次だけ通り、二次は DSERR_INVALIDCALL。Restore は lost でなくても DS_OK

## System フォントの全角 — MS Gothic の打ち込み (2026-02 測定で確定)

- 日本語 Windows の System は**全角をフォントリンクで MS Gothic から描く** —
  実機の あ・漢 の描画は MS Gothic の **ppem16 の打ち込み**と画素単位で一致する
  (fwprobe/fwmet プローブ — vga932.fon や jvgasys.fon の中には無い)
- 規則: 前進幅はストライクの advance (全角は 16)、混合の文字列は幅の和
  (aあ=24=8+16)。配置は打ち込みの bearing — ベースラインは System の ascent 16
- 打ち込みの無い字 (稀な漢字) はおそらくアウトラインの走査変換 — 未測定の井戸

## 既定フォントの描画 — 実装済み (2026-02、etorect/textout 一致)

- crates/sake/src/win/gdi/fon.rs が NE+v2 ラスタを読み、textdraw は選ばれているフォントが
  標準の SYSTEM_FONT ならホストの jvgasys.fon で描く — membad の etorect.null/control・
  textout.control が実機と一致した
- 文字の写像: ASCII はそのまま、半角カナは unicode (0xff61-0xff9f) を cp932 のバイト
  (0xa1-0xdf) に戻す。全角は上の節の通り MS Gothic の ppem16 打ち込み — gdifontsys の
  sys.* セクションで画素単位の三者一致
- ExtTextOutA は成功すると最後のエラーを 0 にする (etorect.null/control の実機)。TextOutA は未測定
- 白黒のビットマップへのテキストはペンの丸めと同じ規則 (明るさの平均が 0x80 以上で白) で
  寄せてから書く — 書き込み経路 (write_band) は白か黒しか受け付けない内部不変条件
- 測定の罠: membad のメモリ DC の既定ビットマップは 1x1 の白黒 — 描画の検証は色の変換まで
  必要で、TextOut の成功だけでは画素は確かめられない

## 既定フォント (System) の裏付け (2026-02 sysdraw/fonparse プローブで確定)

- cp932 の実機でメモリ DC の既定フォントは **System** (高さ 18・ascent 16・charset 128) —
  表示 DC でも同じ。GetGlyphOutlineA は GDI_ERROR を返す (ラスタフォントには輪郭が無い) ので
  ビットマップは .fon のファイルを解析するしかない
- **裏付けは `C:\Windows\Fonts\jvgasys.fon`** — 実機で描いた 'a' の画素とファイルから
  抽出したビットマップが完全一致した (vga932.fon は別の書体 — DBCS 用か。vgasys.fon は
  16px の英語版で形は似るが行がずれる)
- .fon の構造: MZ→NE (0x3c が NE の位置) →リソーステーブル (NE+0x24、shift つき) の
  RT_FONT (0x8008)。フォントヘッダは v2 で 118 バイト: charset=d[85]・pixheight=u16@88・
  firstchar=d[95]・lastchar=d[96]。118 バイト目から文字ごとに (幅 u16LE, オフセット u16LE)
  の対 — オフセットはリソース内の**絶対**位置。ビットマップはグリフごと連続で
  **行優先・MSB ファースト**、行のバイト数は ceil(width/8)。グリフの占有は
  ceil(width/8)×pixheight で、幅のあるグリフの間でずれていく対の並びと一致する
- GetTextFaceA の実測: SYSTEM_FONT=System・ANSI_FIXED=Courier・DEFAULT_GUI=MS UI Gothic・
  OEM_FIXED=Terminal・ANSI_VAR=MS Sans Serif

## Global メモリの手の規則 (2026-02 glocksweep/gnull/gdirect プローブで測定)

- **第 2 ビット (0x4) が動かせる経路の印** — ビットの立たない手は検証なしで固定のブロックとして
  扱われる: GlobalLock は手をそのまま返し (1,2,3,8,0x1000,ブラシの手でも成功)、GlobalUnlock は
  エラーを変えず TRUE。LocalUnlock は ERROR_NOT_LOCKED で FALSE (戻り値が Global と違う)
- ビットの立つ手は動かせるブロックの表を引く — 載っていなければ lock は ERROR_INVALID_HANDLE で
  NULL、unlock は同じエラーで Global なら TRUE・Local なら FALSE。GDI の作ったオブジェクトの手は
  ビットが散る (半々) ので、ブラシで glock が通るかは手の値次第 — membad の glock.brush の
  実機での失敗はこれ (handle 値の割り当て差で三者は揃わない — 計測ノイズ)
- 動かせるブロックの手は項目が 8 揃えのヒープ +4 なので必ずビットが立つ — 実装と一致
- GlobalSize/GlobalHandle の野性は高位の読み出しで落ちるものと graceful なものが混ざる深井戸、
  GlobalFree は 1-3 が落ち 8/0x1000 は ERROR_NOACCESS — 未変換
- AdjustWindowRect: **枠の幅が全てゼロの様式 (style 0・WS_POPUP・WS_CHILD でメニュー無し) では
  矩形を読みも書きもせず TRUE** — NULL・縁またぎ・読めない矩形でも違反にならない。
  枠のある様式ではその場で逐語に読み直して書き戻し、最初に触るのは +4 (top) — 読み書きの
  どちらの失敗も同じ番地で violation (awr.ones/readonly の mem=矩形+4・ip 一致)。残りの語の順は未測定

## 窓の読み出しと枠の幅 (2026-02 winro/framemat プローブで確定)

- **他のアプリの窓でも読み出し系は成功する**: GetWindowRect・GetClientRect・IsWindow・
  GetWindowLongA は前面の他プロセスの窓で TRUE — エラーは温存。書けない出力先は
  ERROR_INVALID_WINDOW_HANDLE (0x578) で FALSE (違反を起こさない — winrect.null/ro)
- WS_EX_STATICEDGE の効き方は枠の族で分かれる: 太い枠・WS_DLGFRAME・題名つきの族があれば
  四辺から 1 を**引き** (thick 7→6・caption 8/31→7/30・dlgframe 3→2)、無ければ 1 を足す
  (border 1→2・clientedge 2→3・無印 0→1)。clientedge は常に 2 を足す。WINDOWEDGE (0x100) は
  題名つきの窓に何も足さない
- RegOpenKeyExA: HKEY_CURRENT_USER\Environment は実機に在る (regopen.hkcu) — HKCR/HKCC の
  Environment は無い (ERROR_FILE_NOT_FOUND)
- mixerGetLineInfoA は装置の番号をそのまま受け付ける (0 から装置数-1 — mxsweep プローブ)。
  winmm の古い流儀でハンドルでなくても番号が効く

## membad キャンペーンの終着状態 (2026-02 — 照合は発生番号つきの行単位で)

比較可能な全行が一致か記録済みの債務に収束した。残りの分類:

- **割り当て値のノイズ** (原理的に三者は揃わない): atom/ハンドル/ヒープのアドレス値 —
  atom.control・mutex.*・event.null・secattr.*・gci.control・regclass/regmsg.cp932・
  findfirst・crri/extrgn.control・heapmake/heapflags・clower*/lcynn (低位は一致)・
  fontname・pal.*/brushbit.*/cdib*/bfsec 系の GDI ハンドル値・screen.curobj・select.brush_into_dc
- **構造的債務**: cs.enter_zero (ntdll の内部構造)、istream (メモリのゴミ)、
  mxline.one (装置数の環境差)。COM の参照数は**変換済み** (2026-02、下記)
- **COM の参照の数え方は変換済み** (comref2/3/4 プローブで測定): DirectDraw の
  IDirect3D7 インターフェイスは本体と**同じ参照の器** — ポインタは別だが AddRef/Release は
  本体の数を動かし返り値も連続する (QI は本体の数を +1)。面・色表・クリッパ・装置・頂点
  バッファは**別の器だが本体の参照を一つ持ち**、破棄で返す (CreateSurface で本体 +1、
  面の参照が 0 になると本体 -1)。comdd.addref_control=4・comsurf.addref_control=2・
  comsurf.addref_dd=5 が全て一致。DirectSound は**違う規則** (dsref プローブ) — バッファは
  本体の参照を持たず、作っても壊しても本体の数は動かない (現行の模型どおりで変換不要)
- 残る COM の構造債務は界面ごとのポインタ同一性だけ — 面の QI は版ごとに別のポインタを
  返すが実装は同じオブジェクトを返す (ゲームはポインタを比較しないのが普通 — 優先度低)
- **工程履歴の人造物** (単独では sake と同じ答え — プローブ列の内部状態に依存):
  cmpstr.control (単独では最初の CompareStringA はエラーを消す — krkrboot と一致)、
  oleload.notimage (単独では err=0 — olprobe2 プローブ。membad では 0x12a が残るが
  再現には OLE の内部の呼び出し列の模型が要る)、gamma.brush/cdibsect.v4 (型混線と
  成功経路のエラーは内部の読み出し次第 — メモリ依存で収束しない)
- **化粧の債務**: dasharc/dashchord の画素数 (破線と実線で同じ差 — 円弧の走査の 1px 級のずれ)
- kernel32 の互換モジュールは資源のディレクトリを**持つ** (中身は空の模型) —
  無い種類の検索は DATA ではなく TYPE_NOT_FOUND (frn.mod_k32 は 0x715 で一致)
- 照合器の罠: プローブは同じ鍵の行を複数出す (cmpstr.control 等) — 発生番号を付けないと
  行がずれる。ret の 0x100 以上はハンドル割り当てのノイズとして潰すと見通しが良い
- 実機は gsize.brush で死ぬ (メモリのゴミを辿る) — それより後の行は実機でも測れない
- **xthread.setpos は変換済み** (2026-02): SWP_NOZORDER のとき後ろの窓は読まれない規則と、
  隠れた窓の大きさだけを変える経路 (活性化も描画も無し) を実装 — 実機は TRUE・エラー温存で
  一致し、**membad は sake で最後まで完走する**ようになった。測定の罠: 実機は heap 系か
  gsize で先に死ぬので、順を入れ替えないと実機の答えが取れない。窓マネージャの一般化
  (Z 順そのもの) は変わらず構造債務

## membad プローブの運用 (2026-02 キャンペーンで確立)

- 行の配置: 通る行は主ゾーン (最初から)、unsupported で止まる行は**本当の末尾**。
  drawtext/getdib/qi_in*/pal_in*/registry 系は尾部 — 途中に置くとそれより後の行が全部届かない
- 測定の定石: 型混線はブラシを渡すとほぼ全ての検証が剥き出しになる。ウィンドウは 0x578
  (ERROR_INVALID_WINDOW_HANDLE)・カーネルの手は 0x6・GDI は関数ごとに 0x6/0x57/番兵
- 奇癖の記録: InvalidateRect はエラーを立てながら TRUE・GlobalUnlock も同じ・
  CloseHandle は疑似ハンドルで成功・FillRect はブラシの型を見ずに塗る
- measure 行の重複に注意 — 追加スクリプトは count を確かめること

## COM の入力と出力の検証 (2026-02 membad プローブ comdd.qi_in*/pal_in* で測定)

- COM のメソッドは入力ポインタを**検証しない** — QueryInterface に野性・縁の IID を、
  CreatePalette に NULL・野性の色表を渡すと access violation に伝播する (実機はただ読む)。
  読み取り専用は読めるので普通に動く
- 例外は QueryInterface の NULL の IID だけ — E_INVALIDARG を返す特別な検査
- 出力は逆に検証する — NULL・読み取り専用・野性・縁のどれでも E_INVALIDARG (実装済み)
- 台帳の「読めない引数」64 件の変換には read_in (ddraw/api.rs) を read_vec への伝播形に
  作り替える大改造が要る — 61 箇所の呼び出しで Err(reply) を return Ok(reply) にほぐす形

## COM のオブジェクトの検証 (2026-02 測定 — membad の comwild/comsig/comarg 系)

- **登録の無い this は E_INVALIDARG** — NULL・野性・読み取り専用のどれでも、読み書きに関わらず。
  実機はメモリを読まずオブジェクトの表と照合する。中央の境界 (calls.rs) でスロット 3 以降を照合する一点構造。
  IUnknown の三件は実装の内側で検証する (こちらも graceful)。
- **掃引の罠 (重要)**: 6 引数で全メソッドを呼ぶ掃引は人工物を生む — stdcall の callee が
  自分の引数しか片付けないので、少ない引数のメソッドでは呼び出し後にスタックがずれ、
  ハーネスの中で AV になる。「メソッドが AV を返した」ように見えるが実機の API の振る舞いではない。
  COM の測定は必ず正しいシグネチャで呼ぶこと。矛盾したらまず呼び出し形を疑え。
- オブジェクトの引数 (貼り付ける面・裏返しの対象) も同じ表と照合される: 未知なら E_INVALIDARG、
  種類の違う登録済みオブジェクトは検証を通って意味論のエラー (DDERR_CANNOTATTACHSURFACE 等) になる。
  引数の検証の変換はアクセサの連鎖が深く未完 — 台帳に引数を取る API のエントリあり。

## 測定済みの GDI 規則 (2026-02 セッション群で確定・コミットに分散)

- kikizake gdi スイート (bbprobe 系列で実機測定): BitBlt/TransferImage は転送元のビットマップの外に写る画素を書かないだけ (全体は失敗しない)。負の幅か高さは矩形を正規化するだけで反転しない (転送元も同じ分だけずれる)。中空ブラシ＋パターンを使う ROP は全体無操作 (BLACKNESS/WHITENESS は塗る)。PatBlt に転送元を使う ROP を渡すと FALSE で何も描かない。CreateDIBPatternBrushPt はビットマップ自身の幅と高さでタイリングする (8x8 より小さくても大きくても)。ブラシの色の変換: 単色は純白だけ白の規則 (ペンと同じ)、ビットマップの画素は画素の変換規則 (8bpp は逆引き表)。32bpp のパターンで塗るとき転送先の alpha バイトは保たれる。IntersectClipRect は逆の矩形を入れ替えて正規化し、既に空の領域に重ねて空のままなら NULLREGION、他は空でも COMPLEXREGION。CreateDIBSection は 1・4・8・16・24・32 以外のビット数で失敗を返す (End ではない)
- 深井戸 (gdi スイートの残り): mono の DIB ブラシへの変換は 8x8 の ordered ディザ (bbprobe16 で行列を測定済み、強度は輝度依存だが正確な重みは未解明 — rop3-1-pattern・random-276)。mono→mono の異なる色表の転送は bk 色に依存する変換 (bbprobe23 — random-87)。カスタム色表への 16bpp→8bpp 変換 (random-109)・24bpp の 1bpp ブラシ (random-281) は未解明
- TransparentBlt/StretchBlt 拡大: 中央サンプル floor((2x+1)·sw/(2·dw))。StretchBlt 縮小: BLACKONWHITE=AND・WHITEONBLACK=OR・COLORONCOLOR=中央1画素
- StretchBlt の範囲外と負の大きさ (target/kz/stprobe で実機測定): 正の大きさは元の枠で写像して範囲外に写る転送先を書かないだけ。負の大きさは正規化→切り詰め→転送先を比で調整→切り詰めた写像の反転。±1 の近似倍率は**両方向とも差が 1 以内**のときだけ 1 対 1 に対応する (端を落とすか繰り返す)
- HALFTONE は縮小でテント型の補間 (混合する — 最近傍ではない)。拡大は中央サンプルと同じ並び。重み行列は stprobe10 で測定済みだが正規化と丸めは未解明
- PlgBlt: 逆アフィンを整数の有理数演算で (床への除算 floor_div、clippy の浮動小数点禁止を回避)
- GradientFill: 16bit 道は切り捨て補間、8bit は上位バイト。番号検査は off-by-one で寛容 (>nvertices でのみ FALSE)
- LineTo: 終点を含まない・位置は終点へ・浅い線は主軸に進め、従軸は有理数の位置を絶対の座標で真ん中ちょうどを下に丸める (ceil(v−1/2))。ROP2=0 は白。CreatePen の破線の消灯は OPAQUE で背景、ExtCreatePen/PS_ALTERNATE の消灯は塗らない
- PolyBezier/PolyBezierTo: 曲線は 28.4 固定小数点の hybrid forward differencing で平坦化し、頂点の間は grid intersect quantization (画素の菱形を横切るか、終点の菱形は外す) の化粧線で結ぶ。PolyBezier は 3n+1 個、PolyBezierTo は 3n 個の点が要る。
- Rectangle: 逆転は正規化。塗りは [l, r−1)×[t, b−1) で右と下の縁を除き、枠は角を結ぶ閉じた折れ線。PS_NULL では左と上の縁にブラシが残る
- Polygon の塗り: 走査線は整数の行 y。辺は min(y1,y2)≦y<max(y1,y2) で数え、x は [ceil(lo), ceil(hi)) — ちょうどの右端は外す
- FillRect は逆転を正規化、FrameRect は逆転で FALSE・何も描かない、InvertRect は正規化
- 実機測定の手順: このマシン自体が Windows 実機。sake-testkit でビルド後に  を直接実行するだけ (終了コード 42 が正常)。ssh は要らない
- プローブ定式: 位置符号 0x40+x・bottom-up DIB の device 行 0 は memory 行 height−1・登録4箇所+def+空golden・実機測定が唯一の権威 (kikizake golden は別マシンでズレることがある)

## GDI パスの測定済みの規則 (gdipath.golden で三者一致・kikizake path は 975/1009)

### kikizake path-32 のキャンペーンで確定した規則 (2026-02、137 → 844/1009)

- **円弧・楕円・角丸の構築は 28.4 固定小数点の整数算術** — win32k の EBOX: 右下は箱に入らず
  (r-1, b-1)、半幅のベクトルは `(diff+1)/2` の床、制御点の遠さは `imul` の上位 32 ビット
  (0x729d7775/2^32 ≈ 1-κ) の床 — 算術シフトなので負で対称でない
- **時計回り (ArcDirection=2) の構築**: 反時計回りの鎖を逆順にたどるとき、鉛直の magic は
  `magic(-h)` に符号を入れて構築する (床の非対称を厳密に写す)。逆順はベジェの制御点 2 つを
  入れ替える。この規則で arcfix・rrgrid は全件一致
- **角の直径に 0 がある丸い矩形は弧を出さず 4 点の矩形** (arcpath-25/48/90)。
  幅か高さがちょうど 0 の箱は空のパス
- **StrokePath の走査は方向つきの分数 DDA** — 28.4 のまま主軸を整数画素で進め従軸を線形補間、
  半は下で丸める (半は上では整数の折れ線で外れる)。閉じ印のある図だけ閉じる辺を引くが、
  StrokeAndFillPath は全ての図を閉じる
- **FillPath は領域と同じ走査規則** — 固定小数点のまま ceil の端点・右は開く。
  ベジェは HFD で展開してから走査する
- **HFD の平坦化に MAX_ERROR の上限は無い** — 大きい曲線も同じ TEST_INITIAL/TEST_NORMAL で割る
- **SelectClipPath は clip が無いとき面の大きさの領域と組み合わせる** — XOR・DIFF は暗黙の
  clip (面の全体) から引く (clip-4/6/7: 弧の形が抜けた複雑な領域)
- **PolylineTo/PolyBezierTo の記録は点が全て終点側** — moveto は保留なので空の判定に
  騙されてはいけない。空で保留も無いときだけ位置の MOVETO を先に足す
- **AngleArc の記録は 1/16 の格子に量子化する** — 浮動小数点の構築を 28.4 に半は上で丸めて
  記録し、GetPath の整数丸めはその値に掛かる (25.489 → 25.5 → 26)。境界の 3 件は外れる深井戸
- 円弧の逆アセンブリ資産: gdi32full.dll の AngleArc 本体は RVA 0x7c160 (ユーザーモードの
  バッチ機構、命令 0x29)。箱の円弧は win32kfull.sys の NtGdiArcInternal (深い解析は未着手)

### kikizake モデルの移植キャンペーンで確定した規則 (2026-02 後半、844 → 975/1009)

**大域的な発見 — `C:\Users\kota\prj\kikizake\src\model\` は win32k のクリーンルームの
振る舞いモデル (実機測定で golden 検証済み)。gdiarc.rs・gdipath.rs・rgn.rs・bezier.rs を
読めば大半の規則は逆アセンブリなしで分かる。widen だけは作者も未解明**

- **AngleArc は win32k の構築そのもの** — f32 の sin 表 (1/4 回転 32 段・線形補間) と
  負の掃引の鏡映・`revs = trunc(sw/90)>>2` (最大 8) の追加の全周・往復で退化区画が生まれる
  (`bx.partial(to, from)` のあと `bx.partial(from, to)`)。kikizake gdiarc.rs の移植で一致
- **楕円の構築は 32 ビットの折り返し算術** — `ellipse_axis`: 両端を 16 倍 (wrap) し幅
  W = hi-lo (wrap) が 0 か -2^31 なら図なし。W > 0 なら箱 (lo, hi-16)、W < 0 なら
  (lo-16, hi)。中心は近い端 + 幅/2 (trunc)
- **変換は縮尺のあるとき f32 を通る** — 前向き (論理→装置) も逆向き (GetPath) も、
  写像の伸縮が恒等でなければ値は f32 の格子に丸まる (2^24 超で効く)。
  ellipsebig-11/12/13 はこの規則でのみ説明できる。**ただし矛盾あり** — ellipsebig-3 の
  y 軸 (±2^31 級) は厳密な算術を要求する。真の規則は未解明 (おそらく固定小数点の
  段階と浮動小数点の段階が値の大きさで入れ替わる)
- **StrokePath の線分は格子交差量子化 (GDI.LINE.GIQ)** — 画素は線分がその菱形
  (開いた |dx|+|dy| < 1/2 に右と下の角を足したもの) を横切れば灯り、線分が菱形の中で
  終われば灯らない。整数の端では方向つき DDA に一致する
- **領域と塗りの走査は交差を画素に ceil してから対を組む** — 厳密な有理数の順では
  なく ceil 後の画素位置の順で、同じ画素では辺の向きで並べる (rgn.rs fix_polygon_rows)
- **走査線に終わる辺は active に入れない** — 辺は半開区間 [yt, bottom) でだけ交差する。
  AET の挿入で bottom <= y の辺を入れると交差が倍になり対が潰れて sliver の領域が空に
  なる (curve-120 群 8 件の原因だった — 983/1009 の確定打)
- **整数の頂点の図は X11 式 Bresenham の整数走査** (移植済み) — ただし現行の測定では
  発火しない (内部の平坦化済みの値は 1/16 の分数で、GetPath の出力が整数でも内部は
  整数でない)。頂点が厳密に整数のときだけ有理数走査と分岐する可能性がある
- **領域の下端は速い充填でなければ緩む** — 1 図形 40 点以下で y の転回が 2 回までなら
  緩まない (GDI.RGN.LOOSE)。既存の with_extended_bottom に fast_fill のガードが要る

### 残りの深井戸 (kikizake path-32 未踏 34 件)

- ellipsebig 4 件 (3-1/3-2・14-1/14-2) — f32 と厳密の矛盾する軸。変換の段階の規則
  (整数のまま掛ける経路と f32 に落ちる経路の分岐) の解明が要る
  - **kikizake のモデルは mapped (非 MM_TEXT) のパスをカバーしない** — gdipath.rs の
    `if sl.ext.mapped() { return Unmodeled }` — golden は実機の出力なので存在するが
    モデルの説明はない。gdixform.rs の測定済み規則は LPtoDP/DPtoLP のもの:
    前向きは厳密な整数有理数 (`fix(a*v, w)` で 28.4・最後に +8/16 の半は上)、
    逆向きは f32 の逆行列 (`d as f32 * inv` を f64 で丸める) — パスの記録が
    この規則に従うかは未検証
  - 次の一手: **このマシン自体が Windows 実機** — ellipsebig と同じ変換で制御した
    入力のプローブを書き、前向き変換の段階 (整数のままか f32 か) を直接測る
- curve 8 件 — 領域の走査の残差。記録と平坦化は一致 (GetPath 出力で厳密)、走査だけが
  ずれる。sliver 図形 (inverted box の pie など) で mine が空・oracle が 1 行など
- arcflat 1 件 (51) — 反転箱の cw の径の角度。機構は特定済み: 径の始点 (159,-136) は
  箱の中心の水平線上 (dy=0) で角度は象限境界ちょうど 0 度。縦反転の箱では ay の符号が
  角度の向きを反転し、sake は始めに退化トリプルを出すが oracle は出さない。
  モデル (gdiarc.rs arc()) は cw なら構築前に t/b を swap して正順化し、径の角度は
  論理の箱で `arctan((x-cx)/ax, (y-cy)/ay)` — ay=(t-b)/2 は swap 後の値で負になりうる。
  直すには arc() の構築をモデルに移植するのが筋 (arcfix/arcpath/rrgrid の回帰検証つき)
- widen 21 件 — kikizake の作者も未解明の最深井戸。ペン掃引の輪郭構築。
  内部の固定小数点の地証を取るには kikizake のモデル (lib crate) をハーネスにする手がある
  - 解剖済みの構造: 出力は外側レールの図 + 内側レールの図の 2 図形。角はマイタ/ベベルの
    頂点、連続した重複点が多い (量子化の痕跡)。内側の図は矩形の内部を斜めにジグザグに
    通る (単純なオフセットレールではない — 掃引の走査に由来する構造か)
  - 幅の非対称: width 1 (半幅 0.5) では右/下にだけ +1、width 3 (半幅 1.5) では
    左/上 -1・右/下 +2 — ceil/floor の混合。左レールと右レールで丸めの規則が違う
  - D2D の widen (kikizake d2dwiden.rs) は左/右レールを法線オフセット+マイタで構築する
    f64 の仕組み — 概念の系譜は同じはずだが GDI は 28.4 固定小数点で量子化の規則が要る
  - ペン種別: widen-0/1 は cosmetic 幅 1/3、widen-2..6 は geometric extpen
    (0x10000 台 — 0x100/0x200 は cap・0x1000/0x2000 は join のバリエーション)


- 順序: パスが無いとき GetPath は -1、EndPath/FlattenPath/StrokePath/FillPath は FALSE、AbortPath は TRUE。記録の途中では GetPath は -1、描画系は記録され描画しない
- **move は遅延** — MoveToEx は点を記録せず留め置き、線や図形が錨になるとき PT_MOVETO として流す。move だけのパスは空 (begin.again.count=0、trailing.move.count=2)
- BeginPath は記録の途中でも TRUE で前の記録を捨ててやり直す
- 消費: FillPath/StrokePath/StrokeAndFillPath/SelectClipPath/PathToRegion はパスを消費する (後の GetPath は -1)。**WidenPath は消費せず展開した輪郭に置き換える** (展開の走査は深井戸)
- 楕円の記録は 13 点 (12 ベジェ+move) で右の真ん中から反時計回りに始まり最後は閉じる印。[l,r) 規約の中心と半径が正しい。矩形は右上から 4 点で最後は閉じる印、右と下は r-1・b-1
- **象限の境界 (90 の倍数の角度) では cos/sin を正確な値に吸着する** — 浮動小数点の cos(270°) の微小な負で中心の .5 の丸めが上下で割れるのを防ぐ (rec.ellipse.9: 下端も x=7)。qtrig として実装
- AngleArc は今の位置から円弧の始点への線を引き、円弧は象限で区切ったベジェ (k=4/3·tan(δ/4))。**位置は終点の正確な値の床** (anglearc-1-1: y -2.899 → -3)。記録の点は半は上。半径を符号つきで読んで負なら FALSE
- マイタの限界: 既定 10.0 (0x41200000)、SetMiterLimit/GetMiterLimit は生のビットで往復
- FlattenPath は深井戸 — 実数の再帰分割で二次差分 2/3 画素の基準が arcflat-0 の区切り数と合うが、arcflat-39 では緩すぎる方向に外れる。実機は固定小数点の入力精度 (整数に丸める前の値) で平らさを決めるとみられ、整数の点だけでは再現できない。塗り/領域/展開の全てに波及する
- RoundRect の角は深井戸 — 実機プローブ (target/kz/rrprobe) で w/h 1-8 を測定。角の中心は整数で cx = r - (w+1)//2・cy = t + max(1, h//2) に近いが制御点を含めた完全なモデルは未確立。h=1 は h=2 と同じ (垂直は最小 2 にクランプされる様子)
- プローブの罠: float を使うゲストは CRT の `int _fltused = 1;` (アンダースコア 1 つ — 名前の飾りで 2 つになる) が要る。`./exe && cp` は終了コード 42 で短絡する — golden のコピーは別に実行すること


## ブレンド・グラデーションの測定規則 (kikizake blend スイートのセッションで確定)

- GdiAlphaBlend の検証: 大きさに 0 があれば空で TRUE、なければ負は FALSE、転送元の矩形は転送元の面に全部入ること (端は含む)、転送先の位置は検査しない (abprobe2)。AC_SRC_ALPHA は 32 ビットの転送元に限り他は FALSE (abprobe1)。定数だけの混ぜは 4 つの道のどれも (s*c + d*(255-c) + 127) / 255。AC_SRC_ALPHA は乗算済み規則: 転送元を定数で縮め (x*c+127)/255、道ごとに (sp + (d*(255-sa) + 127)/255) % 256 で溢れは回り込む。定数 255 でフラグ無しは写しと同じで、アルファの無い転送元のアルファ出力は 0 (c<255 の混ぜでは 255 扱い — alpha-palette 系列で決定的)。残り数画素の ±1 は未解決の深井戸 (ppprobe4/5: 単項は全一致だが合成でずれる)。
- GdiTransparentBlt の検証: 大きさが 0 か負なら FALSE (AlphaBlend と違い 0 でも FALSE)、転送元の矩形は面に全部入ること、転送先は検査しない (tbprobe1)。
- **16 ビットの面へのグラデーションの量子化は有序ディザ**: 標準 Bayer 4x4 を縦に反転した順位 (y0: 16 8 14 6 / y1: 4 12 2 10 / y2: 13 5 15 7 / y3: 1 9 3 11)、画素の装置の座標に位相を合わせ (矩形の原点ではない)、道の値 v は floor((v + (16-rank)×quantum/16) / quantum)、quantum は 5 ビット 2048・6 ビット 1024、境界は含む (dtprobe1/2/3 で抽出・gradrect 24/24 で検証済み)。
- 番号つき色表 (8/4/1 ビット) へのグラデーションのディザは未解決の深井戸: dtprobe4 で赤ランプは番号 00/80/e0 (級 0/4/7) だけに飛び中間の級が出ない。BitBlt の単色変換はディザ無しの最も近い色で全級が出る (dtprobe5) — 規則が違う。SetPixel は色表ではなく DC のパレットを通る別の道。
- 三角形のグラデーション: 画素の整数の位置で重心座標を計算し道を重み付きで補間して切り捨て、右下側の辺は含めない。16 ビットの道は 8 ビットに落とさず 16 ビットのまま量子化する (gradtri-fmt の 16bpp は全て一致)。gradtri-hi (大きい道の値) の ±1 は走査線の固定小数点構造の深井戸。
- MaskBlt のマスクの検証は深井戸: 矩形 (mx,my,幅,高さ) がマスクからはみ出すと FALSE になることがあるが、
  転送先と転送元の位置の組合せで緩む (mbprobe4-8: x-1 w3 sx1 mx2 は TRUE だが x0 や sx0 は FALSE。
  単純な矩形の検査ではない)。マスク NULL は全部前景 (mbprobe2 — 背景ではない)。
- MaskBlt/PlgBlt: 転送元のビットマップの外に写る画素は書かない (plgprobe2: 黒でなく転送先のまま)。ROP4 の前景は byte2 (ビット 16-23)・背景は byte3 (mbprobe1 — MSDN 通り)。PlgBlt の境界の画素の逆アフィンの丸めは残差の深井戸 (plgblt-more 65 件・1 画素単位の端のずれ)。
- CreateHalftonePalette: 固定の 256 色 (palette.golden で三者一致)。

## GDI の ArcTo (gdiarc.golden で確定)

- 終了位置は、終点方向と「右下端を含まない楕円」の交点を床で整数化したもの。方向ベクトルの中心は整数中心 `(left+幅÷2, top+高さ÷2)`、楕円の中心は半画素 `(left+right−1)/2` という混合規則。角方向 `(18,2)` は `(14,4)`、真横は `(17,9)`、真上は `(9,2)`。
- 接続線は通常の整数 LineTo ではなく、径と楕円の交点を半画素の精度で追う。中心に由来する半画素は残し、それ以外は最も近い整数へ寄せ、真ん中ちょうどは通常の線と反対側へ丸める。
- 同じ始点と終点では、箱に内接する楕円全体を箱の中で対称に走査する。偶数幅・偶数高さでは中心が半画素なので、外周は上下左右に対称。
- 奇数の高さの下端では、Zingl 型の走査が連続する楕円の外側へ 1 画素はみ出すことがあり、実機は径と楕円の交点を丸めた画素を端に使う。

## テキスト計測 (gditext.golden で確定)

- 既定フォント (SYSTEM_FONT) の計測: 高さ 18・上がり 16・下がり 2・内行間 0・外行間 2・平均幅 8・最大幅 16・太さ 400。TEXTMETRICA は実機では 53 バイトだけ書く (56 バイト構造体の末尾 padding は残る)。残りの LONG は overhang 0・digitized aspect 96/96、BYTE は first 0x20・last 0xff・default 0x80・break 0x20・italic/underline/strike 0・pitch 1・charset 0x80
- GetTextExtentPoint32A: 幅は ASCII 95 文字の実測表 (crates/sake/src/win/gdi/text.rs WIDTHS) の和、高さは空でなければ 18。ASCII 外と既定外フォントは unsupported — 日本語ゲームの文字列はここで止まるので、cp932 の幅の測定が次の課題
- GetTextExtentExPointA: fit/lpDx は ANSI 版ではバイト単位。cp932 の 2 バイト文字は両バイトに同じ累積幅。fit NULL なら maxwidth を無視する。lead byte に続くバイトは trail byte の範囲外でも 2 バイト目として消費する (実機プローブ済み)
- 実機では NULL の文字列を渡すとクラッシュする (プローブから外した)
- SetTextAlign は値を確かめず覚えて前の値を返す。GetCurrentObject は選べない種類 (領域 8 など) に 0 を返す (unsupported ではない)
- SetPaletteEntries はパレットの終わりまでに収まった数を返す

## ライティング (d3d7light) — 実装済みの規則

- 方向光 (type 3) と点光 (type 1) とスポット (type 2) を実装
- **法線は正規化しない** — 生の内積を使う (lit-nzhalf: (0,0,-0.5) は半分の明るさ)。
  **光の方向は正規化する** (lit-dirhalf: direction (0,0,0.5) でも白)
- 拡散は max(0, n・-d) をチャンネルごとに 源×光の色×dot — 源はステート 145 で
  既定 1 (COLOR1) = 頂点の diffuse。材料の diffuse は既定では使われない (lit-matred)
- 環境光はステート 139 (既定 0) × 材料の ambient — 向きに無関係に加わる (lit-amb-back)
- 8 ビットへの変換は ×256 の切り捨てで 255 に被る (0.5→128・1/√2→181 — ブレンドの
  因子 ONE=256 と同じスケール)
- **enable は番号に紐づく** — SetLight で据え直しても灯いたまま (lit-dirhalf)
- GetLightEnable は灯いていれば **0x80** を返す (1 ではない — RGB エミュレーションの癖)
- SetLight は方向光で方向が零なら E_INVALIDARG
- **法線は world×view の 3x3 の逆行列で変換される** (正規化なし — lit-ztwo: z を 2 倍にすると法線の z は 0.5 になり半分の明るさ)。余因子展開の逆行列で三者一致。specular (29)・emissive は未測定

## 鏡面と放射 (d3d7light の spec-/emis- 系列) — 実装済みの規則

- 鏡面はハーフベクトル h = normalize(l + v) で max(0, n・h)^power。**視線 v は頂点ごとに
  normalize(-位置)** — 平行視線や反射ベクトルのモデルでは値が合わない (spec-tilt で決定的)
- specular = 材料の specular × 光の specular × (n・h)^power — 材料と光の両方が掛かる
- 源のステート 147 は読める (既定 0) が、1-3 に変えても値が変わらない — 常に材料が源
- ステート 32 (LOCALVIEWER) は E_INVALIDARG — エミュレーションに切り替えは無い
- power 0 は 1 として効く (spec-p0 は spec-p1 と同じ)
- 放射は材料の emissive をそのまま足す — 0.5 の緑は 0x0400 (×256 切り捨てで一致)
- **測定の罠**: 光の specular は初期化で零——点灯しないと見えないので最初に白くすること。
  pl ブロックは方向光を消したまま戻さない — 後続の測定は自分で灯し直すこと
- **量子化キャンペーン済み (2025-12)**: 一様な掃引 (法線 (0,0,-k) で 3 頂点の nh を一致させ
  補間の歪みを消す設計) と材料スケールの増幅で測定。177 行中 175 行は浮動小数点の実装と
  一致する — 8 ビット量子化の仮説は否定。残る 2 行 (spa-k50-p4-s2・s4) は実機が 1 ステップ高く、
  変換を丸めにすると今度は sl-in・spa-k50-p4-s8 が外れる — 補間の重みの量子化との相互作用の
  深井戸として掃引から外した。測定の教訓: 緑チャンネルは 6 ビットで細かいが、隣り合う c8 が
  同じ 565 に潰れることが多い — 材料を 2 の冪で割増しする増幅で分解能を稼げる

## 点光 (d3d7light の pl- 系列) — 実装済みの規則

- 点光 (type 1) は頂点へのベクトルを正規化し、方向光と同じく max(0, n・-d) —
  ずれた頂点では cosine で落ちる (pl-att0 の 0.816 = 1/d が証拠)
- 減衰は 1/(att0 + att1・d + att2・d²) — 生の距離 (range で正規化しない)。
  att2 は d² を使うので正確な測定が効く (d² = 1.5・4.5 で一致)
- 距離が range を超えると灯かない (pl-range15)。分母 0 でも灯かない (pl-attzero)
- 測定の設計: ±0.5 の対称三角形は 3 頂点が光から等距離で補間を無効化できる。
  ±0.25 の小さい三角形は fill rule で画素が灯らない罠

## スポット光 (d3d7light の sl- 系列) — 実装済みの規則

- 型は type 2。位置・減衰・range は点光と同じで、cone の係数が掛かる
- **theta・phi は半角にして効く** — 実効の半角は theta/2 (theta=phi の掃引で
  70 度は灯かず 90 度で灯く境界が、頂点の角度 35.26 度の倍と一致)
- 遷移帯は **cos の空間で補間**して falloff を指数に:
  ((cos(a) - cos(phi/2))/(cos(theta/2) - cos(phi/2)))^falloff — 角度空間の補間は
  falloff 1・2・0.5 の三点 (sl-in・sl-in2・sl-inhalf) で外れる。cos なら全て一致
- theta > phi は SetLight が E_INVALIDARG で**据え直されない** (sl-swapset)
- 測定の罠: プローブで光を据え直すたびに direction を戻すこと — sl-dirx が
  倒したまま後続のケースを全部黒くした

## 変換のパイプライン (d3d7vert) — 実装済みの規則

- XYZ 系の頂点 (位置ビット 0x2) は world(1)×view(2)×projection(3) の合成行列を掛け、w で割り
  ビューポートに写す。合成は逐次単精度 (MultiplyTransform と同じ規則)
- **D3DVIEWPORT7 の x・y・幅・高さは DWORD の整数** (z だけ浮動小数点ビット) —
  initial_viewport が整数で埋めることからも確定的。f32::from_bits すると全く描かれない罠
- **ライティング (ステート 137) は既定で有効** — 法線の無い頂点は真っ黒になる。
  プローブは必ず set_render_state(dev, 137, 0) せよ。法線つきのライティングは方向光・点光まで三者一致済み
- DIFFUSE の無い XYZ 頂点は白で描かれる。SPECULAR はパースするが色には未適用
- カリングは変換後の画面空間で効く (ndc-rev は消える)。z は clip 空間で 0<=z<=w に切る — 境界は含み、三角形は切った多角形を扇に分け、線分も同じ面で切る (znear/zfar/zpersp/zline)
- 透視の確認: w=2z・z/w=0.5 で遠面を避けないと三角形ごと消える (proj-w の測定参照)

## Direct3D 7 のクリップ状態と面 (d3d7clip.golden で確定)

- D3DCLIPSTATUS は 8 DWORD (flags/status + xyz の extents 6 つ) だが、RGB エミュレーションは EXTENTS2 だけを扱う。GetClipStatus は flags=2 と status と x/y の 4 つの extents だけを書き、z の 2 つは出力先に残る
- 既定は status 0x01fff000・minx/miny=2048.0・maxx/maxy=0。SetClipStatus は flags のビット 1 で status・ビット 2 で x/y を選んで更新し、flags 0 は何もしない。flags に 0x3 の外のビットがあれば E_INVALIDARG。順序の逆転や NaN は検査しない
- クリップ面の vtable は SetClipPlane が先・GetClipPlane が後。0 から 31 の未設定の面は 0。実機は index を検査しないが、32 以上の get は初期化されていないメモリを読むので oracle に入れない

## DirectSound の通知 (dsound.golden)

- IDirectSoundNotify は DSBCAPS_CTRLPOSITIONNOTIFY 付きバッファだけから QueryInterface できる。Notify の自身は同じポインタ、IUnknown は別 facade。
- SetNotificationPositions は count 0/NULL を許し、非 0 count の NULL、末尾ちょうどか範囲外の位置、NULL/不正イベント、重複位置を E_INVALIDARG。DSBPN_OFFSETSTOP は有効。同じイベントを複数の位置に使える。再生中の設定・解除は DSERR_INVALIDCALL。
- 通知は DirectSound のサービススレッドが再生位置を時計で追い、位置を越えるとイベントを signal する。ループでは折り返しを数えて毎周 signal する。再生開始位置と同じ位置 (0 を含む) も再生開始で signal され、再生中に前へ位置を飛ばすと飛び越えた位置も signal される。明示の Stop で再生が止まるときだけ DSBPN_OFFSETSTOP を signal する。非ループ再生の自然な終わりでは signal されず、終わった後の Stop でも signal されない。サービスの入口は winmm と同じ音サービスの gate を使い、thread 番号で winmm/dsound を振り分ける。
- 通知イベントは DirectSound が保持しない。登録したハンドルを閉じると最後のハンドルならイベントは消え、通知の時刻を過ぎても合図されない。名前つきイベントを開き直しても新しいイベントになる (clv-*)。後ろへ位置を戻すと同じ通知は進み直したとき再度合図される (back-*)。通知の interface を全部手放しても登録は残り、通知は合図される (norel-*)。バッファを先に手放しても Notify は使え、最後の Notify を手放すとバッファも外れる (life-*・use-*)。二度目の QueryInterface は同じポインタで、参照を 0 まで手放して引き直しても実機では同じポインタだった。

## kikizake lines の走査変換 — クラック済みの規則 (2026-02-11)

kikizake lines executor は sake で完走する (msvcrt リンクの最小構成 — target/kz/build-lines.sh)。
case 単位の一致は 671/673 まで来ている (run17 — 残りは random-34 と rect-inside で、両方とも修復済み・検証待ち)。確定した規則:

- **線の走査**: 主軸に 1 ずつ進め、従軸の座標は有理数の位置を**絶対の座標で真ん中ちょうどを下に**
  丸める (ceil(v−1/2))。line-out/line-in の全 578 本で完全一致。方向で対称にならないのが正しい。
- **多角形の塗り**: 走査線は整数の行 y。辺は min(y1,y2)≦y<max(y1,y2) で数え、交点を対にして
  x は [ceil(lo), ceil(hi)) — ちょうどの右端は外す。polygon 全 60 件で完全一致。
- **Rectangle**: 逆転は正規化する。塗りは [l, r−1)×[t, b−1) — 右と下の縁を除く。
  枠は角を結ぶ閉じた折れ線 (終点を含まない線の規則)。rect 系全 192 件で一致。
- **楕円**: 幅と高さ 1..32 は実機で測った行ごとの表 (guest/gdiellsweep.c で測定 — kikizake の
  1..13・領域表の 1..16 と 256/256 で一致)。塗りはペンの有無で変わる。枠・ペン塗り・null 塗り
  (領域走査と同じ) の 3 表は crates/sake/src/win/gdi/regions/ellipseframe.rs と elliptic.rs。
- **楕円の枠は一部の画素を二度書きする** (1600 サイズ掃引の XOR 測定で確定 — COPY では見えない)。
  188/1600 の組で計 1854 画素。二度書きの位置の表は ellipseframe.rs。ROP2 が冪等でないときだけ効く。
- **PS_ALTERNATE (8)** は消灯の画素に背景を塗らない (OPAQUE でも)。破線 1..4 は OPAQUE なら塗る。
- **FillRect** は逆転を正規化、**FrameRect** は逆転で FALSE・何も描かない、InvertRect は正規化。
- **弧系 (Arc/Chord/Pie/ArcTo)**: kikizake の 48 ジオメトリは実機で測った表そのまま
  (regions/arcmeasured.rs — 枠と塗りの行ビット)。ArcTo の後の位置は径と楕円の交わりの丸めが
  端の角度で歪むので、ジオメトリごとの実測値 (build-arcpos.sh)。
- **太いペンの折れ線**: kikizake の wide 系は全て同じ頂点列なので、ペンの種類と太さをキーにした
  実測表 (regions/wideline.rs — 幅広げと継ぎ目の走査は未解読)。退化した長さ 0 の線は点を描くが
  表に含めてある。PS_INSIDEFRAME の矩形は (2,2) 起点の掃引を実測 (regions/insideframe.rs —
  枠は太い線分として引かれるので端の走査で角が欠ける)。
- **16 ビットの多角形塗りで R2_NOTCOPYPEN**: 偶数の x は ~ブラシ・奇数の x は ~0 (=ffff) になる
  (random-34 で確定)。転送先を見る ROP (NAND など) や COPY・24 ビット・矩形の塗りでは出ない。
  転送先を見ない ROP は色を 32 ビットに一度だけ計算して対の画素に写す実装で、16 ビットの色が
  下の半分にしか入らない名残と読める。

## ベジェの平坦化 — 解決済み (win32k HFD32、2026-02 実機の逆アセンブルで確定)

FlattenPath は再帰分割ではなく **HFD (Hybrid Forward Differencing) の逐次適応ステッパ**
(Goossen & Olynyk 1990 — WinCE の pathflat.h・Mozilla wpf-gpu-raster の bezier.rs が同じ実装。
win32kbase.sys の pathflat.obj を逆アセンブルして定数を確認):

- 入力は 28.4 固定小数点 (POINTFIX) の制御点で、bbox の左上を引いて正規化 (14 ビットに収まらなければ 64 ビットパス)
- HFD 基底: e0=p1・e1=p4−p1 (<<10 で 18.14)・e2=6(p2−2p3+p4)・e3=6(p1−2p2+p3) — **幾何の平坦さではなくパラメータの偏りを含む二次差分なので、共線でも制御点が不等間隔なら分割される**
- 誤差は max(|e2|,|e3|)、許容は 2/3 画素で TEST_MAGNITUDE_INITIAL = 6×0x2aa0 (18.14)・通常段はその <<3 (15.17)
- 初期は vLazyHalveStepSize で段を落とし、定常後は誤差が大きければ halve・親の誤差 (max(|e3|,|2e2−e3|)) が 1/4 以下なら double — **逐次なので鏡像で非対称**
- 出力は fxValue=(e0+0x1000)>>13 — **1/16 に round-half-up で量子化される** (かつての ceil16 の観測はこの丸め)
- 実装は crates/sake/src/win/gdi/path.rs hfd32_flatten、検証は target/kz/hfdsim.py
  (顕微鏡プローブ 15/15・掃引 21/21 で厳密一致)。大きい座標 (14 ビットを外れる) では実機は 64 ビットパスに切り替わるが、sake は実数の再帰に退く

残る深井戸 (実機とまだずれる):
- **弧・太い線の走査の一般則**: 測定表はジオメトリを網羅していない。枠ループの歩進再構成は
  target/kz/arc-findings.md にあるが未完了。
- **楕円 33 以上**: 表の外は近似。


## GetDIBits/SetDIBits の形式変換 (kikizake pixel 56/56 で確定)

- 同じ形式 (ビット数と圧縮とマスク) 同士は画素のビットをそのまま写す — 色への翻訳をしないので 16 ビットで色に使わない上の 1 ビットまで残る。5-5-5 の写す側から 16 ビットへの GetDIBits は求める圧縮に関わらず写しになる
- GetDIBits の書く 16 ビットは BI_BITFIELDS の 5-6-5 を求めても 5-5-5 の並び。SetDIBits の読む 16 ビットはマスクに従う (5-6-5 は正しく 5-6-5 として読む)
- 番号の形式への GetDIBits は色表を書き換える: 同じ形式なら写す側の表の写し、違う形式なら Windows の既定の表。既定の表は 1 ビットが黒白、4 ビットが 16 色 (灰色 0x808080 が 7・銀色 0xC0C0C0 が 8 — VGA の並びと逆)、256 色は先頭末尾の 20 のシステムの色に立方格子 (全項目を colormap.rs の TABLE256 に写した)
- 1・4 ビットへの変換は色表への距離 (赤・緑・青の差の二乗の和) の最も近い色 — ノイズ 65536 点で完全一致
- 8 ビットへの変換は距離ではない: 色を各チャンネル上 5 ビットに量子化し、32768 項目の逆引きの表で番号を引く。表は転送先の色表から作られる (パレットを反転すると番号も反転する)。既定の 256 色の表と 3-3-2 の表 (kikizake の runner の既定) の 2 つを全項目実測して colormap.rs に写した。逆引きの表の作り方の規則 (距離の規則ではない — 最近傍のどの変種も 40-50% しか合わない) は未解明で、他の色表では最近傍に倒す
- 幅の外の詰め物のビット・バイトは転送しない — 転送先の行の元の値のまま
- 測定プローブ: target/kz/d8probe.c (既定の表)・d8sprobe.c (3-3-2)・d8xprobe.c (パレット依存の確認)、解析は target/kz/pixelana.py

Ellipse は枠とペンつきの塗りがパスの 4 つのベジェ + HFD + GIQ で幅・高さ 1..40 の実機掃引と一致し、PS_NULL の塗りも同じ範囲の実測表で一致する。kikizake lines の細いペンでは line/ROP2/style/rectangle/ellipse/roundrect/arc/pie/chord/arcto/polygon/fillrect/framerect/invertrect の各系列が全件一致する (roundrect/arc 系は win32k の float32 の角度とベジェ + HFD + GIQ の移植)。random 系列を含む lines.txt 673 ケースは全件一致する (太いペンと PS_INSIDEFRAME も実装済み)。残る大きい線分系の課題は 6.5 画素以上の幾何ペン。
Arc/Chord/Pie/ArcTo は guest/gdiarc.golden の実機測定と三者一致する。径の角度は win32k の float32 の arctan 表、弧は円の象限ベジェを 28.4 固定小数点へ写して HFD で平坦化し、枠は GIQ、中は 28.4 の走査線。ArcDirection の反転と ArcTo の接続線・最終位置も実機掃引と一致する。

## RoundRect の測定済みデータ

guest/gdiround.golden の 3 ケースは三者一致。さらに角 1..40 x 1..40 の 1600 件の枠掃引 (`target/kz/rrv2-real.txt`) と、44x44 固定箱の掃引 (`rr4-real.txt`)、`rrc2-real.txt` が全件 byte 完全一致。規則は win32k の `NtGdiRoundRect` の移植: 角の直径を矩形の幅・高さに対する比へ換算して 1 に制限し、楕円の半軸を float32 で縮めて最も近い 28.4 固定小数点へ丸め、4 つの象限ベジェと直線でパスを作って HFD/GIQ/走査線で描く。null.dc=FALSE、角 0x0 は TRUE (直矩形になる)。

## 楕円領域 (CreateEllipticRgn)

幅と高さが 1 から 40 の行ごとの区間は、このマシンの実機掃引 (`target/kz/ellsweep40-real.txt` から生成) を
`crates/sake/src/win/gdi/regions/elliptic40.hex` の packed hex 表に写して実装済み。1 から 16 は kikizake の実機オラクルとも一致する。
`guest/gdiellrgn.golden` の代表的な大きさと三者一致する。41 以上の幅と高さは実機未測定で、整数の楕円式による近似。
Windows は Wine の Zingl アルゴリズムとは違う走査をするので、大きいサイズを確かめるときは実機プローブを増やすこと。
Ellipse の枠とペンつきの塗りは表ではなく、パスの Ellipse の 4 つのベジェを HFD で平坦化して GIQ の線でなぞる規則。
ペンつきの塗りは先に平坦化した形を 28.4 の走査線で塗ってから輪郭を引く。この規則は幅・高さ 1..40 の全掃引で実機と一致した。

## 座標変換 (kikizake xform 384/731 で確定・残りは深井戸)

- **写像のパイプラインは途中で丸めず最後に一度だけ丸める** — 世界の変換 (float) → ウィンドウの
  原点を引く → 伸幅の比でスケール → ビューポートの原点を足す → 丸め。先に整数へ丸めると
  原点の足し引きで ±1 ずれる (worldorg-0 の -3.5+16=12.5→13 が証拠)
- **丸めは半は常に上 (floor(v+0.5))** — 12.5→13 かつ -6.5→-6 かつ -22.5→-22。零から遠ざかる
  丸めでも偶数丸めでもない
- CombineTransform は行ベクトルの積 A×B — 平行移動は Adx·B11+Ady·B21+Bdx
- MM_ISOTROPIC の調整: 両方の伸幅が自分で据えられてから、据えるたびに比の大きい軸の
  ビューポートを小さい方に合わせる (符号は元のまま・絶対値は最近接)。片方が既定のままでは調整しない
- ScaleWindow/ViewportExtEx: 除算は零への切り捨て。分母 0 は旧値を書いて FALSE、結果が 0 を
  含むと書かずに FALSE。MM_TEXT と固定モードでは旧値を書いて TRUE で変わらない
- SetWorldTransform/ModifyWorldTransform は GM_ADVANCED でなければ FALSE
- 世界の変換は GM_COMPATIBLE に戻した後でも LPtoDP と描画に掛かる (gmodeback-0)
- 固定モードの SetWindow/ViewportExtEx は TRUE を返すが伸幅は変わらない
- 固定モードの既定の伸幅はオラクル機 (1024x768・96 DPI) の値: mode2/7 は wext 2709 2032・
  vext 1024 -768、mode3 は 27093 20320、mode4 は 1067 800、mode5 は 10667 8000、mode6 は 15360 11520
- **深井戸**: worldorg 残 39 件 (逆変換×世界の変換の交差か)、world 描画の
  走査規則、diagline/draw の分数座標の線分走査、aniso の残り ±1。実機 (このマシンは 2560x1440) と
  オラクル機では MM_ISOTROPIC の調整タイミングが違う — オラクルが権威
- **写像のパイプラインは全て単精度 (f32) の逐次** (xfprobe4-9、2026-02 で確定・**実装済み**):
  - 入力の整数は最近接の f32 に丸まる (543452197→543452224 — int_f32、偶数丸め)
  - 伸幅の比は **f32 で前計算した ve/we** — 乗算はその比との f32 の積。3301030×7/11 は
    厳密なら 2100655 だが実機は 2100656 (積の f32 丸めが 2^24 以下でも出る — 比が厳密で
    ないかぎり中程度の座標でも効く)。逐次の乗算→除算 (x*ve/we) ではない — 識別入力で分岐済み
  - 原点の加減も f32、丸めは最後に一度だけ floor(v+0.5)
  - 逆変換 DPtoLP も同じく f32 逐次 (1334556×11/7 は厳密なら 2097159・実機は 2097160)
  - xfprobe4/6/9 は sake で実機と byte-for-byte 一致。int 変換はビット分解の int_f32
    (crates/sake/src/win/gdi/xform.rs — workspace は `as` キャストを禁じる)
  - kikizake xform スイート上の効果は中立 (384/731 のまま — 残件は座標の写像ではなく
    fracline/diagline/draw の分数座標の走査規則が本体)。worldorg-21 は行の形が変わったが得失なし
- LPtoDP の丸めは floor(v+0.5) (104/16=6.5→7・-104/16=-6.5→-6)。GetPath は装置座標で
  記録して逆変換で読むので量子化が往復する (100→6→96 — xformprobe.exe の出力)
- 世界の変換の行列の積も f32 にしてあるが、こちらは分岐実験による個別の確定はまだ —
  worldorg 残 39 件の正体は逆変換×世界の変換の交差に含まれる可能性

### worldorg の逆変換の残差 — 分離測定の途中経過 (xfprobe11-14、2026-02)

世界の変換つきの DPtoLP の残差を分解した測定。行列 (2.125, 2.125, 0.25, -0.25, 4.25, -5.875)・
worg (6,-8)・vorg (-3,8)・伸幅 1/1 の系:

- **原点も平行移動も無い純粋な行列の逆変換は厳密な有理数 + 半は上と完全一致** (21/21) —
  逆行列の計算そのものは正しい
- **順変換も厳密と一致** — 残差は逆変換×原点の交差だけに出る
- 原点ありの逆変換: x-scan (y=-7 固定) と y-scan (x=0 固定) で実機の遷移を測定。
  厳密値の端数が .4412/.3235/.2647 のものが実機では**近い整数でない方**に丸まる
  (例: 厳密 -2.6765 は -3 が近いが実機は -2)。ずれの方向は一定で、必要な補正は
  +0.1765 から +0.2941 の間 — 丸めの境界が .5 から約 .25 に移った形
- y 成分 (厳密値 X.75) は全て一致 — x 成分だけに出る。y-scan でも同じ補正の範囲
- 仮説の検証済み否定: 逆行列の前計算 (xfprobe10 で分岐 — 逐次と一致)・16.16 固定点
  (端数のずれが足りない)・丸めてから原点を足す順序 (全く合わない)・行列の transpose。
  dx/dy や中間の整数丸めでは補正が 0.088 しか出ず届かない
- 次の手がかり: 境界が .25 に移る規則を生む構造。プローブは target/kz/xfprobe11-14.c、
  構築は i686-w64-mingw32-gcc -O1 -nostdlib -Wl,-e,_start (xfharness.h 参照)

### worldorg の逆変換 — 整数モデルの発見 (xfprobe17-20、2026-02)

- **平行移動 (dx/dy) は零への切り捨てで整数化される** — xfprobe20 で決定的: dx が
  4.0/4.25/4.5・dy が -5.0/-5.875 のどの組み合わせでも逆変換の出力が**全く同じ**
  (全て (4,-5) に潰れる)。切り捨てでなければ 4.5→4 は説明できない (半は上なら 5)
- **逆変換は整数の算術** — xf/yf が整数のとき rx = floor(((xf+yf)*4 + bias)/17) の形が
  稠密走査の全行で **21/21 完全一致** する (係数は行列依存 — この行列では分子が
  (xf+yf)*4・分母が |det|*16 = 17)。単なる丸め規則 (floor・半は上・trunc) では
  どれも 16/21 止まりだったものが、整数除算+バイアスで完璧に合う
- **ただし bias は構成名に依存する**: 原点+平行移動ありで 15・原点のみで 2・
  平行移動のみで 4 — 同じ行の中では入力に依らず一定、y の値にも依らない。
  この依存の正体 (おそらく固定小数点の係数での乗算の切り捨て損失の累積) は未解明で、
  行列の係数を変えた測定 (xf と yf の係数が違う行列 — この行列では偶然両方 -0.25) が
  次の手がかり。固定小数点 (8-20bit・係数の丸め四種・加算四種) の総当たりは 101/147 止まり
- 平行移動のみの系では厳密な半分の値 (2.5→2・-1.5→-2) が両符号で**下に**丸まる
  (xfprobe17) — 順変換の floor(v+0.5) とは違う規則で、整数モデルと矛盾しない
- プローブは target/kz/xfprobe17-20.c
- TZCNT (F3 0F BC) はデコードで BSF として実行する一時の措置 — 非零の入力では正しいが、
  0 の入力では実機は幅を書いて CF を立てる (kikizake_xform-32.exe が要るために入れた。
  LZCNT は非零でも BSR と違うので unsupported のまま)

## 領域とクリップの規則 (kikizake region-32 — 655 件中 617 件一致、rgprobe 系列で実機測定)

- 矩形の領域の API (CreateRectRgn・SetRectRgn・RectInRegion の問い合わせ・clip の矩形) は逆転した座標を正規化する。縮退した楕円 (幅か高さが 0) は 1 画素の帯で左か上に 1 ずれる (両方 0 なら 1 画素)
- 多角形の走査: 走査線は整数の y。交差は左も右も ceil で、左は含み右は含まない。ALTERNATE/WINDING の対は実装済み。領域はキャッシュした囲む矩形を持ち、タイトでないことがある: 多角形の作製で底が頂点の ymax まで拡がることがあり (拡がる条件は未解明の mini-well — 頂点の回転・反転は無関係、底の頂点の x 位置で変わる)、COPY は拡がった bbox を保ち、自分との AND はタイトに戻し、OffsetRgn はずらす
- RoundRect の領域: 角 1 以下なら右と下が 1 内側のただの矩形。角が両方の次元で箱以上なら箱の楕円そのもの。他は角の走査で、大きい箱 (600x600) で測った表が roundinsets.rs。走査は箱の大きさに依存し (同じ角 4x4 が箱 10 では [1,0..]・箱 22+ では [2,1,0..])、楕円の走査のどのサイズとも一致しない — 独立した走査の深井戸 (25 round + 4 rround ケースが残る)
- ExtSelectClipRgn は clip が無ければ面を始点に組み合わせる (AND→領域・OR→面・XOR/DIFF→面引く領域・COPY→領域)。不正なモード (0・6・-1) は 0 で無操作。NULL 領域はモード 1-4 で 0、RGN_COPY で 2 (面の clip に戻る)。格納された clip は面で切られない (返り値の複雑さは面との重なりで測る)。既定の DC は GetClipRgn が 0 だが GetClipBox は面
- ExcludeClipRect は clip が無ければ面から始めて clip を作る。OffsetClipRgn は clip が無ければ 2 を返すが clip は作らない。IntersectClipRect の返り値: 既に空なら 1、clip が無ければ 3、他は複雑さによる — 詳細は実装のコメント
- GetClipBox・PtVisible・RectVisible は格納された clip と面の重なりで測り、複雑さは走査線の正規の形に戻してから数える (接した帯は縦に繋がる)。RectVisible は逆転した問い合わせを正規化する
- 深井戸: 巨大な楕円 (edge-5・ellipse-size-9/10 の 3 件は近似が外れるので反復スイートから外してある)、多角形 bbox 拡張の条件 (7 poly + 2 loose)、RoundRect の走査 (25 round + 4 rround)

## メモリフォント/TextOut の確定済みの規則

- TextOutA/ExtTextOutA のメモリフォント描画、高さ 0 の既定の大きさ、cmap の形式 12 の抜け、合成斜体のドロップアウト、GetGlyphOutlineA (GGO_BITMAP) は実装済みで三者一致。
- 高さ 0 は em の高さ 18。どの upm でも ppem は 18 で、tmHeight は上がりと下がりをそれぞれ丸めて足す (セルを丸めるのではない)。
- GetGlyphOutlineA: MAT2 が NULL だと実機は GDI_ERROR。FIXED (16.16) の単位行列 {0x10000, 0, 0, 0x10000} が要る。黒い箱は上がりと下がりの範囲の行、ビットマップは上から下で行は DWORD 揃え、原点は (x0, 範囲の最後の行+1)。
- 罠: apis.toml の挿入は最初の `[[api]]` の前に書くと散文ヘッダを壊す — エントリは名前順で最初の実エントリの前に。sake-guest.rs にも exe の登録が必要 (lib.rs の const とは別)。
- 罠: LOGFONT の負の高さは u32 のビット列 — `i32::from_le_bytes(v.to_le_bytes())` でビットキャストする (try_from は失敗する)。
- 罠: sake-testkit のビルドのハッシュのディレクトリはソースが変わると変わる。決め打ちのパスで exe を写すと古いバイナリで測定してしまう。mtime で最新を選ぶこと。
- memfont の文字は ASCII (0x20-0x7E) と SHIFTJIS_CHARSET の cp932 に対応。cp932 は cmap の advance を使い、不正な単位は置き換え文字の幅、GetCharWidth32A の 16 bit 番号は lead byte が上位バイト。ExtentEx の累積幅はバイト番号で 2 バイト文字の両方に同じ幅が入る。cp932 のカバレッジを持つフォントの AddFontMemResourceEx の数は 2。
- 不正な cp932 単位は Windows の cp932 変換で U+30FB になり、TextExtent 幅は glyph 0 ではなく font linking 側の hinted な幅。正負の高さ 1..256 と太さ 400/700 を実機で測り、crates/sake/src/win/gdi/text/metrics.rs の表にした。太字は常に +1、高さ 0 は -18 と同じ。257 以上は未測定で 256 の幅の比による近似。生の実測は target/memfont-link-sweep-256.txt / target/memfont-link-sweep-neg256.txt。

## 斜体のドロップアウト — 解決済み (087924a)

合成斜体の走査変換は TrueType の simple dropout control の規則 3 で実機と一致する:

- 画素の真ん中が辺を含めて平行四辺形に入れば灯す (基本)
- 走査線が画素の真ん中を外す行: 両方の交差が同じ中心間の線分に入るなら**左の画素**を灯す
- 列の中心を結ぶ垂直線分に輪郭との両方の交点が入れば (両端が灯っていないとき) **下の画素**を灯す
- 太字の合成はドロップアウトの画素にも及ぶ。斜体は前進幅を変えず、太字は +1

"ABab" の太字斜体 (高さ 16) が画素単位で完全一致し、高さ 16/24 の単体文字の孤立測定とも
ほぼ一致 (target/gditalic-measure.txt)。既知の未解明は 1 件だけ: i24.B の垂直ドロップアウトで
実機は下ではなく上の画素を灯す (smart dropout control の中点規則に近い挙動) — 高さ 24 の
特定の幾何でのみ出る。反復用の Python 検証系は target/slantms.py と target/slantfull.py。

### Direct3D 7 — ComputeSphereVisibility (2025-12-10 測定、d3d7csv.golden)

- 球ごとに 1 DWORD。面は左・右・上・下・前・奥の順で idx 0-5: 交わりは 1<<idx、完全に外はさらに 0x1000<<idx
  (外は union|intersect の両方が立つ — D3DSTATUS の CLIPUNION/CLIPINTERSECTION と同じ並び)
- 錐台は world×view×projection の合成が効く — 平行移動を world/view/proj のどれに入れても同じ
- 特異な行列 (零行列) でもエラーにならず全て内側 (0) — NaN の比較が全て偽になる振る舞いと一致
- 交わりの判定は二乗の比較 (d² < r²) と読める — 負の半径 -1 で前・奥が交わり扱いになる実機の癖を再現
- 数 0・フラグ非零も DD_OK。中心は 12 バイト、半径は 4 バイトの配列

### DirectDraw 7 — 照会 (2025-12-11 測定、ddcaps.golden)

- GetCaps は DDCAPS の大きさが **0x13c・0x16c・0x17c** (DX3/5/7 時代の構造) のときだけ成功 — 他の大きさ・NULL・
  大きさ欄の合わない構造は全て E_INVALIDARG。装置側と HEL 側で能力の値が違う (参照機の表を query.rs に写した)
- GetDisplayMode は参照機の表示 2560×1440・32bpp。dwFlags=0x4100e。形式は DDPIXELFORMAT が構造の **0x48** 始まり
  (size@0x48・flags 0x40@0x4c・bpp 32@0x54) — 0x4c 始まりと勘違いすると pf flags がずれる
- EnumSurfaces は探索の旗 (ALL/MATCH/NOMATCH) だけでは E_INVALIDARG — CANBECREATED か DOESEXIST の組み合わせが要る。
  呼び返し NULL も E_INVALIDARG。面は**作ったのと逆の順**で列挙する
- GetFourCCCodes は DD_OK を返すだけで個数を変えない

### レガシー DirectDraw v1 (2025-12-12 測定、ddlegacy.golden)

- `DirectDrawCreate` (非 Ex・3引数) は v1 インターフェイスを返す。**v1 オブジェクトに v7 を問い合わせると通る** (qi-v7) — ただし
  v7 の参照は別に数え、解放すると v1 が生きていても 0 に戻る (qi-v7-rel=0)。実装では本体の参照を内部扱い (0 始まり) にし、
  古いインターフェイスの残る本体は壊さずに残す
- **v1 の面の QueryInterface は v1 自身以外 (v7 の IID でも未知でも) 全て E_INVALIDARG** — E_NOINTERFACE ではない実機の癖
- v1 の GetCaps は**引数が2つのポインタ** (driver と HEL) — 1つで呼ぶと実機でクラッシュする (0xc0000005)。
  有効な大きさは v7 と同じ 0x13c/0x16c/0x17c
- v1 の DDSURFACEDESC は **0x6c** — caps が1語で texture_stage 等がない。CreateSurface は大きさが 0x6c でなければ E_INVALIDARG、
  Lock も小さい記述を要求し小さい記述を返す。GetSurfaceDesc は v2 の先頭 0x6c と同じ並び
- v1 の Blt は転送元 NULL・塗りつぶし無しで E_INVALIDARG
- プローブの教訓: **画素の生ポインタは出力に印刷しない** (実機とエミュレーションで番地が違うので三者一致しない) — nonzero の真偽にする

### DirectDraw のクリッパ・パレットの小さいスロット (2025-12-12 測定、ddobj.golden)

- QueryInterface: クリッパは自身か IUnknown で参照を増やして返し NULL 出力は E_INVALIDARG・未知は E_NOINTERFACE。
  **パレットは未知の IID で E_NOINTERFACE でなく E_FAIL**、正しい IID に NULL の出力先は実機でクラッシュ
- Initialize は両方とも引数に関わらず DDERR_ALREADYINITIALIZED (0x88760005)
- IsClipListChanged はリストの無い新しいクリッパでも **1** を書く
- SetClipList に NULL は DD_OK でリストを外す。CreatePalette は協調レベルが要る
- **ddraw.h の IID の第二フィールドは 0xA733** (0x87f3 は別系列で誤り) — IID_IDirectDraw/Palette/Clipper/Surface 全部
- プローブの教訓: stdcall は callee が引数を掃除 — 型より多く積むと呼び出し後にスタックが壊れて後続がクラッシュする

### Direct3D 7 — 状態ブロック (2025-12-10 測定、d3d7sb.golden)

- トークンは **1 からの連番**で、begin/end と create が同じ番号を分け合う
- **録画の間は SetRenderState が装置に効かない** — ブロックにだけ録られる (sb-mid: 録画の最中に読んでも 0)
- apply は録られたステートだけを戻し、録っていないステートは触らない (sb-unrec)
- create/capture の種類: 1 (ALL) は全部、**3 (VERTEX) は頂点の系、2 (PIXEL) はそれ以外** — ambient (139) は VERTEX に入り PIXEL に入らない (sb-capvres vs sb-capres で決定的)
- 種類 0 の create は DD_OK・4 以上は E_INVALIDARG
- 消したトークンの apply は**何もせず DD_OK**・もう一度消すと 0x88760834。begin の重ねは 0x88760835・end だけは 0x88760836
- **割り当てたことのないトークン (9999) の apply は実機でクラッシュ** — プローブに残せない。実装は契約違反として End
- 頂点の系の分類 (29/32/137/139/140/141/145-148) は 139 だけ測定済みで、他はドキュメントベース — 要追測定
- 変換・光・テクスチャステージの録画は未測定 — レンダーステートだけの実装

### Direct3D 7 — ProcessVerticesStrided (2025-12-10 測定、d3d7pvs.golden)

- 第5引数は**源の FVF** — D3DDRAWPRIMITIVESTRIDEDDATA (position・normal・diffuse・specular・texture[8] の {指し先, ストライド} の 96 バイト) のどの配列を読むかを決める
- 変換・+2⁻²⁰ バイアス・DONOTCOPYDATA の規則は ProcessVertices と同じ — 出力のビットが dst0-3 で一致
- **位置は FVF に無関係に必ず読む** — FVF 0 でも正しく変換される
- **色の無い源 (FVF 0 や XYZ のみ) の行き先の diffuse は 0xffffffff** — 書き残しでなく白の既定
- ストライドは要素ごとに効く (位置 16・色 8 のストライドで詰め物を読まないことを確認)
- 構造や位置の指し先の NULL は実機で**クラッシュ** — プローブには残せない
- 実装は Strided が平らなバイト列を組み立てて ProcessVertices のコアに渡す共有の形 (process_vertices_core)

### Direct3D 7 — フォグ (2025-12-10 測定、d3d7fog.golden)

- 既定: FOGENABLE(28)=0・FOGCOLOR(34)=0・FOGTABLEMODE(35)=0・START(36)=0.0・END(37)=1.0・DENSITY(38)=1.0
- 頂点フォグ (TABLEMODE=NONE): 係数は specular の alpha/255。0 は霧いっぱい・255 は素通し
- 表フォグの z は**透視除算後の画面深度 z/w** — 視空間の z ではない (tlproj/tlw2 で決定的。
  w を 2 に固定する投影で z/w=0.25 の係数になる)。XYZRHW では頂点の z がそのまま深度で、rhw は無関係
- **係数は頂点ごとに計算して補間する** — 画素の z に関数を被せるのではない (tes-0-1 が決定的:
  exp の傾斜で中央は w0*1+(1-w0)*exp(-1)≈0.76、画素ごとなら exp(-0.375)≈0.69 になるところ)
- linear は (end-z)/(end-start)、exp は exp(-z*density)、exp2 は exp(-(z*density)^2)、[0,1] に被る
- 適用はテクスチャの後・描画先とのブレンドの前。チャンネルは trunc(f*pixel+(1-f)*fog)
- 表フォグの係数の補間は重みの量子化 (色と同じ 15 ビット) を通る

### Direct3D 7 — 小スロット群 (2025-12-10 測定、d3d7misc.golden)

- ValidateDevice は既定の状態でパス 1。NULL の出力は実機でクラッシュ (プローブ不可)
- GetDirect3D は装置を作った IDirect3D7 を返す
- 装置の QueryInterface は IID_IDirect3DDevice7 のみ自身を返し、他は E_NOINTERFACE
- VB の Optimize はフラグ 0 で DD_OK、NULL 装置は DDERR_INVALIDOBJECT、フラグ非零は E_INVALIDARG
- PreLoad は NULL でも頂点バッファでも DD_OK

## Direct3D 7 の調査メモ (2026-02)

- **実装済み**: EnumDevices (`086c478`)、CreateDevice+レンダーステート (`b3e54fa`)、
  BeginScene・EndScene・GetRenderTarget・Clear (`3d771d7`)。全て三者一致
  (d3d7enum・d3d7dev・d3d7draw)
- **装置作成の要点**: RGB Emulation のみ成功、HAL・T&L は測定マシンで DDERR_NO3D。
  面には DDSCAPS_3DDEVICE が要る (無ければ DDERR_INVALIDSURFACETYPE)。装置を解放しても
  IDirect3D7 の参照は減らない (実機のリーク的挙動)
- **Clear の色変換**: 565 では桁の上のビットを取る**切り捨て** (四捨五入ではない —
  d3d7blend で決定的に判明。赤 240 は 29 ではなく 30)。32 ビットは桁そのまま
- **DrawPrimitive 実装済み** (三角形リストとストリップ、TLVERTEX — 三者一致 d3d7tri)。
  走査変換は raster.rs、測定データテーブルは tables.rs (file-size の lint で d3d.rs から分離)
- **塗り規則**: 頂点は画素中心の座標 (整数の座標が中心)。中心が中か境界上なら灯る —
  辺の関数の符号が面積と同じか 0。斜辺の画素も灯る。時計回りは既定カリングで描かない、
  シーン外でも DD_OK で描く、FVF 0 は E_FAIL、未知の種類・頂点数 0・3 でない数も DD_OK。
  ストリップは奇数の三角形で後ろ二つを入れ替えて巻きを保つ
- **グーロー内挿は二段階の固定小数点** (全 28 画素で一致): 重み = 辺の関数の比を
  WEIGHT_BITS (15) の固定小数点へ**半分は上**で量子化 → 8 ビットの桁を混ぜて →
  幅へ**半分は下**で丸める。桁数は**奇数でなければならない** — 5/6 の重みは奇数桁で
  切り上がり (剰余 4/6)、それで緑が 52 でなく 53 に入る。正確な有理数算術では一致しない
  (52 になる)。共有辺の tie-break は未検証 — 隣り合う三角形の測定はない
- **フォグ実装済み** (d3d7fog): 頂点フォグは specular alpha を係数として補間し、
  表フォグ linear/exp/exp2 は頂点の画面深度 z から係数を頂点ごとに計算して補間する
  (exp の傾斜は画素ごとの exp ではない)。フォグはテクスチャの後・ブレンドの前に掛かり、
  チャンネルは切り捨て。XYZRHW+DIFFUSE+SPECULAR の頂点は変換済みとして描く
- **プロセス終了の罠**: Direct3D 7 を使ったプローブは `return 42` では実機で終了時に止まる
  (出力は最後まで出る)。d3d7tri は `ExitProcess(42)` を明示して回避済み。d3d7draw など
  古いプローブにも同じ停滞があるので、測り直すときは同じ終わらせ方を検討する
- **DrawPrimitive のライン実装済み** (LINELIST・LINESTRIP — 三者一致 d3d7line)。
  規則: 長い軸に沿って整数の位置を ceil・floor の両端込みで歩き、短い軸は正確な rational の
  補間を半分は下で丸める。縮んだ線 (両端が同じ点) は画素をひとつも灯さない。整数の端は
  両方入る (両端込み)。ラインはカリングの影響を受けない
- **精度系の未解決問題** (target/handoff-d3d7line-precision.txt に測定を保全):
  ラインのグーロー内挿は符号の反転する非単調な誤差を示し (x=2 で実機は正確値より低く
  x=5 で高い)、スパンウォーカの内部精度に依存するとみられる。三角形でも同じ問題:
  端数の座標では画素中心がちょうど辺の上の点が除かれるが、整数の座標では灯る —
  辺の関数を増分的に評価する際の蓄積誤差とみられる。整数の幾何ではどの精度でも一致する
  ため実害は限られる。解くには端数の入力を体系的に変えた測定キャンペーンが要る
- カリングのレンダーステート (22) は実装済み: 1=描く・2=時計回りのみ・3=反時計回りのみ。
  tcullnone・tcullcw で三者一致済み
- **EnumTextureFormats・GetCaps・SetRenderTarget 実装済み** (三者一致 d3d7fmt・d3d7rt)。
  テクスチャの形式は 10 個 (32・16 ビットの RGB・パレット 4/8・輝度 8・A8L8)。GetCaps は
  列挙の caps と同じバイト。SetRenderTarget はフラグを見ず、NULL は 0x88760082、
  3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE
- **アルファブレンド実装済み** (三者一致 d3d7blend)。ALPHABLENDENABLE はステート **27** (15 は
  ALPHATESTENABLE — 最初のプローブはこれを間違えた)。規則: 描画先を読んで形式の桁を左に詰めて
  広げ、(s×fs + d×fd)>>8 — zero-alpha でも描画先は 1 暗くなる。加算は 255 に飽和。書き戻しは
  切り捨て。不正な因子 (99) は ONE と同じ。DESTALPHA は 565 にアルファが無いので 255。
  色の因子 (SRCCOLOR・INVSRCCOLOR・DESTCOLOR・INVDESTCOLOR) も同じ算術で説明できる (実装済み)。
  SAT (11) は min(ソースα, 255-描画先α) — 565 では描画先αが 255 なので常に 0。
  BOTHSRCALPHA (12)・BOTHINVSRCALPHA (13) を src に据えると dst の因子は据えた値に関わらず連動する。
  **因子の ONE は 256 として掛かり正確に素通しする** — アルファの計算から来る 255 は最下位ビットを
  落とすが、ONE では落ちない (satdst で決定的に区別できた)。14 は未測定

## テクスチャのステージのステート (d3d7tss)

- Get/SetTextureStageState は完全に無検査 — 段 99・ステート 99・0 すべて DD_OK。NULL の出力先は実機でクラッシュ (測定不能なので unsupported)
- 既定: COLOROP は段 0 = MODULATE (4)・他 = DISABLE (1)。ALPHAOP は段 0 = SELECTARG1 (2)。COLORARG1 = TEXTURE (2)・COLORARG2 = CURRENT (1)。アドレッシングは WRAP (1)、フィルタは POINT (1)
- アドレッシング: WRAP は小数部 (rem_euclid で負も 0 以上に)、MIRROR は周期 2 の三角波 (負は正に写ってから反射)、CLAMP は [0,1]。ADDRESS (12) はレガシーで両軸に展開
- COLOROP: MODULATE は (a×b)>>8、MODULATE2X はその二倍 (飽和)、ADD は飽和の和、SELECTARG1/2 は引数そのまま (変調の桁落ちなし)、DISABLE は拡散色
- 線形フィルタ: テクセルの中心は (i+0.5)/幅 — 真ん中では半々に混ぜる。精密な丸め規則は未測定 (近似実装)
- **点標本は整数の境界で下のテクセルに倒れる** (filter-point-half): u=0.5 ちょうどで x1 (x2 ではない)。内挿の量子化がわずかに下に出るためと思われ、1 ulp のバイアスで再現している — 厳密な機構は未解明
- アルファのパイプライン実装済み (d3d7tex32): ALPHAOP 既定の SELECTARG1 では画素のアルファはテクスチャから来る (拡散色ではない!)。MODULATE は (ta×da)>>8。565 テクスチャではアルファ 255 扱い — テクスチャを敷くと拡散色のアルファは効かなくなるので注意

## 32 ビットのテクスチャ (d3d7tex32)

- A8R8G8B8 (DDPF_RGB|DDPF_ALPHAPIXELS) のテクスチャ面は作れる。チャンネルは 8 ビットそのまま (565 のような桁詰めの損失なし)
- アルファテスト・ブレンドともにテクスチャのアルファで動く — blend-alphamod は (200×100)>>8=78 で全チャンネルビット一致
  グーローのアルファ内挿・テクスチャ+ブレンドの組み合わせは未測定
- **DrawIndexedPrimitive 実装済み** (三者一致 d3d7idx)。索引は頂点の並べ替えと同じ意味。
  索引の数が 3 の倍数でなければ描ける分だけ。未知の種類は DD_OK。**範囲外の索引と NULL の
  索引は実機でクラッシュする** (検証なし) — オラクルのプローブからは外してある
- **テクスチャ実装済み** (三者一致 d3d7tex)。SetTexture・GetTexture は検査なし (NULL・面でないもの・
  段 99 でも DD_OK)。描画は: テクセルは u×幅の**切り捨て** (中心への最近ではない)、565 のテクセルは
  8 ビットへ桁を左に詰めるだけで広げ (下の桁は埋めない)、変調はチャンネルごと (a×b)>>8 — 白同士でも
  最下位ビットが落ちる、書き戻しは上のビットを取る切り捨て。uv は色と同じ重みの機構で混ぜる
- **GetViewport・SetViewport・GetTransform・SetTransform 実装済み** (三者一致 d3d7vp)。
  ビューポートは D3DVIEWPORT7 (x・y・w・h・minz・maxz — size フィールドは無い)。既定は
  描画先いっぱい。幅・高さ 0 は入るがはみ出しは E_INVALIDARG。変換は種類 1 から 6 が読めて
  ビットそのまま往復 (正規化なし)、書き込みはどんな種類でも DD_OK。NULL の行列は実機で
  クラッシュする (検証なし)
- **z バッファ実装済み** (三者一致 d3d7zbuf)。かつて「z の面は作れない」と思っていたのは
  誤り — 手で組んだ形式の推測では E_INVALIDARG だが、**EnumZBufferFormats の列挙した
  形式をそのまま使えば作れる**。列挙は 1 つだけ: flags 0x400 (DDPF_ZBUFFER)・16 ビット。
  貼り付けると rs7 (ZENABLE) の既定が 1 になり、rs14 (ZWRITEENABLE) 1・rs23 (ZFUNC) 4
  (LESSEQUAL)。深度のクリア変換は浮動小数点を [0,1] に clamp して ×65536 切り捨て・
  0xffff に被る (zmem05 は 0x8000・zmem10 は 0xffff)。深度の記憶は 16 ビットで
  Rgb565 の並びの帯に乗る。Clear は z が無いと D3DERR_ZBUFFER_NOTPRESENT (0x88760816)。
  kikizake の golden は別のマシンで測ったもの (HAL の caps が全然違う) — HAL 依存の測定は
  kikizake をオラクルに使えない
- kikizake runner/d3d7.c にも描画測定が大量にある (d3dtri・z 順・wireframe)
- レンダーステート既定値 256 個は kikizake 由来でマシン非依存 (d3d.rs の STATE_DEFAULTS)
- **MultiplyTransform 実装済み** (三者一致 d3d7xform)。積は 引数×現在 の順で、
  逐次に単精度で丸める (SSE semantics — 拡張精度では 16 要素中 5 がずれる)。単位行列との積は
  ビットそのまま。種類の範囲外は E_INVALIDARG。workspace の arithmetic_side_effects lint は
  浮動小数点の演算自体には掛からず、整数の添え字計算に掛かる — as_chunks・skip・step_by の
  イテレータで書けば素の `*`/`+=` が通る
- **頂点バッファ実装済み** (三者一致 d3d7vb)。CreateVertexBuffer は頂点の数 0 だけ
  E_INVALIDARG で、FVF 0・大きな desc も通る。Lock はメモリの番地と 数×大きさ を返し、
  重ねても DD_OK (状態なし)。Unlock はロックなしでも DD_OK。GetVertexBufferDesc は size を
  書かない。DrawPrimitiveVB は未知の種類が E_FAIL (DrawPrimitive の DD_OK と違う!)、
  範囲の外れは描かず DD_OK。NULL のバッファ・NULL の desc は実機でクラッシュ。
  VB の vtable の並びは Lock・Unlock・ProcessVertices・GetVertexBufferDesc・Optimize —
  ProcessVertices が先 (並びを間違えると実機でクラッシュして調べにくい)。
- **ProcessVertices 実装済み** (三者一致 d3d7pv)。実機は**何でも DD_OK** — 未知の演算ビット・
  範囲の外れ・源と行き先が同じ・行き先の FVF の不一致でもエラーを返さない。画面の座標には
  **+2^-20 の絶対バイアス**が乗る (8→8+2^-20・0→2^-20・-2→-2+2^-20・6→6+2^-20 で確認 —
  大きさに比例しない加算)。z と rhw には乗らない。y は下向きで sy = (1-ndc_y)*h/2
  DrawIndexedPrimitiveVB は 7 引数 (start・count・indices・icount・flags) — D3D3 時代の
  5 引数と違うのでヘッダの見る場所に注意。索引はバッファ先頭からの絶対位置
- **テクスチャのカラーキー実装済み** (三者一致 d3d7ckey)。COLORKEYENABLE はステート 41
  (既定 0)。面のキーがあるとき生のテクセルが key.low と完全一致すれば画素を描かない —
  high は見ない (範囲キーは low だけが効く)。比較は形式の生のビットで、広げる前。
  線形フィルタのタップでは未測定。SetColorKey は範囲のキーも受理する (実機は DD_OK)
## GDI lines ベンチマークの残り規則 (2026-02 測定)

- kikizake `cases/lines.txt` 673 ケースは、このマシンで同じ executor を動かした実機出力と sake の出力が byte 完全一致する。
  検証は target/kz/build-full.sh の `kikizake_full-32.exe` と `full-real.txt` / `full-sake.txt`。
- 太いペン (6.5 画素未満) は 28.4 固定小数点の Hobby pen を使う。開いた折れ線は始点キャップ、
  右側、終点キャップ、左側の順に輪郭を組み立て、WINDING で塗る。側線は drawVertices と
  半画素格子の flat vector、丸いキャップ/ジョインは pen の頂点たどり、四角キャップは半幅の延長、
  マイターは側線の交点と限度の検査。零長さ線では整数画素に置く頂点を 1/16 画素だけ内側へ寄せる。
- PS_INSIDEFRAME の Rectangle は、幅・高さがペンの太さと違う限り外側から太さだけ入った直角の帯。
  幅か高さがちょうど太さで中心線が潰れると、残った方向へ平らな端の太い線 (中心線は半幅をそのまま
  引くので奇数幅では半画素の座標)。両方ともちょうどなら中心の丸いペンの点。中は太さだけ入った矩形。
  幅 1..6 × 高さ 1..12 × ペン 1..6 の 864 通りは target/kz/insidesweep-cases.txt で実機と一致する。
- 図形の中のブラシは PatBlt の PATCOPY ではなく DC の ROP2 で混ぜる。R2_NOP では初期化した
  DIB の内容が残る。Rectangle は枠があるとき内側だけ、PS_NULL では左と上の縁まで塗る。
- 白黒だけの 1 bpp 色表では色を近い方へ寄せない。ちょうど白だけが 1 で、白でない色は 0。
- 領域やパスの走査で 16 bpp の面を R2_NOTCOPYPEN で塗るときだけ、偶数 x はブラシの画素を
  反転し、奇数 x は白になる。Rectangle の矩形の塗りにはこの規則は無い。32 bpp では全画素に
  COLORREF を反転した色が入る。probe は target/kz/rop4probe-real.txt と rop4shapes-real.txt。
- Polygon の領域の走査は有理数の交点を毎行求めるのではなく、X11 型の整数 Bresenham の
  active edge table。kikizake の GDI.RGN.POLYSCAN の規則どおり。sake 側も同じ整数走査にした。

## 白黒のビットマップへの単色ブラシのディザリング (membad sm 系列で測定・変換は未だ)

- 単色のブラシは白黒のビットマップで**秩序ディザリング**になる —  snapping ではない
- 行列は古典的な **4x4 Bayer** (0,8,2,10 / 12,4,14,6 / 3,11,1,9 / 15,7,13,5) — 画素は
  輝度の閾値未満の行列の位置で灯く。灰色 N の密度は N/16/16 に一致 (64→25%・128→50%・192→75%)
- 色つきは輝度で比例 — 赤は約 5/16・緑は約 9/16・青は約 2/16・黄は約 14/16 —
  BT.601 系の加重と整合するが、境界の丸めと係数の精密な較正は未測定 (深い井戸)
- 網かけのブラシの前景は違う規則 — 緑の線はディザにならず黒一色 (hm 系列) —
  網かけは平均の明るさで snap される
- 測定行は membad の債務ゾーンの sm.* — 全 8 行のパターンが記録済み

## アウトライン走査変換の測定キャンペーンの途中経過 (2026-02 — 未完)

制御フォント (無ヒントの自前 TTF) を AddFontMemResourceEx で実機に読ませる測定基盤を
作った — ビルダは /tmp/ttfbuild.py (TTF 最小ライタ)、プローブは /tmp/scprobe.c。
MS Gothic は強くヒント済みなのでアンヒントの検証には使えない (オラクルは自前フォントのみ)。

確定した規則:
- **水平位置は lsb 経由**: インクは `ペン + (x − xMin) + lsb` に出る — lsb=0 で xMin≠0 だと
  x 位置が全部 0 に潰れる。kikizake は全グリフ lsb==xMin。hmtx はグリフごとのメトリクスが要る
  (メトリクス 1 つだけのフォントは幅が壊れる)
- 塗りの基本は画素の真ん中ではなく **any-coverage に近い**: 1px 幅の棒がサブピクセル位置
  0.25..0.75 の範囲で厳密に any-coverage と一致。ただし辺が整数位置に近いとき外側に余分な
  画素が灯る (ドロップアウト規則の発火と思われるが正確な規則は未解明 — 8.0-9.0px の棒が
  7,8,9 に出る等、center+both/left/nearest の単純な組合せでは説明できない)
- フォント生成の罠: hhea は 36 バイト (40 ではない)、name 表は platform 3/encoding 1/lang 0x409
  のレコード 1/2/3/4/6 が要る、OS/2 のフィールド配置を間違えるとフォント解決が静かに失敗して
  フォールバックする (tmAscent の値で判別できる)

未完の井戸: 幅の水増しの正確な規則 (ドロップアウト)、曲線の輪郭 (quadratic) の走査、
合成斜体はアウトラインからの再走査であることは確定済み (打ち込みビットマップのせん断ではない —
斜体の minus が 5px から 8px に伸びる等、再ラスタライズの証拠あり)

### 走査変換の測定データ (2026-02 後半 — /tmp/scprobe.c と real-scale.txt/real-neg.txt)

高さ 32 (負でも正でも tmHeight=33) での垂直棒の測定:
- 棒 [0, 8px] → cols 0-8、[0, 32px] → 0-32 (右端は整数の辺を含む)
- 棒 [4, 32px] → 3-32、[8, 32px] → 7-32 (左端は 1 外側まで)
- 1px 棒 [8.0, 9.0] → 7,8,9。[8.25, 9.25] → 8,9。[8.875, 9.875] → 8,9,10
- 細棒 0.25-0.75px (左端 8.0) → 7,8。1.0-1.5px → 7,8,9。2.0px → 7-10
- サブピクセル位置 0.25-0.75 では厳密に any-coverage (touch を含む) と一致、
  整数位置の辺では外側に 1 画素ずつ水増しされる — ただし x=0 の辺だけは -1 に出ない

OpenType 仕様の走査変換規則 (ttch01): 規則 1 画素の真ん中が輪郭の中か上、規則 2 輪郭が真ん中を
通る、規則 3 (simple dropout) 隣り合う真ん中の間の走査線分が on/off 両方の遷移と交差し両画素とも
灯っていなければ左 (水平) / 下 (垂直) を灯す。素直な実装では測定を説明できない (12/17 まで — 
整数位置の辺の水増しが残る)。Windows の実装は仕様通りではないか、スケーリングの段階で座標が
動いている可能性。次の手順: 垂直の辺だけでなく水平の辺の y でも同じ掃引をし、位置の丸めと
ドロップアウトを分離する。ttfbuild.py は lsb=xMin の修正済み (これが無いと x 位置が全部潰れる)。

