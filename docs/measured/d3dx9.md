# D3DX 9 (d3dx9_35.dll・d3dx9_43.dll) の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。DLL は Windows に付かないので、CI は .github/actions/windows-machine で Microsoft の再頒布の書庫から、808 と同じ SHA-256 のものを置く。

## D3DXAssembleShader のピクセルシェーダー 1.0 (guest/asmps10.golden、体験版 e155)

- `ps.1.0` と `ps_1_0` は版 1.1 (0xFFFF0101) として組み立て、`warning X2015` を必ず知らせる。大文字の `PS.1.0` は版ではなく、版の無い文と同じ `error X2001` だけになる。
- 区切りは空白・タブ・改行。注釈は `;`・`//`・`/* */`。文の中の NUL の後は読まない。知らせの行番号は文の行で、文の終わりの検査は終わりの行を出す。
- 数の `f` は小数部の数字の後だけに付く。`1.f` の `f` は別の語で、文法の誤りになる。値は最も近い単精度 (非正規化数も残る)。
- `mov` の書き先は 0x800F0000 の形、読み元のそのままの選び方は 0xE4、`.a` は 0xFF。
- 文法の誤り (X2000) はそこで止まる。範囲の外の登録 (X2005) の後は、文の終わりの検査をしない。書いていない印の読み (X5036) は読み元ごとに続けて知らせる。
- 検査の誤りは D3DXERR_INVALIDDATA (0x88760B59)、文の終わりの検査 (r0 の書き忘れ X5090、計算が 8 を超える X5088) だけなら E_FAIL。
- 失敗すると、語の出力先に NULL を書く。知らせの ID3DXBuffer は、成功しても失敗しても作る。大きさは終わりの NUL を含む。どちらの出力先も NULL でよい。NULL の文は空の文と同じ。
- 最後のエラーは、プロセスで初めての呼び出しだけが (成功しても) 0 にする。

## ID3DXBuffer (guest/asmps10.golden)

- 作ったときの参照は 1。IUnknown と ID3DXBuffer の照会は同じポインタを返して参照を増やす。他の IID は E_NOINTERFACE で NULL を書く。
- 出力先か IID が NULL の照会は例外になる。順は ID3DBlob と同じ (d3dcompiler.md)。sake は ID3DBlob の一つの実装を使う。

## 計算の関数 (guest/dxmath.golden・guest/dxnear.golden)

- 関数ごとに SSE の単精度か x87 で計算する。x87 の途中の値は、呼んだスレッドの制御語の精度で丸める (Windows の既定は倍精度、Direct3D 9 の装置を作った後は単精度)。x87 を使うのは、射影・視点・軸の回転・四元数の回転の行列・点と法線の平面・色の調整・画面の座標と、角の sin と cos (FSINCOS)。
- 正規化・逆行列・座標の変換 (w で割る)・交点は、逆数か平方根の逆数の近似の命令 (RCPSS・RSQRTSS) を一回だけニュートン法で直す。近似の値は CPU の製造元ごとに違うので、答えの最後のビットも違う。guest/dxnear.c は同じ CPU の命令で規則を計算して照らす。関数ごとに 5,000 組 (精度の二つの設定で 10,000 回) を CI の Windows で照らし、全て一致した。guest/dxmath.c の関数は 1,200 組 (行列式は 1,900 組) で全て一致し、CPU の違う三台 (EPYC 7763・9V74・9V45) の答えは同じ。
- 二成分と三成分の正規化は、長さの二乗が 2^-46 より小さいと 0 にする。NaN は、三成分なら 0、二成分なら NaN のまま。四成分・四元数・三点の平面は境目を持たず、長さ 0 は NaN になる。
- 逆行列は Intel が公開した手順 (AP-928) の順。行列式が 0 か NaN なら NULL を返し、どの出力先にも書かない。行列式の出力先は NULL でよい。
- 行列の積は、0 行と 3 行が (a+b)+(c+d)、1 行と 2 行が ((a+b)+c)+d の順で足す。3 行だけは右の行列の値が掛け算の一つ目のオペランドになる。
- 二つの項が共に NaN のとき、残るのは命令の一つ目のオペランドの NaN。変換の関数は行列の番地が 16 の倍数かでオペランドの順が変わる。
- 配列の変換は、11 個以上なら先頭の (個数 / 4) × 4 個をまとめて計算し、((x+y)+z)+w の順で足す。掛け算の一つ目のオペランドは行列の値。残りは一つずつの関数と同じ。番地と幅にはよらない。
- YawPitchRoll の sin と cos は FSINCOS ではなく、半分の角を象限へ簡約した多項式。大きな角では値は意味を失うが、同じ手順の同じ値になる。
- FSINCOS の範囲の外 (2^63 以上) の角では、命令が値を積まない。cos の場所に元の角、sin の場所に空の登録の不定値が残り、積み重ねの頭が、範囲の外だった角の数だけ進む。
- 二次元の変換は、角が 0 なら回転の行列を掛けない。傾けない拡大の中心は (1 - 倍率) × 中心を平行移動に置く。
- D3DXVec3Unproject は、二つ以上の行列の積が逆にできなければ、積のまま変換する。行列が一つだけで逆にできなければ、初期化しない記憶の行列で変換するので、答えが決まらない (扱わない使い方)。
- 答えの場所を入力と重ねたとき、始まりが同じなら読み終えてから書いたのと同じ答えになる。ただし視点の行列の視点の位置・二次元の変換のベクトル・点と法線の平面の点・配列の変換の行列は、答えを書いた後で読み直すので答えが変わる (扱わない使い方)。転置を同じ場所に書くと、対角の値は読みも書きもせず、SNaN もそのまま残る。
- 配列の変換は、答えと入力を同じ場所に置いても、一つの構造体の別の欄に置いても、離した場所と同じ答えになる。
- 平面と直線の交点は、呼ぶ前から xmm5 と xmm6 の上の二つの欄に残っていた値にも 0 を足すので、そこに非正規化数か SNaN が在ると旗が立つ。直線が平行でも、始点から面までの距離の計算の旗が残る。
- 例外の旗は、答えに入らない成分の計算の分も MXCSR と x87 の状態語に残る。最後のエラーは変えない。

## 読み込みと export の名前 (guest/loaddx43.golden・loaddx43u.golden・loaddx35.golden・loaddx35u.golden・exportsd3dx.golden・exportsdx43.golden、2026-12-22、体験版 47d8)

- LoadLibraryA で初めて読み込むと、user32 をまだ読み込んでいないプロセス (kernel32 だけを import) では成功しても最後のエラーが ERROR_SXS_KEY_NOT_FOUND (14007) になる。user32 と gdi32 を import した実行ファイルでは変わらない。二つ目の版を読み込んでも変わらない (一つ目が user32 を読み込んでいる)。35 版と 43 版は同じ。
- GetProcAddress は大文字と小文字を区別し、無い名前は NULL と ERROR_PROC_NOT_FOUND。二度読み込んで一度放しても読み込んだまま。
- export は 35 版が 0x14E 個、43 版が 0x149 個で、全て名前を持つ。

## シェーダーのコードを読む関数 (guest/d3dxshader.golden)

- コードは版の語から終わりの語 (0x0000FFFF) まで。2.0 からの命令は後ろの語の数を持ち、1.x の命令は最上位のビットの立つ語が続く。1.x の def は値の四語を含めて後ろが五語
- D3DXGetShaderSize と D3DXGetShaderVersion は NULL が 0。版の語がシェーダーでなくても大きさと版を返す。長さがコードを越える注釈は、そのまま後ろの記憶を読む
- D3DXFindShaderComment は目印の後ろに一語より多くある初めの注釈を返し、命令の後の注釈も探す。目印だけの注釈は見つからない。版の上の半分は頂点・画素・テクスチャ (TX) を受ける。無ければ S_FALSE、NULL は INVALIDCALL、他の版は D3DXERR_INVALIDDATA で、どれも出力に 0 を書く
- 意味と標本の関数は版の上の半分が頂点か画素だけを受け、他は個数 0 で D3DXERR_INVALIDDATA。NULL のコードは、意味の関数は何も書かず INVALIDCALL、D3DXGetShaderSamplers は access violation
- 入力: 頂点シェーダーと 3.0 の画素シェーダーは入力の dcl の順。2.0 の画素シェーダーも dcl の順で、色は番号 0、テクスチャ座標はレジスターの番号。1.x の画素シェーダーは使ったレジスターから、テクスチャ座標、色の順にそれぞれ番号順
- 出力: 3.0 の頂点シェーダーは dcl の順。2.0 までの頂点シェーダーは書いたレジスターから、テクスチャ座標、色、位置・霧・点の大きさの順。2.0 からの画素シェーダーは書いた色の番号順の後に深度。1.x は色 0 の一つ
- D3DXGetShaderSamplers は定数の表 (CTAB) のサンプラーの定数を表の順に詰めて書き、個数は定数の数 (レジスターの数ではない)。名前の番地はコードの中を指す。頂点シェーダーは個数 0

