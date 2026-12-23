# 作り切りの計画

設計書 (sake/kome アーキテクチャ) の §20 の段階 5 から 11 と、アーキテクチャのメモ
(性能・正しさ・試験のしやすさを設計で保証する) との差分を、依存の順に並べる。段階 0 から 4 は
済んだ (kome は komodaru/kome、headless の縦断シナリオは Windows 実機と一致する)。

各項目は、完了条件を満たしたときに「済」にする。完了条件を満たさないまま次へ進んだ項目は、
理由と残りをここに書く。

## A. 基盤 (段階 5 より前に入れる)

| 項目 | 作るもの | 完了条件 |
|---|---|---|
| A1 構成表 | `architecture.toml`: crate ごとの許す依存、unsafe、ホストの I/O、可変な static、決定性。ARCH 番号の規則として sake-lint が実際の依存とコードに照合する | 構成表に反する依存・unsafe・static を、規則ごとの壊す自己試験で検出する |
| A2 例外の台帳 | `docs/exceptions.toml`: 規則、場所、理由、関わる不変条件、ベンチ、回帰試験。lint の抑制は台帳に載ったものだけ許す | 台帳に無い抑制、試験やベンチの無い例外を lint が拒む |
| A3 複雑さ | ファイル 500 行で分割の検討、800 行で例外の審査、関数の長さ。生成コード・命令表は別の基準 | 超えたファイルを lint が出し、今の 3 ファイル (win/mod.rs、exec.rs、api.rs) を責務で分ける |
| A4 篩型 | Flux で幅とマスク、ページとアドレスの境界、ゲートの番号、ハンドルの番号の範囲を型に書く。CI に flux のジョブ | Flux の検査が CI で通り、範囲を外す変更がコンパイルで落ちる |
| A5 不変条件の台帳 | sake の `docs/invariants.toml` (kome と同じ形: 証明・モデル・結びつけ・試験で何を示し何を示さないか) | 台帳の各項目の試験・証明が実在することを lint が確かめる |
| A6 試験時間の予算 | cargo-nextest、試験の種類ごとの時間の予算 (純粋関数、モジュール、全体、CI の必須)、試験用のプロファイル (test-fast、release-checked) | 予算を超えた試験を CI が名前つきで出す。CI の実時間を記録する |
| A7 記録と再生 | 再生の標準の形式 (ランタイムの revision、seed、実行の形、初期のスナップショット・イメージ・入力の列・障害の計画のハッシュ)、`sake record`・`sake replay`・`sake minimize` | headless の失敗を記録から再現し、縮めた列を回帰に保存できる。kome の #2 と形式を合わせる |
| A8 fuzz と mutation | sake-cpu の解読・PE の解析・ゲートの引数に fuzz、cargo-mutants を週次 | 週次のジョブが走り、生き残った変異を Issue にする |

## B. 段階 5: baseline Wasm とモジュール管理

| 項目 | 作るもの | 完了条件 |
|---|---|---|
| B1 停止と復元の契約 | statepoint: API の境界・fault・実行量の切れ目で、PC・レジスタ・フラグ・確定したメモリ作用を回収する契約。参照実行器と同じ `Exit` | 参照実行器と baseline が同じ停止点・同じ状態を返すことを差分試験で確かめる |
| B2 baseline コンパイラ | `sake-wasm`: 命令の意味定義から基本ブロック単位で Wasm を作る (wasm-encoder、wasmparser で検証)。TargetProfile (Wasm の機能・メモリの形・最適化の形) を分ける | x86-oracle の全ての命令の種類で参照実行器と一致する。生成した Wasm を wasmparser が受け付ける |
| B3 モジュール管理 | 翻訳の単位、登録、上限つきのコードキャッシュ、自己書換えの検出 (backing の世代)、直接リンクの失効 | 書換え・失効・回収の試験を通す。キャッシュに上限と上限到達時の動作がある |
| B4 実際の Wasm ホスト | sake を Wasm にして Node (V8) で動かすホスト。headless シナリオを Wasm ホストで通す | Windows 実機と同じ出力。起動時間・メモリ・翻訳量を測って記録する |
| B5 性能のゲート | ベンチ (起動、頻出領域、ホスト呼び出し回数、メモリの内訳) と、退行を出す CI のジョブ。全体のメモリ予算 (guest、JIT、画像、音声、記録の内訳と上限) | 基準値を記録し、閾値を超える退行で CI が落ちる |

