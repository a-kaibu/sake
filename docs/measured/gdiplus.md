# gdiplus (GDI+) の測定

## GdiplusStartup・GdiplusShutdown (gdipstart.golden、808、2026-12-21)

- 起動の構造が NULL なら InvalidParameter (2)、版 0・4・0xFFFFFFFF は UnsupportedGdiplusVersion (17)。版 1 で裏のスレッドを抑えて出力の構造が
  NULL なら InvalidParameter。どれも印と最後のエラーを変えない。
- 版 1・2・3 は起動でき、印は 0 でなく、起動ごとに違う。SuppressExternalCodecs は答えを変えない。
- 最後のエラーは、起動していないときの起動だけが 0 にする。起動の数は GdiplusShutdown のたびに、印が 0 でも一つ減る: 0 の印で二度
  終えたぶん、版 2・3 の印を終えないうちに no_codecs_first の起動が初めての起動に戻り、最後のエラーが 0 になった。
- 裏のスレッドを抑えない起動は出力の構造 (NotificationHook・NotificationUnhook) を書かない。
- GdiplusShutdown は最後のエラーを変えない。

## 行列 (gdipmat.golden、CI の windows-2025、2026-12-22)

x86 の gdiplus.dll を、選んだ行列と疑似乱数の行列 36 個の格子で測った。式の順序まで `win/gdiplus/matrix/rules.rs` の形で全ての行のビットが一致する。

- 新しく作る GdipCreateMatrix・2・3・3I は、起動していなければ (終了した後も) NULL を確かめる前に GdiplusNotInitialized (18)。行列を受け取る関数は、
  起動していなくても NULL なら InvalidParameter (2)。どの関数も最後のエラーを変えない。
- GdiplusShutdown で起動の数が 0 になると、残った行列のポインタを使う関数は全て access violation になる。
- GdipTransformMatrixPointsI は、数が負なら他の引数によらず OutOfMemory (3)、点が NULL で数が正なら access violation (他の点の関数は InvalidParameter)。
- 同じ行列どうしの GdipMultiplyMatrix は、順が正しくなくても ObjectBusy (4)。掛ける行列が NULL なら InvalidParameter。
- NaN の内容は SSE の規則 (初めの NaN のオペランドを静かにした値、無ければ 0xffc00000) で行列にも点にも残る。
- 点の変換は行列の種類で式が変わる: 係数の大きさの最大 × 0x3a1c4000 (約 0.0005960) より小さいせん断は 0 とみなし、1 との差が 0x3a1c4000 より小さい倍率は 1 とみなす。
  移動はちょうど 0 のときだけ無いとみなす。ベクトルの変換は恒等とされる行列だけを特別に扱う。
- INT の点は REAL に直してから変換し、単精度で 0.5 を足して負の無限大の方向へ丸める。
- GdipRotateMatrix の角は単精度で π/180 (0x3c8efa35) を掛けた弧度で、sin と cos は x87 の FSINCOS (66 ビットの π) を倍精度を経て単精度に丸めた値。
  弧度の大きさが 2^63 以上なら、先に 64 ビットの仮数の π × 2^62 で割った余り (FPREM1) にする。2^63 以上の弧度の角 38 個で確かめた。
- GdipCreateMatrix3 の行列式は ((x + w)(y + h) - x y) - (y w + x h) で、大きさが 2^-23 より小さければ OutOfMemory。位置が大きさよりずっと大きい長方形では、
  丸めの誤差で行列式の値も符号も変わり、その行列がそのまま返る (例: 位置 (100, 100)・幅 2^-14・高さ 1 の横の倍率は -4096)。
