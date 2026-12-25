# oleaut32 の実機の測定

## BSTR (guest/bstr.golden、808、2026-12-21、体験版 b502)

- 返す番地は 8 で割って 4 余る。前の 4 バイトがバイトの長さ、終わりに 16 ビットの 0。中の 0 も写す。
- SysAllocStringLen は成功すると最後のエラーを 0 にする。長さ 0 も NULL でない BSTR。元が NULL なら場所だけを取る (中身は決まらない)。
- 長さ 0x80000000 と 0xFFFFFFFF は NULL で最後のエラーを変えない (バイトの数があふれる)。0x3FFFFFFF と 0x7FFFFFF0 は NULL と ERROR_NOT_ENOUGH_MEMORY。
- SysReAllocStringLen は TRUE で最後のエラーは 0。元が NULL なら前の中身を長さの分だけ残し、自分の中を指す元も正しく写す。NULL の BSTR には新しく作る。大きすぎる長さなら FALSE で前の BSTR と最後のエラーを保つ。
- SysFreeString は最後のエラーを 0 にし、NULL なら何もせず変えない。

## BSTR の残り (bstrmore.golden、windows-2025)

- SysAllocStringByteLen は奇数の長さも作り、終わりの 2 バイトの 0 はその直後。SysStringLen は切り捨て。0xFFFFFFEB 以上は最後のエラーを
  変えずに NULL、それより短くて入らない長さは ERROR_NOT_ENOUGH_MEMORY
- SysReAllocString の元が NULL なら、前の BSTR を放して NULL を置き TRUE

## OleLoadPicture の BMP (olebmp.golden)

- 24 ビットと 32 ビットの BI_RGB を元のビットの数の、下から上の DIB にする。上から下の BMP は行を逆に並べ替える。biSizeImage は見ない
- lSize は 0 か流れの大きさのどちらでも読め、fRunmode は答えを変えない。アプリが先にビットマップを消しても IPicture::Release は 0 を返し、
  最後のエラーを変えない

## SAFEARRAY (samake.golden・sause.golden、windows-2025)

- 記述は CoTaskMemAlloc の一つのブロック。先頭の 16 バイトに IID (FADF_HAVEIID) か、その最後の語に型 (FADF_HAVEVARTYPE) を置き、
  返す番地は 16 バイト後ろ。範囲は次元の逆の順。データは別のブロックで、SafeArrayCreateVector だけは記述のすぐ後ろ
  (FADF_CREATEVECTOR)
- 要素になる型: 1 バイト 10・11、2 バイト 2・B・12、4 バイト 3・4・A・13・16・17・25・26、8 バイト 5・6・7・14・15、16 バイト E、
  BSTR (8)・IDispatch (9)・IUnknown (D) の 4 バイト、VARIANT (C) の 16 バイト。他は (VT_ARRAY や VT_BYREF の付いたものも、
  IRecordInfo の無い 24 も) NULL で、最後のエラーは変えない
- 大きさは要素の大きさから置いてある順に掛け、途中で 32 ビットを超えたら、後ろに 0 個の次元が在っても断る
- 最後のエラー: 確保か解放をした成功は 0。SafeArrayCreate のデータが取れない失敗も 0 (記述を放すため)。SafeArrayCreateVector と
  SafeArrayAllocData の取れない失敗は 8。引数で断る失敗は変えない
- SafeArrayGetUBound は、数が 0x7FFFFFFF を超えると何も書かず、和だけが超えると -1 を書く。どちらも DISP_E_OVERFLOW
- 錠の数が 0xFFFF のとき、SafeArrayPutElement は錠の数を変えず、SafeArrayGetElement は一つ減らす。どちらも E_UNEXPECTED
- SafeArrayRedim は、大きさを確かめる前に最後のエラーを 0 にする。断られた配列は元のまま。記述と同じブロックのデータは、
  増えなければ動かない
- SafeArrayDestroyData は、FADF_STATIC ならデータを 0 で埋めて残し、FADF_AUTO・FADF_EMBEDDED なら触れない
- FADF_RECORD の立った配列は、放すときに記述の前の IRecordInfo を呼ぶ (無ければ落ちる)

### 放すものを持つ要素 (saown.golden、windows-2025)

- 放すのは番地の順。FADF_AUTO・FADF_STATIC・FADF_EMBEDDED の配列も、データの場所を残すだけで要素の持つものは放す。知らない種類の
  VARIANT は飛ばす