## C. 段階 6: ウィンドウ、再入、GDI、音声、入力

| 項目 | 作るもの | 完了条件 |
|---|---|---|
| C1 ウィンドウとメッセージ | ウィンドウクラス、メッセージの列、再入する callback (WndProc)、タイマ | 実機の golden と一致するメッセージの順序 |
| C2 GDI と DIB | DC の状態、座標変換、clip、ROP、palette、DIB の向きと stride、直接アクセスとの同期 | 実機の画素 golden と一致 |
| C3 音声 | waveOut 系のバッファ、再生位置、通知、停止・再開。callback は準備済みのサンプルを取り出すだけ | underrun と通知の順序の試験。callback が確保しないことの検査 |
| C4 入力 | 到着順、座標、キーの状態、focus、IME を記録できるイベントにする | 記録した入力の再生で同じ出力 |
| C5 小さな GUI シナリオ | ウィンドウを作り、入力で画像を更新し、短い音声を鳴らす | 偽ホスト・実ホスト・Windows 実機で比較できる |

## D. 段階 7: ゲーム製品との接続

| 項目 | 作るもの | 完了条件 |
|---|---|---|
| D1 公開 API | 起動・停止・状態の取得・入出力の接続 (型・時刻・完了・取消・背圧つき)。masu は内部の表を直接触らない | masu から sake を呼ぶ adapter が動く |
| D2 必要な API | 代表アプリが使う API を台帳に足す。DirectDraw (surface、lock、blit、palette、喪失と復旧) | 代表アプリを起動から終了まで実行できる |
| D3 互換設定 | ゲーム別の回避策を、対象・理由・条件・検証結果を持つ設定にする。カーネルにタイトル名の分岐を入れない | lint がタイトル名の分岐を拒む |

## E. 段階 8: 頻出領域の最適化とメモリ削減

| 項目 | 作るもの | 完了条件 |
|---|---|---|
| E1 Guest SSA | レジスタとフラグの SSA、メモリ・例外・外部作用を区別する。statepoint と結ぶ | 変換の前後を翻訳の検証 (SMT) で確かめる |
| E2 最初の最適化 | 不要なフラグ計算の除去、定数伝播、書き戻しの削減、重複ロードの削減、直接分岐の接続、呼び出し境界の特殊化、実行頻度で選ぶ | 互換性を保ったまま実測値が改善する |
| E3 研究寄りの最適化 | 複数出力の演算 (ADC・SBB・CMP/Jcc・MUL・シフト)、スカラーからの SIMD 化、実行履歴で選ぶ命令の融合 | 代表アプリで実行時間・生成時間・メモリを測り、採用を決める |

## F. 段階 9: 共有メモリと並列 worker

kome の IPC・Executor の契約・M:N の文脈保存 (kome のスレッドが作る) の上に作る。x86 のメモリ順序、原子操作、非整列アクセスの扱いを定め、litmus 試験で確かめる。完了条件は順序・失効・寿命の検証を通すこと。

## G. 段階 10: x64、D3D、追加アプリ

x64 の ABI (呼び出し規約、例外の表、TEB の形) と、対象の D3D。追加範囲の ABI と実機比較を持つこと。

## H. 段階 11: Linux・macOS、GUI コマンド化

Windows 以外の Personality を、Windows 固有の前提を kome に入れずに追加する。Linux は crates/sake-linux: 静的リンクの i386 と Arm64 の ELF を、
プロセス一つ・スレッド一つと、標準入出力とメモリの中のファイルの木で動かす (`sake linux`)。同じ実行ファイルをホストの Linux でも動かして比べる
(i386 は crates/sake-linux/tests/native/main.rs、Arm64 は本物の Arm の Linux の記録も持つ tests/arm64.rs。ファイルは、同じ行を両方の CPU で動かす tests/files)。Mac は crates/sake-mac: 静的な x86-64 の
Mach-O を同じ形で動かし (`sake mac`)、本物の macOS 26 の記録した答えと比べる (crates/sake-mac/tests/macos.rs)。使われている範囲の表と
一つのプロセスは、両方が crates/sake-process を使う。保存・通信・スレッドはホストへ渡し、kome に通信の実装は入れない。GUI の観測・操作 API (画面、音声、UI の意味情報、入力、成果物)。

