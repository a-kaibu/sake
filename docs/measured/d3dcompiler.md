# シェーダーのコンパイラ (d3dcompiler_47.dll) の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。DLL の版は CI の 10.0.26100.34029。808 の 10.0.26100.9818 でも、試しの測定で同じ構造を確かめた。

## ID3DBlob (guest/d3dparts.golden、guest/asmps10.golden)

- D3DCreateBlob の中身は 0 で埋めない (実行ごとに違う)。中身の先頭は 8 バイトの境で、大きさ 0 でも NULL でない。
- 取れない大きさは E_OUTOFMEMORY。0xFFFFFFE0 まではヒープが断って最後のエラーが 8 になり、0xFFFFFFE1 からは頭を足した大きさがあふれ、最後のエラーを変えない。
- QueryInterface は、先に出力先へ NULL を書き、次に IID を読む。出力先が NULL なら知らない IID でも書き込みの例外、IID が NULL なら読み込みの例外 (出力先は NULL になっている)。d3dx9_35 の ID3DXBuffer も同じ。

## export の名前 (guest/exportsd3dc.golden)

- d3dcompiler_47.dll (10.0.26100.34029、windows-2025) は名前を 29 個 export し、序数だけの export は無い。

## シェーダーの入れ物 (DXBC) の確かめ方 (guest/d3dbox.golden)

- 入れ物は 8 語の頭 (印 `DXBC`・検査和 4 語・版 1・全体の大きさ・区画の数)、位置の表、区画 (印・中身の大きさ・中身)。検査和は先頭 20 バイトの後ろの MD5 で、最後のブロックの並びだけが違う。
- 確かめる順は、頭 (NULL と 32 バイト未満は読まずに断る)、位置の表の収まり、区画ごとの位置と大きさ、検査和。要る所だけを読むので、構造が壊れていれば、その先が読めないページでも例外にならない。
- 構造の誤りは D3DERR_INVALIDCALL (0x8876086C)、検査和の違いは E_FAIL (0x80004005)。
- 最初の区画は位置の表の直後、次の区画は前の区画の終わりの直後になければ断る。端数のある大きさでもそろえない。区画の頭の 8 バイトは入れ物に収まらなければならない。
- 最後の区画の終わりは全体の大きさ + 1 まで受け、+ 2 から断る。1 バイト超えた中身を写すときは、入れ物の後ろの 1 バイトを読む (読めなければ例外)。
- 番地の計算は 32 ビットのままで、大きさ 0xFFFFFFF8 以上の区画は、終わりが自分の頭の中に戻るので受ける。その区画に触れない部品は取り出せる。写すと、読めない所か書けない所で例外になる。
- 区画の後ろの余りと、入れ物の番地の端数は問わない。

## ファイル (guest/d3dfiles.golden)

- D3DReadFileToBlob は読む者だけを許して開く。D3DWriteBlobToFile の第 3 引数が 0 なら、前からあるファイルは ERROR_FILE_EXISTS の HRESULT (読み取り専用でも同じ)。開けなければ出力先は元のまま。最後のエラーは CreateFileW の決めたものが残る。
- NULL の名前は ERROR_PATH_NOT_FOUND の HRESULT。

## 前処理 (guest/d3dpretok.golden・d3dpremac.golden・d3dpreif.golden・d3dpreself.golden・d3dpreprag.golden・d3dpreinc.golden・d3dprelong.golden・d3dpremix.golden)