- SafeArrayPutElement は、オブジェクトなら前の値を Release してから新しい値を AddRef する。SafeArrayCopyData は逆に AddRef が先
- SafeArrayPutElement の NULL の BSTR は NULL のまま。SafeArrayGetElement は NULL の BSTR を長さ 0 の BSTR で返す。VARIANT は、
  種類を 0 にしてから VariantCopy と同じに写す。出力に前からあるものは放さない
- SafeArrayRedim で減らすと、落ちる要素を放してから移す。増えた要素は 0
- SafeArrayCopy は、記述の前の 16 バイトをそのまま写し、旗は型・IID・要素の旗だけを残し、錠は 0。写せない VARIANT に当たると、作りかけの
  配列を放して NULL を書く
- SafeArrayCopyData は次元の数と各次元の数だけを比べる。型・要素の大きさ・下限・錠は見ず、元の大きさのバイトを写す
- データの無い配列の SafeArrayCopy は落ちる

## VARIANT (varhold.golden、windows-2025)

- 種類は 0-E・10-17・24。VT_ARRAY・VT_BYREF・両方の付いたものは、0 と 1 を除いた同じもの。他は DISP_E_BADVARTYPE。48 (VT_CLSID) の
  VariantClear は落ちる
- VariantClear は種類の語だけを 0 にし、予約の語と中身は残る。VariantInit は 16 バイト全てを 0 にする
- VariantCopy は元の種類を先に確かめる。数・参照・オブジェクトは 16 バイト全てを写し、BSTR・配列・レコードは種類と中身だけを書く (行き先の
  予約の語が残る)。NULL の BSTR は長さ 0 の BSTR、NULL の配列は NULL
- VariantCopyInd は、参照なら行き先を空にしてから先の種類を確かめる。書くのは種類と値の幅だけ (DECIMAL は 16 バイト)。配列の旗が在れば
  他のビットを見ずに写す。VARIANT の参照は一度だけ辿り、その先も VARIANT の参照なら E_INVALIDARG

## VARIANT と SysAllocString (variant.golden、808、2026-12-22、体験版 35b2)

- SysAllocString(NULL) は NULL で最後のエラーを変えない。他は SysAllocStringLen と同じ形の BSTR で、最後のエラーは 0。
- VariantInit は 16 バイトを全て 0 にする。VariantClear は型だけを 0 にし、他の欄は残す。どちらも最後のエラーを変えないが、文字列を解放した VariantClear は 0 にする。
- VariantClear は型 15・24・77 を DISP_E_BADVARTYPE (0x80020008) で断り、何も変えない。NULL の VT_BSTR・VT_DISPATCH・VT_UNKNOWN は S_OK。
- VT_BSTR への VariantChangeType: 整数は型の幅だけを読んだ 10 進 (VT_UI4 の 0xFFFFFFFF は 4294967295)、VARIANT_BOOL の真は `-1`、偽は `0`、VT_EMPTY と
  NULL の文字列は空。成功は最後のエラーを 0 にする。VT_NULL は DISP_E_TYPEMISMATCH (0x80020005) で、型も値も最後のエラーも変えない。

## VARIANT の計算 (varadd・varsub・varmul・vardiv・varidiv・varmod・vardecs・varkinds・varspot の golden、windows-2025)

- 答えの置き場所に前に入っていた値は放さない (オブジェクトも Release しない)。書くのは種類の 2 バイトと値の幅だけで、予約の語と残りの中身は元のまま。
  VT_EMPTY との和と差は 16 バイト全ての写し (予約の語も)、VT_EMPTY との積は 8 バイトの 0、VT_I4 の計算の積と全ての失敗は、始めの 4 バイトを書く
- 失敗した通貨の積は、途中の値を中身に残す。通貨どうしは 0x8000000000000000、VT_I8 とは積の下の 64 ビット。VT_I8 との積は大きさが 2^63 なら負でも範囲の外
- 整数は UI1・I2・I4・R8 の順に広げる (I4 から I8 へは広げない)。I8 どうしの積は、ちょうど 2^63 なら最小の負の数になる (2^62 * 2 も)
- 単精度の計算は、無限と NaN の答えを VT_R8 で返す。VT_R8 と日時の計算と全ての商は DISP_E_OVERFLOW
- DECIMAL の商は 9 桁ずつ桁を増やす。増やせるかは上の 64 ビットだけを限りの値と比べ、等しければ増やさないので、96 ビットに入る桁を一つ残すことがある。
  増やした後で 96 ビットを超えれば一桁戻して丸める