## 状況

- A1–A6: 済 (sake-lint の ARCH001–ARCH005・exceptions-ledger・file-size・function-size・flux-scope・invariants-ledger・test-budget)。
  A3 の 3 ファイルは構造の立て直し (2026-12) で分けた: 互換層の関数は DLL ごとのディレクトリ (win/kernel32 など) と
  その表 (`win/<DLL>/mod.rs` の TABLES、lint dll-layout) に、win/mod.rs は 500 行の内に収まり、実行の統括は
  crates/sake-jit と crates/sake/src/run に移った。
  A4 の注釈は全ての製品の crate に入った: 整数を受け渡す全ての関数に篩型の注釈があり (台帳 docs/flux-pending.txt は空)、
  sake-crt を除く全てで check-overflow = "strict" の検査が通る。Flux が扱えない書き方と代わりの書き方は docs/flux.md に
  集めてあり、lint flux-ice が同じ書き方の持ち込みを拒む。
- A7: 済。`crates/sake/src/trace/` が記録 (Recorder)・再生 (Replayer)・縮小 (台本のホスト) とテキストの形を持ち、
  `sake record`・`sake replay`・`sake minimize` がそれを使う。記録はホストの境界のやり取りの列で、sake は
  ホストの応答だけから決まるので、kome に入る入力の列もこれで決まる。kome の #2 と同じく、最初に違った
  位置で止めて両方の値を返し、読み飛ばしも並べ替えもしない。記録は実行ファイルの SHA-256 とランタイムの
  revision を持つので、ゲストを作り直した・kome を上げたときは記録を取り直す (縮めた記録は回帰として
  保存できるが、clang の版でゲストのバイト列が変わるため、試験は記録をその場で取って確かめる)。

- A8: 済。fuzz/ (cargo fuzz) の対象は decode (解読)、pe (解析と短い実行)、gate (互換層の全ての関数を
  任意の引数で呼ぶ実行ファイル、crates/sake-testkit/src/synth.rs)。gate は同じ入力の読み方の性質試験
  (crates/sake/tests/gate.rs) が毎回の CI でも走る。週次のジョブ (.github/workflows/weekly.yml) が
  各対象を 20 分、変異試験 (cargo-mutants、16 に分けてワークスペースの試験で) を走らせ、生き残った
  変異・時間切れ・fuzz の失敗を一つの Issue にする。最初に手元で見つかった生き残り
  (Update の読み出しを Kani の証明だけが見ていた) は crates/sake-cpu/tests/update.rs で捕まえた。

- B1・B2: 済。crates/sake-wasm が基本ブロックを Wasm に訳す (emit・translate)。状態はメモリ env.state の
  決まった位置 (abi.rs)、演算は import で sake-cpu の alu を呼び、メモリのアクセスは import でホストが
  答える。ブロックは実行量の切れ目・fault・トラップ・TF で参照実行器と同じ所で止まり、状態を書き戻す
  (Code: Budget・Next・Fault・Trap・Interpret)。訳せない命令 (境界の中・ブロックの始めで解読できない)
  は参照実行器で一つ進める (dispatch.rs の Translator)。差分試験 (tests/differential.rs) は全ての命令の
  種類と任意の命令の列を wasmi と参照実行器で走らせて比べる。見つかった誤り (条件の中で作った影が
  条件の外で 0 を書き戻す) は lint の jit-shadow で戻らないようにした。TargetProfile は今は
  ブロックの長さだけを持つ。

- B3: 済。コードキャッシュ (dispatch.rs) はブロックごとに頁の世代 (Backing) を持ち、入る前と走らせた
  後に確かめて、変わっていれば捨てる。実行中のブロックが自分の命令のバイトを書いたら、生成した
  コードはその命令を終えた所で返る (Stored::Code)。ブロックは互いに直接飛ばず毎回表で引くので、
  表から消せばリンクも消える。上限 (Limits: ブロックの数と Wasm のバイト数) に届いたら表を空にして
  から入れ、上限より大きなブロックは置かずに参照実行器で進める。lint の jit-store が、書き込みが
  書き換えの検出を通ることと、実行器が store の結果を Stored::of で作ることを守る。

