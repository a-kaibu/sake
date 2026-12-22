# gdiplus (GDI+) の測定

## GdiplusStartup・GdiplusShutdown (gdipstart.golden、808、2026-12-21)

- 起動の構造が NULL なら InvalidParameter (2)、版 0・4・0xFFFFFFFF は UnsupportedGdiplusVersion (17)。版 1 で裏のスレッドを抑えて出力の構造が
  NULL なら InvalidParameter。どれも印と最後のエラーを変えない。
- 版 1・2・3 は起動でき、印は 0 でなく、起動ごとに違う。SuppressExternalCodecs は答えを変えない。
- 最後のエラーは、起動していないときの起動だけが 0 にする。起動の数は GdiplusShutdown のたびに、印が 0 でも一つ減る: 0 の印で二度
  終えたぶん、版 2・3 の印を終えないうちに no_codecs_first の起動が初めての起動に戻り、最後のエラーが 0 になった。
- 裏のスレッドを抑えない起動は出力の構造 (NotificationHook・NotificationUnhook) を書かない。
- GdiplusShutdown は最後のエラーを変えない。

## ペンと領域とメモリの確保 (gdippen.golden、CI の windows-2025、2026-12-22)

- GdipCreatePen1 の単位は 0 と 2 から 6。太さは負の数も NaN も無限大も通る。
- 長方形の領域は、幅や高さが負でも NaN でも作れる。
- GdipAlloc は起きていなければ NULL で、最後のエラーに触れない。大きすぎれば NULL で、最後のエラーは ERROR_NOT_ENOUGH_MEMORY。大きさ 0 でも NULL でない。
  ブロックはプロセスのヒープの物ではなく (HeapSize が違う大きさを返す)、GDI+ が終わった後の GdipFree は落ちる。

## 一色と網かけの筆 (gdipbrush.golden、CI の windows-2025、2026-12-22)

- 筆の関数は筆の種類を確かめない。一色の筆は網かけの形に 0、線と地の色に 0xff000000 を答え、網かけの筆は一色の色に 1 を答える。
- 網かけの筆への GdipSetSolidFillColor は Ok で、読み返す一色の色だけが変わる。写しではその色が 1 に戻る。
- GdipCreateHatchBrush は形の番号 0 から 52 だけを受け取り、他は出力先に触れずに InvalidParameter。

## 描く先の設定と領域の問い合わせ (gdipgfx.golden、CI の windows-2025、2026-12-22)

- パレットの絵からも描く先を作れる。作れないのは、灰色・四色・不透明度 1 ビットの色・決まっていない並びだけ。
- 設定の番号は持つときに直す: 補間は 0・1 が 3、2 が 7、滑らかさは 0・1 が 3、2 が 4。色の混ぜ方の質は、範囲の外の番号もそのまま持つ。
- 倍率は 1e-9 以下と 1e9 より大きい数を拒み、NaN は受け取る。Display の単位では倍率を使わない。
- 長さ 1 の画素の数は、倍率に 96 を掛けてから 72・300・25.4 で割る。先に割ると最後のビットが合わない。
- 領域が空かは、(x + 幅) を先に足してから画素の数を掛け、16 倍して 0.5 を足して切り捨て、16 の倍数へ切り上げた両端で決まる。4608 個の乱数の長方形で合う。
  領域の境の長方形は、描く先の単位で変わらない。
- GDI の筆を DC として渡すと OutOfMemory だが、最後のエラーは変わらない。GDI のハンドルでない値では ERROR_INVALID_HANDLE になる。
- GdipGetInterpolationMode だけは出力先の NULL を確かめず、落ちる。

## 文字の並べ方 (gdipfmt.golden、CI の windows-2025、2026-12-22)

- GdipCreateStringFormat は旗のどのビットも残し、言語は読み返せない (数字の置き換えの言語にもならない)。始めの値は、削り方が 1 で他は 0。
- 位置の番号は 2、& の扱いは 2、削り方は 5 まで。旗・数字の置き換え・測る範囲の値は確かめない。
- タブの位置は、始めの幅か位置のどれかが 0 より小さければ NotImplemented。-0 と NaN は通る。数が 0 以下なら、始めの幅も変えずに Ok。
  読む関数は、持つ数より長い出力先でも Ok で、後ろに触れない。負の数では出力先の外まで書いて落ちる。
