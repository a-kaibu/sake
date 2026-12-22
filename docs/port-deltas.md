# port-measured-fixes のマージで留保した意味差 (領域ごとの再適用パスで取り戻すもの)

マージ解消では上流の構造を優先し、port 側の実測意味論で上流とずれるものをここに記録した。
各項目はローカル main の AGENTS.md と membad プローブに測定の根拠がある。

## kernel32

- **長い名前は graceful**: CreateMutexA/CreateEventA/OpenMutexW/GetModuleHandleW など — 実機は
  32768 を超える名前でも照合して失敗するだけ (membad mutex.len33000 は NULL・mutex.longname 300 バイトは成功)。
  上流は MAX_PATH 超で Unsupported。port は Name::TooLong (32768 超) と 32768 バイトまでの受理を実装。
  → objects.rs には織り込み済み (TooLong は graceful)。library.rs の read_wide_name は未適用 (260 で Unsupported のまま)
- **ヒープの検証連鎖**: heapalloc.wild/zero — +8 を読みその +4 を辿る。port 実装は留保せず織り込み済み (heap.rs)
- **疑似ハンドルの graceful 失敗**: wait/semaphore/mutex/event — membad 疑似ハンドル族。織り込み済み
  (上流の pseudo() 拒否を除去)。ただし上流が pseudo() を入れた他の箇所との整合は未検証
- **kernel32 の空の資源ディレクトリ**: frn.mod_k32 — 織り込み済み (findres.rs)
- **コロンの退化した形**: colonprobe — path.rs に port の実装が残っているが上流の u16 化と混在。要検証
- **DOS デバイスは拡張子を剥がさない**: devprobe — path.rs に織り込み済み
- **セキュリティ属性の受理**: secattr.valid — mutex/semaphore に織り込み済み

(領域の解消が進んだら追記する)
- **疑似ハンドル全般**: membad では wait/semaphore/mutex/event/close で graceful (ERROR_INVALID_HANDLE)。
  上流の pseudo() 拒否は unreconciled — wait.rs 等では除去済みだが api.rs の pseudo 自体は残る。
  全呼び出し側の棚卸しが要る
- **version.dll の縮め方**: **深井戸と確定** (2026-02 の掃引): wLength の式 (min(len, (size-4)/2 を 4 倍へ)) と 92/96 の境界は確定したが、写る内容は節ごとの構造コピーで port の実装 (tree[0..shown]+印) も実機と合わない — 印は縮めた入れ物に書かれない。生データは upstream docs/measured/version.md。version.dll はユーザモードなので逆アセンブリが容易
  92-95 は INVALID_DATA、96+ は成功。上流は A 64 バイト以外 unsupported。port の実装 (fileversion.rs) が測定済みで完全
- **version.dll の入れ物 AV**: fv.badbuf/vqv.badread — 読めない入れ物は +4 から触って access violation。 (上流には or_raise の機構がある — 測定プローブに SEH のハーネスが要る)
  上流は unsupported
- **GetWindowRect の書けない出力先**: 上流は access violation と契約に書くが、membad の winrect.null/ro は
  ERROR_INVALID_WINDOW_HANDLE で FALSE (違反なし) — port の測定を優先した。upstream の desktopwin.golden と矛盾しないか要検証
- **xthread 系列**: 別スレッドの窓にも題名の読み書き・タイマ・SetWindowPos が効く (membad xthread.*)。
  上流は OtherThread* で unsupported — msg/wintext/place では port を優先したが、
  上流の own_window_or_fail を使う他の API との整合は未検証

## gdi32 (解消方針: port の測定意味論を優先)