- B4: 済。sake の実行器を Executor で差し替えられるようにした (参照実行器 Reference と、翻訳した
  コードの Translator)。ゲストのメモリは実体の頁ごとに書き込みの世代を持ち (Backings)、kome の
  MapGen と合わせて頁の世代になる。crates/sake-wasmi は wasmi の上の実行器で、メモリの import は
  呼び出しを中断してゲストのメモリで答える。縦断シナリオは翻訳した実行でも参照実行器と全て等しく、
  Windows 実機の出力と一致する (crates/sake/tests/translated.rs)。crates/sake-node が sake を
  wasm32 にし、node/sake.mjs がその import (記憶域・時計・コンソール・ブロックの読み込みと呼び出し)
  を Node で与える。ブロックは V8 が WebAssembly.Instance にし、メモリと演算の import は
  sake_node.wasm へ呼び返す。縦断シナリオは V8 の上の翻訳した実行でも Windows 実機と同じ出力に
  なる (crates/sake-node/tests/node.rs)。起動・実行の時間、翻訳の量、記憶は docs/measurements.md。
  lint の node-contract が Rust と JavaScript の関数の名前、状態の記憶の位置、記憶域の失敗の番号を照合する。

- B5 (済): 性能のゲート。node/bench.mjs が試験のゲストを Node のホストで何度か動かし、数
  (命令・翻訳・捨てたブロック・生成した Wasm・呼び返し・ブロックの呼び出し・ゲストの記憶の最大) は
  同じ機械で動かした変更前と比べ、増えれば落ちる。時間は同じ実行の中の二つのシナリオの比 (speedups) と、
  変更前 (main との分かれ目) を同じ機械で交互に動かした 変更後 / 変更前 の中央値 (bench.ab、--against) で
  確かめる (基準の時間との比は CI のランナーごとに 1.5 倍以上揺れるので 2026-12-06 に外した)。記憶は docs/memory-budget.json の内訳
  (process の RSS・v8_heap・runtime・engine・guest・jit。Windows のゲームを一本動かす前提の上限で、根拠は
  masu で測った実ゲームの値) ごとの上限と全体の上限と、繰り返した回の最大で比べる。CI の bench の
  ジョブ (scripts/ci/bench.sh) が走らせ、変更前の数を一つ減らした写しで落ちることも確かめる。
  lint の bench-gate が、ジョブと予算の内訳と、数をリポジトリに置かないことを守る。ブロックの import は受け口の
  module (crates/sake-wasm/src/adapter.rs) が sake_node.wasm の export に直に繋ぎ、演算と短い
  メモリのアクセスは JavaScript を通らない (実行 441 ms → 139 ms、docs/measurements.md)。受け口は
  wasmi の上で helpers と直のメモリに対する差分試験 (crates/sake-wasm/tests/adapter.rs) を持ち、
  lint の node-contract が受け口の import の名前を JavaScript と照合する。
- C1 (済): ウィンドウとメッセージ。crates/sake/src/win/user32 がクラス・ウィンドウ・スレッドごとの
  メッセージの列・タイマを持ち、win/callback.rs がゲストの手続きを呼ぶ (再入。境界の入口
  CallbackReturn へ戻り、ESP を積む前へ戻して続き Then を処理する)。user32 の 16 関数と
  GetModuleHandleA は台帳 (docs/apis.toml) にある。guest/window.c の出力は Windows 実機
  (guest/window.golden、CI の windows ジョブ)・sake の実ホスト・偽ホスト (任意の速さ)・翻訳した
  実行・Node で一致する。実機で分かったこと: DestroyWindow は WM_DESTROY の前に 0x0090 を送り、
  DispatchMessageA は TIMERPROC の EAX を返す。KillTimer は無いタイマで最後のエラーを変えない。
  台帳に USER-1、lint user-default。