## 行列のスタック (guest/d3dxstack.golden)

- D3DXCreateMatrixStack は旗 0 と 5 を受ける。出力先が NULL なら D3DERR_INVALIDCALL。
- 行列は 16 の境に並び、GetTop の番地は Push で 64 増え、Pop で 64 減る。今の段が容量 (始めは 16) に届く Push (16・32・64 回目) で別の場所へ移る。Pop では移らない。底の Pop は何もせず S_OK。
- 掛ける方法は D3DXMatrixMultiply と同じ計算で、`Local` の付かないものは 今の行列 × 掛ける行列、付くものはその逆。回転・拡大・平行移動の行列は同じ名前の関数の答えと同じ (x87 の精度が単精度でも倍精度でも)。
- QueryInterface は IUnknown と ID3DXMatrixStack に同じポインタを返し、他の IID には E_NOINTERFACE を返して出力先に何も書かない。
- LoadMatrix・MultMatrix・RotateAxis の引数が NULL なら access violation。

## 版の確認とシェーダーのプロファイル名 (guest/d3dxprofile.golden)

- D3DXCheckVersion は、Direct3D の版が 32 (最上位の旗は問わない) で D3DX の版が 35 のときだけ TRUE。
- プロファイル名は装置の GetDeviceCaps を一度呼んで決める。失敗の HRESULT と NULL の装置では NULL。
- 版の語は下の 16 ビットだけを見る (上の 0xFFFE・0xFFFF は問わない)。
- 頂点: 1.1 は vs_1_1、2.x は vs_2_0 (述語の能力があり、動的な深さ 24 以上、一時レジスタ 13 以上なら vs_2_a)、3.0 以上は vs_3_0。
- 画素: 1.1〜1.4 は同じ版の名前、3.0 以上は ps_3_0。2.x は、能力の旗の下 5 ビットが全て立ち一時レジスタが 22 以上なら ps_2_a、そうでなく 0x10 の旗があり 32 以上なら ps_2_b、他は ps_2_0。命令の数と流れの制御の深さは使わない。
- 2.0 の能力の欄は符号つきで比べる (全ビットが 1 の装置は vs_2_0・ps_2_0)。

## テクスチャの要件と作成 (guest/d3dxtexture.golden・d3dxformat.golden)

能力と受ける形式を好きに答える自作の装置と IDirect3D9 (guest/d3dxtexfake.h) を渡して測った。

- 断る: 装置か出力先が NULL、D3DUSAGE_WRITEONLY、置き場 4 以上は、装置に何も聞かずに D3DERR_INVALIDCALL。
- 聞く順: MANAGED は先に QueryInterface(IID_IDirect3DDevice9Ex) し、答える装置なら Release して D3DERR_INVALIDCALL。次に GetDirect3D・GetDeviceCaps・GetDisplayMode(0)・CheckDeviceFormat(D3DCAPS9 の AdapterOrdinal と DeviceType、表示の形式、使い方、D3DRTYPE_TEXTURE、形式) を表の順に呼び、IDirect3D9 を Release して、もう一度 GetDeviceCaps する。作るときは MANAGED なら QueryInterface をもう一度呼んで CreateTexture する。
- 頼んだ形式が使えると答えられたら、そこで聞くのを終える。使えなければ表の終わりまで聞き、形式ごとの決まった順で代わりを選ぶ。どれも使えなければ D3DERR_NOTAVAILABLE で、値は変えない (二度目の GetDeviceCaps もしない)。表に無い形式と D3DFMT_UNKNOWN は A8R8G8B8 から選ぶ。
- 置き場が SCRATCH のときは装置に何も聞かない。UNKNOWN だけを A8R8G8B8 にし、0 を 1 に、塊の形式を 4 の倍数にし、段を大きさから決める。
- 大きさ: 指定の無い辺 (D3DX_DEFAULT) は他の辺、両方なら 256。0 は 1。順に、装置の最大の辺、縦横の比、2 の冪 (NONPOW2CONDITIONAL で段を 1 と頼み塊の形式でなければそのまま)、正方形 (短い辺)、DXT の 4 の倍数。
- 段: MIPMAP の能力が無いか、NONPOW2CONDITIONAL の装置で 2 の冪でない辺があれば 1。そうでなければ、D3DUSAGE_AUTOGENMIPMAP は 1 と頼めば 1、他は 0。それ以外は 0 か全部より多い数が大きさから決まる全部。
- GetDirect3D が失敗すると形式は聞かずに頼んだままにし、GetDisplayMode の失敗は見ない。GetDeviceCaps の失敗も見ず、初期化していないスタックを D3DCAPS9 として使う (値は決まらないので照合しない。sake は 0 で埋めた D3DCAPS9 を使う)。

## キューブと立体テクスチャの要件と作成 (guest/d3dxcube.golden)

平面のテクスチャと同じ装置を渡して測った。聞く順、形式の選び方、断り方は平面と同じで、CheckDeviceFormat の種類は D3DRTYPE_CUBETEXTURE (5) と D3DRTYPE_VOLUMETEXTURE (4)。

- MANAGED で作るときは、GetDirect3D の前に QueryInterface を二度続けて呼び、装置に聞いた後は呼ばない (平面は聞く前と作る前に一度ずつ)。
- キューブ: 辺は D3DX_DEFAULT なら 256、0 は 1。幅は MaxTextureWidth、高さは MaxTextureHeight に合わせ、返す辺は高さ、段は大きい方から決める。縦横の比と SQUAREONLY は見ない。2 の冪は CUBEMAP_POW2。段の能力は MIPCUBEMAP。
- 立体: 幅と高さは平面と同じ指定の扱いで、奥行きは指定が無ければ 1。三辺とも MaxVolumeExtent に合わせる。2 の冪は VOLUMEMAP_POW2 (三辺)、DXT の 4 の倍数は幅と高さだけ。段の能力は MIPVOLUMEMAP。
- NONPOW2CONDITIONAL で段を 1 と頼んでも、辺を変えずに残すのは平面だけ。
- CUBEMAP と VOLUMEMAP の能力は無くても同じ答え。

## 画像の情報を読む関数 (guest/d3dximage.golden)

- データが NULL か大きさ 0 は D3DERR_INVALIDCALL。出力先が NULL なら中身を見ずに D3D_OK。読めない中身は D3DXERR_INVALIDDATA で出力先は書かない。
- 形式は名乗りで選ぶ。BMP・PNG・JPEG・DDS・PPM・PFM・HDR の順で、どれでもなければ見出しの無い BMP (DIB)、TGA の順。GIF と CMYK の JPEG は読まない。
- ファイルの版は、開けなければ出力先が NULL でも D3DXERR_INVALIDDATA で、最後のエラーは CreateFile のもの。空のファイルは D3DERR_INVALIDCALL で ERROR_INVALID_HANDLE。
- BMP: bfSize はファイルの長さ以下。画素の始まりの位置 (bfOffBits) は見ない。最後の行の詰め物を除く画素が全部要る (RLE は見ない)。色の欄は見出しが 52 バイト以上のときだけで、表に無い欄は A32B32G32R32F。
- PNG: 初めの IDAT の見出しまで読む。IHDR と PLTE の CRC が違えば失敗し、tRNS の CRC や長さが違えば無いものとする。幅と高さは 1,000,000 まで。
- JPEG: 一回の走査の順の JPEG は SOS の終わりの 3 バイト手前まであれば読める。段階的なものは終わりの印まで要る。途中で切ると d3dx が返ってこない長さがある (sake は D3DXERR_INVALIDDATA)。
- TGA: 見出し・識別の欄・色の表があればよく、画素は見ない。
- DDS: 全部の段と面の画素が要る。10 ビットの 2 形式の色の欄は逆に読む。深さの旗があれば立体、キューブは 6 面が揃うときだけ。
- PPM: 最大の値は 255 まで。P6 は、足りない画素のデータがちょうど画素の境目で終わると失敗し、画素の途中で終われば成功する。コメントの途中で切ると長さを越えて読むので照合しない。
- HDR: 幅が 8 から 32767 なら長さを詰めた行だけを受ける。

## 画素を面に読み込む (guest/d3dxload.golden)

`D3DXLoadSurfaceFromMemory` は面の GetDesc、LockRect (矩形を渡し、旗は D3DLOCK_NOSYSLOCK)、AddRef、UnlockRect、Release をこの順で呼ぶ。

