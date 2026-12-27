# windowscodecs (WIC) の実機の測定

記録は CI の windows-2025 (WindowsCodecs.dll 10.0)。画素の値は komodaru/kikizake の wic の記録 (899 の変換) とも照らした。

## CMYK (wiccmyk.golden)

- 組み込みの色のプロファイルと sRGB の間の、格子の表の補間。CMYK から三色へは 16^4、三色から CMYK へは 32^3 の格子。値の表は kikizake の
  WIC.TO.CMYK・WIC.FROM.CMYK の測定と同じ
- 最後のエラーは ERROR_ACCESS_DENIED (5) になる: CMYK と他の形式の間の変換器の Initialize、CMYK の源の大きさの変換の Initialize、
  InitializeFromBitmap。同じ形式なら変えない
- CMYK の源は bgra32 にしてから頼まれた形式へ変える。頼まれた形式が bgra32 なら後の変換が無いので、範囲の外のディザと種類も通る

## COM でない関数 (wicflat・wicflaterr・wicproxy・wicsection.golden)

- WICConvertBitmapSource は、同じ形式でも新しい変換器を参照 1 で作り、ディザ無しで初期化する。索引の形式へは絵の色から選んだパレットを使う。最後のエラーを 0 にするのは、WICCreateImagingFactory_Proxy が工場を
  作った後だけ (一度作ればそのまま)。名前・名前空間・共有メモリの関数や _Proxy の呼び出しは引き金にならない
- `IWIC…_Proxy` は、`this` と要る引数が 0 でないかを見て、`this` の表のメソッドを同じ引数で呼び、答えをそのまま返す。最後のエラーは触らない
- WICCreateBitmapFromSection(Ex) は共有メモリの上の画素をそのまま使う。書いた画素は共有メモリに見え、渡したハンドルは閉じてもよい

## GIF (wicparts・wicphantom・wichalf・wiccuts・wicloops・wicrecount.golden)

- 絵の後の区画が途中で切れれば、無い番目の絵の答えは切れた所で変わる: 区画の印の途中は 0x88982F72、絵の扱いの長さの前は 0x88982F05、
  絵の見出しの直後と拡張の小さい塊の途中は E_INVALIDARG。数える前と後、間の絵を通るときで流れの位置も違う
- 回数の塊の無い繰り返しの拡張は、名前の値が無く並びが空の塊になる。二つ目からの繰り返しの拡張は並べない
- 画素の行が揃う前に、長さの足りない小さい塊 (長さのバイトの後でファイルが終わる) に届くと、読んだ行は組み込む順で一つ後の行に入り、初めの行は 0 に
  なる。塊の切れ目でファイルが終われば、ずれない (wicgifcut.golden)
- 切れた塊にデータのバイトがあると、Windows は前の塊の残りの混じった値を書くことと、行の初めの一画素だけの端を後の行に置くことがある。sake はこれを
  写さない (壊れた絵の画素の違い)
- デコーダーのパレットは、画面の色の表に初めの絵の透明の色を合わせたもの
- 画素の符号の展開は weezl (版を固定)。壊れた符号の絵の画素と答えは Windows と違いうる。表に無い符号があれば、画素を写すと 0x88982F60

## ゲストの作った源からのビットマップ (wicguestbmp.golden)

- 今すぐ写す作り方 (CreateBitmapFromSource の 2) は GetPixelFormat、QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetSize、
  GetPixelFormat、GetResolution、(索引の形式なら) CopyPalette、ビットマップのブロックへの CopyPixels 一回の順。矩形は GetSize を二度聞く。
  源の参照は増えない
- 形式は二度目の GetPixelFormat、大きさと矩形の切り方は一度目の GetSize の答え。3 以上の作り方は、形式と QueryInterface を聞いてから E_INVALIDARG
- QueryInterface が成功の答えで何も渡さなければ E_INVALIDARG。ほかの呼び出しの失敗はそのまま返し、成功の答え (S_FALSE) は成功と扱う。色の
  無いパレットでもビットマップはできる
- 32 ビットに収まらない大きさは二度目の形式の後で 0x80070216、0 の大きさは解像度の後で E_INVALIDARG
- CreateBitmapFromSourceRect の矩形は符号付き: 負の始まりは 0 に切り詰め (長さもその分縮む)、源の外だけの矩形は E_INVALIDARG。WIC の源でも同じ

## ゲストの作った源の色からのパレット (wicguestpal.golden)

- 一度目の GetPixelFormat が道を決める。24bppBGR なら、ビットマップを作る道: QueryInterface({7543696A-…})、GetPixelFormat、(索引なら)
  CopyPalette、GetSize 二度、GetPixelFormat、GetResolution、全体を一回の CopyPixels。写す矩形と行の幅は一度目の大きさで、二度目の大きさに
  収まらなければ E_INVALIDARG
- 二度目の大きさが一度目より小さい (行の幅が足りない) と、Windows は小さい方で場所を取って大きい矩形を写させ、自分のヒープを壊す。
  wicguestpal をこの組を含めて 40 回動かすと 11〜16 回が 0xc0000374 などで落ち、外すと 40 回とも通った (2026-12-27、windows-2025)。
  ゲストにはこの組を載せない。sake はヒープを壊さず、二度目の幅の段で全ての行を写して色を作る
- 他の形式は、QueryInterface(IWICBitmapSourceTransform)、GetPixelFormat、GetSize、QueryInterface({7543696A-…})、GetPixelFormat、GetSize、
  (索引なら) CopyPalette、GetResolution、一行ずつの CopyPixels の順。行は一度目の大きさの幅と高さで、行の幅 (stride) は二度目の大きさの幅で数える
- 二度目の形式が CMYK なら {7543696A-…} を尋ねず、二度目の GetSize の後に IWICBitmapSourceTransform をもう一度尋ねる。三度目の形式は CMYK か
  32bppBGRA で、他は 0x88982F80。CMYK でない道の三度目の形式が CMYK なら 0x88982F80
- 二度目の形式だけが 24bppBGR なら、GetSize は一度で、GetPixelFormat を二度聞いて全体を一回で写す
- CopyPalette の後で色が無ければ、一行ずつの道は GetResolution を聞かずに 0x88982F45
- 失敗はそのまま返し (一行ずつの写しはその行で止まる)、成功の答え (S_FALSE) は成功と扱う。QueryInterface の失敗は無視する。成功で何も渡さない
  {7543696A-…} は E_INVALIDARG (IWICBitmapSourceTransform で同じ答えを返すと Windows は落ちる)