- 測る範囲は 32 個まで (33 からは ValueOverflow)。負の数は 0 と同じ。
- 共有の並べ方 (GenericDefault と GenericTypographic) はいつも同じポインタで、変えた値が残り、GdipDeleteStringFormat は何もせずに Ok を返す。
  GDI+ が終わって始め直すと元の値に戻る。起きていないときに求めると落ちる。
- NULL の並べ方は、番号や出力先の確かめで先に拒まれなければ落ちる (測る範囲の二つの関数だけは InvalidParameter)。

## 絵から作る GDI のビットマップ (gdiphbm.golden、CI の windows-2025、2026-12-22)

- DIB は 32 ビットで、下の行から並ぶ。
- 画素は、不透明度を掛けた色に、背景の成分に残りの不透明度を掛けて最も近い整数へ丸めた値を足し、255 で止める。不透明度が 0 の画素は、
  色の成分が残っていても背景の色になる。全ての不透明度と六つの背景の組で合う。

## 絵の画素 (gdipbig・gdipbmp・gdipbuf・gdipbusy・gdipconv・gdipdeep・gdiplock・gdipnear・gdipshare、CI の windows-2025、2026-12-22)

- 画素を GDI+ が持つ絵は、幅も高さも 0x1ffffff まで、全体が 2^31 バイト未満。行の幅は 4 バイトに揃え、頼んだ行の幅は見ない。呼び元の画素の絵には大きさの限りが無く、
  行の幅は負でも、行より狭くてもよいが 4 の倍数。
- 番号の色は、書く色を 4 ビットへ切って 17 倍し、赤・緑・青の差と、パレットの色の不透明度の 255 からの差の、二乗の和が最も小さい最初の色で選ぶ。書く色の不透明度は
  見ない。パレットの色が並びの表せる番号より多ければ、書く呼び出しは InvalidParameter で何も書かない。読むとき、パレットに無い番号は不透明な黒。
- 16 ビットの色は 8192 が 1.0 で、光の強さに比例する。不透明度を掛ける前に戻す割り算は、不透明度が 1 から 8193 のときだけする (8192 を一つ超える値も割る)。
- GdipBitmapLockBits は、並びが同じでバイトの境から始まれば画素の番地そのものを渡す。他は、行を 4 バイトに揃えたブロックを渡し、記述の終わりの語に 0x10000 を足す。
  並びが同じ 1・4 ビットの画素を呼び元の置き場所へ読むとき、バイトの境から始まれば終わりのバイトは丸ごと写し、境から始まらなければ長方形の外のビットを変えない。
- GdipBitmapUnlockBits は、幅・行の幅・並び・番地・印を渡された記述から読み、左上と高さは貸したときの物を使う。並びが同じでも、番号は色から選び直し、
  32 ビットの RGB の使わないバイトは 255 になり、灰色と四色と 0 は InvalidParameter になる。
- 貸し出している間の答えは WrongState。貸し出していない絵を一度でも返そうとすると、その画素では以後ずっと Win32Error になる。
- GdipCloneImage の写しは、画素・パレット・貸し出しを分け合い、GdipBitmapLockBits か GdipBitmapSetPixel (拒まれる呼び出しも) か、正しい GdipSetImagePalette を呼ばれた絵が分かれる。
  分かれた絵は貸し出されておらず、行は上から下へ、4 バイトに揃う。GdipBitmapGetPixel と GdipBitmapUnlockBits では分かれない。
- GdipBitmapGetPixel が色の並びで拒むとき、出力先に書かれる値は実行ごとに変わる。GDI+ のブロックに書かれなかったビットも決まらない。

## 絵の筆 (gdiptex.golden、CI の windows-2025、2026-12-22)

- 筆は絵の写しを、不透明度を掛けた 32 ビットの色 (0x000e200b) で持つ。元の絵を変えても消しても、GdipGetTextureImage の返す絵を変えても、筆は変わらない。
  貸し出している絵からも作れる。
- 塗り方が 4 より大きいときと、長方形が空か絵の外に出るときは、OutOfMemory で NULL を書く。GdipSetTextureWrapMode は 4 より大きい番号を無視して Ok を返す。
- REAL の長方形は、四つの値をそれぞれ 0.5 を単精度で足して負の無限大の方向へ丸めてから調べる (幅 0.5 は 1、0.4 は 0 で OutOfMemory、左 -0.5 は 0)。
- 2^31 バイトを超える写しは作れず OutOfMemory で、最後のエラーは変わらない。
- 行列の関数は、線のグラデーションの筆と同じ規則で答える。

## 線のグラデーションの筆 (gdipline.golden・gdipblend.golden、CI の windows-2025、2026-12-22)