- 面・画素・読む矩形が NULL なら何も呼ばず D3DERR_INVALIDCALL。書く矩形が裏返しか面の外なら GetDesc の後で D3DERR_INVALIDCALL。読む矩形の外は調べない。
- フィルタの番号が 1 から 5 の外なら D3DERR_INVALIDCALL。知らない形式の番号は E_FAIL。どちらもロックした後に返す。GetDesc の失敗は見ない。
- 形式も大きさも同じで色抜きが無ければ、フィルタによらずバイトを写す (X の桁も残る)。他は成分を 0 から 1 の単精度にして直し、無いアルファは 1、書く形式の X の桁は 0。
- 成分は `floor(値 * 最大 + 1/2)`。ディザは 1/2 の代わりに `(M[y%4][c%4] + 1/2) / 16` を足す (M = 15 7 13 5 / 9 1 11 3 / 12 4 14 6 / 10 2 8 0)。x と y は書く矩形の左上からで、c は偶数の行が x、奇数の行が x から書く矩形の幅を引いた値。
- 書く矩形が面の全体なら、矩形を渡されていても LockRect には NULL を渡す。
- 輝度は 0.2125 R + 0.7154 G + 0.0721 B。
- 色抜きは、読んだ画素を A8R8G8B8 にした値が同じなら透明な黒にする。
- NONE は左上から写し、足りない所は透明な黒。POINT は 16.16 の固定小数の刻みの切り捨ての番。
- LINEAR は書く画素の中心の元の位置の両隣を、単精度の `(2k+1)*s / (2d) - 1/2` の端数で混ぜる。端は MIRROR が無ければ反対の端につながる。TRIANGLE は書く画素が覆う範囲に、元の画素の中心を頂とする半幅 1 の三角が重なる面積。BOX はどの軸もちょうど半分 (か 1 から 1) のとき 2x2 の平均で、他は TRIANGLE。二次元は横の和を先に取り、縦に足す。
- D3DX_DEFAULT のフィルタは TRIANGLE | DITHER。

## ファイルからのテクスチャ (guest/d3dxtexfile.golden)

`D3DXCreateTextureFromFileInMemory{,Ex}` は次の順で呼ぶ。

- 装置が NULL なら何もせず D3DERR_INVALIDCALL。Ex でない版は、まず装置が Ex かを QueryInterface で聞き、Ex なら置き場を DEFAULT にする。
- データか出力先が NULL、大きさ 0 は D3DERR_INVALIDCALL、読めない中身は D3DXERR_INVALIDDATA。
- MANAGED は Ex の装置かを二度聞いてから、`D3DXCreateTexture` と同じ問い合わせをして CreateTexture を呼ぶ。
- 幅と高さの D3DX_DEFAULT は画像の辺を 2 の冪に切り上げる。D3DX_DEFAULT_NONPOW2 と D3DX_FROM_FILE は画像の辺。形式の D3DFMT_UNKNOWN は画像の形式で、24 bit の画像は X8R8G8B8。
- D3DXIMAGE_INFO は CreateTexture の前に書く。32 bit の BMP は、0 でないアルファが一つでもあれば A8R8G8B8、無ければ X8R8G8B8。
- 一番上の段は GetSurfaceLevel、GetDesc、LockRect (NULL)、AddRef、UnlockRect、Release、Release。DEFAULT の置き場は、同じ形の SYSTEMMEM のテクスチャを作って書き、UpdateTexture で送る。
- 下の段は、下の段のフィルタが 0 でなければ一つ上の段をロックして読み、D3DX_DEFAULT は BOX。0 なら画像から `filter` で読む。
- フィルタが 0 など扱えない値なら、ロックを返してテクスチャを Release し、D3DERR_INVALIDCALL。出力先は書かない。
- 大きさが同じ読み込みは、どのフィルタでも画素を一つずつ直す (ディザは残る)。
- ちょうど半分に縮める BOX は、成分の値を単精度で掛けて切り捨てる。

## ファイル名から読むテクスチャ (guest/d3dxtexpath.golden)

`D3DXCreateTextureFromFile{A,W}{,Ex}` はファイルを読み終えてからメモリの版と同じ順で呼ぶ。

- 装置が NULL ならファイルに触れず D3DERR_INVALIDCALL。Ex でない版はファイルを開く前に Ex の装置かを聞く。
- 名前が NULL は D3DERR_INVALIDCALL。開けないときは D3DXERR_INVALIDDATA で、最後のエラーは無いファイル 2、途中の無い名前と空の名前 3、ディレクトリ 5、共有できない 32。空のファイルは D3DERR_INVALIDCALL と 6。
- 出力先が NULL でも、先にファイルを開く。
- 能力から値を直すところまで進むと、`D3DXCheckTextureRequirements` と `D3DXCreate*Texture*` はどれも最後のエラーに 126 (ERROR_MOD_NOT_FOUND) を残す。読めない中身では変えない。

## PNG からのテクスチャ (guest/d3dxtexpng.golden)

- テクスチャの形式は `D3DXGetImageInfoFromFile*` の答える形式。灰色は L8、透明度のある灰色は A8L8、三色は X8R8G8B8 (アルファの桁は 0xFF)、透明色のある三色と四色は A8R8G8B8。
- パレットの出力先は、パレットの無い画像では 256 個すべて 0xFFFFFFFF。
- 色抜きの色があると、透明度の無い形式は透明度のある形式 (X8R8G8B8 は A8R8G8B8、L8 は A8L8) を頼む。
- gAMA があると `255 * (v / 255) ^ (1 / (γ * 2.2))` を四捨五入して色に掛ける。γ * 2.2 が 1 から 0.05 も離れなければ掛けない。sRGB の塊があれば掛けない。アルファは変えない。
- 行が足りない、途中で切れた、壊れた、検査の数の合わない画素の流れは D3DXERR_INVALIDDATA で、D3DXIMAGE_INFO もパレットも書かない。

## パレットの PNG からのテクスチャ (guest/d3dxtexpal.golden)

- 画像の情報の形式は D3DFMT_P8 (41)。装置が P8 を受ければ P8、受けなければ A8P8 (40)、それも受けなければ A8R8G8B8。
- パレットの出力先には PALETTEENTRY (赤・緑・青・透明度) が 256 個。透明度は tRNS の値で、無ければ 255。PLTE に無い番号は白。色抜きの色と同じ項目は 0 になる。
- P8 の面の画素は画像の索引のまま (色抜きでも変わらない)。深さ 4 の索引は 1 バイトずつに広げる。
- A8P8 の面の画素は、画素の色と同じ赤・緑・青を持つ最初の番号と、画素の透明度 (色抜きは 0)。PLTE に無い番号の画素は、最初の白の番号になる。
- A8R8G8B8 の面の画素は、索引をパレットで引いた色。
- gAMA の補正はパレットの色に掛かり、同じ表が二度掛かる (深さ 8 のパレットでない PNG は一度)。
- P8 と A8P8 の面へ大きさを変えて読むとき (下の段を含む) の番号の選び方は、移していない (`D3dx9Case::UnmeasuredPaletteChoice` で止まる)。

## 16 bit の PNG からのテクスチャ (guest/d3dxtexwide.golden)

- 画像の情報の形式は、灰色が L16 (81)、三色と四色が A16B16G16R16 (36)、透明度か透明色のある灰色が A8L8 (51)。A8L8 と答える灰色も、画素は 16 bit のまま変換する。
- テクスチャの形式は装置が受ける形式から選ぶ (L16 を受けなければ A2B10G10R10、次に A2R10G10B10。A16B16G16R16 を受けなければ A8R8G8B8)。色抜きのある L16 の画像は A16B16G16R16 を頼む。
- 低い深さの形式への変換は、8 bit の画像と同じく、D3DX_DEFAULT のフィルタのディザで切り捨てる。
- 色抜きは、色の 8 bit の値の 257 倍と 16 bit の画素がちょうど同じ所だけが抜ける。
- gAMA の補正は `floor(65535 * (v / 65535) ^ (1 / (γ * 2.2)) + 0.5)` で、一度だけ掛かり、透明度は変えない。
- ちょうど半分に縮める BOX は四つの画素を順に足す。16 bit の成分は倍精度で丸める。

## 残りの BMP と浅い PNG からのテクスチャ (guest/d3dxtexbmp.golden)