- CMYK でない形式を答えた後で CMYK と答える源の、ビットマップを作る道の色の式は測れておらず、sake はそこで止まる

## JPEG (wicjpeg・wicskip・wicshrink.golden)

- 読み手は libjpeg-turbo と同じ答えを出す (正常なファイル、算術符号、縮めた読み方)。sake の走査の解読は zune-jpeg (版を固定)
- 壊れたファイルと極端な値のファイル (途中で切れた走査の一部、規格に無い段階、表の外の値など) の画素と答えは Windows と違いうる。
  Windows は読む、横の細かさが 3 の部品の絵は、sake では画素を写すと 0x88982F60
- 縦に粗い部品を持つ絵で行を飛ばして写すと、前に読んだ行の色が見えることがある
- 大きさの変換は、JPEG の絵を、答えの大きさに足りる一番小さい 1/8・1/4・1/2 に縮めて読んでから計算する

## PNG (wicpng・wicclear.golden と crates/sake-image/src/file/measured)

- 検査の数 (CRC) は見ない。画素の流れは決まった大きさの置き場所 (頼んだ大きさ、上限つき) へ少しずつ解き、丸ごとある行から絵に移す。誤りは次の
  バイトを出す手前まで読み進めて見つけ、見つかったときに置き場所にあった行は残らない
- Adam7 は丸ごと読めた段だけが残る
- 解像度は 1 メートルの画素の数に 0.0254 を掛けた単精度の値
- iTXt などの塊、tRNS と PLTE の長さと順、IHDR の違いごとの答えは wicpng.golden の file の行

## ディザ・しきい値・色を選ぶパレット (wicdither・wicgrid・wicspread・wicgrays・wicoptimal.golden)

- 並べるディザ (1〜7) は絵の中の位置で模様を選ぶので、矩形で分けて写しても同じ。働くのはハーフトーンのパレットの 8 ビットの索引だけで、
  白黒・灰色・渡したパレットは E_INVALIDARG。16 ビットに詰めた三色 (555・565) へは 4x4 (1) だけが働き、2〜8 はディザの無い変換と同じ
- 模様は 1 から始まる順位の表。二重の渦の 8x8 だけは、順位 26 が無く 29 が四つある
- 誤差を散らすディザ (8) は、偶数の行を右から、奇数の行を左からたどり、最も近い色との差を 7・3・5・1 の割合で隣と次の行へ渡す。上の行から
  続けて写せば誤差を引き継ぎ、続かない行から写せば 0 行目から左端の列でたどり直す。白黒と 2・4 ビットの灰色は灰色 8 ビットを通る
- 灰色 8 ビットから 256 段の灰色のパレットの索引へは、値がそのまま番目になる
- しきい値は 255 倍の百分の一の四捨五入で、透明度がそれより小さい画素が透明になる。索引では透明な黒に最も近い色の初めの番目、白黒と灰色では 0
- 絵の色から選ぶパレット (種類 1、InitializeFromBitmap): 透明度は見ない。色と透明の色が入り切れば、初めて出た順の色そのもの。入らなければ、
  三原色の上の 5 ビットずつの立方体を箱に分ける。升目の重みは画素の数に 1 を足したもの。辺の長さと重みの積が最も大きい辺を、重みを付けた段の
  平均で切り、色の数だけ分けたら重い順に並べる。透明の色を足すなら箱を一つ減らす

## デコーダーと絵 (wicdecoder・wicframe・wicheld・wicrooms.golden)

- ファイルは流れの今の位置から始まる。BMP と GIF は流れの先頭でなければ断る。断れば位置を戻す。絵は同じ番目なら同じポインタで、デコーダーと
  参照の数を共にする
- 初めてデコーダーを探す呼び出しは最後のエラーを 0 にする (部品の表を全て読んだ後なら変えない)。初めて作れた GIF は 203 か 0 にする (「読み込む DLL」)。PNG の初めての
  写しは、画素を広げる置き場がそれまでに同時に生きていた数を超えるときだけ 0 にする
- 画素は写すたびに読む。BMP は写す行だけ、PNG は初めと上の行へ戻るときに画素の全て、GIF と JPEG は上の行へ戻るときに初めから読み直す
- 幅か高さが 0 の PNG は 0x88982F61、大きさの上限を超えれば 0x88982F60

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

## ロックの参照と解放 (wiclockrefs.golden)

CreateBitmapFromMemory で作った 2×2 の 8bppGray を左右 1 列ずつロックし、各手の後で全体を CopyPixels した。

- 読み取りの Lock を二度行うと、同じ列でも別の列でもビットマップの参照は 1 から 3 になる。
  一つのロックを AddRef した場合はロックの参照が 2 になり、ビットマップの参照は 2 のまま。
- ロックの Release が 1 を返した後も制限は残る。読み取りなら写せるが書き込みの Lock はできない。
  読み書きなら同じ列の読み取りも全体の写しも 0x88982F0D で断る。Lock の出力先と CopyPixels の 4 バイトは初期値のまま。
- 最後のロックを離すとビットマップの参照は 1 に戻り、全体を写せる。

## メタデータ (wicmeta・wicnames・wicnumbers・wickinds・wicwide・wicstep*・wicholds・wicmetaone.golden)