点・長方形・角の 1,000 通りほどで、長方形と行列の全てのビットが `win/gdiplus/brush/line/rules.rs` の式と一致する (NaN の内容も)。

- 二点から作るとき、横も縦も |差 / 終わりの座標| (終わりが 0 なら差のまま) が 0x35a00000 (約 1.19e-6) より小さければ NULL を書いて OutOfMemory。
  横だけ、縦だけが近ければ、残りの長さの正方形を線が真ん中に来るように置く。角は atan2 に 180 を掛けて π で割り、単精度に丸める。
- 行列は、角の向きの線が長方形の端から端まで渡る枠の三つの角を倍精度で計算し、単精度に丸めてから GdipCreateMatrix3 と同じ式で作る。
  行列式の大きさが 2^-23 より小さければ OutOfMemory (GdipCreateLineBrush も。InvalidParameter ではない)。
- 角は 360 で割った商を INT に切り捨てて直す。商が INT に入らない大きい角は直らず、そのまま sin と cos に渡る。小さい角の sin と cos は正しく丸めた値、
  この大きい角では x87 の FSINCOS (66 ビットの π) の値で、2^63 以上の弧度は GdipRotateMatrix と同じ FPREM1 で先に割る。90 × 2^33 から 90 × 2^59 までの角で確かめた。
- isAngleScalable と形の番号 (LinearGradientMode) は、角を 1 × 1 の正方形で測ってから長方形に引き伸ばす。形の番号が 0 から 3 の他なら NULL を書いて OutOfMemory。
- 塗り方の 4 (WrapModeClamp) は、作る関数でも替える関数でも InvalidParameter。5 からの番号は、作る関数ではそのまま残り、GdipSetLineWrapMode では Ok を返して変わらない。
- 混ぜ方の端の位置は 0 と 1 から 2^-23 までずれてもよく、NaN もよい。間の位置と係数は確かめない。係数が一つなら位置を持たず、読むときも位置に触れない。
- GdipSetLineSigmaBlend は、正規分布を ±2σ で切って 0 から 1 に伸ばし、65536 分の 1 に切り捨てた 256 個の表 (後の半分は前の半分の裏返し) に高さを掛ける。
  頂が端なら 256、他は 511 の並び。位置は、頂までは単精度で 頂 × i / 255、頂からは倍精度で 頂 + (1 - 頂) × i / 255。
- 頂の場所が NaN なら 0 と同じ。範囲の外 (−2^-24 や 1 の次の数) は InvalidParameter。
- GdipMultiplyLineTransform は、行列が NULL なら筆が NULL でも Ok、順は 0 の他の全ての値で後。移動・拡大・回転は、順が 0 でも 1 でもなければ InvalidParameter。
  逆の無い行列を渡す GdipSetLineTransform と GdipMultiplyLineTransform は InvalidParameter だが、0 倍の拡大は通る。
- 色の並びを持つ筆に GdipGetLineBlend を呼ぶと、出力先が並びより短ければ InsufficientBuffer、他は NULL の並びを読んで落ちる。GdipGetLinePresetBlend は、色の並びを持たない筆でも、並びより長い出力先でも、
  確保したままの値を出力先へ写す (実行ごとに変わる)。
- 線のグラデーションの関数に他の種類の筆を渡すと、筆の外を読み書きする (値は決まらず、落ちた)。

## 線の端 (gdipcap.golden、CI の windows-2025、2026-12-22)

- GdipCreateCustomLineCap は塗りの道から確かめる: 一点か二点なら InvalidParameter、塗りの長さ (縦の軸 x = 0 と交わる辺の最も低い点の深さ) が 2^-23 より小さければ
  NotImplemented (6)。続けて、線の道が一点なら InvalidParameter。どれも出力先に NULL を書く。点の無い道は渡しても無いのと同じで、作るのに成功する。
- 作るときの底の端は 0 から 3 の他なら LineCapFlat になり、GdipSetCustomLineCapBaseCap は InvalidParameter で変えない。つなぎの番号と、引っ込み・倍率のビットは確かめずに持つ。
- 矢じりの高さ・幅・中の切れ込み・塗りを今と違う値 (数として。-0 は 0 と同じで、NaN は何とも違う) に替えると、底の端は LineCapTriangle、底の引っ込みは高さ / 幅
  (幅が 0 なら 0) に戻る。同じ値を渡したときは何も変わらない。