- 答えの文は、字句を 1 つの空白で並べて終わりの 0 を付けたもの。行が 1 つ進むなら改行、他は `#line` の印。閉じていない `{` 1 つに空白 4 つの字下げが付く。NULL のソースと NULL の出力先は E_INVALIDARG。最後のエラーは 0 になる。
- 誤りの文は `名前(行,桁-終わりの桁): error X….: 文`。名前の ASCII でない字は `?`。1 行が 4096 バイトに届くと、決まった文に置き換わる。
- 自分自身に (他のマクロや、引数と同じ名前のマクロを経て) 戻るマクロは、一度も展開されずに名前のまま残る。`#ifdef`・`#ifndef`・`defined` では定めていないのと同じ。中身の `(` の有無や、文字列にする `#`・つなぐ `##` に使われるだけかは問わない。
- マクロの引数の数が違うか、空の引数があれば、囲む呼び出しも全て失敗して一番外の名前が残る (X1516)。引数の中の `#` の指令も働く。
- 同じ中身 (間の空白は見ない) の再定義は誤りにならない。
- `#if` の式には `%`・`<<`・`>>`・`~`・`,` が無い。値は符号の無い 32 ビット。0 で割ると最初の 1 回だけ誤りになり、値は 0。
- `#include` の中身は、ID3DInclude の Open が一つ前の中身のポインタを親として受ける。Close は次の Open か終わりの前に、終わった順に呼ばれる。中身が NULL なら Close は呼ばれない。標準のハンドラは、書き方に関わらず最初のソースの名前のディレクトリ、次に現在のディレクトリから探す。
- `#pragma def` の行は、改行も含めて 512 バイトに届くと失敗する。
- 決まらない入力: 終わらない展開・引数の中で、集めている途中のマクロを変えること・終わりの引用符の無いままソースの終わりに着く文字列。Windows は落ちるか、放したメモリかソースの後ろを読む。

## 剥がす・置く (guest/d3dstrip.golden)

- D3DStripShader の旗: 1 は RDEF・STAT、2 は SDBG・SPDB・RPLY、4 は SMID・SDTL・PERF・CRPT、8 は PRIV、16 は RTS0。他の旗は見ない。NULL の出力先だけは E_FAIL。旗が 0 でも新しい入れ物を作る。
- D3DSetBlobPart が置けるのは 10 (PRIV) と 12 (ILDN) だけ。同じ印の区画を全て除いて最後に置く。残す区画に同じ印が並ぶと、どれも最初のものの中身になる (数と順は変わらない。D3DStripShader はそれぞれの中身を残す)。置けない番号・旗・NULL か 0 バイトの中身は、検査和より先に D3DERR_INVALIDCALL。

## 反映 (guest/d3dreflect.golden、guest/d3dreflectbad.golden、guest/d3dreflectkin.golden、guest/d3dreflectedge.golden、guest/d3dreflectsign.golden)

- D3DReflect が作れるのは ID3D11ShaderReflection と ID3D12ShaderReflection の二つの IID だけ (IUnknown と 10・10.1 の IID は E_INVALIDARG)。どちらも同じ仮想関数の表で、違いは割り当ての構造体の後ろに空間と番号が付くことだけ。できた反映の QueryInterface は IUnknown と両方の IID に答える。
- 確かめる順は、入れ物、検査和、IID、要る区画、NULL の出力先。要る区画 (入力の署名・出力の署名・本体) が一つでも無ければ E_INVALIDARG。
- 同じ役目の区画は、ISGN > ISG1、OSGN > OSG5 > OSG1、PCSG > PSG1、SHEX > SHDR の順に選ぶ。部品を取り出す関数 (新しい印が先) とは署名で逆になる。
- 統計 (STAT) は無くてもよい (全て 0)。大きさは 112・116・148 バイトだけを受ける。署名の区画は、区画の先頭から 8 + 要素の大きさ (24、OSG5 は 28、…1 は 32) × 数が、入れ物の終わりを越えれば E_INVALIDARG。区画の終わりは見ないので、足りない所は次の区画の頭と中身を要素として読む。
- D3D11_SHADER_DESC の版は、本体の先頭の語から 8〜15 ビット目を落としたもの。
- 機能レベルは版の段と番号で決まる。Aon9 があればその先頭の語、SFI0 のビット 2 (どの段でも UAV を使う) があれば 11.0 まで上げ、ビット 3 (64 個の UAV) があれば 11.1 にする。知らない版は E_INVALIDARG、3.0 までの古い版は S_FALSE と -1。
- RDEF は版 5.0 から、28 バイト目に印 (5.0 は `RD11`、5.1 は 0x25441313) と記録の大きさ 6 個 (60・24・32 か 40・40・36・12) の並びを持つ。Windows は書かれた大きさで表を読むので、版と違う大きさは決まらない入力 (guest/d3dasmhead.golden で正しい並びを確かめる)。
- 要る機能は、SFI0 の下の 14 ビット (ビット 1 を除く) と、全体の旗の宣言 (0x6A) の旗の和。宣言は命令の並びの先頭から読み、宣言でない命令で止める。読み進める番号は 0x35 と 0x58〜0x6A・0x71〜0x74・0x8F〜0xA2・0xCE。0xEC 以上は Windows が落ち (0xEC〜0x113 の全てと、0x1FF までの抜き取り)、長さ 0 の宣言では止まらない。
- 画素シェーダーでは、決まった意味の番号が 0 で書かれた SV_Target などを、名前 (大文字と小文字は問わない) から補う。入力・出力・パッチの定数のどれでも同じ。
- 無い番号や名前は NULL でなく、プロセスに一つずつの「無いもの」のオブジェクトを返す。その GetDesc は E_FAIL、GetMemberTypeName は `$Invalid`。割り当てと署名の要素は E_INVALIDARG。
- 型の IsEqual は、RDEF の中の記録の位置が同じかだけを見る。別のシェーダーの型でも、位置が同じなら S_OK。
- RDEF の無いシェーダーの GetNumInterfaceSlots は、書いていないメモリを返す (実行ごとに違う)。