- DECIMAL の打ち消し合う和の 0 は、小数の桁の少ない方 (同じなら右) の符号。0 どうしで桁が 9 を超えて違えば多い方の符号
- VarIdiv と VarMod は、他の計算の断る種類 (VT_I1・VT_UI2・参照など) も VT_I4 に変えて受け取り、文字列の True・False も読む。左を変え終えてから右を見る
- VarAdd だけは、VT_ERROR を文字列を読む前に断る (最後のエラーが変わらない)。VarSub・VarMul・VarDiv は左の文字列を先に読む
- 文字列から VT_EMPTY を引いた答えの、後ろの二つの予約の語は決まっていない
- VarNeg は、VT_UI1 の 0 だけを VT_UI1 で返し、VT_ERROR と VT_UNKNOWN の失敗だけは答えの置き場所に触れない

## VariantChangeType (varnumber・vartext・vardec・vardate・varday・varjapan・varflag の golden、windows-2025)

- 行き先の種類は 0-8・B・E・10-17・D・9・A と 2011。C・24・他の配列・参照は DISP_E_TYPEMISMATCH、それ以外は DISP_E_BADVARTYPE で、
  元の種類が正しくないときも同じ。NULL の参照は DISP_E_TYPEMISMATCH。VT_ARRAY と VT_BYREF の両方の付いた同じ種類へは、参照のまま写す
- 答えを作ってから行き先を VariantClear する。失敗は行き先に触れない。オブジェクトは AddRef か QueryInterface の後で行き先の古いものを Release
- 整数へは一番近い整数 (真ん中なら偶数)。同じ幅の符号違いはビットをそのまま写す。R4・R8・DATE から 8 バイトの整数へは -2^62 以上 2^62 未満。
  CY から I8 へは、上の 32 ビットが 0 でないと 0 から離れる側へ一つ進む。DECIMAL から UI8 へは、小数の桁が無ければ符号を見ない
- 数の文字列から R8 へは始めの 19 桁、R4 へは 12 桁だけを使う。UI4 と UI8 へは 2^31 以上 2^32 未満で、UI8 へは 2^63 以上でも、端数を繰り上げない。
  八進と十六進の 16 桁以上は CY に入らない
- 日時の文字列は、英語なら月・日・年、日本語なら年・月・日の順で読み、暦に無ければ他の順を試す。二桁の年は 50 から 1900 年代。
  日本語は全角と半角を同じに読み、年月日・時分秒の字と元号も読む
- 最後のエラーは、文字列を読むか作るときだけ 0 になる。`&` で始まる数と、真偽の値にする True・False では変わらない

## VarBstrCat・VarBstrFromBool・VarBstrFromR8 (varbstr.golden、windows-2025)

- 置き場所に前に在った BSTR は放さない。NULL の置き場所を E_INVALIDARG で断るのは VarBstrFromBool だけで、他の二つは access violation
- VarBstrFromBool は、ロケールと旗によらず True か False (VariantChangeType は旗が無ければ -1 か 0)
- VarBstrFromR8 の旗は、ロケールの文字を引く番号 (LCTYPE) にそのまま足される。小数点は 0xE に、小数点の前の 0 を書くかは 0x12 に足した番号で引き、
  引けた文字列の始めの文字だけを使う (書くかは `0` でないか)。英語で旗 1 の 0.5 は `,5`、旗 0x40 の 1.5 は `1N5` (11 月の Nov)、日本語で旗 0x20 なら `1金5`。
  四文字に収まらない文字列 (Friday) と無い番号は旗の無い時と同じ
- 引く番号に入らない旗は 0x00FF0000 と 0xC0000000、引けなくする旗は 0x2F000000。0x10000000 (LOCALE_RETURN_GENITIVE_NAMES) は綴りの終わりに
  決まっていない文字が付く
- VariantChangeTypeEx は、同じ旗を渡しても小数点が変わらない

## VarCmp・VarBstrCmp (varcmp・varcmpkind・varcmpedge の golden、windows-2025)

- 種類の一番上のビット (0x8000) は見ない。右が配列かレコードなら、左が何でも DISP_E_TYPEMISMATCH。左だけがそうなら、右が 0-11・14 のときだけ DISP_E_TYPEMISMATCH で、
  他は DISP_E_BADVARTYPE。VT_INT は左に置いたときだけ VT_I4 として比べ、右なら DISP_E_BADVARTYPE。参照は比べない
- 種類の検査は VT_NULL より先。VT_ERROR どうしは符号の付いた 32 ビットの順
- 数の種類は DECIMAL、CY、浮動小数点、整数の順に勝つ。NaN は、DECIMAL とは (符号が在っても) 大きく、他のどの数とも等しい。
  範囲の外の浮動小数点の数は符号の側に在るとし、CY に入らない VT_I8 だけが DISP_E_OVERFLOW。R4 と R8 か DATE は単精度に、R4 と整数は倍精度にして比べる