- 塗る矢じりの写しは、右の角・先・左の角 (切れ込みが 0 でなければ底の中央も) の閉じた道の塗りの長さが 2^-23 より小さければ NotImplemented で、NULL を書く。作るときは確かめない。
- 道から作った端に矢じりの関数を呼ぶと、Windows は物の外を読み書きする (値は決まらず、ヒープが壊れて落ちた)。GdipCloneCustomLineCap は出力先が NULL だと access violation。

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

## 道 (gdippath.golden、CI の windows-2025、2026-12-22)

- GdipCreatePath と GdipSetPathFillMode は塗りの決まりの番号を確かめずに持つ。GdipCreatePath2・2I は 0 と 1 だけを受け取る。
- GdipCreatePath2 は種類の並びが正しくなくても Ok を返し、点の無い道を作る。7 点の道の一点を 256 通りにした 12,544 本と、六つの種類の 5 点までの全ての並び
  9,330 本で照らした: 図形の始めの点は種類を問わず (3 なら次も 3)、続きは直線の点か三つ組のベジエの点が一つ以上。閉じる印は、直線の点か三つ組の三つ目にあるときだけ図形を
  終わらせる。一点だけの道はどの種類でも受け取る。種類はバイトのまま残り、道の始めの点だけが 0 になる。
- 数が負のとき、GdipCreatePath2 は出力先に NULL を書き、GdipCreatePath2I は出力先に触れない (どちらも OutOfMemory)。
- GdipGetPathPoints・Types は、数が 0 以下なら空の道でも InvalidParameter、点の数より少なければ InsufficientBuffer (5)。
- GdipAddPathPolygon は、四点以上で終わりの点が始めの点と数として等しい (-0 と 0 も) とき、終わりを一つだけ落とす。NaN は等しくない。
- GdipAddPathRectangle は、幅か高さが 2^-23 以下なら何も足さない (NaN は足す)。位置が大きく、足した角が始めの角に丸まる長方形は、多角形の規則で三点になる。
- GdipAddPathEllipse の腕の長さは単精度で ((√2 - 1) × 4) / 3 (0x3f0d6288)。倍精度で計算した値 (0x3f0d6289) では下の桁が違う。

## 道のグラデーションの筆 (gdippgrad.golden・gdippgblend.golden、CI の windows-2025、2026-12-22)

500 通りの点の並びで、長方形と中心の全てのビットが `win/gdiplus/brush/path_gradient/rules.rs` の式と一致する (NaN の内容も)。

- 点を囲む長方形の最小と最大は SSE の MINSS と MAXSS。横の最小だけは比べる順が他と逆で、等しい値 (0 と -0) と NaN では後の点が残る。
  幅か高さが 0 なら NULL を書いて OutOfMemory。線のグラデーションと違って近さの幅は無く、2^-149 でも作れる。NaN も作れる。
- 中心は、点を前から順に単精度で足して数で割った平均。道から作るときは曲線の制御点もそのまま点に数える。
- 中心の色の始めの値は、点から作れば不透明な黒、道から作れば不透明な白。囲む色は全て不透明な白。道から作った筆の塗り方は 4 (WrapModeClamp)。
- 作る関数の塗り方は 0 から 4 (線では拒まれる 4 も通る) で、5 からは OutOfMemory。GdipSetPathGradientWrapMode の 5 からの番号は Ok を返して変わらない。
- 点が NULL か数が負のとき、GdipCreatePathGradient は NULL を書いて OutOfMemory、GdipCreatePathGradientI は出力先に触れずに InvalidParameter (点が NULL) か
  OutOfMemory (数が負)。
- GdipSetPathGradientSurroundColorsWithCount は、足りない点を渡された終わりの色で埋める。読む関数の答える数は、終わりに続く同じ色を一つに数えた数。
- 混ぜ方は、位置と係数を 1 から引いて逆の順に持ち、読むときに戻すので、1 - (1 - x) で読まれる (2^-25 は 0 になる)。係数が一つならそのまま。
- 並びを裏返して持つので、GdipGetPathGradientPresetBlend は並びより短い出力先に終わりの方を Ok で書き、長い出力先では始めに確保したままの値を書く。
  数が 1 なら、並びを持つ筆でも InvalidParameter で、色の出力先に確保したままの値を書く。
- GdipSetPathGradientPresetBlend は位置の NULL を確かめずに読んで落ちる (線では InvalidParameter)。
- GdipGetPathGradientPath は、どの引数でも NotImplemented。
- 関数の中で落ちた呼び出しは筆の錠を持ったままになり、ハンドラで続けると、同じ筆への後の呼び出しは ObjectBusy になる。