- 1・4・8 ビットの BMP は、画像の情報の形式が P8 で、パレットの PNG と同じ扱い (P8 を受けない装置では A8R8G8B8)。色の数の欄より後の番号は不透明の白。OS/2 の 12 バイトの見出しのパレットは一色 3 バイト。
- 16 ビットは、画素の語をそのまま使う。見出しが 40 バイトで非圧縮なら X1R5G5B5 (上の桁も残る)。V4・V5 の見出しは色の欄で R5G6B5・X1R5G5B5・A1R5G5B5・A4R4G4B4 になる。
- 32 ビットの V4 は色の欄で X8R8G8B8・A8R8G8B8・A8B8G8R8 になり、画素の語はそのまま。
- 40 バイトの見出しの BI_BITFIELDS は D3DXERR_INVALIDDATA で、D3DXIMAGE_INFO もパレットも書かない。
- 高さが負の BMP は、上の行から並ぶ。
- RLE8・RLE4 は下の行から並ぶ。流れが飛ばした画素の値は決まらない (実機では毎回違いうる) ので、全部の画素を書く流れだけを読み、他は `D3dx9Case::UnmeasuredImage` で止まる。
- 深さ 1・2 のパレットの PNG は、深さ 4・8 と同じ (索引を 1 バイトずつに広げる)。
- 深さ 1・2・4 の灰色の PNG は L8 で、段の値を 0 から 255 に広げる。透明色があれば A8L8 で、透明な画素も灰色の値は残る。

## JPEG からのテクスチャ (guest/d3dxtexjpeg.golden)

- 三色は X8R8G8B8 (X の桁は 0)、灰色は L8。色の間引き (4:4:4、4:2:2、4:2:0)、奇数の大きさ、段階的な物の画素は sake の読み手 (WIC に合わせた物) と一致する。
- 四色 (CMYK) と、走査の後の終わりの印まで届かない物は D3DXERR_INVALIDDATA で、情報も書かない。

## TGA からのテクスチャ (guest/d3dxtextga.golden)

- 24 bit は X8R8G8B8 (X の桁は 0)、32 bit は A8R8G8B8 (向きの欄の透明度の桁数に依らず 4 バイト目が透明度)、16・15 bit は A1R5G5B5・X1R5G5B5 でバイトのまま、灰色は L8。
- 行は向きの欄の通りに並べ直す。指定が無ければ下の行から、右から左の指定は左右を返す。
- 行を詰めた物は、行をまたぐ並びと、画素の足りない物が D3DXERR_INVALIDDATA。
- 索引の物は P8 (装置が受けなければ PNG のパレットと同じ)。パレットは色の表を始まりの番号から置き、他の番号は白。16 bit の表は上の桁が透明度で、5 bit の色は上の桁を繰り返して広げる。24 bit の表の透明度は 255。

## DDS からのテクスチャ (guest/d3dxtexdds.golden)

画素ごとに並ぶ (圧縮しない) 形式で測った。

- テクスチャの段はファイルの段をそのまま読み、無い段だけを一つ上の段から下の段のフィルタ (既定は BOX) で作る。
- 大きさを変えるときも段ごとにファイルのその段を読み、既定のフィルタで直す (5x3 は 8x4 になり、段 1 はファイルの段 1 の 2x1 から)。
- `D3DX_SKIP_DDS_MIP_LEVELS` は上の段を飛ばし、情報の大きさと段の数も飛ばした後の値になる。
- キューブは面 0、立体は一枚目を読む。画素が一バイトでも足りなければ D3DXERR_INVALIDDATA、余りは見ない。
- 同じ形式をちょうど半分に縮める BOX は成分ごとの整数の平均で半分を切り上げる (1555 の 8.5 は 9)。X8R8G8B8 の使わないバイトも平均する。

## DXT の DDS からのテクスチャ (guest/d3dxtexdxt.golden)

- 同じ形式の面へは、幅と高さが 4 の倍数の段は塊をそのまま写し、他の段 (6・3・2・1) は色にしてから塊にし直す。塊からはみ出る画素は段の中の 0・0・1 番目の列 (行) を写したもの。
- 展開は呼んだスレッドの x87 の精度で式を計算し、変数に置くたびに単精度へ丸める。端は c * (1/31)・c * (1/63)、どの形式でも c0 <= c1 なら 3 色、DXT2・4 は色に 1/a を掛けて 1 で止める (a が 0 なら 0)。
- 圧縮は呼んだスレッドの x87 の精度のまま、0 の方向へ丸める。色の誤差を配る重みの透明度は DXT1 の他では 1。
- DXT4・5 の 8 段のアルファの端を当てはめる表は、終わりの端の重みの最後が 1 でなく 8/7。2 値の塊では大きい方の端が値より大きくなる (100 と 160 で 176 と 99)。6 段の表は本来の値。2 値の塊 256 個で確かめた (d3dx9_35.dll の表を読み、実機の答えで合わせた)。

## リソースからのテクスチャと画像の情報 (guest/d3dxtexres.golden)

- D3DXCreateTextureFromResource{,Ex} と D3DXGetImageInfoFromResource は、RT_BITMAP を引き、無ければ RT_RCDATA を引く。中身はメモリの画像として読む。RT_BITMAP は見出し (BITMAPFILEHEADER) の無い DIB (D3DXIFF_DIB)。RT_RCDATA の DIB も読める。
- 引けなければ D3DXERR_INVALIDDATA で、最後のエラーは引いた順に FindResource が残すもの。RT_BITMAP に無く RT_RCDATA に在る資源でも、失敗するときは RT_BITMAP の 1814 が残る。
- 装置が NULL なら引かずに D3DERR_INVALIDCALL。出力先が NULL かは資源を引いた後に見る。
- 色の欄の無い 40 バイトの見出しの BI_BITFIELDS は D3DXERR_INVALIDDATA。
- 8 ビットの BMP と DIB の情報の形式は P8。パレットの予備のバイトは見ず、透明度は全て不透明。形式の指定が無いテクスチャは、段が一つなら P8、二つ以上なら X8R8G8B8。

## 画像から面に読み込む (guest/d3dxloadfile.golden)

`D3DXLoadSurfaceFromFile{InMemory,A,W}` と `D3DXLoadSurfaceFromResource{A,W}` は次の順に進む。

1. 面かデータが NULL か大きさ 0 は D3DERR_INVALIDCALL。ファイル名が NULL も同じ。
2. 画像を読めなければ D3DXERR_INVALIDDATA で、情報は書かず面も呼ばない (GIF を含む)。
3. 情報を書く。
4. 読む矩形が画像の外か裏返しなら D3DERR_INVALIDCALL。面は呼ばない。空の矩形は受け、書く矩形の全体が 0 になる。
5. `D3DXLoadSurfaceFromMemory` と同じく面を呼ぶ。

- ファイルは先に開いて読むので、無いファイルは面が NULL でも D3DXERR_INVALIDDATA (最後のエラー 2)、在るファイルで面が NULL なら D3DERR_INVALIDCALL。資源も先に引く。空のファイルは D3DERR_INVALIDCALL で最後のエラー 6。
- 面をロックできると、最後のエラーは 126 (ERROR_MOD_NOT_FOUND)。`D3DXLoadSurfaceFromMemory` も同じ。
- 透明度がどの画素も 0 の 32 bit の BMP は X8R8G8B8、透明度の桁がどの画素も 0 の 16 bit の TGA は X1R5G5B5 として読み、情報の形式もそうなる (画素を読まない `D3DXGetImageInfoFromFile*` の TGA は A1R5G5B5)。32 bit の TGA は A8R8G8B8 のまま。

## 立方体と立体のテクスチャをファイルから (guest/d3dxtexcube.golden)

- `D3DXCreateCubeTextureFromFileInMemory{,Ex}` に立方体でない画像を渡すと、情報を書いてから E_FAIL。装置は呼ばない。立体は平面の画像と立方体の DDS (面 0) から奥行き 1 で作れる。
- 立方体は六つの面を順に、面ごとにファイルの段を書く。全部の面を書いた後で、ファイルに無い下の段を面ごとに作る (GetType と GetLevelCount は一度だけ)。
- 立方体の面を画像から書くときは、面の端をつながず折り返す (平面のテクスチャはつなぐ)。下の段を作るときは平面と同じ。
- 立体の下の段は、上の段の GetDesc、LockBox、AddRef、下の段の GetDesc、LockBox、AddRef の順に呼ぶ (面の段より GetDesc が少ない)。
- 立体のフィルタは縦の外側、奥行き、横の順に和を取る。ちょうど半分の BOX は八つの画素を順に足して倍精度で丸める。
- 立体のディザは面の番号で列がずれる: 偶数の行は面の番号だけ右、奇数の行は幅と面の番号だけ左。
- ディザの無い LINEAR・TRIANGLE・半分でない BOX で立体の大きさを変えると、実機の丸めの順を決め切れないので止める (POINT・NONE・ディザ・半分の BOX は一致する)。
- ディザの無い TRIANGLE・半分でない BOX で立方体の面を縮めると、アルファの丸めが 1 ずれる場合があり順を決め切れないので止める。LINEAR・拡大・ディザは一致する。指定したフィルタでも面の端はつながず折り返す。
- ファイル名と資源の版 (`FromFile{,Ex}{A,W}` と `FromResource{,Ex}{A,W}`) は、平面の版と同じ開き方と失敗の答えで、その後はメモリの版と同じに作る (guest/d3dxcubepath.golden)。