- C2 (済): GDI と DIB。crates/sake/src/win/gdi32 がメモリ DC・DIB セクション (8・16・24・32 ビット、
  向きと 4 バイトの境の行の幅)・ブラシ・原点・clip を持ち、画素はゲストのメモリだけに置いて
  関数ごとに行の帯を読み書きする (直接の書き込みとの同期)。画素の規則は gdi/surface.rs (純粋)。
  gdi32 の 19 関数と user32 の FillRect は台帳にある。guest/gdi.c の出力は実機・実ホスト・
  偽ホスト・翻訳した実行・Node で一致する。実機で分かったこと: ROP は 32 ビットの上の 8 ビットも
  含む生の画素のビット演算 (WHITENESS は 0xFFFFFFFF、ブラシの色の上の 8 ビットは 0)、GetPixel は
  上の 8 ビットを捨てる、GetObjectA の高さは常に正、色表の違う 8 ビットの間の転送は最も近い色の
  番号を通す、IntersectClipRect は重なりが空でも COMPLEXREGION を返す、標準のオブジェクトの
  DeleteObject は TRUE。台帳に GDI-1、lint verified-lines (台帳の verified が golden の行を指す)。
- C3 (済): 音声。crates/sake/src/win/winmm が waveOut の 10 関数と、開いた装置ごとの通知の
  スレッド (ゲストから見える一つのスレッド。CALLBACK_FUNCTION の手続きはここで呼ぶ) を持つ。
  仮想の装置 (winmm/device.rs) は仮想の時計で消費し、鳴らした PCM はホストの境界 Speaker へ渡す。
  実時間の音声の callback は svc/audio.rs の Ring から取り出すだけで確保しない (試験で確保を数え、
  lint hot-path (docs/hot-paths.toml) が形を守る)。台帳に AUDIO-1。CI の Windows には音声の装置が無いので、使用者の
  判断で仮想の音声装置 Scream 3.6 を版と SHA-256 を固定して入れ (scripts/ci/audio-device.ps1。
  4.0 は windows-2025 で devcon が止まった)、guest/audio.golden を実機で取った。出力は実機・実ホスト・
  偽ホスト・翻訳した実行・Node で一致する。実機で分かったこと: TIME_MS の waveOutGetPosition は
  wType を TIME_BYTES に書き換えてバイト数で答える。
- C4 (済): 入力。ホストの入力は InputEvent (移動・ボタン・ホイール・キー・文字・フォーカス・IME) で、
  trace の input・next-input の行として記録・再生できる (無作為な時刻の入力の再生で同じ実行、
  crates/sake/tests/input.rs)。win/user32/input/ がデスクトップ (カーソル・非同期のキーの状態・
  活性とフォーカス・重なりの順) とスレッドの入力の列を持ち、seq.rs が活性化・非活性化・表示・
  破棄で送るメッセージの列を Step の列として順に送る (再入は Then::Sequence)。retrieve.rs が
  取り出しの順 (送られたもの、投函、入力、WM_PAINT、WM_TIMER) と、マウスの WM_NCHITTEST・
  WM_SETCURSOR、ダブルクリック、同期のキーの状態を扱う。user32 の 11 関数 (ShowWindow・
  SetForegroundWindow・SetFocus・SendInput・GetKeyState・GetAsyncKeyState・TranslateMessage など)
  は台帳にある。guest/input.c の出力は実機・偽ホスト・翻訳した実行・Node で一致する。実機で
  分かったこと: 表示は WM_SHOWWINDOW・WM_WINDOWPOSCHANGING (0x43、0x03)・WM_ACTIVATEAPP・
  WM_NCACTIVATE・WM_ACTIVATE の順で、フォーカスは WM_ACTIVATE の既定の処理の中で移り
  (WM_IME_SETCONTEXT の既定の処理が WM_IME_NOTIFY を送る)、手続きが WM_ACTIVATE を既定の処理へ
  渡さなくても後で移る。押し続けたキーの WM_KEYDOWN は繰り返しの数へまとまり、マウスの取り出しは
  覗くたびに WM_NCHITTEST、取り出すときに WM_SETCURSOR を送る。WINDOWPOS の hwndInsertAfter は
  最も前のウィンドウの最後か HWND_TOP。台帳に INPUT-1、lint user-queue-writes (列が無いときに
  書き込みを捨てない)。