- VT_UI1 と VT_BOOL は、VT_BOOL の下の 8 ビットだけを比べる (0x100 の BOOL は 0 と等しい)
- DECIMAL の符号は印のバイトの一番上のビットだけで決まる
- 文字列はどの数よりも大きい。VT_EMPTY は長さが 0 か 1 バイトの BSTR と等しい
- ロケール 0 の VarBstrCmp は旗 (正しくない旗も) を見ない、16 ビットの単位の値の順。他のロケールは、どちらかが 0 バイトなら単位の数の順で、他はロケール (最後のエラー 57)、旗 (最後のエラー 3EC) の順に確かめる。
  1 バイトの BSTR は単位の無い文字列で、0 バイトと等しい
- 旗 8 (SORT_DIGITSASNUMBERS) は数字の並びを長さによらず数として比べ、同じ数なら前の 0 の多い方が小さい。旗 4 は ASCII の記号を無いものとするが、記号は数字の並びを切る
- 旗 8 の数字の並びは、前から 19 字ずつの数に区切って比べる
- 数と文字列の組で VT_HARDTYPE (0x8000) が片側だけに在ると、比べ方が変わる (varcmphard.golden)。数の側だけなら、文字列を数の種類に読む (VT_BOOL は真偽の値の綴りか数、
  VT_DATE は日時の書き方か数。DECIMAL と CY は文字列を直に読み、R4 は倍精度で比べる)。読めなければ数が小さい。文字列の側だけなら、数を VariantChangeType と同じに綴り
  (VT_BOOL は True か False) VarBstrCmp で比べ、最後のエラーは 0 (綴った文字列を放す)。数が右のときは答えが 2 から引いた値で、失敗の HRESULT も同じ (80070057 は 7FF8FFAB)。
  両側に在ると、VT_DATE は文字列を数に読んで比べ、他の数は文字列が負の数なら数が大きく、他は数が小さい

## スレッドのエラーの情報 (errinfo.golden・errgive.golden・errtouch.golden・errorder.golden、windows-2025)

- 情報はスレッドごとに一つ。SetErrorInfo は前の情報を Release してから新しい情報を AddRef する (同じ情報でも)。GetErrorInfo は IErrorInfo を QueryInterface で頼み、断られればその答えと NULL で情報は残り、受け取れば情報を Release して手放す。
- 予約の引数が 0 でなければ E_INVALIDARG。GetErrorInfo は NULL を書く。最後のエラーは変えない。
- スレッドで初めての呼び出しは最後のエラーを 0 にする。CoInitialize・OleInitialize を先に呼んでいれば (終わらせた後でも) 変えない。CoUninitialize だけ・CoGetMalloc・CoCreateGuid・CoTaskMemAlloc・予約の引数の誤りは数えない。
- 最後の CoUninitialize・OleUninitialize は情報を Release して手放す。COM を初期化したまま終わるスレッドも、FLS の後始末の後に Release する。COM を初期化していないスレッドは Release しない。

## VarParseNumFromStr

guest/varparse.golden・varparsefail.golden・varparseedge.golden。読み方は `sake_variant::parse`。

- 数字の前は、通貨の印一つ、符号か開く括弧のどちらか一つ、空白をどの順にも。後ろは、空白、閉じる括弧、通貨の印 (何度でも)、前に符号も括弧も無ければ符号一つ。
- 置けない文字で止まり、NUMPRS_USE_ALL が無ければそこまでで成功。閉じていない括弧はいつも DISP_E_TYPEMISMATCH。
- 数字が無ければ、cchUsed は 0 で、読んだものの旗が残る (空白だけでも LEADING_WHITE)。
- 指数の桁が、先頭の 0 を除いて 9 を超えると指数を読まない。NUMPRS_USE_ALL なら DISP_E_TYPEMISMATCH、無ければ DISP_E_OVERFLOW。
- 入る桁の数 0xFFFFFFFF は 0 と同じ。0 の時も rgbDig[0] に一つ書く。
- 十進として読むと最後のエラーは 0。`&` の数と NULL の文字列は変えない。
- ja-JP は全角を半角にしてから読み、通貨の印は逆斜線と円記号。
- 他のロケールは区切りと通貨の印がロケールの表による (de-DE はコンマが小数点、fr-FR は空白が桁の区切り、知らない番号は最後のエラー 87)。sake はこの関数でも Unsupported で止める。