## D3DXFillTexture (guest/d3dxfill.golden)

- 呼ぶ順: GetLevelCount、段 0 の GetLevelDesc を二度、段ごとに (段 1 からは GetLevelDesc、) GetSurfaceLevel、(前の面の UnlockRect と Release、) GetDesc、LockRect(NULL, D3DLOCK_NOSYSLOCK)、AddRef、左から右へ上の行から画素ごとに関数、Release。最後の段の後に UnlockRect と Release。
- 関数の位置は (番号 + 1/2) × (1 / 辺)、大きさは 1 / 辺 (どれも単精度)。
- 関数の色の置き場は段 0 の幅の一行分で列ごとに使い回し、前の行 (段の最初の行は前の段の最後の行) に書いた値が残る。最初の行はヒープの残りで決まらない。
- 色は成分ごとに 0 から 1 に止め (NaN は 1)、順序ディザで丸める。
- テクスチャか関数が NULL なら D3DERR_INVALIDCALL。面をロックできると最後のエラーは ERROR_MOD_NOT_FOUND。
- 測っていない: ロックできない面、上の 10 の他の形式。

## D3DXSaveSurfaceToFileInMemory と D3DXSaveTextureToFileInMemory (guest/d3dxsave.golden)

- 面: GetDesc、LockRect(矩形か全体なら NULL、D3DLOCK_READONLY | D3DLOCK_NOSYSLOCK)、AddRef、GetDesc、UnlockRect、Release。ファイルの形式が 8 より大きければ二度目の GetDesc を呼ばずに解いて D3DERR_INVALIDCALL。面の外の矩形はロックせずに D3DERR_INVALIDCALL。空の矩形は大きさ 0 のファイル。
- テクスチャ: GetType、GetLevelDesc(0)、(DDS は GetLevelCount、) 段ごとに GetSurfaceLevel、GetDesc、LockRect、AddRef。下の段から UnlockRect と Release、その後に段 0 から Release。BMP と TGA は段 0 だけ。
- BMP と DIB は同じファイル (BITMAPFILEHEADER も付く)。下の行から並び、終わりに 0 が二つ付いて大きさの欄もそれを含む。面の形式のまま置き、R5G6B5 は 52 バイトのヘッダと三つのマスク、A1R5G5B5・A4R4G4B4・A8・A8L8・A2B10G10R10 は 56 バイトと四つ。A8 は A8R3G3B2 の 16 ビット (色は 0)、L8 は灰色の 256 色のパレット、DXT は A8R8G8B8 に戻す。
- TGA は上の行から並び、ID は "Saved by D3DX"。アルファを持つ形式は 32 ビット、他は 24 ビットで、順序ディザで直す。
- DDS は面の形式の画素か塊をそのまま置く。アルファのマスクがあれば caps に DDSCAPS_ALPHA、段が二つ以上なら旗 0x20000 と段の数と caps 0x401008。
- 面をロックできると最後のエラーは ERROR_MOD_NOT_FOUND。出力先か面かテクスチャが NULL なら何も呼ばずに D3DERR_INVALIDCALL。
- 実機は JPG・PNG・PPM・HDR・PFM も作る (HDR は作った時刻を書く)。この五つは書き方を移していないので止まる。

## D3DXLoadSurfaceFromSurface (guest/d3dxsurf.golden)

- どちらかの面が NULL なら何も呼ばず D3DERR_INVALIDCALL。
- 書く面の GetDesc、読む面の GetDesc の順に聞く。
- 二つの矩形の大きさが同じで色抜きが無ければ、読む面の GetDevice を呼び、終わりに装置を Release する。
  - 両方が D3DPOOL_DEFAULT なら StretchRect (D3DTEXF_NONE)。形式が違っても同じ。面はロックしない。
  - 読む面が SYSTEMMEM で書く面が DEFAULT なら UpdateSurface。
  - どちらも、矩形が NULL でも面の全体の矩形を渡す。
- それ以外は、読む面の GetDesc をもう一度呼び、読む矩形を確かめてから LockRect (D3DLOCK_READONLY | D3DLOCK_NOSYSLOCK)、AddRef し、D3DXLoadSurfaceFromMemory と同じ順で書く面に書いて、UnlockRect と Release で解く。書く矩形が面の外なら、書く面はロックせずに読む面を解いて D3DERR_INVALIDCALL。
- 読む面が DEFAULT で書く面が SYSTEMMEM のときは、書いた後、読む面を解く前に GetDevice、TestCooperativeLevel、装置の Release が入る。
- 呼び出しの後の最後のエラーは、面を写すところまで進むと ERROR_MOD_NOT_FOUND。
- 次の組み合わせは測っていないので止まる: 読む面が DEFAULT で書く面が MANAGED か SCRATCH、読む面が DEFAULT で書く面が DEFAULT でなく大きさか色抜きがあるもの、読む面が SCRATCH で書く面が DEFAULT、SYSTEMMEM から DEFAULT への形式の違う写し。

## D3DXCreateBuffer (guest/d3dxsurf.golden)

- 大きさ 0 でも中身の番地が NULL でないバッファを作り S_OK。
- 出力先が NULL なら D3DERR_INVALIDCALL。
- 取れない大きさ (0x7FFFFFF0) は E_OUTOFMEMORY で、出力先は変えず、最後のエラーは ERROR_NOT_ENOUGH_MEMORY。

## D3DXGetShaderConstantTable と ID3DXConstantTable の問い合わせ (guest/d3dxconst.golden)

- 表は本体の CTAB の写し。GetBufferPointer は写しの番地で、説明の名前や既定値の番地も写しの中を指す。呼ぶたびに新しいハンドルを作る。
- code が NULL は D3DERR_INVALIDCALL。CTAB が無い、ヘッダーが 28 バイトより短い、表の外を指すのは D3DXERR_INVALIDDATA。版が合わないものは S_OK で表は NULL。
- ハンドルでない値は名前として読む。表の一番上は名前順とみなして二分探索し、並んでいない表では引けないことがある。
- 名前は `.名前` と `[番号]` をたどる。番号は前後の空白を読み飛ばし、32 ビットで回る (`weights[4294967297]` は 1)。`[` の前の空白は読み飛ばす。それ以外の所の空白は測っていないので止める。
- GetConstantDesc は Count に 1 を書く (入力の Count が 0 でも)。NULL や無いハンドルは D3DERR_INVALIDCALL で Count を書かない。
- 要素 1 つのレジスタ数は、bool の組が行×列、int と float の組が行優先の行列なら行数、列優先なら列数、ほかは 1。

## ID3DXConstantTable の値を書く方法 (guest/d3dxset.golden)

- 値を定数の型に直してから、レジスタの組の型に直す。小数から整数へは 0 の方向へ丸め、収まらない値と NaN は 0x80000000。bool へは 0 でなければ 1 (-0.0 は 0)。
- 値の型と定数の型が同じとき、bool のレジスタと、列が 4 つで列が先でない形は、語を直さずに写す。行列の定数への SetVector と SetMatrix の系、番地の並び、転置は直す。
- 要素がそろった分だけ書き、レジスタの数は定数の数で切る。要素が足りなくても装置は 0 個で呼ぶ (構造体は呼ばない)。
- ベクトルの値はベクトルの定数では要素 1 つ、行列の定数では 1 行。行列の値は行列の定数では要素 1 つ、ベクトルの定数では 4 行。スカラーの定数は詰めて読む。
- int のレジスタに置く int のスカラーは、3 つ目の欄 (繰り返しの刻み) が 1。
- 構造体は欄ごとに装置を呼ぶ。構造体の配列を丸ごと書くと、どの要素も配列そのものの欄のレジスタに書く。
- 値を直さずに写せる形は、渡された番地をそのまま装置へ渡す (NULL でも装置を呼び、装置の中で落ちる)。
- 装置が失敗を返せばそこで止めてその値を返し、ほかは S_OK。サンプラーは E_NOTIMPL、NULL や無いハンドルは D3DERR_INVALIDCALL。
- SetDefaults は既定値のある定数を表の順に、写しの中の語をそのまま書く。
- 構造体への番地の並びと転置は、書かれる値が渡した値の並びだけで決まらないので、止める。

## ID3DXSprite (guest/d3dxsprite.golden)