- C5 (済): 小さな GUI。guest/gui.c は見えるポップアップの画像を DIB に持ち、WM_PAINT で
  BeginPaint の DC へ写す。クリックで四角を描いて InvalidateRect、キーで色を変えて消去つきの
  InvalidateRect、UpdateWindow、GetDC の DC への直の描画、'S' のキーで CALLBACK_WINDOW の音。
  win/user32/paint.rs が GetDC・ReleaseDC・BeginPaint・EndPaint・InvalidateRect・UpdateWindow を、
  win/gdi32 が DC の描く先 (Surface: ビットマップかウィンドウの面) とシステムの領域 (Region) を持つ。
  描いた面は EndPaint・ReleaseDC でホストの境界 Screen (Frame) へ渡す。音の装置の有無は
  Options の speakers (sake run の --speakers、記録の見出しの speakers の行)。出力は実機
  (音の装置の無い CI)・実ホスト・偽ホスト・翻訳した実行・Node で一致し、偽ホストの画面は
  ゲストが読んだ画素と同じ。実機で分かったこと: fErase は最後の WM_ERASEBKGND が 0 を返したかで
  消すまで立つ (bErase の無い InvalidateRect の後も)、BeginPaint は更新の領域 (離れた矩形は
  その間を含まない) だけへ描き、rcPaint はそれを囲む矩形、UpdateWindow は WM_PAINT を直に送る、
  前の実行のプロセスが最後の入力を受けていると ShowWindow は前面にせずに活性化する
  (WM_NCACTIVATE が 0)。台帳に PAINT-1、lint guest-stdout (ゲストは書く前に標準出力の
  ハンドルを取る)。
- D1 (済): 公開の接続。crates/sake/src/session.rs の Session が起動 (start)・区切った実行 (advance)・
  停止 (cancel)・状態 (status)・入力 (input、届く時刻つき)・出力 (output、画面と音) を持つ。advance と
  cancel は Session を受け取って終われば Ended を返すので、終わった実行は進められない
  (compile_fail の doc 試験)。区切りは実行権の切れ目にだけ置き、待たずに返した (Wait::Return)
  後はまず時計を進めるので、どう区切っても run と同じ実行になる (性質試験)。背圧: 出力は上限
  (Flow::outputs、NonZeroUsize) まで溜まると命令を実行せずに Backlog で返り、入力は上限と時刻の
  逆順を拒む。台帳 SESSION-1、lint session-surface (接続は内部の型を見せず、Runtime は crate の外へ
  出ない)。masu 側は a-kaibu/masu の crates/sake-adapter (独立したワークスペース) が、ゲームの
  フォルダと .exe から実時間のホストで動かし、headless・GUI のゲストが Windows 実機と同じ出力を
  出し、GUI の画面が masu に届く (masu の CI ジョブ sake-adapter、masu-lint sake-session が
  session・host・run・end 以外の sake の道筋を拒む)。

- D2 (済): DirectDraw 7。代表アプリは自前のゲスト guest/ddraw.c (VN のエンジンが使う形: ウィンドウの
  協調レベル、主面とクリッパ、システムメモリの 32 ビットと 8 ビットの面、Lock、塗りつぶし、Blt・BltFast、
  整数倍の拡大、色のキー、色表、喪失と復旧、参照の数) で、起動から終了まで Windows 実機と全行一致する
  (偽ホスト・翻訳した実行・Node)。COM の土台 (crates/sake/src/win/ole32/com.rs) は仮想関数の表をゲストの
  メモリにインターフェイスごとに一度置き、実装した方法は境界の入口へ、実装していない方法は実装して
  いない import と同じ入口へ結ぶ。表の並びは lint com-vtables がゲストのヘッダ (SDK の順) と比べる。
  方法は 34 個を台帳 (docs/apis.toml) に載せ、測っていない使い方は End::Unsupported。台帳に DDRAW-1。
  実機で分かったこと: 行の幅は一行のバイト数を 8 の倍数に切り上げた数、形式を指定しない面は 32 ビットの
  RGB、面の外へ出る矩形は切り詰めずに DDERR_INVALIDRECT、8 ビットから 32 ビットへの Blt は E_NOTIMPL、
  GetPalette は参照を増やす、Lock の記述のフラグに DDSD_LPSURFACE は無い。