## 名前での読み込み (guest/d3dload.golden)

- 名前だけで初めて読み込むと最後のエラーは 0 になる。GetProcAddress は最後のエラーを変えない。

## 翻訳 (guest/d3dcompargs.golden・d3dcompile.golden・d3dcompilebad.golden・d3dcompilehole.golden)

- 二つの出力先は、他の何より先に NULL になる。次に対象の名前を読む (NULL は番地 0 の access violation)。`lib_*` の対象は X3713 の文と D3DERR_INVALIDCALL で、最後のエラーは変わらない。他の終わり方では最後のエラーが 0 になる。
- 確かめる順は、使えない旗、名前の旗の両方、入口の名前の NULL (「pEntrypoint pointer is invalid」)、厳しさと古い書き方の旗の両方、資源の重なりの旗、対象の名前。ソースはその後に読む。
- 入口の名前の番地が読めなくても、ソースに誤りがあれば、その誤りで終わる。誤りが無いときだけ access violation になる。
- 名前の無いソースは、誤りの文では `Shader@0x` とソースの番地の 8 桁。
- 効果の旗は、0x10 と 0x20 が揃うと、誤りの無いソースの翻訳が E_FAIL と「internal error: compilation aborted unexpectedly」で終わる (警告の文は前に残る)。下の 16 ビットの全ての組で、他の旗は何も変えない。
- D3DCompile2 の比べる相手の容器は、旗・入口の名前の番地・対象の名前の後、マクロ・ソース・取り込みの前に確かめる。壊れていれば「internal error: compilation aborted unexpectedly」だけを文にし、構造なら D3DERR_INVALIDCALL、検査和なら E_FAIL。32 バイトより短い大きさなら番地を読まず、他は全体の大きさ (24 バイト目) から読む。
- 書ける資源 (UAV) の無い正しい相手は、旗 1〜7 のどれでも容器を変えない (資源の番号が食い違っていても)。UAV のある相手は、旗 1 でソースに合わない時に、X3700・X3698・X4017・X4509 の誤りか内部の誤りになる。
- D3DCompile2 の、知らない旗 (7 の外)・旗の無い相手・相手の無い大きさは E_INVALIDARG。出力先は NULL になり、最後のエラーは変わらない。
- 値を入れていない成分を写す出力は、書いた成分だけを宣言し、X3578 の警告を return ごとに一つ書く。一つも書かない出力は宣言もしない。asint・asuint・asfloat を通しても同じで、他の計算に使えば X4000 の誤り。
- どの道でも書かない成分が SV_Position・SV_ClipDistance・SV_CullDistance・SV_Depth・SV_Coverage にあれば X4580 の誤り。SV_DepthGreaterEqual・SV_DepthLessEqual は誤りにならず、宣言が消える。
- どの要素にも値を入れていない並びは、番号が決まっていなくてもレジスタに置かない。写した出力は、命令が無いまま全ての成分を宣言し、X4000 の警告を書く。
- D3DCompileFromFile の名前は WideCharToMultiByte で ANSI になり、誤りの文に出る。NULL の名前は E_FAIL で、最後のエラーは ERROR_INVALID_PARAMETER。開けないファイルは Win32 のエラーの HRESULT で、出力先は元のまま。

## 逆アセンブル (guest/d3dasm.golden・d3dasmdcl.golden・d3dasmflags.golden・d3dasmhead.golden・d3dasmargs.golden)