- 塊の名前は `/名前`、同じ種類の二つ目からは `/[1]名前`。値の名前は `/言葉`・`/{str=…}`・`/{ushort=…}`・`/{}`。居場所は尋ねた名前をつないだもの
- 名前は `/` ごとの区切りの並びで、初めの区切りから探す。後の区切りの誤りは、前の区切りが見つかるまで答えにならない。`[*]` は全ての塊に尋ねる。
  `\` は次の文字をそのままにする
- tEXt の名前は、ANSI のコードページへ似た文字に置き換えて (WideCharToMultiByte の既定) 比べる。並べるときは一バイトを同じ値の一文字にするので、
  0x80 のバイトの名前は、並んだとおりに尋ねても `?` になって見つからない
- 数の名前は、十進なら空白・符号・括弧・桁の区切り・小数・指数を読み、整数へは半分を偶数へ丸める。`&H` は 16 進、`&O` と `&` は 8 進
- 塊は初めて探したときに順に読む。最後のエラーが 0 になるのは、プロセスで初めて塊を読むか塊の名前を探したとき、iTXt を初めて読んだとき、JPEG の塊を初めて探した
  とき、量子化の表を初めて開いたとき。PNG の塊を初めて探すと、流れは最後に読んだ塊の頭の後へ動く
- 並びの Clone は出どころの参照を増やすが、写しを放してもその参照は減らない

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

## 大きさの変換の読む順 (wicorder・wicweave.golden)

- 面積の平均で幅を 5 分の 1 より小さくし、左の端から始まらず右の端まで届く矩形だけを写すと、Windows は書いていない置き場の値を答えに混ぜる。
  同じ画像でも実行ごとに違う (幅 20 までの源で、ヒープを 0x00 と 0xFF で汚して確かめた)。sake は全体を写したときと同じ計算で答える
- 源の行は、補間に要る行だけを上から、持っている行を使い回しながら一行ずつ頼む。どの行が使い回されるかは写しの順で決まる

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
  それぞれ一度ずつ。知らない形式か CMYK への変換が先なら、後の CanConvert は変えない (wicinklist.golden)
- 登録されている形式は 89 (CreateComponentEnumerator の並び。`format.rs` の表)。登録の無い GUID は COMPONENTNOTFOUND (0x88982F50)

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

## 流れのどこまで読むか (wicreach・wicrecount.golden)

- 読み手は 4096 バイトずつ頼む。見出しを読んだ後の位置は、要る印を含む塊の終わり。GIF と JPEG の途中までの写しがどこまで読むかは決まらない
  (4096 バイトより長いファイルでは、その後の流れの位置は読み手だけが知る所になる)

## 源から作るビットマップ (wicwrap・wicedge.golden)

- option 0: 源が IWICBitmap ならその物に参照を足して返す。他の源なら毎回源を読む物で、パレットと解像度は作ったときの写し。据え付けは写しの
  ブロックで、書いた画素は捨てる。据え付けの間も CopyPixels は断らない
- option 1: CopyPixels・Lock・CopyPalette・SetPalette・SetResolution のどれかで初めて全ての画素を写し、源の参照を返す。GetSize と
  GetResolution では写さず、GetResolution はそれまで源の今の値を答える
- option 2 と CreateBitmapFromSourceRect: 今写す。矩形は源に切り詰める。3 以上は E_INVALIDARG
- 索引の形式だけパレットを引き継ぐ。源にパレットが無ければ、0 と 2 は作るときに、1 は初めて使うときに PALETTEUNAVAILABLE

## ゲストの作った源の上の切り抜きと向きの変換 (wicguest・wicguestfail.golden)

- 向きの変換の初期化は、源に QueryInterface(IWICPlanarBitmapSourceTransform)、QueryInterface(IWICBitmapSourceTransform)、GetPixelFormat を聞き、縦横を入れ替えて 8 ビット以上なら QueryInterface(IWICBitmap) を聞き、GetSize と AddRef をする。答えは GetSize の HRESULT。切り抜きの初期化は GetSize、矩形の確かめ、AddRef の順。
- 大きさ・形式・解像度・パレット・画素は、使うたびに源に聞く。源の失敗の答えはそのまま返し、成功の別の答えもそのまま返る。
- 画素の写しは、縦横を入れ替えなければ呼んだ側の置き場に 1 行ずつ読んで、左右反転はその行の中で行う。縦横を入れ替えるときは 8 行ずつの帯 (幅が 8 以上で全体を読み、8・16・32 ビット) か全体を、呼んだ側の置き場の外に読む。
- 8 ビット未満の画素の左右反転: 1 ビットと 2 ビットは端数のビットが 0。4 ビットは端数の半分のバイトが元の行のまま残り、2 画素の組の数 (幅の半分) が奇数なら真ん中の組が元のバイトのまま (幅 2 の行 0x12 は 0x12 のまま)。WIC のビットマップの上でも同じ。上下反転だけなら行のバイトは端数のビットまで元のまま。

## ゲストの作った源の上の変換器 (wicguestconv*.golden)

- 初期化は、源の NULL、しきい値の確かめ、QueryInterface(IWICBitmapSourceTransform)、GetPixelFormat、GetSize の順。同じ形式への変換はここで終わる。
- 変換があれば、頼まれた形式を読み、QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、ディザとパレットの種類の確かめ、GetPixelFormat (変換の元の形式)、GetSize、索引の源なら CopyPalette。
- 初めの GetPixelFormat か GetSize の失敗は、源の参照を一つ持って、もう一度初期化できる。後の失敗は参照を二つ持ったまま使えない。できた変換器は参照を三つ持つ。
- 大きさは初期化のときのもの。同じ形式なら、形式・解像度・パレット・画素は源の方法そのもの (出力先の NULL も渡る。CopyPixels の置き場の NULL だけは変換器が断る)。
- 変換のある CopyPixels は、矩形の位置を確かめずに、源を 1 行ずつ、源の全体の幅の行 (4 バイトに揃える) に読む。行の失敗でない別の答えは無視し、失敗はそのまま返して、それまでの行は残る。

## 画素の値

- sRGB の 8 ビットの値と線形の光の間は 256 の節の表を引く。8 ビットへ戻すのは線形の値の 3354 等分の表、16 ビットへ戻すのは節の間の
  256 等分。明るさは単精度で r × 0.2126 + g × 0.7152 + b × 0.0722 をこの順に足す。2^24 の全ての色で Windows と同じ
- 8 ビット未満の形式への変換は、行の終わりのバイトの画素の無いビットを置き場のまま残す。写しはバイトごと

## 読み込む DLL (loadwic・wicmods・wicdeeds・wicloaded・wicinked・wiccan・wicturns・wicthread・wiclisted・wicinklist・wicbare.golden、CI の windows-2025)

- windowscodecs を名前で読み込むと、combase・rpcrt4・ucrtbase も入り、最後のエラーは 0
- 「プロセスで初めて」だけ変わる最後のエラーは、DLL の読み込みかクラスの初めての作成の名残

| 初めての動作 | 読み込む DLL | 最後のエラー |
|---|---|---|
| GIF のデコーダー | oleaut32 (windowscodecs と一緒に降りる) | 203。oleaut32 が既に有れば 0。二つ目の道 (塊) と合わせて一度だけ |
| 覚え書きの塊を見つける | oleaut32 (残る) | 同じ。その前に、COM を初期化してから初めてなら 0 |
| XMP の塊の読み手 | oleaut32・WindowsCodecsExt | COM を初期化してから初めてなら 0 |
| `/` で始まらない名前 | PhotoMetadataHandler・propsys・shcore・msvcp_win | 5 |
| CMYK と他の形式の間の CanConvert | oleaut32・WindowsCodecsExt | 0 |
| CMYK と他の形式の間の変換 | 上と、mscms・icm32・msvcrt | 何度目でも 5 |
| IWICBitmap の CopyPixels と Lock・option 2 の CreateBitmap・InitializeFromBitmap | gdi32・gdi32full・imm32・msvcp_win・user32・win32u | user32 が無ければ 0x36B7、有れば変えない |

- IWICBitmap の外の画素 (絵や変換器、option 0 のビットマップ) の CopyPixels と Lock は何も読み込まない
- クラスで載せた windowscodecs は、プロセスの最後の CoUninitialize で降りる。工場が残っていても降り、他のスレッドが COM を初期化していれば残る
  (アパートメントの種類の全ての組で同じ)。名前で読み込んだか、WindowsCodecsExt・PhotoMetadataHandler を読み込んでいれば残る
- 降りれば、次の工場では「初めて」がもう一度起きる。塊を初めて読んだことだけは、降りても覚えている

## 部品の情報と短い名前 (wicinfo・wiccomponents・wicflat・wicnameone.golden)

- 同じ形式の情報は何度作っても一つの物で、プロセスが参照を一つ持ち続ける
- 部品の種類ごとの列挙は 1〜32 で成功し、64 と 128 は E_INVALIDARG
- WICMapGuidToShortName は、プロセスで初めて名前のある GUID を渡したときに最後のエラーを 0 にする。名前の無い GUID では変えない
- 短い名前からは大文字と小文字を区別せず、名前空間は一文字ずつ比べる

## ゲストの作った源の上の大きさの変換 (wicguestscale・wicguestscalemodes・wicguestscaledepth.golden)

- 初期化は QueryInterface(IWICBitmapSourceTransform)、GetPixelFormat、QueryInterface({7543696A-…}) の後で、0 の大きさを E_INVALIDARG、二度目の
  初期化を WRONGSTATE で断る。次の GetPixelFormat の後で大きすぎる大きさを 0x80070216、その次の後で知らない補間を E_INVALIDARG で断る
- 8 ビットの青緑赤の形式と灰色は、この後 GetSize と QueryInterface(IWICPlanarBitmapSourceTransform)。他の形式は GetSize、GetPixelFormat、
  GetSize、(索引なら CopyPalette)、QueryInterface。源の参照は一つ増える。初めの GetSize が断ると、索引でなければ形式だけは答える
- CopyPixels は源を一行ずつ読む。行の幅と大きさは、8 ビットの青緑赤と灰色では読む左端から源の右端まで、他は源の一行を 4 の倍数にしたもの
- 源が途中で断ると、作り終えた出力の行だけが書かれる。初めの行で断られた後の写しは初めから読み直す。二行目より後で断られた後の写しが何を
  使い回すかは補間ごとに違い、sake は測っていないので次の CopyPixels で止まる (`BrokenScaler`)
- GetResolution は出力先の NULL も含めて源にそのまま渡す。CopyPalette は PALETTEUNAVAILABLE

## 初めて使うときに写すビットマップ (wiclazy.golden)

ゲストの作った源を CreateBitmapFromSource の 1 の作り方で渡したときの動き。

- 作るときは GetPixelFormat だけを聞き、源の参照を一つ持つ。GetPixelFormat の失敗はそのまま返る。
- 写すまでの GetSize・GetPixelFormat・GetResolution は、呼んだ側の出力先の NULL まで含めて源の方法そのもの。
- CopyPixels・Lock・CopyPalette・SetPalette・SetResolution は、初めに QueryInterface({7543696A-BC8D-46B0-5F81-8D95728972BE})、GetSize、GetPixelFormat、GetResolution、(索引の形式なら) CopyPalette、CopyPixels の順で全てを写し、源を離してから方法を行う。矩形や行の幅の拒みは写した後。
- CopyPixels の置き場と Lock の出力先の NULL は、写さずに E_INVALIDARG。読み書きの旗の無い Lock と、パレットの NULL は、写してから E_INVALIDARG。
- 写しの途中で源が断れば、その HRESULT を返して写していないまま残り、次に使うときにもう一度写す。

## 毎回源を読むビットマップ (wicview.golden)

ゲストの作った源を CreateBitmapFromSource の 0 の作り方で渡したときの動き。

- 作るときは今写す作り方と同じ順で聞き (CopyPixels は呼ばない)、源の参照を一つ持つ。大きさ・形式・解像度・パレットはこのときの写しで、SetPalette と SetResolution で変えられる。
- CopyPixels は呼んだ側の引数のまま (NULL も含めて) 源の方法そのもので、据え付けの間も断らない。
- Lock は出力先の NULL、読み書きの旗、矩形、重ねられない据え付けを源を呼ばずに断る。他は矩形のポインタのまま、4 バイトに揃えた行の幅の別のブロックに写す。源が断ればその HRESULT を返して据え付けない。書いた画素は捨てる。

## ゲストの作った源を読む物の上に重ねる (wicstack・wicstackb・wicstackm.golden)

内側は、ゲストの作った源の上の切り抜き・向きの変換・大きさの変換・変換器・毎回源を読むビットマップ・写していないビットマップ。

- 外側の切り抜き・向き・大きさ・変換器・写しは、内側の物をゲストの作った源と同じに読む。内側の物へ尋ねるインターフェイスはゲストの源に届かない。
- 内側がビットマップなら、縦横を入れ替える向きは源の矩形を一度に読む。形式を変える変換器は、誤差を進める前の行と頼んだ矩形をそれぞれ一度に読む。パレット作成は全体を一度に読む。縦横を入れ替えない向き・切り抜き・大きさの変換・同じ形式の変換器は、ゲストの源の上と同じ読み方。
- ビットマップを CreateBitmapFromSource の 0 の作り方で渡せば、同じ物が返る。写していないビットマップは、その前に GetPixelFormat を源に聞く。

## ゲストの作った源の色からパレットを選んで変える (wicguestcut・wicguestcutcmyk・wicguestcutfail・wicguestcutclear.golden)

形式の変換器を、ゲストの作った源から中央値分割のパレットの索引の形式へ初期化するときの動き。

- 始めの形式と大きさを聞いた後、IWICPalette::InitializeFromBitmap と同じ順で源を全て読み、その後で変換の元を聞く (U F S、索引の源は P)。しきい値が 0 でなければ、色を読む前に形式をもう一度聞く。
- 色を読む途中の失敗はその HRESULT で、変換器は使えなくなり、源の参照を二つ持つ。範囲の外のディザは、色を読んで U を聞いた後で断る。
- CMYK の源は、パレットの種類によらず、始めの T F S の後で F S T を聞き、U F S は聞かない。中央値分割なら続けて R を聞いて一行ずつ読む。T より後の失敗は源の参照を三つ持つ。
- 中央値分割のパレットがしきい値で透明な黒を足すのは、源の形式がアルファを持つ (bgra・pbgra・rgba・prgba・rgba64・alpha8) か、索引か、CMYK のときだけ。源が WIC のビットマップでも同じ。

## 向きを変えた写しを持つ源の向きの変換 (wicturned・wicturnedb.golden)

- 源が IWICBitmapSourceTransform を答えると、向きの変換は源とそのインターフェイスに参照を足し、向きの指定の語をそのまま
  渡して DoesSupportTransform を尋ねる。成功して TRUE なら大きさを聞いて終える (形式は聞かない)。失敗か FALSE か大きさの失敗
  なら、画素を読む道に移り、そちらの結果 (成功なら源の参照をもう一つ足す) の後で、足した参照を写しのインターフェイス・源・
  写しのインターフェイスの順に返す。
- CopyPixels は置き場が NULL なら何も呼ばず E_INVALIDARG。他は矩形を確かめず、毎回源の形式を聞いてから、呼んだ側の矩形・
  行の幅・大きさ・置き場と、向きを変えた後の大きさ・形式・向きの指定の語を写しのインターフェイスの CopyPixels に渡し、
  答えをそのまま返す。
- 物を消すと、源、写しのインターフェイスの順に参照を返す。

## 向きを変えた写しを持つ源の大きさの変換 (wicshrunk・wicshrunkb・wicshrunkc・wicshrunkd.golden)

- 写しのインターフェイスを持たない源では、QueryInterface({7543696A-…}) の後で源の参照を足し、その後の断りでは返してから答える。
- 源が IWICBitmapSourceTransform を答えると、源とそのインターフェイスに参照を足し、頼まれた大きさを GetClosestSize に渡して
  形式を聞く。どちらかが失敗すれば二つの参照を返して、持たない源と同じ道に移る。
- 形式を聞いた後で 0 の大きさと二度目の初期化を断る。GetClosestSize の答えが頼まれた大きさなら QueryInterface(IWICPlanar…) の後で
  そのまま写す物になり、補間と大きさの上限は確かめない。違えば答えの大きさを源の大きさとして、持たない源と同じ順に確かめる
  (源の GetSize は呼ばない)。
- そのまま写す物は、向きを変えた写しを持つ源の向きの変換と同じで、CopyPalette も源に渡す。出力先とパレットの NULL は源を呼ばずに
  E_INVALIDARG。
- 大きさを変える物は、行ごとに源の形式を聞いて、写しのインターフェイスの CopyPixels で、答えの大きさ・形式・向き 0 を渡して読む。

## ゲストの作った流れの PNG (WICDecodeMetadataCacheOnDemand)

Windows 実機 (CI の windows-2025) で、呼ばれた順と大きさを記録する IStream を渡して測った。呼び順の計画は `sake_windowscodecs_core::incoming`。

- 初めに流れへ {C3933843-C24B-45A2-8298-B462F59DAAF2} を尋ね、AddRef し、{3A55501A-BDCC-4E63-96BC-4DDB6F44CCDD} と一つ目をもう一度尋ねる。
  流れが答える (S_OK を返す) と Windows は落ちる。作れなければ、位置を戻した後で Release する。
- 次に今の位置を聞き、名乗りを 24 バイト読む (塊の読み手を一度作った後のプロセスでは 33 バイト。GIF の読み手を作る、PNG の塊を名前で読むか並べる、tEXt を持つ PNG か GIF を WICDecodeMetadataCacheOnLoad で読む、で作る。塊を持たない PNG と BMP の OnLoad、無い塊の PNG の読み手を作るだけでは作らない)。今の位置への
  戻し (位置の受け取り先は NULL) を 15 回繰り返す。6 回目が失敗すると残りを続けた後 WINCODEC_ERR_COMPONENTNOTFOUND、15 回目の
  失敗はその値が返る。ほかの回の失敗は無視する。
- 位置を聞き、戻し、位置を聞き、Stat を呼ぶ。
- 流れがどの位置から始まっていても、シグネチャと塊は流れの先頭から読む。2 枚の PNG を並べて 2 枚目の位置で作ると、1 枚目の
  絵になる。シグネチャが 8 バイト読めて違えばもう一度読んで断る。
- 塊ごとに、位置へ移って見出しを 8 バイト読み、移って中身と CRC を読む。PLTE の中身は飛ばし、最初の IDAT の見出しで止まる。
  索引の色なら、そこで PLTE の塊を丸ごと読む。
- 見出しと CRC が流れに収まらない位置、流れより長い塊、IEND は、読まずに (または見出しだけで) WINCODEC_ERR_UNKNOWNIMAGEFORMAT。
- 見出しの短い読みは、前の中身の先頭だけを書き換える。塊の見出しと IHDR の移動と読みの失敗は WINCODEC_ERR_UNKNOWNIMAGEFORMAT。
  IHDR の中身は 1 バイトも読めなければ進み、13 バイトに満たなければ断る。補助の塊の中身は、移れなくても読めなくても進む。
- ほかの読みと移動の失敗はその値が返る。断るときは、呼ばれた位置へ戻す (名乗りと位置の問い合わせの失敗では戻さない)。
- 索引の色で最初の IDAT より前に PLTE が無ければ、IDAT の後の塊を読み進め (後の IDAT は見出しだけ)、PLTE で止まる。無ければ
  WINCODEC_ERR_UNKNOWNIMAGEFORMAT。
- 名乗りが PNG でも知っている形式でもなければ (ファイルの途中の位置など)、読み手を調べた後で WINCODEC_ERR_COMPONENTNOTFOUND。
  何も読めないか短すぎる名乗りでは、全ての読み手が流れを読む。GIF などの名乗りと合わせて、この呼び順は測りきっていないので止まる。
- できたデコーダーは流れの参照を一つ持ち、デコーダーと絵の全てを離したときに Release する。大きさ・形式・解像度・パレットは
  流れを呼ばない。

画素の写し (CopyPixels) で流れを読む順 (`sake_windowscodecs_core::incoming::pixels`):

- 最初の IDAT は、塊の位置へ移って見出しを 8 バイト読み、もう一度移って切れ端を読む。二つ目からは、前の塊の見出し、今の塊の
  見出し、切れ端の順。
- 切れ端は 5120 バイトまで。塊の最初の切れ端は「中身 + 20」(最初の塊) か「中身 + 12」まで、続きは「見出し 8 バイト + 中身」の
  残りを読む。切れ端ごとに、その位置へ移る。
- 切れ端は、それまでの中身を展開して求める行が揃わないときだけ読み足す。次に写す行より上の行 (最後に写した行も) を頼むと、
  初めから読み直す。インターレースは、求める行とそれより上のどの行についても、使う段の行が揃うまで読む。
- 失敗の答えは、初めの写しで測った。前の写しで読んだ所からの失敗と、インターレースの後の失敗は測っていないので止まる。
- 最初の見出しと切れ端の呼び出しの失敗はその値が返る。後の失敗は S_OK で、揃った行だけを書き、頼まれた矩形の残りは 0 にする。
  次の写しは初めから読み直す。

WICDecodeMetadataCacheOnLoad (`sake_windowscodecs_core::incoming::onload`):

- 見出しまでの呼び順と失敗は OnDemand と同じ。その後、流れの 8 バイト目から塊をたどる。塊ごとに位置へ移って見出しを 8 バイト読み、
  IHDR・tRNS・pHYs は移って「中身 + CRC」を読む。IDAT と PLTE の中身は読まない。IEND か、流れに収まらない塊で終わる。
- たどる間の失敗は作成を失敗させない。見出しの移動と読みの失敗と短い読みはそこで終わり、中身の移動の失敗は読まずに次へ進み、
  中身の読みの失敗は無視する。
- 画素より前に iCCP があれば、たどる前にその中身をもう一度読む。
- たどり終えると、メタデータを読む。対象は IHDR・IDAT・PLTE・tRNS・pHYs・IEND のほかで中身を読めた塊で、ファイルの順。画素より
  前の iCCP は、初めにも一度読む。読みの一回は、位置を聞き、読む所へ移り (そこにいれば移らない)、読み、元の位置へ戻る。
- 塊の初めの読みは「中身 + 8」と 33 の小さい方。続きは、tEXt・iTXt・iCCP が長さ・名前・中身、gAMA・cHRM・sRGB・tIME と
  RGB の bKGD が長さ・名前・欄ごと (長さの違う塊は長さだけ)、ほかの塊は丸ごと (中身 + 8)。
- tEXt と丸ごと読む塊は、どの呼び出しの失敗もその値で作成を失敗させる。ほかは初めの読みの失敗だけが作成を失敗させ、後の失敗は
  その塊を読むのをやめる。区切りの無い tEXt は E_INVALIDARG。
- hIST、RGB でない絵の bKGD、区切りの欠けた iTXt と iCCP、縮めた iTXt、流れの終わりで切れたメタデータの塊は測っていないので
  止まる。
- tEXt か iTXt を読むと、次の名乗りは 33 バイトになる。
- 画素の写しの読む順は OnDemand と同じ。

流れの終わりで切れた画素の塊は、中身の長さを流れに入る分までにして読み、届いた分で行が揃えば写せる。揃わないときは測っていないので
止まる。

## ゲストの作った流れの絵を源にする (PNG と BMP)

guest/wicstconv.golden。変換器・ビットマップ (写しを作るものと作らないもの)・大きさの変換・切り抜き・向きの変換は、
流れの絵を源にすると、絵の CopyPixels を通して流れを読む。読む順は、絵を同じ矩形で写すときと同じ。

- 形式の変換器は、PNG の絵には要る行を一度に、BMP の絵には 1 行ずつ頼む。BMP の途中の失敗はその失敗を返し、呼んだ側の
  置き場は前の行だけが変わる。PNG の三つ目の読みの失敗は S_OK で、絵が揃った行の後は 0 の画素を変えたものになる。
  初めの読みの失敗は、何も書かずにその失敗を返す。
- JPEG の絵 (guest/wicstjc.golden、wicstjcb〜e) は、形式の違う変換器にすると、次の写しで流れを先頭へ移して解読し直し、
  1 行ずつ頼む。初めの読みの失敗は WINCODEC_ERR_BADHEADER、後の失敗は BADIMAGE で、前の行だけが変わる。同じ形式の変換器、
  ビットマップ、切り抜き、上下の反転は、絵の写しをそのまま続ける。
- JPEG の絵の上の大きさの変換と向きの変換 (guest/wicstjs.golden、wicstjsb〜i) は、絵の IWICBitmapSourceTransform で、
  要る行を順に読んで解読する。
  - 大きさの変換は、高品質の 3 次補間のほかは、答えの大きさに足りる割合 (1/2・1/4・1/8) に縮めて解読する。割合を変える写しは
    流れを先頭へ移して初めから読み直す。絵をそのまま写した後に縮めて写すときと、その逆も読み直す。
  - 向きの変換は、答えの矩形を写す源の行を読む。90 度と 270 度の回転は、どの矩形でも全部の行。解読した行より上が要れば読み直す。
  - 縮めて解読するときは色を広げないので、読みが失敗した後に使える行は、解読した MCU の行の全て。元の大きさの 4:2:0 は下の
    2 行を除く。
  - 読みの失敗は、揃った行で作れる画素だけを書いて失敗を返す。次の写しは初めから読み直す。

## ゲストの作った流れの BMP

Windows 実機 (CI の windows-2025) で測った (ゲスト `wicstreambmp`)。呼び順の計画は `sake_windowscodecs_core::incoming` の
`bitmap` と `lines`。

- 名乗りまでと、読み手を調べる戻しは PNG と同じ。BMP の読み手は一つ目で、その戻しが失敗すると WINCODEC_ERR_COMPONENTNOTFOUND。
- 位置を聞き、流れの先頭へ移り、14 バイト、4 バイト (見出しの長さ)、見出しの残りを続けて読み、Stat を呼ぶ。その後にパレット
  (色の数 × 4、BITMAPCOREHEADER は × 3) かビットの欄 (12 バイト) を読む。
- 14 バイトの読みが失敗しても 4 バイトは読んでから、WINCODEC_ERR_UNKNOWNIMAGEFORMAT。ほかの失敗はその値。見出しの短い読みは
  WINCODEC_ERR_STREAMREAD、画素が流れに収まらなければ WINCODEC_ERR_BADIMAGE。
- WICDecodeMetadataCacheOnLoad でも呼び順は同じで、次の名乗りの大きさは変わらない。
- 画素の写しは、矩形の上の行から順に、行の位置へ移って行のバイトだけを読む。写しのたびに読み直す。失敗はその値が返り、読んだ
  行だけが書かれる。
- 圧縮した絵、8 ビットより深い絵の色の数、画素との間に隙間のあるパレットと欄は測っていないので止まる。

## 途中で切れた JPEG

終わりの印 (FF D9) の無いまま走査の途中で終わる段階の無い JPEG は、拒まれず全部の行が写せる (guest/wicjpgcut.golden と
wicjpgshort.golden、windows-2025)。

- ビットが足りなくなった MCU は、残りを 0 のビットとして解読する。
- その後の MCU は係数が全部 0 である (灰色)。再開の印の直後で切れた場合は、印の後の一つ目の MCU が 0 のビットから解読され、
  直流の予測は 0 に戻る。
- 4:2:0 などの色の引き伸ばしは、解読した区画と灰色の区画にまたがる。
- zune の画素はこれと違うので、sake は係数を自前で解読し、足りない MCU を 0 にした全体の JPEG を作って zune に渡す
  (`sake_image` の `file/jpeg/cut.rs`)。
- 終わりの印があってビットの足りないファイルと、段階のある絵の途中で切れたものは測っていない。zune の解読のままである。

## ゲストの作った流れの JPEG

段階の無い 8 ビットの JPEG (灰色、4:4:4、4:2:0) を WICDecodeMetadataCacheOnDemand で開いて写すときの呼び順 (guest/wicstreamjpg.golden、
windows-2025)。

- 名乗りを調べる順は PNG と同じで、JPEG の読み手の番は 0 から数えて 4 番目の戻しである。失敗すると COMPONENTNOTFOUND。
- その後は Stat、位置の問い合わせ、読みの順で、流れの先頭へは移らない。
- 読みは 4096 バイト (流れがそれより短ければ流れの大きさ) で、走査の見出しが届くまで続ける。作った後の流れの位置は読んだ所。
- 最初の読みの失敗は、始まりへ戻して参照を返してから BADHEADER。二回目以降の一度の失敗は、同じ所をもう一度読む。
- 画素は写しの下の端の行が解読できなくなったときだけ読み足す。要る所は libjpeg の 32 ビットの置き場の読み方と一致する: 残りが
  足りなければ 25 ビット以上になるまでバイトを足し、符号は 8 ビットずつ引く。COM の塊で走査を 0 から 1799 バイトずらした
  3600 通りで、読みの行が全て一致した。4:2:0 は前後の行を見るので、行 `y` には `(y + 2) / 16` 番目の MCU の行まで要る。
- 写し終えた行より上を写すときは、先頭へ移って初めから読み直す。
- 画素の読みの失敗は、解読できる行だけを書いて BADIMAGE。その後は読み足さず、戻る写しで初めから読み直す。
- 流れが絵の途中で終わると、Windows は足りないビットを 0 として解読し、続く区画を灰色にする (下の「途中で切れた JPEG」)。
- 写しの読み直しは、呼ばれたときの位置でなく流れの先頭から読む。先頭が JPEG でなければ BADHEADER。
- 段階のある JPEG とほかの細かさは `UnmeasuredFile` で止まる。

WICDecodeMetadataCacheOnLoad (guest/wicjpgload.golden):

- 見出しを読むまでは OnDemand と同じ。その後は流れの先頭へ移って見出しを読み直し、APPn と COM の塊を読み越えるたびに位置を
  聞く。この位置の問い合わせが失敗すると、その塊の読み手が作られないだけで、作成は続く。
- 次に塊ごとの読み手が、位置を聞き、項目ごとに「位置を聞く、移る、読む、戻る」を行い、最後にもう一度戻る。塊の位置を p、長さの
  語を L とする。移る呼び出しは、塊の一つ目の項目だけが移った位置を受け取る。
  - JFIF の APP0: (p+2, 2)、(p, min(L+2, 33))、(p+4, 5)、(p+9, 9)、縮小した絵があれば (p+18, 3×横×縦)。無ければ、位置を
    聞いて戻るだけの項目になる。
  - COM: (p+2, 2)、(p, min(L+2, 33))、(p+2, 2)、(p+4, L-2)。
- 途中の失敗は、覚えた位置と呼ばれたときの位置へ戻して参照を返し、失敗の HRESULT (読み直しの失敗は BADIMAGE) で断る。
- 塊の読み手を作ると、次の名乗りを調べる読みは 33 バイトになる。塊の無いファイルは変わらない。
- 呼ばれたときの位置が 0 でない流れは、先頭を読み直すので、先頭が JPEG でなければ BADIMAGE。
  - 中身を知らない APPn (APP0 の JFXX、APP1 の Exif と XMP でないもの、APP3 から APP12、APP15): (p+2, 2)、(p, min(L+2, 33))、
    (p, L+2)。読み越えた後の位置の問い合わせは、本文を読み込む前 (長さの語まで読んだ所) で行う (guest/wicjpgapp.golden)。
- 塊の順は問わない (JFIF が二つあっても、COM の後でもよい)。
- APPn が 4096 バイトの読みの境をまたいでも、長さの語まで届いた所で位置を聞く。
- APP14 の塊 (中身が Adobe でもそうでなくても) があると、全ての塊を読み越えた後、読み手の前に先頭へ移って見出しをもう一度読む
  (guest/wicjpgadobe.golden)。塊の読み手は中身を知らない塊と同じ。
- APP2 と APP13 の塊は、読み越えて位置を聞いた直後に先に読む (guest/wicjpgpre.golden)。塊の位置を p、長さの語を L とする。
  - APP2 (ICC の色の情報でも他でも): 位置を聞き、もう一度聞き、p+2 へ移り、2 読み、戻り、p へ戻り、L+2 読み、戻る。
  - Photoshop でない APP13: 位置を聞き、p+4 へ戻り、10 読み、戻る。
  - どちらも塊の読み手は中身を知らない塊と同じ。
- ICC の APP2 が一つなら他の APP2 と同じ (guest/wicjpgicc.golden)。
- ICC の APP2 が二つ以上で、総数 (中身の 13 バイト目) が 2 以上、番号 (12 バイト目) が違うものは、一つ目の塊の位置の一つの
  読み手がまとめて読む (guest/wicjpgiccm.golden)。項目はファイルの順で、塊ごとの (p+2, 2) (どれも移った位置を受け取る)、
  先頭から合わせて 33 バイトまで、塊ごとの (p, L+2)。後の二つは、塊の間で覚えた位置へ戻らない。全てが 1/1 の塊は、それぞれの
  読み手を持つ。ほかの番号の並び、APP1 の XMP の塊、二つ以上の Photoshop の APP13 は、`UnmeasuredFile` で止まる。
- APP1 の中身が `Exif` と 0 が二つで始まる塊は TIFF の読み手を持つ (guest/wicjpgexif.golden)。項目は (p+2, 2)、
  (p, min(L+2, 33))、(p+4, 6)、続けて TIFF の中身の読み。`Exif` の後が別のバイトの塊は、中身を知らない塊。以下の位置は TIFF の
  先頭からで、中身の大きさを n とする。
  - 見出し (0, min(n, 8))。n が 0 なら読まない項目になり、STREAMREAD (0x88982f72) で断る。`II` と 42、`MM` と 42 のどちらでも
    なければ BADMETADATAHEADER (0x88982f63)。初めの IFD の位置が n 以上なら E_INVALIDARG。
  - 下調べ: 初めの IFD の項目の数 (2 バイト) を読み、項目が中身に収まらなければ BADIMAGE。続けて次の IFD の位置 (4 バイト) を
    読み、収まらなければ STREAMREAD。
  - 初めの IFD: 項目の数をもう一度読み、項目を 12 バイトずつ、次の IFD の位置を 4 バイト、4 バイトを超える値を項目の順に読む。
    値の大きさは型の大きさ (型 1 から 12) と数の積で、位置が 8 未満か中身に収まらない値は読まない。知らない型は読まない。
  - GPS の IFD を指す項目 (0x8825) と、Exif の IFD の中の相互運用の IFD を指す項目 (0xa005) は、型が LONG か IFD で数が 1 なら、
    その項目の直後に指す先の IFD を同じ順で読む。壊れた GPS の IFD は読めた所まででやめて続ける。
  - Exif の IFD を指す項目 (0x8769) は、初めの IFD の値の後に読む。中身の外なら VALUEOUTOFRANGE、初めの IFD を指せば項目の数を
    読んで BADHEADER、項目が収まらなければ BADMETADATAHEADER。
  - 次の IFD は、位置が 0 でなく中身の内なら最後に読む。項目が収まらなければ BADMETADATAHEADER。そこから指す IFD と、その次の
    IFD は読まない。
  - 失敗は、読み手が終わりに戻った後に、始まりへ戻して参照を返して断る。
  - XMP (0x2bc)、Photoshop (0x8649)、IPTC (0x83bb) を持つ IFD は、中の読み手の順を測っておらず `UnmeasuredFile` で止まる。
- APP1 の中身が `http://ns.adobe.com/xap/1.0/` と 0 で始まる塊は XMP の読み手を持つ (guest/wicjpgxmp.golden)。以下の位置は塊の印から。
  - 項目は (p+2, 2)、(p, min(L+2, 33))、XMP の中身 (p+33 から塊の終わり) の先頭 min(長さ, 76) バイト、中身の全体、位置を聞いて戻る。
  - 開くのは UTF-8 の整形式の XML で、根が rdf:RDF か rdf:RDF を一つ持つ x:xmpmeta のもの。rdf:RDF の子は rdf:Description。
    xpacket の囲み、コメント、CDATA、実体参照、末尾の 0 一つは通る。
  - 根が RDF でないと WINCODEC_ERR の 0x88982f8f、XML 宣言があると 0x88982f63、BOM、UTF-16、整形式でないもの、二つの根、
    二つ以上の末尾の 0 は E_INVALIDARG。これらは `UnmeasuredFile` で止まる。
  - 中身の全体は、先頭の 4092 バイトと残り全部の二回で読む (guest/wicjpgxmp.golden)。Windows は 8200 バイトほどまではこの区切りで、
    それより長いと XML の中身で区切りが変わる (詰め物で 12300 なら 4092、4461、3747、65000 なら 4092、4461、8192、16384、31871)。
    sake は長いものも二回で読む (こたの判断。結果と画素は同じ)。XMP の読みと Seek の失敗は測っていない。