- ~~破線ペンと位相の引き継ぎ~~ **解消** (PR #221・devin/port-dash): gdidash プローブの実機測定で「位相は常に 0」「弧は実線」は覆た — 位相は DC が持ち LineTo・PolylineTo は書き戻し、MoveToEx は 0 に戻し、Polyline・多角形は 0 から書き戻し、矩形は右上から反時計回りで書き戻さず、弧も破線。guest/gdidash.golden で三者一致
  (元の記述: 上流は破線を unsupported だった)
- ExtCreateRegion の xform の角変換 — **深井戸と確定** (PR #205 の調査): 参照実装の round-half-up は実機と合わない (同じ 3.5 が正の移動で 4・負の移動で 3)。28 症例の生データと反証済み規則は upstream docs/measured/gdi32.md — win32k の逆アセンブリか系統的掃引が要る
- ~~regions の +8 先読み・読めない点の graceful-0~~ **解消** (PR #213・devin/port-membad): extrgn の +8 先読みと点の列の graceful は gdibadptr.golden で三者一致。残るのは xform の角変換だけ (参照実装も実機と合わない深井戸 — upstream docs/measured/gdi32.md に 28 症例の生データ)
- arc_direction の円弧の向き
- 上流の `dc` 引数つき draw_styled_line など、呼び出し側の型の齟齬はコンパイルで洗う

## フォント系 (上流の構造を優先 — 以下は再適用が要る port の寄与)

- **System フォントの全角 — MS Gothic フォントリンク** (c34add84): 日本語 System は全角を MS Gothic
  ppem16 の打ち込みで描く。mod.rs の system_raster/system_dbcs フィールドは残したが、描画経路は
  上流の text 構造に再実装が要る
- **既定フォント System のラスタ描画** (f2a9c049): jvgasys.fon + 成功時のエラー消去
- **GetGlyphOutlineA cp932** (7d5bedd0) と **EBDT/EBLC 埋め込みビットマップ** (9dfc1dec)
- **CreateFont 名解決 — OS のファイルから cp932** (a2151c9b): match_memfont/load_system_font。
  上流の bind/sysface と機能が重なる — 統合の設計が要る
- **GetTextExtentPoint32A の末尾から読む順序** (tepin.len1-8) と制御文字・cp932 幅表
- **fon.rs** (jvgasys NE パーサ) は port 専用ファイルとして残存 — 参照が切れているので再配線が要る

## gdi32 描画系 (実証のため上流で統一 — 再適用すべき port の差分)

upstream main は kikizake lines 673/673・pixel 48/48・region スコープ内 421/421 を自力で通す。
統合を単純にするため draw/* は上流に揃えた。再適用すべき port の差分:
- ~~破線ペンの位相の引き継ぎ~~ **解消** (PR #221 — 上記)

- ~~pen_frame の dash_is_solid~~ **解消** (PR #221 — 実機では弧・弦は破線になる。実線化は参照実装の誤りだった)
- ~~**regions.rs** の建設家族~~ **解消** (PR #205・devin/port-region): ceil 走査の統一・CreateRoundRectRgn・楕円の縮退で 606/658 (残りは参照と同じ深井戸)。残件: xform の角変換は深井戸のまま。元の記述:: ExtCreateRegion の xform 角変換・+8 先読み・読めない点の graceful-0、
  CreatePolyPolygonRgn 系 — kikizake region-full 測定で上流は poly/round/ellipse/rround 建設家族が
  落ちる (200/658、途中で停止) — region 建設は上流に無い大きな領域

## 上流で統一した追加ファイル (再適用パスで port の測定を戻す)

- ~~**regions.rs**~~ **解消** (PR #205/#213 — 前述。xform の角変換だけ深井戸として残る)
- ~~device.rs: mono_brush の Bayer 8x8 順序ディザ~~ **解消** (PR #214・devin/port-bayer): 輝度の規則と網かけの snap は devbitmap.golden で三者一致。ビットマップのブラシは halftone のパイプラインの別機構と判明し unsupported のまま (docs/measured/gdi32.md)

- **text/ttf.rs**: face_offsets (TTC)・family_names の言語ごとの収集 — 上流は sysface に統合済み
- **text/draw.rs**: encoding/cp932 の単位走査 — 上流の units 機構に再適合が要る