- D3 (済): 作品ごとの互換設定。compat/<名前>.toml が対象 (実行ファイルの SHA-256 と人が読む作品の名前) と
  回避策 (設定・値・理由・条件・検証結果) を持ち、crates/sake/src/compat.rs が読んで実行の設定
  (Options) に当てる (`sake run --compat`)。対象と違う実行ファイルには当てずに止める。互換層と
  カーネルは作品を知らず、lint compat-titles が製品のコードの実行ファイルの名前・互換設定の作品の名前と
  SHA-256・実行ファイルを計る所 (照合と記録の他) を拒む。台帳に COMPAT-1。設定は今は speakers だけで、
  作品を動かす段階で Setting に足す。

- E1 (済): Guest SSA (crates/sake-ssa)。一つの基本ブロックを、値 (定数・入口の状態・読み出した値・
  32 ビットの演算・選択)、順序のあるメモリの作用 (読み出し・書き込み。失敗しうる作用)、命令ごとの
  statepoint (命令の後のレジスタ・EFLAGS・EIP) にする。フラグは sake-cpu の alu と同じビットの式。
  ブロックの終わり (分岐・持ち上げない命令・読めない命令・上限) を区別し、TF が立つときは使わない。
  持ち上げ (lift) と実行 (eval) は参照実行器との差分試験で、簡約 (定数の畳み込み・恒等式・共有・使わ
  ない値の除去) は前後のブロックの同値を z3 (SMT-LIB2、QF_BV) で確かめる。z3 の問いの式の意味と、
  問いが違いを見逃さないことも z3 で確かめる。ブロックを変換する関数に z3 の試験があることと、CI が
  z3 を入れることは lint ssa-validated が守る。台帳に SSA-1。

- E2 (済): 最初の最適化。最適化の段 (crates/sake-wasm/src/tier.rs) は Guest SSA の簡約 (不要なフラグの
  式・定数・共有・使わない値) と重複ロードの削減の後のブロックを訳し、書き戻しはブロック (自分へ戻る
  繰り返しなら、繰り返し) が変えた欄だけにする。持ち上げない命令は台帳 docs/ssa-ops.toml (lint
  ssa-ledger)。直接分岐の接続: ブロックは共有の funcref の表 `env.links` (4096 欄、欄の番号は抜ける EIP の
  乗算のハッシュ、欄の印は状態の記憶) を引き、Next で抜けて実行量が残れば、つないだブロックの `run` を
  末尾呼び出し (`return_call_indirect`) する。戻り・間接の分岐も同じ表を引く。つなぐのは
  走った回数を数え終えた (baseline のまま数えていない) ブロックだけ。つなぎは実行の終わりに印 (メモリ・境界・
  見張りの世代・対応の世代) を封じ、次の実行の始まりに保たれていれば残す (API の呼び出しで戻るたびにつなぎ直さない)。書き込みは状態の記憶の RUNNING
  (走っているブロックの先頭) で照らし、つないだブロックの頁 (実体の頁で、別名も含む) を書いたらその場で
  全てのつなぎを外す。置き場から module を返す前・置き場を捨てる前・印が保たれない実行の始まりにも外す (試験は
  docs/guards.toml の jit-link)。計算のゲスト (guest/compute.c) のブロックの呼び出しは 340,596 回から 1,289 回になり、
  参照実行器との実行時間の比は 1.76 倍から約 3 倍になった (docs/measurements.md)。メモリの直接の道:
  ゲストのメモリの実体は全て実行器が持つ一続きの領域 (crates/sake-guestmem/src/region.rs) に置き、プロセス
  ごとの kome の `SoftTlb` (4096 項目) を、ブロックは 1・2・4 バイトのアクセスごとに引く
  (crates/sake-wasm/src/fast.rs、baseline と最適化の段の両方)。当たれば `env.guest` の領域を直に読み
  書きし、外れたら import で答えて、その頁を表に載せる。表の番地と領域の番地は状態の記憶の
  TLB_BASE・REGION_BASE で、ホストが呼び出しごとに書く (V8 は sake_node.wasm の記憶の中の表をそのまま
  引き、wasmi は呼び出しの初めと載せた後に `env.guest` の先頭へ写す)。翻訳したコードの頁は、置く前に
  書き込みの側を載せない頁にする (kome の `protect_code`、どの別名・どのプロセスからも) ので、命令の
  バイトへの書き込みは必ず遅い経路を通り、書き換えの検出・見張り・世代はそのまま成り立つ。sake の
  対応・保護の変更は通知つきの口を通す (lint fast-path-observed)。ブロックと実行器の側は lint
  fast-path-emitted。メモリの呼び返しは compute で 785,048 回から 18 回、参照実行器との比は約 3 倍から
  8〜11 倍になった。実行頻度で選ぶ: まだ翻訳していない入口へは参照実行器で `translate_after` 回 (製品の
  形は 4 回) 入り、翻訳と同じ区切りで止める。それを超えた入口だけを baseline で翻訳し、さらに 16 回
  走ったら最適化の段へ上げる (試験は docs/guards.toml の cold-entries)。headless の翻訳は 129 個から 31 個、実行は中央値で
  32.8 ms から 23.3 ms になった。最初の命令を持ち上げないブロックはその命令だけに作り直し、続きを
  最適化の段へ上げる (compute の演算の import は 149,253 回から 40,681 回)。呼び出し境界の特殊化:
  受け口は演算ごとの口 `sake.jit_<演算>` と二語目の `sake.jit_high` を import し、sake_node.wasm は
  演算ごとの export で答える (番号で振り分ける汎用の口を通らない。lint node-contract。二語目を覚えた値で答えることは docs/guards.toml の jit-hot-path の試験)。
  E2 は済。