- APP13 の中身が `Photoshop 3.0` か `Photoshop 2.5` と 0 で始まる塊は Photoshop の読み手を持つ (guest/wicjpgphot.golden)。
  読み越えた直後の先読みは Photoshop でない APP13 と同じ。中身が `Photoshop ` の 10 バイトだけなら中身を知らない塊。以下の位置は
  塊の印から。
  - 項目は (p+2, 2)、(p, min(L+2, 33))、本文の全体 (p+4, L-2)。本文が名乗りの 14 バイトだけなら本文を読まずに
    BADMETADATAHEADER で断る。
  - p+18 から、8BIM の項目ごとに見出し 7 バイト (足りなければ残りを読んで STREAMREAD で断る) と大きさ 4 バイトを全部読む。
    名前は長さの 1 バイトと合わせて偶数に詰め、中身は偶数に詰める。詰めを含めて塊を越えれば E_INVALIDARG。`8BIM` の 4 バイトは
    確かめない。
  - 続けて項目ごとに (項目の位置, min(全体, 33))。解像度 (0x3ed)、IPTC (0x404)、IPTC の要約 (0x425) は、名前の長さ、名前、
    詰め、大きさを読み、解像度は中身が 16 バイトなら 4、2、2、4、2、2、要約は 16 バイトなら全体、IPTC は全体と記録ごとの欄を
    読む。ほかの番号は (項目の位置, 全体)。
  - IPTC の記録は印、記録の番号、項目の番号、長さ 2 バイト、値。長さの上の 1 ビットが立てば下の 15 ビットは長さを持つバイトの数
    (4 だけを測った)。残りが足りなければ残りだけを読んで終わる。
  - 解像度と要約の先頭の後の呼び出しと、IPTC の記録の呼び出しは、失敗しても断らない (guest/wicjpgphf.golden)。覚えた位置へ
    戻って次の項目へ進む。
- 塊の読み手を一つでも作れば、後で断っても、次の名乗りの読みは 33 バイトになる。