- 確かめる順は、出力先 (先に NULL を書く。書けなければ例外)、旗と NULL の入れ物 (D3DERR_INVALIDCALL)、0 の大きさ (E_INVALIDARG)、入れ物の構造と検査和 (どちらも E_FAIL で、他の関数の D3DERR_INVALIDCALL と違う)、注釈の番地。
- 旗: 1 は色 (HTML)、4 は命令の番号、0x20 は位置、0x40 は見出し無し、0x80 は即値を 16 進。2 と 0x10 は文を変えない。8 と 0x100 からは断る。
- 5 バイト以上で、頭の語の上の半分が 0xFFFF・0xFFFE・0x4C50・0x4C56 なら、9 の代の本体として読む。
- 見出しは、D3DReflect の読める入れ物 (入力と出力の署名が両方あり、統計の大きさが正しい) にだけ付く。無ければ版と命令の行だけ。
- 注釈は、作り手の行の後ろにそのまま挟む (`//` も改行も足さない)。
- パッチの定数の署名は、区画があれば要素が 0 個でも書く。入力・出力より前。
- レジスタの番号が -1 の要素は、名前 (大文字と小文字は問わない) が SV_Depth・SV_Coverage・SV_StencilRef などなら oDepth・oMask・oStencilRef、決まった意味が 7 なら primID、他は special。名前が先。
- 構造体の前の空の行は、2 つ目からの構造体と、中括弧を開いた後の最初の変数の前。空の構造体なら、その次の変数の前に付く。
- 頭の語に続く修飾の語は 3 つまで。同じ種類が重なると、最後の値を重なった数だけ書く。
- インターフェイスのバッファの使わない変数は、位置と大きさが N/A で、初期値も書かない。
- 精度を守る印は、4 要素の全てなら `[precise]`、他は `[precise(xz)]`。
- 命令の数は統計の先頭の語を符号の付いた数で書き、数が 1 でも slots。
- 即値は、指数の両端 (0 と 0xFF) の値を整数か 16 進、他を小数 6 桁で書く。静かな非数は 1.#QNAN0、負の既定の非数は -1.#IND00。
- 決まらない入力: 本体の外を読む長さ・無い番号の命令。Windows は隣のメモリを読むか落ちる。倍精度の即値の字が 509 を越えると、後ろの引数の番号も壊れる。

## 部品 (guest/d3dparts.golden)

- 番号と区画: 0 入力 (ISG1 > ISGN)、1 出力 (OSG5 > OSG1 > OSGN)、2 入力と出力、3 パッチ (PSG1 > PCSG)、4 三つ全て、5 SDBG、6 Aon9、7 XNAP、8 XNAS、9 SPDB、10 PRIV、11 RTS0、12 ILDN、0x8000 SMID、0x8001 SDTL、0x8002 PERF、0x8003 CRPT。英大文字と数字の 4 文字の印を全て入れた入れ物で、他に部品になる印が無いことを確かめた。
- 0 から 4 と 11 は新しい入れ物、他は区画の中身のまま。版の新しい印は並びの前後によらず選ばれ、同じ印は最初のもの。2 と 4 は一つでも欠ければ E_FAIL。
- 引数の確かめ: 出力先の NULL と旗は入れ物より先、知らない番号は検査和より後 (どれも D3DERR_INVALIDCALL)。失敗すると出力先は元のまま。最後のエラーは変えない。

## asfloat と定数のビット
`guest/d3dcasfloat.c`。
- 値の全部が定数なら畳まれ、非正規化数と -0 は 0 になる (`asfloat(5u)`、`asfloat(uint2(p.x, 5)).yyyy`)。
- 定数でない成分と一緒の値は整数の定数のビットを保つ (`asfloat(uint4(p.x, 5, 6, 7))`)。
- 実行時の小数の計算を畳んでできた 0 (`p.x * 0`、`p.x - p.x`) は後の段で畳むので、読み直す所ではまだ定数でない。整数の計算 (`uint(p.x) * 0`) は定数。
- 両側が 0 か非正規化数の定数の選び (`c ? 5u : 6u`) を読み直すと 0。
- 小数のリテラルの非正規化数は 0。掛け算と割り算の定数の非正規化数は 0 として読む。