- E2 の後 (翻訳と V8 の読み込み、2026-11-28): つなぎの表を import するのはつなぎの module
  (crates/sake-wasm/src/chain.rs) だけにし、ブロックは `env.chain` を末尾呼び出しする (V8 の Instance が
  表の import で約 3 倍重く、表を import した Instance の数でさらに重くなるため)。製品の形は baseline を
  経ずに、冷たい回数 (8 回) を超えた入口を初めから最適化の段で訳す (`Tiering::Direct`)。前者は lint
  link-table-owner、後者は docs/guards.toml の cold-entries の試験が守る。数と時間は docs/measurements.md。
- x87 (済、2026-11-28、2026-11-29 に全ての命令): D8〜DF と FWAIT を参照実行器で実行する。超越関数・FPREM・FSCALE・FXTRACT・FNSAVE・FRSTOR・FBLD・FBSTP・16 ビットの形の環境も実機 (checks/x86-oracle) に合わせる。予約の番号は実機と同じく #UD。
  隠していない例外は実機と同じ結果 (行き先を書かない、指数を 24576 ずらした値、FOP・FDP) にして待たせ、待つ命令で
  #MF を起こして Windows の例外 STATUS_FLOAT_* にする (順位と終了コードは guest/mf*.c で実機と比べる)。規則は実 CPU との照合
  (checks/x86-oracle の x87) で決め、スレッドの初めの制御語 0x027F と double の計算は guest/x87.c で
  Windows 実機と比べる。翻訳は x87 の命令の前で抜ける。参照実行器は命令ごとに整数の部分だけを写す
  (lint x87-state)。
- msvcrt (進行中、2026-11-28): Windows の msvcrt.dll をゲストの中で動く C の DLL (guest/crt/、sake-crt)
  として作り、関数ごとに docs/crt.toml の台帳と Windows 実機の golden で確かめる (lint crt-ledger)。
  済: メモリ・文字列・文字の種類・確保・errno・rand・数の読み取り・qsort・起動と終わり・fprintf (浮動小数点数を含む)・流れ (fopen ほか、
  ファイルの番号と文字の形、guest/stdio.c)。次: atof・setjmp・スレッド・時刻・ロケール・remove と _mkdir。
- msvcrt のマルチバイト (予定): GetACP・GetCPInfo を互換層に入れ、C のランタイムの先頭バイトの表
  (_ismbblead・__mb_cur_max) をそのコード ページから作り、__getmainargs の分け方も先頭バイトを
  区別する。実機の CI はコード ページ 1252 なので、932 の分け方は先頭バイトの表の golden で確かめる。

## 進め方

- main へ直接 push する。各項目は試験 (unit 以外を含む)、lint の規則、台帳の更新と一緒に入れる。
- kome の revision は kome の CI が緑のものに上げ、上げるたびに縦断試験を通す。
- 長い実行 (Kani、mutation、fuzz) は CI の時間の予算に収める。収まらない証明は分けるか範囲を狭め、範囲を docs/proofs.tsv に書く。
