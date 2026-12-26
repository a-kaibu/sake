# DirectShow (quartz) の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## MIDI のファイルの RenderFile (guest/graphmidi.golden、808、2026-12-22)

- 種類は名前の終わりでなく中身で決まる。RIFF の RMID も読む。読んだ後はファイルを閉じている (鳴らす前に消せる)。
- 無いファイルは 0x80040216 と最後のエラー 2。空のファイルは 0x80040265、`MThd` で始まる壊れた中身は 0x80040266 で、最後のエラーは 0 (808 の Windows 11。
  CI の Windows Server 2025 では壊れた中身は 0x80040218。golden は Windows 11 の値)。
- 壊れた中身: 見出しの数にトラックが足りない、終わりの印が無い、途中で切れる、状態の無いデータ、0xF1 から 0xF6 と 0xF8 から 0xFE の状態、
  3 バイトでないテンポ、トラックの前の別の区画。
- 長さは、終わりの印を除く最後の出来事の時刻。終わりの印までの空きも、終わりの印の後の出来事も数えない。文字・専用の出来事・テンポも出来事に
  数える。同じ状態のバイトを書かない続きは、文字や専用の出来事を挟んでも読める。
- 形式の番号 (0 から 3 まで測った) によらず、見出しの数のトラックを同じ頭から並べる。数を超えるトラックは読まず、数が 0 なら長さは 0。
- テンポはどのトラックに書いても全体に効く。SMPTE の時刻 (一秒 20・24・25・29・30 枚) はテンポによらず、29 枚は 30 枚と同じ長さ。
- 分け方 0 の長さは 240000 秒になった。鳴り方を測っていないので sake は止まる。

## グラフの解放と、用意を終えた知らせ (guest/dsgone.ja-golden、808、2026-12-22、9 つの場面、3 回同じ)

- IMediaEventSink::Notify の EC_WINDOW_DESTROYED (0x15) は、どの状態でも S_OK で、並びにも窓にも伝わらず、渡したフィルタの参照も最後のエラーも
  変えない。フィルタの NULL は確かめずに読んで落ちる (access violation)。
- グラフの参照が無くなるとフィルタを一つずつ外す。一度も Pause も Run もしていなければ足した新しい順 (Render の足した二つが一番新しい)、していれば
  描き手から源への順。一つを外すときは、つながったピンの相手の Disconnect と自分の Disconnect、SetSyncSource(NULL)、JoinFilterGraph(NULL) の順で、
  つながっていないピンの Disconnect は呼ばない。
- 初めの Pause か Run でグラフが自分で選んだ時計だけは、その前に全てのフィルタから外す。SetDefaultSyncSource で決めた時計では、しない。
- 時計の決まったグラフへフィルタを足すと、JoinFilterGraph の後に、その時計を SetSyncSource で渡す。
- Pause だけのとき、GetState は描き手の用意が済めばすぐ S_OK を返し、EC_PAUSED は少し遅れて届く。届く前に Stop すると出ない。用意しただけの
  Pause の後の Run は S_OK で、EC_PAUSED を繰り返さない。走ってから Pause した後の Run は、また EC_PAUSED を知らせる。

## フィルタグラフのポインタ (guest/comgraph.golden・graphmidi.golden)

- 一つのオブジェクトが面ごとに違うポインタを持つ。IGraphBuilder と IFilterGraph、IMediaEvent と IMediaEventEx は同じポインタ。
  IMediaControl・IBasicAudio・IUnknown はそれぞれ別。参照の数は一つ。IDispatch は E_NOINTERFACE で、出力先を NULL にする。

## 再生の操作 (guest/graphmidi.golden)

- Run と Pause は、止まった所からなら S_FALSE で最後のエラーは 0、再生中か一時停止中からなら S_OK で変えない。Stop はいつも S_OK で、
  動いていたときだけ最後のエラーを 0 にする。
- 終わりに着いても再生中のまま。その後は、止めても一時停止しても、次の Run はすぐに終わる。途中で止めた後の Run は初めから、途中で一時停止した
  後の Run は続きから。
- 状態の切り替えは別のスレッドが進める。Run の直後に GetState を呼ぶと、待ち時間を渡しても、切り替えの途中 (0x40237、VFW_S_STATE_INTERMEDIATE) の
  ときと済んでいる (0) ときがあり、途中でもう一度 Run を呼ぶと最後のエラーが 0 になることがある。sake では切り替えがすぐ済む。golden は、
  切り替えが済むまで GetState を繰り返してから測る。

## 標本の入れ物 (guest/dsalloc.ja-golden、808、2026-12-22)