- 装置には仮想関数を通して呼ぶ。`D3DXCreateSprite` は AddRef、GetDirect3D、CreateVertexDeclaration、GetDeviceCaps、GetCreationParameters の後、描く先の形式を聞いて (GetRenderTarget、GetDesc、GetDisplayMode、CheckDeviceFormat) 面を Release する。CheckDeviceFormat の装置の種類は D3DCAPS9 の DeviceType。
- `Begin` は、頂点の番号のバッファと頂点のバッファの無い方だけを作る。頂点のバッファを作るときに状態ブロックを六つ記録する。作れなければその HRESULT を返し、Begin していないままになる。
- 状態ブロックは装置の状態、透過の状態、変換の行列の三組。`Begin` は使う組を Capture して Apply し、`End` は覚えた方を Apply する。
- 画面の座標では GetViewport の後、(x + 0.5, y + 0.5) からの射影を置く。m43 は正の 0。
- `Draw` は、前と違うテクスチャなら GetLevelDesc で大きさを聞き、AddRef する。テクスチャの座標は、単精度にした辺の逆数を掛ける (辺で割るのとは、2 の冪でない辺で最後のビットが違う)。
- 頂点は左上、左下、右上、右下の順。四角形は 4096 個まで入るバッファに続けて書き、先頭に戻るときは D3DLOCK_DISCARD、他は NOOVERWRITE。Lock はバッファの先頭から。
- 並べ替えは深さが先で、テクスチャは番地の大きい順。OBJECTSPACE の深さの向きは SetWorldView の手系による。
- ビルボードは中心を行列で移し、行の長さで伸ばした軸に平行な四角形を置く。SetTransform も SetWorldView も呼ぶ前は長さが 0。
- 行列の掛かる頂点の位置は、w の逆数の近似の命令が CPU の製造元で違うので、最後の数ビットが実機どうしでも違う。ゲストは行列を使う場面の位置を下 4 ビットで丸めて記録する。
- 知らない IID の `QueryInterface` は E_NOINTERFACE で、出力先に NULL を書く。

## ID3DXFont の作成と問い合わせ (guest/d3dxfont.golden)

- `D3DXCreateFont*` は装置を AddRef し、IDirect3DDevice9Ex を QueryInterface で聞き、テクスチャの要件を D3DXCheckTextureRequirements (MANAGED、A8R8G8B8) と同じ呼び出しで二度確かめる。
- DEFAULT_QUALITY (0) は ANTIALIASED_QUALITY (4) にして覚える。ほかの値はそのまま。名前は最初の 0 の前の 31 文字までで、後ろは 0。
- `GetDC` の DC はマッピングモードが MM_TEXT で、記述の LOGFONT を選んでいる。`GetTextMetrics*` はその DC の値で 1 を返す。
- 装置か出力先か記述が NULL なら D3DERR_INVALIDCALL。`GetDevice`・`GetDesc*` の出力先が NULL でも同じ。
- 描くまでは装置の上に何も持たないので、`OnLostDevice`・`OnResetDevice` は S_OK を返すだけ。最後の `Release` が装置を Release する。
- 知らない IID の `QueryInterface` は E_NOINTERFACE で、出力先に NULL を書く。
- 9Ex の装置と、名前が空か無いフォントの `GetTextMetrics*` は測っていないので止める。

## ID3DXFont の字のテクスチャ (guest/d3dxglyph.golden、guest/d3dxpreload.golden)

- テクスチャは 256×256 の A8R8G8B8、MANAGED。作るたびに全面を 0x00FFFFFF で埋め、字ごとに LockRect して書く。画素は濃さを A に持つ白。
- 升の一辺は tmHeight 以上の 2 の冪で、番号順に Z の形で詰める。空白のように黒い箱の無い字は升を使わないが、LockRect はする。満ちたら次のテクスチャを作る。
- 黒い箱は原点より左と升の下からはみ出す分を切り、周りに 1 画素の縁を足す。`GetGlyphData` の位置は (max(原点x,0)-1, max(ascent-原点y-1,0))。
- ビットマップを持つ大きさの MS Gothic は二値、ほかは GDI の灰色の文字の濃さ。ビットマップの無い字番号 0 も二値。
- `GetGlyphData` は読み込んでいなければ読み込み、出力先が NULL の値は書かない。テクスチャの出力先があるときだけ AddRef する。
- `PreloadCharacters` は最初が最後より大きいと何もせず S_OK。`PreloadText*` は文字列が NULL なら D3DERR_INVALIDCALL、長さが 0 なら S_OK、負なら 0 まで。
- `PreloadGlyphs` は、静的に読むと GetGlyphOutline が失敗した字の番号だけを配列に書き、成功した字の分は初期化していない作業領域を読み込む。実行ごとに変わるので、sake は何も読み込まずに S_OK を返す。
- 0xFFFF を超える字の番号の読み込みは測っていないので止める。

## ID3DXFont の DrawText (guest/d3dxdraw.golden)

- 受け付ける旗は DT_CENTER・RIGHT・VCENTER・BOTTOM・WORDBREAK・SINGLELINE・EXPANDTABS・NOCLIP・CALCRECT・RTLREADING だけで、ほかがあれば 0 を返す (`&` はそのまま描く)。文字列が NULL で長さが 0 でないときも 0。矩形が NULL なら原点に置き、文字の高さを返す。
- 文字列は Uniscribe の区切りの中を語の始まりで分ける。復帰は字を持たず次の字の送り幅を無くす (字は描くので重なる)。改行とタブは空白の字の番号で幅が無い。行の終わりからは、末尾の改行と復帰の並びを一つにつき一字ずつ除く (`"AB\r\nCD"` の 1 行目は B が消える)。字より多く除く文字列は本物が例外で落ちる。
- 折り返し (WORDBREAK) は語の単位、語が行より長ければ字の単位。EXPANDTABS のタブは tmAveCharWidth の 8 倍。末尾の空白の幅は 0。
- DT_VCENTER と DT_BOTTOM は DT_SINGLELINE が無くても効き、戻り値は (行の上端 - 矩形の上) + 高さの合計。DT_CALCRECT は矩形を書き戻すだけで描かない。
- NOCLIP でなければ、矩形の上より上の行を飛ばし、下端以降を描かず、字を矩形で切る。切るとテクスチャの範囲と中心が縮み、位置は変わらない。
- 中心は箱の半分、位置は左上に中心を足した値。
- スプライトが NULL なら、フォントが自分のスプライトを一度だけ作り、Begin(D3DXSPRITE_ALPHABLEND)、Draw、End をする。OnLostDevice・OnResetDevice・解放はそのスプライトにも伝わる。
- 詰め幅 (GPOS) は語の並びごとに ScriptPlace と同じ数を送り幅に足す。
- 黒い箱が送り幅をはみ出す字 (GetCharABCWidths の A か C が負) を含む語の並びは、並びの全体を一枚の絵に描いて字ごとに切り出し、字の番号のテクスチャと別のテクスチャに、並びごとに覚える (guest/d3dxjoin.golden)。含まない並びは字の番号のテクスチャのまま。
  - 字ごとの升は、ペンの位置から字の詰め幅の無い送り幅の分の列。隣の字のはみ出した画素は隣の升に入る。
  - 箱は升の列の中の画素の範囲に 1 画素の縁を付けたもの。上は絵の上で切り、左は絵の外に出たまま (描くときの矩形が切る)。
  - テクスチャの升目の中の横は (升目の一辺 - 送り幅) / 2 + 箱の左 - ペン、縦は字の番号のテクスチャと同じ。画素の無い字は升目を使わない。
  - 置く位置はペン + (箱の左 - ペン)。字を足し合わせた濃さは 255 で止める。

## コンパイル済みの効果 (D3DXCreateEffect と ID3DXEffect の問い合わせ)

guest/d3dxfx.c (中身は実機の ID3DXEffectCompiler で作った 2 進の形) で測った。sake は [`sake_d3dx9_core::effect`] で同じにする。

- 作るときの装置の呼び出しは、AddRef、ファイルのリソースの順にシェーダーを作る (この中身では画素が先)、作った順に GetFunction (大きさ) → GetDevice → GetFunction → 装置の Release。忘れるときはシェーダーを作った順に Release して、装置を Release する。
- GetDesc の作り手は "D3DX Effect Compiler"、functions は 0。空の名前と意味の名前は NULL。
- D3DXPARAMETER_DESC: 構造体は rows 0、members は欄の数、bytes は欄の和。文字列は bytes 4、テクスチャは 4、サンプラーは 0。注釈の旗は 4。
- ハンドルは引数・要素・欄・注釈・テクニック・パスごとに一つで、名前で引いても同じ。
- 名前は大文字と小文字を区別する。`a.b`、`a[1]`、`a@注釈` で引ける。無い名前は 0。
- ハンドルの代わりの文字列も引ける。どの名前でもない文字列は、GetParameterDesc と GetTechniqueDesc が D3DERR_INVALIDCALL、要素・欄・名前の引き方が 0。
- GetParameter と GetParameterElement の終わりの先、配列でない引数の要素、GetTechnique・GetPass・GetAnnotation の終わりの先は 0。
- D3DXPASS_DESC の pVertexShaderFunction と pPixelShaderFunction は、シェーダーの版の語で始まる中身を指す。

