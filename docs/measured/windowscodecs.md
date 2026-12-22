# windowscodecs (WIC) の実機の測定

記録は CI の windows-2025 (WindowsCodecs.dll 10.0)。画素の値は komodaru/kikizake の wic の記録 (899 の変換) とも照らした。

## ビットマップ (wicbitmap・wicedge.golden)

- CreateBitmap の option は下の 28 ビットだけを見て、0 は E_INVALIDARG、1・2 は成功、他は E_OUTOFMEMORY。大きさ 0 は E_INVALIDARG、
  全体が 2^32 バイト以上なら VALUEOVERFLOW (0x80070216)。断るときは出力先に触らない。画素も解像度も 0、行の幅は 4 の倍数、索引の形式は
  色の無いパレットを持つ
- CreateBitmapFromMemory は渡した行の幅のまま写す。断るときは出力先を NULL にする。索引の形式もパレットを持たない
- CopyPixels の拒みの順は物で違う。ビットマップ: 置き場の NULL、矩形 (負の値は 0x80070216、空とはみ出しは E_INVALIDARG)、据え付け、行の幅、
  大きさ (0x88982F8C)。切り抜き: 負の値も E_INVALIDARG。変換器: 負の幅と高さ、行の幅、大きさ、源の矩形。向きの変換: 負の幅と高さ、
  大きさ、源の矩形、行の幅で、縦横を入れ替えるなら行の幅を見ない。入れ替えず裏返すだけなら高さ 0 は S_OK
- Lock は読むか書くかの旗が要る。読むだけどうしは並び、他は ALREADYLOCKED (0x88982F0D)。書く据え付けの間は CopyPixels も断る。置き場の
  大きさは「行の幅 × (高さ - 1) + 一行のバイト数」。始まりがバイトの途中なら別のブロック (行の幅は 4 の倍数、大きさは行の幅 × 高さ) に
  写し、外すときに矩形の画素だけ書き戻す

## 変換器 (wicconvert・wicedge.golden)

- Initialize は、源の NULL と 0〜100 でないしきい値だけがやり直せる。その後の拒みは源の参照を二つ持ったまま使えない物にする。順は
  知らない形式、同じ形式なら成功 (ディザもパレットも見ない)、範囲の外のディザ (9〜) と種類 (13〜)、源のパレット、先のパレット
- 源への参照は、同じ形式なら三つ、変換するなら四つ
- 索引の形式へは、渡したパレットが種類より先。色が形式の数より多ければ切り詰めた写しを持つ。決まったパレットは色の数が収まらなければ
  E_INVALIDARG。1〜7 のディザは白黒と渡したパレットに使えない
- CopyPalette は、同じ形式なら源のパレット、渡したパレットならその物の今の中身、決まったパレットならその種類。変換の表は Initialize で決まる

## 大きさの変換 (wicscaler.golden と kikizake の wicscale の 2,833 ケース)

- Initialize が断る順は、源の NULL (E_INVALIDARG)、源そのものの答え (初期化していない大きさの変換は COMPONENTNOTFOUND で、最後のエラーが 0)、
  0 の大きさ (E_INVALIDARG)、初期化済み (WRONGSTATE)、大きすぎる答え (0x80070216)、パレットの無い索引の源 (PALETTEUNAVAILABLE)、知らない補間
  (E_INVALIDARG)。大きすぎるのは、源の形式で一行のビット数 + 7 が 2^31 - 1 を超えるか、4 の倍数の行の幅 × 高さが 2^32 以上のとき
- 補間は 0〜4 と 0x7FFFFFFD 以上 (面積の平均と同じ) だけを受ける。補間だけで断ったときは、GetPixelFormat が答えの形式を返し、他は初期化の前のまま
- 答えの形式は最近傍でも源のままとは限らない。どの補間でも、白黒と 2〜8 ビットの灰色は灰色 8 ビット、BGR24・RGB24・BGR32・PBGRA32 はそのまま、
  BGRA32・RGB32・RGBA32・PRGBA32・透明度だけの形式は BGRA32、16 ビットの形式と索引は PBGRA32。例外が二つある。高品質の三次は灰色 16・RGB48・
  RGBA64・RGB32・RGBA32・PRGBA32・透明度だけの形式も保ち、面積の平均は灰色 16 と RGBA64 を単精度の形式で答える
- パレットは答えない (PALETTEUNAVAILABLE)。源のパレットは Initialize のときの写し。画素と解像度は毎回源の今の値
- 三次と高品質の三次は、前の CopyPixels で読んだ行を使い回す。間で源を書き換えると前の画素が混ざり、混ざり方は読んだ順による
- CopyPixels の拒みの順は切り抜きと同じ
- 源への参照の数は、源の種類で違う:

  | 持つ物 | 源がビットマップ | 源が切り抜き | 源が他 |
  |---|---|---|---|
  | 変換器 (同じ形式 / 変換) | 3 / 4 | 3 / 3 | 3 / 3 |
  | 向きの変換 (そのまま / 縦横を入れ替える) | 1 / 2 | 1 / 1 | 2 / 2 |
  | 大きさの変換 (形式がそのまま / 変わる) | 2 / 4 | 2 / 3 | 3 / 4 |