- SetProperties は、境界が正でなければ VFW_E_BADALIGN、次に Commit の済みなら VFW_E_ALREADY_COMMITTED。断ると答えの出力先は全て 0。大きさは前置きと
  合わせて境界の倍数へ切り上げる。
- 時刻の終わりの無い標本の GetTime は VFW_S_NO_STOP_TIME で、終わりは始まりの次。時刻の無い標本は VFW_E_SAMPLE_TIME_NOT_SET で何も書かない。

## 終わりの待ち WaitForCompletion (guest/graphmidi.golden)

- 止まっているか、一時停止中か、終わりの知らせを受け取った後は 0x80040227 で番号 0。時間切れは 0x80004004 で番号 0。終わりは番号 1 で、
  一度の再生に一度だけ。最後のエラーは変えない。
- 番号の出力先は確かめない (NULL は access violation)。
- 待つ間は投函されたメッセージもタイマも配らない。10 ミリ秒より長い待ちでそれらが列に残っていると、最後のエラーが 0 になり、登録した
  メッセージ `AMUnblock` (ウィンドウ・wParam・lParam は 0) が列に一つ残る。続けて待っても一つのまま。このとき実機の待ちは期限の
  2 倍近くまで延びることがある。
- 待つ間に別のスレッドから SendMessage で送られたメッセージは、待ちの中で手続きへ渡る。

## 自作のフィルタを足した MPEG-1 の動画のグラフ (guest/dsmovie.ja-golden・dstimes.ja-golden・dspins.ja-golden、808、2026-12-22、体験版 47d8)

- Render(源の出口) は、間に「MPEG-I Stream Splitter」と「MPEG Video Decoder」を足してつなぐ。源の IAsyncReader には、個数 3・一つ 0x10000 バイトの
  入れ物を頼み、頭を SyncRead で 0x8000 バイトずつ読んで形と長さを決める。
- 分け手の入口のピン (名前も番号も「Input」) は、つなぐ前も後も、MEDIATYPE_Stream の System・VideoCD・Video・Audio の四つだけを受け、同じ四つを
  この順に数え上げる。
- 描き手には、映像の形が VIDEOINFO の RGB24 と RGB32 の型を渡し、標本の時刻は 90 kHz の時刻を 100 ナノ秒へ四捨五入した値。長さは終わりの塊の
  最後の時刻から決まる。
- Run は S_FALSE で、EC_CLOCK_CHANGED (0xD)、EC_PAUSED (0xE) の順に知らせる。描き手の全てが終わりを告げると、描き手を書かない EC_COMPLETE が
  一つだけ並ぶ。並びの終わりの符号の無い映像は、最後の二枚を見せずに EC_STREAM_ERROR_STILLPLAYING (7、0x80040264) を先に知らせる。
- フィルタを足したグラフの RenderFile へ無いファイルの名前を渡すと 0x80040216 で、グラフは変わらない。

## 音量と釣り合い (guest/graphmidi.golden)

- MIDI の出力は音量を持たない。読み込む前の四つの方法は 0x80004001 で何も書かない。読み込んだ後の put_Volume は、-10000 から 0 なら値を覚えて
  0x80004005、外なら 0x80070057。get_Volume は覚えた値を書いて 0x80004005。釣り合いは 0x80040253 で何も書かない。

## IMediaEvent の出来事 (guest/graphevent.golden、MIDI のグラフ)

- GetEventHandle のイベントは、列に出来事がある間だけ立つ。描画 (RenderFile) の前から同じハンドル。
- 止まった所から Run か Pause すると、初めの一度だけ EC_CLOCK_CHANGED (0x0D)、続けて EC_PAUSED (0x0E) が並ぶ。走っている間の Pause も EC_PAUSED。一時停止からの Run と Stop は何も並べず、Stop は列を捨てない。
- 終わりに着くと EC_COMPLETE (1、値は 0) が一度の再生に一つ並ぶ。
- GetEvent は一番古いものを取る。無ければ期限まで待ち、来なければ E_ABORT で 3 つの値に 0 を書く。
- WaitForCompletion は走っていなければ VFW_E_WRONG_STATE で列に触れない。0 ミリ秒なら一つだけ取り出し、待つなら終わりの知らせまで全て取り出して捨てる。
- SetNotifyFlags は 0 と 1 (通知しない) だけを受ける。通知しない間は何も並ばない。
- SetNotifyWindow の宛先には、出来事が並ぶたびに 1 個メッセージ (wparam 0、lparam は渡した値) が届く。並んだままの出来事がある時の登録は 1 個投函して最後のエラーを 0 にする。NULL で止める。