## ID3DXEffect の値の読み書き

guest/d3dxfxset.c で測った。sake は `sake_d3dx9_core::effect::values` と `effect::operation::values` で同じにする。

- 値は引数の型の語で、行、列の順に持つ。SetValue と GetValue はそのまま写し (BOOL の語は 0 か 1)、バイト数が足りなければ D3DERR_INVALIDCALL。
- 型の違う書き方は変換する。単精度から整数はゼロへの切り捨てで、収まらなければ 0x80000000。BOOL は 0 でなければ 1。
- SetBool、SetFloat、GetBool、GetFloat は配列でない 1 行 1 列だけ。SetInt と GetInt は、それに加えて単精度の 3 個か 4 個のベクトルを D3DCOLOR として扱う。
- 整数一つの SetVector と GetVector は D3DCOLOR にまとめ、分ける。
- *Array の数は語の数。行列は列を先に数え、呼び出し側の配列の中の場所は行、列の順の番号。多い分は使わない。
- *VectorArray と *MatrixArray は配列だけで、要素より多い数は D3DERR_INVALIDCALL。
- GetMatrix は行列だけ。GetMatrixTranspose は一つの数とベクトルも、入れ替えずに 1 行目に返す。
- SetString は中身の写しを持つ。SetTexture は新しい物を AddRef してから前の物を Release し、同じ物なら何も呼ばない。GetTexture と GetValue は AddRef する。効果を忘れるときは、シェーダーを Release した後に、持っているテクスチャを Release する。
- GetXxxArray (ベクトルと行列も) の数が 0 なら、ハンドルが指すものを見ずに成功する (Set の方は見る)。
- SetTechnique は NULL と無い名前が D3DERR_INVALIDCALL。


## ID3DXEffect の状態の適用 (guest/d3dxfxapply.golden)

状態を保存しない Begin (D3DXFX_DONOTSAVESTATE) の後の呼び出し。

- 状態の操作の番号は状態の名前ごとで、0 から 102 が SetRenderState (CCW_StencilFail は D3DRS_STENCILFAIL に、BlendOpAlpha は D3DRS_BLENDOP に渡る)、103 から 120 が段の状態、121 が SetNPatchMode、122 が SetFVF、123 から 126 が射影・視点・世界・テクスチャの行列、127 から 131 が材質、132 から 145 がライト、146 と 147 がシェーダー、148 から 163 が定数、164 がテクスチャ、165 から 177 がサンプラーの状態、178 がサンプラー。
- 値は引数の型から状態の型へ変える (単精度の状態は PointSize、Fog の始まりと終わりと濃さ、深度の偏り、分割の水準、段の BumpEnv、MipMapLodBias など)。BOOL の状態は 0 か 1 にしない。
- BeginPass は状態の宣言の順に呼ぶ。サンプラーの状態は、サンプラーの中の状態の順に展開する。材質と一つのライトは欄を貯めて、そのパスで最後に書く欄の位置で一度だけ渡す。欄は Begin から次の Begin まで残る。
- CommitChanges は、書いた順の引数ごとに、その引数を使う状態だけを宣言の逆の順に渡す。同じ値を書いても渡し直す。パスの外では何もしない。
- 定数の状態: ConstantF は値の語を 4 語ずつ、Constant1 から Constant4 は値の一列を一本にしてその本数、Constant は一本。
- 列が先の行列を入力にする式の結果は列の順なので、行列の状態では行の順に並べ直す。
- End はパスの中でも成功し、パスは残るので次の EndPass は成功する。始める前の End と CommitChanges は S_OK、EndPass と BeginPass は D3DERR_INVALIDCALL。
- 効果がテクスチャを手放す順は、引数の逆の順。

### シェーダーを持つパス (guest/d3dxfxconst.golden)

- パスのシェーダーの状態の位置で、SetVertexShader (か SetPixelShader)、float の定数、int4 の定数、BOOL の定数、サンプラー (レジスタの順) を渡す。
- float の定数: 前処理の出力と CTAB の定数を合わせたレジスタが切れ目なければ一度で渡す。切れていれば前処理の出力を先に一度で渡し、定数は定数どうしが切れ目なければ一度で、切れていれば一つずつ渡す。
- int4 と BOOL の定数: 切れ目なければ一度で、切れていれば一つずつ。int の値は (値, 0, 1, 0)、配列は要素ごと。
- サンプラーは頂点シェーダーでは 257 段目から。状態はサンプラーの中の順で、配列は要素ごと。
- CommitChanges は、書いた引数ごとに、描画の状態の次に頂点、画素のシェーダーの順で送り直す。前処理が使う引数なら出力をまるごと、定数の引数ならその定数だけ、テクスチャならそれを置くサンプラーの段だけ。
- SetTexture に同じテクスチャを渡すと、書いたことにならず送り直さない。
- 前処理の命令 0x202 は、左が右より小さければ 1、そうでなければ 0。
- BOOL のベクトルは、実機が値の外の初期化していない語を渡すので扱わない。

### 状態を保存する Begin (guest/d3dxfxflags.golden、guest/d3dxfxscope.golden、guest/d3dxfxsave.golden)

- Begin は状態のブロックを頂点シェーダー、頂点のサンプラー、画素シェーダー、画素のサンプラーの順に無ければ記録して作り、頂点、画素、頂点のサンプラー、画素のサンプラーの順に Capture し、残りのブロックを作って Capture する。End は残り、画素のサンプラー、頂点のサンプラー、画素、頂点の順に Apply する。
- ブロックは効果が持ち続ける。装置の参照は 5 増える。OnLostDevice で返し、次の Begin で作り直す。
- DONOTSAVESTATE はブロックを作らない。DONOTSAVESHADERSTATE はシェーダーの二つを作らない。DONOTSAVESAMPLERSTATE はサンプラーの二つを作るが Capture も Apply もしない。後の Begin がフラグを変えると、無いブロックを作る。
- 残りのブロックはテクニックの全てのパスの描画の状態、段の状態、テクスチャ、変換、材質、ライト、FVF、NPatch と、シェーダーのサンプラーのテクスチャ。効果に無い状態は戻さない。
- サンプラーの状態かテクスチャの状態が段 s を書くと、0 段目から s 段目の全ての状態とテクスチャを覚える。シェーダーのサンプラーの段は BeginPass で使ったときに加わる。
- 定数は、状態が書く置き場を 0 番から書いた所まで覚える。シェーダーが書く定数は BeginPass で範囲が広がったときに加わり、そのとき組を作り直して、古い範囲は Begin の時の値を、広がった範囲は今の値を覚える。float の置き場は作り直さない間は c0 だけのシェーダーを覚えない。

## ID3DXEffect の ValidateTechnique・FindNextValidTechnique・IsParameterUsed (guest/d3dxfxvalid.golden)

呼び出しを書く手で作った装置で測った。状態ブロックの記録の中の呼び出しとブロックの方法は書かない (ブロックの扱いは状態を保存する Begin と End の節)。

ValidateTechnique は次の順に装置を呼ぶ。

1. 頂点シェーダーと画素シェーダーを外し、位置 (3 要素) と 8 組の 4 要素のテクスチャ座標の宣言を置く。前の値は状態ブロックに覚える。宣言は初めに一度だけ作り、効果を手放すまで持つ。
2. 状態を保存する Begin (旗 0)、パスごとに BeginPass の呼び出しと ValidateDevice、End を通して、1 の値を戻す。

BeginPass の呼び出しは、確かめない時と次の点が違う。

- 頂点シェーダーを置く前に、シェーダーの入力の宣言 (`dcl`) を命令の順に並べた頂点の宣言を作って置き、すぐ手放す。要素は全て 3 要素で、書く先の欄の絞り込みは見ない。
- パスの頂点シェーダーが NULL なら、1 の宣言を置き直す。
- テクスチャを置くたびに、直前に GetDeviceCaps を呼ぶ。
- 定数は前処理の出力を先に渡す。残りは c0 から切れ目なく並ぶときだけ一度で、他は定数ごとに渡す。
- サンプラーの配列は初めの要素だけを置く。

戻り値:

