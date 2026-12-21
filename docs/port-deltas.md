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
- **version.dll の縮め方**: membad fvsz 系列 — 写る木の長さは (size-4)/2 & !3、92 未満は INSUFFICIENT_BUFFER、
  92-95 は INVALID_DATA、96+ は成功。上流は A 64 バイト以外 unsupported。port の実装 (fileversion.rs) が測定済みで完全
- **version.dll の入れ物 AV**: fv.badbuf/vqv.badread — 読めない入れ物は +4 から触って access violation。
  上流は unsupported
- **GetWindowRect の書けない出力先**: 上流は access violation と契約に書くが、membad の winrect.null/ro は
  ERROR_INVALID_WINDOW_HANDLE で FALSE (違反なし) — port の測定を優先した。upstream の desktopwin.golden と矛盾しないか要検証
- **xthread 系列**: 別スレッドの窓にも題名の読み書き・タイマ・SetWindowPos が効く (membad xthread.*)。
  上流は OtherThread* で unsupported — msg/wintext/place では port を優先したが、
  上流の own_window_or_fail を使う他の API との整合は未検証

## gdi32 (解消方針: port の測定意味論を優先)

- 破線ペンと位相の引き継ぎ (dash_is_solid・dash_lit・draw_styled_line の start 返し) — lines キャンペーン。
  上流は破線を unsupported。篩型は未整備 — flux-signed が要るので要追随
- ExtCreateRegion の xform の角変換 (半は上へ丸め・軸平行のみ) — port 専用プローブ測定
- regions の +8 先読み (extrgn.wild/edge)・読めない点の graceful-0 (SEH 測定)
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
- **破線ペンの位相の引き継ぎ** (draw_styled_line が start を返し PolylineTo で連続) — 上流が lines を
  通すなら不要かもしれないが、位相の連続性を直接測るケースで検証すること
- **pen_frame の dash_is_solid** (弧・弦・扇では破線を実線として描く)
- **regions.rs**: ExtCreateRegion の xform 角変換・+8 先読み・読めない点の graceful-0、
  CreatePolyPolygonRgn 系 — kikizake region-full 測定で上流は poly/round/ellipse/rround 建設家族が
  落ちる (200/658、途中で停止) — region 建設は上流に無い大きな領域

## 上流で統一した追加ファイル (再適用パスで port の測定を戻す)

- **regions.rs**: ExtCreateRegion xform・+8 読み・PolyPolygon 建設家族 (前述)
- **device.rs**: mono_brush の Bayer 8x8 順序ディザ全規則 (輝度=(77R+151G+28B)/256、
  敷居 4xBAYER[y][x]+3 — smg/smr/smn/smb 全掃引で確定) — 上流は 2 色市松だけ
- **text/ttf.rs**: face_offsets (TTC)・family_names の言語ごとの収集 — 上流は sysface に統合済み
- **text/draw.rs**: encoding/cp932 の単位走査 — 上流の units 機構に再適合が要る