- 初期化していない源を渡された変換器と向きの変換は、断っても源の参照を一つ持つ (向きの変換の源が切り抜きなら持たない)。次の Initialize は
  その参照を減らさずに上書きする

## 工場 (wicfactory.golden)

- CLSID_WICImagingFactory1 と 2 のどちらも、IUnknown・IWICImagingFactory・IWICComponentFactory が一つのポインタで、
  IWICImagingFactory2 だけ別。呼ぶたびに新しい物。外側のオブジェクトを渡しても集約せず、普通の物を参照 1 で作る
- 成功と E_NOINTERFACE の後の最後のエラーは 0x36B7。プロセスで初めて DLL を載せる呼び出しだけは実行ごとに違う。CLSCTX_LOCAL_SERVER は
  REGDB_E_CLASSNOTREG と 0x57
- 工場でない物は IUnknown だけ別のポインタで、自分のインターフェイスと IWICBitmapSource は一つのポインタ。据え付けとパレットは
  IWICBitmapSource を答えない。照会の出力先の NULL は E_INVALIDARG
- 初期化の前の答えは、変換器が WRONGSTATE (0x88982F04)、切り抜き・向き・大きさの変換が NOTINITIALIZED (0x88982F0C)。大きさの変換だけは
  GetPixelFormat が DontCare で S_OK、CopyPalette が PALETTEUNAVAILABLE (0x88982F45)
- 最後のエラーを変えるのは、部品の表を初めて読む呼び出しだけで 0 にする: 知っている形式の CanConvert と、知らない形式を渡した呼び出しで
  それぞれ一度ずつ。知らない形式が先なら、後の CanConvert は変えない
- 登録されている形式は 89 (CreateComponentEnumerator の並び。`format.rs` の表)。登録の無い GUID は COMPONENTNOTFOUND (0x88982F50)

## 源から作るビットマップ (wicwrap・wicedge.golden)

- option 0: 源が IWICBitmap ならその物に参照を足して返す。他の源なら毎回源を読む物で、パレットと解像度は作ったときの写し。据え付けは写しの
  ブロックで、書いた画素は捨てる。据え付けの間も CopyPixels は断らない
- option 1: CopyPixels・Lock・CopyPalette・SetPalette・SetResolution のどれかで初めて全ての画素を写し、源の参照を返す。GetSize と
  GetResolution では写さず、GetResolution はそれまで源の今の値を答える
- option 2 と CreateBitmapFromSourceRect: 今写す。矩形は源に切り詰める。3 以上は E_INVALIDARG
- 索引の形式だけパレットを引き継ぐ。源にパレットが無ければ、0 と 2 は作るときに、1 は初めて使うときに PALETTEUNAVAILABLE

## 流れ (wicstream.golden)

- 初期化は一度だけ (二度目は WRONGSTATE)。断られた初期化は数えない。メモリは写さず、IStream は参照を一つ持って位置を分け合い、一部の流れは
  自分の位置を持つ。初期化の前の Read・Write・Seek・Stat・Commit は NOTINITIALIZED
- Revert・LockRegion・UnlockRegion・Clone・CopyTo・SetSize は、初期化の前でも引数が NULL でも E_NOTIMPL。Commit は S_OK。Stat は旗を見ず、
  種類と大きさだけを書く。ファイルの上の流れだけは時刻も書く
- メモリの Seek は、負か 2^32 以上なら 0x80070216、終わりより先なら E_INVALIDARG。一部の流れは、終わりより先なら 0x88982F05
- 一部の流れの始まりと大きさは、元の流れに在るかを見ずに受け取る。読み書きのたびに元の流れの今の大きさで在る分を計り直す。在る分が頼んだ大きさより
  少ないとき、終わりからの Seek は移動量によらず在る分の終わりへ動く。Write は頼んだ大きさまで書け、元の流れを伸ばす
- 一部の流れの読み書きは元の流れの位置を動かして戻す
- ole32 の流れに重なる流れは、Seek を断るときも今の位置を出力先に書く
- ファイルは読み合いだけを許して開いたまま持ち、最後の参照で閉じる。負の位置への Seek は 0x80070083 で、最後のエラーは 0x83。書き手が居れば
  0x80070020。アクセスの 0 は、前の最後のエラーの HRESULT を返す

## 画素の値

- sRGB の 8 ビットの値と線形の光の間は 256 の節の表を引く。8 ビットへ戻すのは線形の値の 3354 等分の表、16 ビットへ戻すのは節の間の
  256 等分。明るさは単精度で r × 0.2126 + g × 0.7152 + b × 0.0722 をこの順に足す。2^24 の全ての色で Windows と同じ
- 8 ビット未満の形式への変換は、行の終わりのバイトの画素の無いビットを置き場のまま残す。写しはバイトごと