- 状態を渡す呼び出しが失敗すると、そのパスの残りの呼び出しは続け、ValidateDevice と後のパスは呼ばずに、最初の失敗の値を返す。ValidateDevice の失敗もその値を返す。正の値は成功。
- パスの無いテクニックは S_OK。NULL は今のテクニック。Begin と End の間と、どの名前でもない文字列は D3DERR_INVALIDCALL。今のテクニックは変わらない。
- FindNextValidTechnique は、渡したテクニックの次から順に確かめ、初めに成功したもののハンドルを書いて S_OK を返す。無ければ NULL を書いて S_FALSE。NULL は初めから。
- IsParameterUsed は、テクニックのパスの状態の値、式の入力、シェーダーの定数と前処理の入力、サンプラーの状態が指す、一番上の引数だけが TRUE。欄と要素は使われていても FALSE。NULL のテクニックは今のテクニック。

## ID3DXEffect の残りの方法 (guest/d3dxfxmore.golden、d3dx9_35)

- QueryInterface は IUnknown と {F6CEB4B3-4E4C-40DD-B883-8D8DE5EA0CD5} だけに答えて参照を足す。他の IID では E_NOINTERFACE で、出力先に何も書かない。
- GetPool は NULL を書いて S_OK。出力先が NULL なら D3DERR_INVALIDCALL。
- コンパイル済みの効果は関数を持たない。GetFunction と GetFunctionByName は NULL、GetFunctionDesc は E_FAIL で何も書かない。
- GetPixelShader と GetVertexShader は、型の合うシェーダー一つの引数にだけ答え、AddRef したシェーダー (NULL の引数は NULL) を返す。配列、他の型、テクニックやパスのハンドル、出力先が NULL は D3DERR_INVALIDCALL。
- 装置に作らせる順はファイルのオブジェクトの並びの順、その後にリソースのシェーダー。読み戻しと Release の順は、シェーダーの引数の順、その後に残り。
- パスの状態は `psa[0]` のように配列の要素を指すシェーダーの引数を持てる。IsParameterUsed は、シェーダーの引数を指す状態の引数も使うと答える。
- SetArrayRange は、始まりと終わりがどちらも要素の数以下なら S_OK (配列でなければ要素は 0)。送る定数は変わらない。テクニックのハンドルを渡すと実機は落ちる。
- SetRawValue の並びは定数レジスタと同じ。スカラーとベクトルは 16 バイト、行列は 64 バイトで列ごとに 16 バイト (row_major も同じ)、配列と構造体は中身を順に並べる。並びの外と空きは捨てる。真偽値は非 0 が 1。書かなくても CommitChanges が引数を送り直す。
- オブジェクトの引数への SetRawValue は S_OK だが、その後の GetString や GetTexture で実機は落ちる。sake はその引数を使う呼び出しを止める。

## ID3DXEffect のパラメーターブロック (guest/d3dxfxblock.golden)

- BeginParameterBlock は記録中と、Begin と End の間では D3DERR_INVALIDCALL。記録中でない EndParameterBlock は NULL。
- 記録中の Set 系と SetValue、SetString、SetTexture、SetRawValue は S_OK を返して値を変えない。SetTechnique はすぐ変わり、記録されない。
  引数が違う呼び出しは失敗し、記録されない。
- 記録するのは書いた語だけ (配列の一部を書けば、その一部)。中身は記録の時に写す。
- SetTexture は記録の時に AddRef し、DeleteParameterBlock で Release する。同じものを置く適用は何もしない。
- ID3DXEffect::Begin は記録をやめる。やめた記録の参照は次の BeginParameterBlock で返す。
- 何も記録していないブロックと NULL と名前の ApplyParameterBlock は D3DERR_INVALIDCALL。記録中の適用は、中身を記録する。
- 記録した SetRawValue は、位置と長さを入れ替えて呼び直される (位置 8、長さ 32 で記録すると、位置 32 に 8 バイトを書く)。
  写すのは長さの分だけで、その先は実機ではヒープの中身になる。sake は 0 を書く。
- Release はブロックと記録の持つ参照、状態のブロック、シェーダー、引数の持つテクスチャの順に返す。
- 消したブロックのハンドルは、実機では解放した場所を読み、他のブロックの中身になることがある。番地もヒープしだいで使い回される。
  sake は消したハンドルに D3DERR_INVALIDCALL を返し、ハンドルを使い回さない。消していないブロックの中身は変わらない。

## ID3DXEffect の状態マネージャー (d3dxfxmanager.golden)

- SetStateManager は新しいマネージャーを AddRef してから前のものを Release する (同じ番地でも)。GetStateManager は AddRef して返し、
  初めは NULL (S_OK)。出力先が NULL なら D3DERR_INVALIDCALL。
- マネージャーがあると、BeginPass と CommitChanges の状態と定数は装置でなくマネージャーに渡る。状態のブロックの記録と
  ValidateTechnique は装置を使う。パスの途中で替えると、次の呼び出しから新しいものに渡る。
- マネージャーの呼び出しが失敗しても残りは呼ぶ。BeginPass は初めの失敗の値を返し、パスは始まらない (EndPass は
  D3DERR_INVALIDCALL)。S_FALSE は S_OK。CommitChanges は失敗を返さない。

## ID3DXEffect の状態のブロックの作成と解放の順 (d3dxfxmanager.golden)

- 残りの組を記録する Begin は、全てのパスの書く所が初めのブロックより広い組を、残りの組を記録している中で作り直す。
  記録の中の BeginStateBlock が失敗する装置 (本物の装置) では作り直さず、BeginPass で広げる (d3dxfxgrow.golden)。
- 定数を書くブロックの順は、実数、真偽、整数。
- 効果を忘れる時は、状態のブロックを残り、頂点、頂点のサンプラー、画素、画素のサンプラーの順で返し、シェーダー、テクスチャ、
  頂点の宣言、テクニックを確かめる前のブロック、状態マネージャー、装置の順で Release する。OnLostDevice は確かめる前の
  ブロックを初めに返す。

## ID3DXEffect の OnLostDevice (guest/d3dxfxlost.golden)

- 状態のブロックを返してから、テクスチャを持っている場所を順に調べる。場所は引数 (番号順、同じテクスチャでも場所ごと)、
  パラメーターブロックの記録 (ブロックの並びの順、記録の順)、終えていない、かやめた記録。
- 場所ごとに GetLevelDesc(0) だけを聞く。成功して Pool が D3DPOOL_DEFAULT なら Release してその場所を NULL にする。種類 (GetType) は
  聞かない。GetLevelDesc が失敗したものと他のプールは持ち続ける。
- 引数を NULL にしても書いたことにならず、パスの途中の CommitChanges は何も送らない。NULL になった記録は残り、適用は NULL を置く。
- Begin の中で OnLostDevice を呼ぶと、End はブロックを戻さない。次の BeginPass は頂点、頂点のサンプラー、画素、画素のサンプラーの
  ブロックを作り直し、残りのブロックは次の Begin で作る。
- DeleteParameterBlock は、消した場所に末尾のブロックを移す。手放す順と調べる順はこの並びになる。

## ID3DXEffect::CloneEffect (guest/d3dxfxclone.golden)

- 装置か書き先が NULL なら D3DERR_INVALIDCALL。D3DXFX_NOT_CLONEABLE で作った効果は E_FAIL。どちらも書き先は変えない。
- 同じ装置では装置を AddRef し、シェーダーを作り直さずにパスが指す順 (テクニック、パス、頂点、ピクセル) で AddRef して、
  それぞれ GetFunction で大きさを聞き、GetDevice、GetFunction、装置の Release を行う。続けてテクスチャを引数の順に AddRef し、
  シェーダー一つの引数ごとに AddRef と Release を行う。
- 別の装置では D3DXCreateEffect と同じ順にシェーダーを作り、元のシェーダーを一つ読み戻すごとに作り直す。シェーダー一つの引数は
  もう一度作り直す。
- 値は、引数を定数のレジスターに並べた形 (数とベクトルは一つ 4 語、行列は列ごとに 4 語の 16 語) の初めから、引数の値の語の数
  だけが引き継がれる。残りは効果の初めの値になる。たとえば `float a[5]` は 2 語、`float3x3` は 7 語。
- テクスチャと SetString の文字列は引き継ぐ。テクニックの選び、状態マネージャー、パラメーターブロック、Begin と記録の状態は
  引き継がない。
- 別の効果の引数とパスのハンドルは、持ち主の値を読み書きする。記録するかは呼んだ効果で決まり、呼んだ効果のブロックを
  当てると持ち主が変わる。持ち主が記録中でも、別の効果からの書き込みはすぐに値を変える。
- 別の効果のテクニックのハンドルで SetTechnique すると、同じ番号のテクニックを選ぶ (名前が違っても)。
