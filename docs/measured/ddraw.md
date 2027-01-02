# DirectDraw と Direct3D 7 の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## 32 ビットのテクスチャ (d3d7tex32)

- A8R8G8B8 (DDPF_RGB|DDPF_ALPHAPIXELS) のテクスチャ面は作れる。チャンネルは 8 ビットそのまま (565 のような桁詰めの損失なし)
- アルファテスト・ブレンドともにテクスチャのアルファで動く — blend-alphamod は (200×100)>>8=78 で全チャンネルビット一致
  グーローのアルファ内挿・テクスチャ+ブレンドの組み合わせは未測定
- **DrawIndexedPrimitive 実装済み** (三者一致 d3d7idx)。索引は頂点の並べ替えと同じ意味。
  索引の数が 3 の倍数でなければ描ける分だけ。未知の種類は DD_OK。**範囲外の索引と NULL の
  索引は実機でクラッシュする** (検証なし) — オラクルのプローブからは外してある
- **テクスチャ実装済み** (三者一致 d3d7tex)。SetTexture・GetTexture は検査なし (NULL・面でないもの・
  段 99 でも DD_OK)。描画は: テクセルは u×幅の**切り捨て** (中心への最近ではない)、565 のテクセルは
  8 ビットへ桁を左に詰めるだけで広げ (下の桁は埋めない)、変調はチャンネルごと (a×b)>>8 — 白同士でも
  最下位ビットが落ちる、書き戻しは上のビットを取る切り捨て。uv は色と同じ重みの機構で混ぜる
- **GetViewport・SetViewport・GetTransform・SetTransform 実装済み** (三者一致 d3d7vp)。
  ビューポートは D3DVIEWPORT7 (x・y・w・h・minz・maxz — size フィールドは無い)。既定は
  描画先いっぱい。幅・高さ 0 は入るがはみ出しは E_INVALIDARG。変換は種類 1 から 6 が読めて
  ビットそのまま往復 (正規化なし)、書き込みはどんな種類でも DD_OK。NULL の行列は実機で
  クラッシュする (検証なし)
- **z バッファ実装済み** (三者一致 d3d7zbuf)。かつて「z の面は作れない」と思っていたのは
  誤り — 手で組んだ形式の推測では E_INVALIDARG だが、**EnumZBufferFormats の列挙した
  形式をそのまま使えば作れる**。列挙する形式は装置で違う (下の「深度の形式とステンシル」)。
  d3d7zbuf の呼び返しは 0 を返して 1 件目で止めるので、そこでは 16 ビットだけが見える。
  貼り付けると rs7 (ZENABLE) の既定が 1 になり、rs14 (ZWRITEENABLE) 1・rs23 (ZFUNC) 4
  (LESSEQUAL)。深度のクリア変換は浮動小数点を [0,1] に clamp して ×65536 切り捨て・
  0xffff に被る (zmem05 は 0x8000・zmem10 は 0xffff)。深度の記憶は 16 ビットで
  Rgb565 の並びの帯に乗る。Clear は z が無いと D3DERR_ZBUFFER_NOTPRESENT (0x88760816)。
  kikizake の golden は別のマシンで測ったもの (HAL の caps が全然違う) — HAL 依存の測定は
  kikizake をオラクルに使えない
- kikizake runner/d3d7.c にも描画測定が大量にある (d3dtri・z 順・wireframe)
- レンダーステート既定値 256 個は kikizake 由来でマシン非依存 (d3d.rs の STATE_DEFAULTS)
- **MultiplyTransform 実装済み** (三者一致 d3d7xform)。積は 引数×現在 の順で、
  逐次に単精度で丸める (SSE semantics — 拡張精度では 16 要素中 5 がずれる)。単位行列との積は
  ビットそのまま。種類の範囲外は E_INVALIDARG。workspace の arithmetic_side_effects lint は
  浮動小数点の演算自体には掛からず、整数の添え字計算に掛かる — as_chunks・skip・step_by の
  イテレータで書けば素の `*`/`+=` が通る
- **頂点バッファ実装済み** (三者一致 d3d7vb)。CreateVertexBuffer は頂点の数 0 だけ
  E_INVALIDARG で、FVF 0・大きな desc も通る。Lock はメモリの番地と 数×大きさ を返し、
  重ねても DD_OK (状態なし)。Unlock はロックなしでも DD_OK。GetVertexBufferDesc は size を
  書かない。DrawPrimitiveVB は未知の種類が E_FAIL (DrawPrimitive の DD_OK と違う!)、
  範囲の外れは描かず DD_OK。NULL のバッファ・NULL の desc は実機でクラッシュ。
  VB の vtable の並びは Lock・Unlock・ProcessVertices・GetVertexBufferDesc・Optimize —
  ProcessVertices が先 (並びを間違えると実機でクラッシュして調べにくい)。
- **ProcessVertices 実装済み** (三者一致 d3d7pv)。実機は**何でも DD_OK** — 未知の演算ビット・
  範囲の外れ・源と行き先が同じ・行き先の FVF の不一致でもエラーを返さない。画面の座標には
  **+2^-20 の絶対バイアス**が乗る (8→8+2^-20・0→2^-20・-2→-2+2^-20・6→6+2^-20 で確認 —
  大きさに比例しない加算)。z と rhw には乗らない。y は下向きで sy = (1-ndc_y)*h/2
  DrawIndexedPrimitiveVB は 7 引数 (start・count・indices・icount・flags) — D3D3 時代の
  5 引数と違うのでヘッダの見る場所に注意。索引はバッファ先頭からの絶対位置
- **テクスチャのカラーキー実装済み** (三者一致 d3d7ckey)。COLORKEYENABLE はステート 41
  (既定 0)。面のキーがあるとき生のテクセルが key.low と完全一致すれば画素を描かない —
  high は見ない (範囲キーは low だけが効く)。比較は形式の生のビットで、広げる前。
  線形フィルタのタップでは未測定。SetColorKey は範囲のキーも受理する (実機は DD_OK)

- **DirectDrawCreateClipper** (guest/ddclipfree.golden、808、2026-12-21、体験版 2199): 集約は出力先に触れず CLASS_E_NOAGGREGATION
  (旗が不正でも先)。出力先 NULL は E_INVALIDARG、0 でない旗は出力先を 0 にして E_INVALIDARG。DirectDraw に属さず、
  全ての DirectDraw を手放した後も使える
- **一次面への Blt とウィンドウのクリッパ** (ddclipfree の inside・frame・beyond・whole・off): 枠のあるウィンドウは
  クライアント領域だけに切り抜く。行き先が画面からはみ出してもよく、伸縮の比は切り抜く前の長方形で決まる。
  空か逆さの長方形は DDERR_INVALIDRECT で画面は変わらない。CI の Windows はウィンドウを見せる間に
  動きを付けて画素を混ぜるので、プローブは見せてから待つ
- **オブジェクトを返す Get 系は参照を一つ増やす** (ddsurfq の ddiface-lent、d3d7misc の gd3d-lent、ddclipfree の found.release)。
  sake では `lend` だけがこれを書く

## Direct3D 7 — 深度の形式とステンシル (guest/ddzfmt 相当の測定と guest/ddzdraw.golden、808、2026-12-27)

- RGB Emulation の EnumZBufferFormats は、flags 0x400 の 16 ビット、flags 0x4400 の 32 ビット (深度 0xffffff00・ステンシル 0xff) の順に 2 つ。
  HAL と T&L HAL は 6 つ (16、32、ステンシル付き 32 が 2 通り、下の桁の 32、24)。
- ステンシル付きの面の画素は上の 24 ビットが深度で下の 8 ビットがステンシル。Clear は ZBUFFER が深度の桁、STENCIL がステンシルの桁だけを書く。
- ステンシルの無い深度の面への STENCIL の Clear は D3DERR_STENCILBUFFER_NOTPRESENT (0x88760817) で、TARGET も塗らない。
- ステンシルを切った描画は、32 ビットの深度の面と同じで、深度の下の 8 ビットがステンシルの桁に論理和で入る。
- ステンシルの比べ方は (基準 & マスク) と (値 & マスク)、書くのは書き込みマスクの桁だけ。

## Direct3D 7 — HAL の深度の形式 (guest/ddzhal.golden、808 と CI の Windows、2026-12-27)

- EnumZBufferFormats は 808 で 6 つ: 16、32 (深度 0xffffff00)、ステンシル付き 32 が 2 通り (深度 0xffffff00 と 0x00ffffff)、32 (0x00ffffff)、
  24。CI の Windows は 4 つ (ステンシル付き 32、32、16、16) で、ステンシルの無い面への STENCIL の Clear を DD_OK にして色も塗る。
  sake は 808 に合わせる。
- 32 ビットの面はマスクの欄がどちらでも、下の 24 ビットが深度で上の 8 ビットがステンシル。深度は 16777215 を単精度で掛けて丸める。
- 深度のテストがあるとき、奥行が 1 以上の画素は色も深度も書かない (テストが無ければ描く)。
- 808 と違うまま残すもの: 16 ビットの深度の丸め (808 は 0.5 が 0x7fff、CI の Windows と sake は 0x8000)、2^-25 の深度 (808 は 1、CI と
  sake は 0)。右へ深度が増える三角形の 24 ビットの深度は、補間の丸めで実機と最後の 1 が違うことがある。
- Lock すると 16 ビットになる 24 ビットの形式 (flags 0x400、24) は列挙するが、描画は断る (深度は 24 ビットで持つ形で、面のメモリに入らない)。

## Direct3D の古いインターフェイスの残り (guest/d3d1rest.golden、CI の Windows、2026-12-28)

- IDirect3D・テクスチャ・実行バッファ・ビューポート・材料・光の Initialize は DDERR_ALREADYINITIALIZED。
- 実行バッファの QueryInterface は IUnknown と IDirect3DExecuteBuffer に自分を返す。Validate は E_NOTIMPL。Optimize は 0 なら E_NOTIMPL、1 なら E_INVALIDARG。
- IDirect3D3::EvictManagedTextures と IDirect3DTexture2::PaletteChanged は DD_OK。

## Direct3D の最初の版 (guest/d3d1old.golden、CI の Windows、2026-12-27)

- IDirect3D の作る材料は IDirect3DMaterial の版。QueryInterface は自分の IID には自分を、2 と 3 の IID には別の番地を返す。Reserve と Unreserve は E_NOTIMPL。
- IDirect3DDevice::GetCaps と GetStats は 2・3 の版と同じ答え。EnumTextureFormats は 6 つの形式を面の記述に入れて渡す。
- IDirect3DTexture::Load は元の面の画素を写し、NULL なら DDERR_INVALIDOBJECT。Unload と PaletteChanged は DD_OK で、ハンドルは残る。
- SwapTextureHandles の後の GetHandle は、相手の初めのハンドルを返す。

## Direct3D 6 — IDirect3D3::EnumZBufferFormats (guest/d3d3zfmt.golden、808 と CI の Windows、2026-12-27)

- RGB Emulation は 16 ビットとステンシル付き、HAL は IDirect3D7 と同じ 6 つ、Ramp は 16 ビット。
- MMX Emulation は E_INVALIDARG (IDirect3D7 は形式を並べる)。T&L HAL と知らない GUID も E_INVALIDARG。
- Reference と NULL の装置は、何も並べずに DD_OK。呼び返しが NULL なら E_INVALIDARG。
- CI の Windows の HAL は 4 つで順も違う (guest/windows-2025/d3d3zfmt.diff)。sake は 808 に合わせる。

## Direct3D 7 — HAL の DXT テクスチャと形式の列挙 (guest/ddzdxt.golden、CI の Windows、2026-12-27)

- HAL の装置の EnumTextureFormats は 19 個で、RGB Emulation の 10 個と違う。DXT1 から DXT5 を含む。808 は 24 個で、NVIDIA の FourCC
  (NVCS・INTZ など) と X8L8V8U8 が増え、X4444・P8・A8P8 が無い。sake は描画を測った CI の Windows に合わせる。
- 一覧の FourCC 0x20 の形式は、sake では面を作れない。
- DXT の面はビデオメモリのまま Lock して塊を書ける。点の標本化の DXT1 から DXT5 の値は Direct3D 9 と同じ展開。

## Direct3D 7 — ComputeSphereVisibility (2025-12-10 測定、d3d7csv.golden)

- 球ごとに 1 DWORD。面は左・右・上・下・前・奥の順で idx 0-5: 交わりは 1<<idx、完全に外はさらに 0x1000<<idx
  (外は union|intersect の両方が立つ — D3DSTATUS の CLIPUNION/CLIPINTERSECTION と同じ並び)
- 錐台は world×view×projection の合成が効く — 平行移動を world/view/proj のどれに入れても同じ
- 特異な行列 (零行列) でもエラーにならず全て内側 (0) — NaN の比較が全て偽になる振る舞いと一致
- 交わりの判定は二乗の比較 (d² < r²) と読める — 負の半径 -1 で前・奥が交わり扱いになる実機の癖を再現
- 数 0・フラグ非零も DD_OK。中心は 12 バイト、半径は 4 バイトの配列

## Direct3D 7 — HAL の装置 (guest/d3d7hal.golden、808、2026-12-21、体験版 9ecf)

- HAL・T&L HAL の CreateDevice は、描画先がビデオメモリ (LOCALVIDMEM・NONLOCALVIDMEM のどちらも) なら DD_OK、システムメモリなら DDERR_NO3D。
  DDSCAPS_3DDEVICE の無い面の DDERR_INVALIDSURFACETYPE と DDERR_NO3D は、出力先に NULL を書く。
- HAL の装置の GetCaps は列挙 (EnumDevices) の HAL の値に D3DDEVCAPS_HWTRANSFORMANDLIGHT (0x10000) を足したもので、残りの 232 バイトは同じ。
- 値は画面の装置に依るので、CI の Windows Server 2025 (WARP) との差は guest/windows-2025/d3d7hal.diff に置く。
- T&L HAL の GetCaps と、HAL・T&L HAL の装置での描画は測っていない (DdrawCase::HardwareDevice で止める)。

## Direct3D 5・6 — HAL の装置の描画 (guest/d3d6hal.golden、CI の Windows Server 2025)

- IDirect3DDevice2・3 の画面座標の頂点の描画は、Direct3D 7 の HAL の装置と同じ画素になる。
- 混ぜ方 DECALMASK (5) と MODULATEMASK (6) は、直前の混ぜ方が描画に使われたかで結果が変わるので、sake は拒む。1 から 4・7・8 のほかの値も拒む。
- テクスチャの色をそのまま直線の補間で読み、混ぜて描くと、混ぜないときと丸めが 1 違う画素がある。この組は拒む。
- テクスチャの境の色 (境の色の状態 43、段の状態 15) は、端の扱い BORDER (4) でその色になる。

## Direct3D 7 — HAL の装置の写し (guest/d3d7halcopy.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- 画面座標の頂点とテクスチャの座標一組 (FVF 0x104) の四つのストリップで、頂点を画素の境の半画素手前に置き、テクスチャと一対一に当てた四角は、
  線形の標本化でも最近傍の標本化でもテクセルの色そのものになる。描画先の使わない上の 8 ビットは 0 になる (テクスチャの上の 8 ビットは写らない)。
  四角の外と、描画先からはみ出した部分には何も書かない。シーンの外でも描く。
- カリング (22) が 2 なら何も描かず、1 と 3 なら描く。
- DrawPrimitive の旗は 0・1・2・4・8・0x10・0x80000000 のどれでも DD_OK で、描いたものも同じ (HAL も RGB Emulation も)。
- RGB Emulation は、縦か横が 2 のべきでないテクスチャでは 0x887602d1 を返して何も描かない。
- レンダーステートの既定は、HAL では 2 と 40 が 0xffffffff で、他は RGB Emulation と同じ。テクスチャのステージのステートは両方の装置で同じで、
  0 は 0xffffffff、21 (MAXANISOTROPY) は 1。

## Direct3D 7 — ProcessVerticesStrided (2025-12-10 測定、d3d7pvs.golden)

- 第5引数は**源の FVF** — D3DDRAWPRIMITIVESTRIDEDDATA (position・normal・diffuse・specular・texture[8] の {指し先, ストライド} の 96 バイト) のどの配列を読むかを決める
- 変換・+2⁻²⁰ バイアス・DONOTCOPYDATA の規則は ProcessVertices と同じ — 出力のビットが dst0-3 で一致
- **位置は FVF に無関係に必ず読む** — FVF 0 でも正しく変換される
- **色の無い源 (FVF 0 や XYZ のみ) の行き先の diffuse は 0xffffffff** — 書き残しでなく白の既定
- ストライドは要素ごとに効く (位置 16・色 8 のストライドで詰め物を読まないことを確認)
- 構造や位置の指し先の NULL は実機で**クラッシュ** — プローブには残せない
- 実装は Strided が平らなバイト列を組み立てて ProcessVertices のコアに渡す共有の形 (process_vertices_core)

## Direct3D 7 — フォグ (2025-12-10 測定、d3d7fog.golden)

- 既定: FOGENABLE(28)=0・FOGCOLOR(34)=0・FOGTABLEMODE(35)=0・START(36)=0.0・END(37)=1.0・DENSITY(38)=1.0
- 頂点フォグ (TABLEMODE=NONE): 係数は specular の alpha/255。0 は霧いっぱい・255 は素通し
- 表フォグの z は**透視除算後の画面深度 z/w** — 視空間の z ではない (tlproj/tlw2 で決定的。
  w を 2 に固定する投影で z/w=0.25 の係数になる)。XYZRHW では頂点の z がそのまま深度で、rhw は無関係
- **係数は頂点ごとに計算して補間する** — 画素の z に関数を被せるのではない (tes-0-1 が決定的:
  exp の傾斜で中央は w0*1+(1-w0)*exp(-1)≈0.76、画素ごとなら exp(-0.375)≈0.69 になるところ)
- linear は (end-z)/(end-start)、exp は exp(-z*density)、exp2 は exp(-(z*density)^2)、[0,1] に被る
- 適用はテクスチャの後・描画先とのブレンドの前。チャンネルは trunc(f*pixel+(1-f)*fog)
- 表フォグの係数の補間は重みの量子化 (色と同じ 15 ビット) を通る

## Direct3D 7 — 小スロット群 (2025-12-10 測定、d3d7misc.golden)

- ValidateDevice は既定の状態でパス 1。NULL の出力は実機でクラッシュ (プローブ不可)
- GetDirect3D は装置を作った IDirect3D7 を返す
- 装置の QueryInterface は IID_IDirect3DDevice7 のみ自身を返し、他は E_NOINTERFACE
- VB の Optimize はフラグ 0 で DD_OK、NULL 装置は DDERR_INVALIDOBJECT、フラグ非零は E_INVALIDARG
- PreLoad は NULL でも頂点バッファでも DD_OK

## Direct3D 7 — 状態ブロック (2025-12-10 測定、d3d7sb.golden)

- トークンは **1 からの連番**で、begin/end と create が同じ番号を分け合う
- **録画の間は SetRenderState が装置に効かない** — ブロックにだけ録られる (sb-mid: 録画の最中に読んでも 0)
- apply は録られたステートだけを戻し、録っていないステートは触らない (sb-unrec)
- create/capture の種類: 1 (ALL) は全部、**3 (VERTEX) は頂点の系、2 (PIXEL) はそれ以外** — ambient (139) は VERTEX に入り PIXEL に入らない (sb-capvres vs sb-capres で決定的)
- 種類 0 の create は DD_OK・4 以上は E_INVALIDARG
- 消したトークンの apply は**何もせず DD_OK**・もう一度消すと 0x88760834。begin の重ねは 0x88760835・end だけは 0x88760836
- **割り当てたことのないトークン (9999) の apply は実機でクラッシュ** — プローブに残せない。実装は契約違反として End
- 頂点の系の分類 (29/32/137/139/140/141/145-148) は 139 だけ測定済みで、他はドキュメントベース — 要追測定
- 変換・光・テクスチャステージの録画は未測定 — レンダーステートだけの実装

## Direct3D 7 のクリップ状態と面 (d3d7clip.golden で確定)

- D3DCLIPSTATUS は 8 DWORD (flags/status + xyz の extents 6 つ) だが、RGB エミュレーションは EXTENTS2 だけを扱う。GetClipStatus は flags=2 と status と x/y の 4 つの extents だけを書き、z の 2 つは出力先に残る
- 既定は status 0x01fff000・minx/miny=2048.0・maxx/maxy=0。SetClipStatus は flags のビット 1 で status・ビット 2 で x/y を選んで更新し、flags 0 は何もしない。flags に 0x3 の外のビットがあれば E_INVALIDARG。順序の逆転や NaN は検査しない
- クリップ面の vtable は SetClipPlane が先・GetClipPlane が後。0 から 31 の未設定の面は 0。実機は index を検査しないが、32 以上の get は初期化されていないメモリを読むので oracle に入れない

## Direct3D 7 の調査メモ (2026-02)

- **実装済み**: EnumDevices (`086c478`)、CreateDevice+レンダーステート (`b3e54fa`)、
  BeginScene・EndScene・GetRenderTarget・Clear (`3d771d7`)。全て三者一致
  (d3d7enum・d3d7dev・d3d7draw)
- **装置作成の要点**: 面には DDSCAPS_3DDEVICE が要る (無ければ DDERR_INVALIDSURFACETYPE)。RGB Emulation はどのメモリの面でも、
  HAL・T&L HAL はビデオメモリの面でだけ作れ、システムメモリの面では DDERR_NO3D (下の「HAL の装置」)。装置を解放しても
  IDirect3D7 の参照は減らない (実機のリーク的挙動)
- **Clear の色変換**: 565 では桁の上のビットを取る**切り捨て** (四捨五入ではない —
  d3d7blend で決定的に判明。赤 240 は 29 ではなく 30)。32 ビットは桁そのまま
- **DrawPrimitive 実装済み** (三角形リストとストリップ、TLVERTEX — 三者一致 d3d7tri)。
  走査変換は raster.rs、測定データテーブルは tables.rs (file-size の lint で d3d.rs から分離)
- **塗り規則**: 頂点は画素中心の座標 (整数の座標が中心)。中心が中か境界上なら灯る —
  辺の関数の符号が面積と同じか 0。斜辺の画素も灯る。時計回りは既定カリングで描かない、
  シーン外でも DD_OK で描く、FVF 0 は E_FAIL、未知の種類・頂点数 0・3 でない数も DD_OK。
  ストリップは奇数の三角形で後ろ二つを入れ替えて巻きを保つ
- **グーロー内挿は二段階の固定小数点** (全 28 画素で一致): 重み = 辺の関数の比を
  WEIGHT_BITS (15) の固定小数点へ**半分は上**で量子化 → 8 ビットの桁を混ぜて →
  幅へ**半分は下**で丸める。桁数は**奇数でなければならない** — 5/6 の重みは奇数桁で
  切り上がり (剰余 4/6)、それで緑が 52 でなく 53 に入る。正確な有理数算術では一致しない
  (52 になる)。共有辺の tie-break は未検証 — 隣り合う三角形の測定はない
- **フォグ実装済み** (d3d7fog): 頂点フォグは specular alpha を係数として補間し、
  表フォグ linear/exp/exp2 は頂点の画面深度 z から係数を頂点ごとに計算して補間する
  (exp の傾斜は画素ごとの exp ではない)。フォグはテクスチャの後・ブレンドの前に掛かり、
  チャンネルは切り捨て。XYZRHW+DIFFUSE+SPECULAR の頂点は変換済みとして描く
- **プロセス終了の罠**: Direct3D 7 を使ったプローブは `return 42` では実機で終了時に止まる
  (出力は最後まで出る)。d3d7tri は `ExitProcess(42)` を明示して回避済み。d3d7draw など
  古いプローブにも同じ停滞があるので、測り直すときは同じ終わらせ方を検討する
- **DrawPrimitive のライン実装済み** (LINELIST・LINESTRIP — 三者一致 d3d7line)。
  規則: 長い軸に沿って整数の位置を ceil・floor の両端込みで歩き、短い軸は正確な rational の
  補間を半分は下で丸める。縮んだ線 (両端が同じ点) は画素をひとつも灯さない。整数の端は
  両方入る (両端込み)。ラインはカリングの影響を受けない
- **精度系の未解決問題** (target/handoff-d3d7line-precision.txt に測定を保全):
  ラインのグーロー内挿は符号の反転する非単調な誤差を示し (x=2 で実機は正確値より低く
  x=5 で高い)、スパンウォーカの内部精度に依存するとみられる。三角形でも同じ問題:
  端数の座標では画素中心がちょうど辺の上の点が除かれるが、整数の座標では灯る —
  辺の関数を増分的に評価する際の蓄積誤差とみられる。整数の幾何ではどの精度でも一致する
  ため実害は限られる。解くには端数の入力を体系的に変えた測定キャンペーンが要る
- カリングのレンダーステート (22) は実装済み: 1=描く・2=時計回りのみ・3=反時計回りのみ。
  tcullnone・tcullcw で三者一致済み
- **EnumTextureFormats・GetCaps・SetRenderTarget 実装済み** (三者一致 d3d7fmt・d3d7rt)。
  テクスチャの形式は 10 個 (32・16 ビットの RGB・パレット 4/8・輝度 8・A8L8)。GetCaps は
  列挙の caps と同じバイト。SetRenderTarget はフラグを見ず、NULL は 0x88760082、
  3DDEVICE の無い面は DDERR_INVALIDSURFACETYPE
- **アルファブレンド実装済み** (三者一致 d3d7blend)。ALPHABLENDENABLE はステート **27** (15 は
  ALPHATESTENABLE — 最初のプローブはこれを間違えた)。規則: 描画先を読んで形式の桁を左に詰めて
  広げ、(s×fs + d×fd)>>8 — zero-alpha でも描画先は 1 暗くなる。加算は 255 に飽和。書き戻しは
  切り捨て。不正な因子 (99) は ONE と同じ。DESTALPHA は 565 にアルファが無いので 255。
  色の因子 (SRCCOLOR・INVSRCCOLOR・DESTCOLOR・INVDESTCOLOR) も同じ算術で説明できる (実装済み)。
  SAT (11) は min(ソースα, 255-描画先α) — 565 では描画先αが 255 なので常に 0。
  BOTHSRCALPHA (12)・BOTHINVSRCALPHA (13) を src に据えると dst の因子は据えた値に関わらず連動する。
  **因子の ONE は 256 として掛かり正確に素通しする** — アルファの計算から来る 255 は最下位ビットを
  落とすが、ONE では落ちない (satdst で決定的に区別できた)。14 は未測定

## DirectDraw 7 — ビデオメモリの転送 (guest/ddconvert・ddscale・ddcross・ddupload・ddreadback・ddkeyed・ddoverlap、808、2026-12-22)

表示装置 (RTX 2080 Ti) の答え。CPU の転送 (システムメモリどうし) とは規則が違う。

- ビデオメモリの間は形式を変換する。狭める色は上のビットを残し、広げる色は上のビットを下に繰り返す。転送元に無い α は全て立つ
  (X1R5G5B5 から A1R5G5B5 だけは 0)。16 ビットの形式と A4R4G4B4 の間の等倍は画素のビットのまま。8 ビットの色表の面と A4R4G4B4 への
  ほかの変換は DDERR_GENERIC。
- 拡大の写す画素は、転送先の i 番目に ⌊(2i+1)(元−1) ÷ (2(先−1))⌋、縮小は ⌊(2i+1)元 ÷ (2先)⌋。二つの画素の境に当たれば前の画素だが、
  歩みが整数のときと、転送元が A4R4G4B4 のときは後の画素。鏡映の旗は効かない。
- キーは転送先のビット数で R5G6B5 か X8R8G8B8 として読み、8 ビットに広げた三つの色が同じ画素と、α が 0 の画素が透ける。
- 一つの面の中の重なる等倍の転送は、重なりの無い写しと同じ結果になる。
- 値で塗ると、X8R8G8B8 の使わない 8 ビットは 0 になる (システムメモリは値のまま)。
- **測ってはいけない**: 転送元が A4R4G4B4 か 8 ビットの色表の、キー付きの転送は表示装置の障害で面が全て失われる。DXT の、
  システムメモリとの間の転送はプロセスのヒープを壊す。深度と色の面の間の転送は面を失う。

## DirectDraw 7 — 作れる面 (guest/ddcreate・ddmany・ddformat・ddmips・ddparts、808、2026-12-22)

- 作れる形式は形式の表 (`ddraw/formats.rs`) で決まり、種類 (テクスチャ・オフスクリーン) と場所ごとに違う。検査の順は、記述の大きさと旗、性質どうしの矛盾、
  大きさ、形式、場所の順で、9,600 通りの記述の答えがこの順で決まる。
- キューブマップは、根、根の下の段、残りの面を下の旗から順に作る。EnumSurfaces はその逆に並べる。記述の色のキーは根の面だけが持つ。
- YUY2・UYVY の行の幅はビデオメモリで 256 バイトの倍数、YV12 は 512。

## DirectDraw 7 — 照会 (2025-12-11 測定、ddcaps.golden)

- GetCaps は DDCAPS の大きさが **0x13c・0x16c・0x17c** (DX3/5/7 時代の構造) のときだけ成功 — 他の大きさ・NULL・
  大きさ欄の合わない構造は全て E_INVALIDARG。装置側と HEL 側で能力の値が違う (参照機の表を query.rs に写した)
- GetDisplayMode は参照機の表示 2560×1440・32bpp。dwFlags=0x4100e。形式は DDPIXELFORMAT が構造の **0x48** 始まり
  (size@0x48・flags 0x40@0x4c・bpp 32@0x54) — 0x4c 始まりと勘違いすると pf flags がずれる
- EnumDisplayModes と GetDisplayMode の記述 (2026-12-21 808 測定、ddrate.golden): 版 1・2 は DDSURFACEDESC (0x6c)、版 4・7 は
  DDSURFACEDESC2 (0x7c) で、並びは同じ。行のバイト数 (幅×4)・リフレッシュレート・色のマスク (0xff0000・0xff00・0xff) も入る。
  EnumDisplayModes の旗 1 はモードごとに 60・100・75 Hz の順に三度渡し、旗 2 は答えを変えず、旗 0・2 のレートの欄は 0。
  **新しい場所に置いた実行ファイルの最初の一度だけ** Windows は 8・16 ビットのモードも足して三倍 (75 個) を渡す — golden は二度目からの答え
- EnumDisplayModes の呼び返しに入ったときのスタックポインタは、EnumDisplayModes に入ったときより版 1・2 で 0x280、版 4・7 で
  0x1c0 だけ低い (2026-12-22 808 で 3 回とも、CI の Windows も同じ、ddresidue.golden)。旗とモードによらない。その下の語は、同じ exe でも最初の一度と
  二度目からで違う (書かれないまま残る語がある) ので golden に入れていない
- EnumSurfaces の受ける旗は DOESEXIST (0x10) と ALL・MATCH・NOMATCH (1・2・4) の一つの組と、CANBECREATED | MATCH (0x0a) の四つだけで、
  ほかと呼び返し NULL は E_INVALIDARG。面は**作ったのと逆の順**で列挙する (guest/ddlisted.golden・ddsearch.golden)
- CANBECREATED は、記述の形式を持つ面を表示モードの大きさごとに試し、作れた面の記述を渡す。大きさを決めた記述なら一度だけ試す
  (guest/ddlistable.golden・ddlistcaps.golden・ddlistkind.golden)
- EnumSurfaces (2026-12-21 808 測定、ddenumref.golden) は呼び返しの前に面を **AddRef して渡す** (呼び返しの中で
  参照数は一つ多い。手放すのは呼び返し側の務めで、Release しなければ面は残る)。呼び返しの中で**まだ渡していない面を
  0 まで手放すと、その面は飛ばして**列挙を続ける (内部の失敗にしない)。sake は並べた面を番地と作った順の番号
  (`ddraw::search::Listed`) で持ち、渡す直前に照らし直す
- GetFourCCCodes は DD_OK を返すだけで個数を変えない

## DirectDraw 7 — 画素ごとに番地の無い形式 (guest/ddblocks.golden、808、2026-12-22)

- システムメモリの DXT は、4×4 のまとまりの角に合う等倍の転送だけが、バイトのままの写し。YUY2・UYVY は面の全体の等倍だけ。4 ビット以下の色表と、
  これらの形式の塗りは E_NOTIMPL。GetDC は 0x88760249。
- 24 ビットの面は、色の並びによらず拡大と縮小の起点が 0。

## DirectDraw 7 — 転送・キー・色表・DC (kikizake の ddraw・ddclip・ddpal・dddc・ddlock・ddflip・dd8)

`sake-ci kikizake` が 7 つのスイートの全てのケースを、Windows の記録と毎回照合する。

- 転送は一画素のバイト数が同じなら形式が違っても画素のビットをそのまま写し、違えば E_NOTIMPL。32 ビットの面は上の 8 ビットも写す。
- 拡大と縮小の転送元の番号は (e + i×元) ÷ 先。e は、等倍なら 0、拡大なら横は (元−1)÷2・縦は 元÷2、縮小なら
  ((元÷先)÷2)×先 + 先÷2。24 ビットの面・鏡映・重なる矩形の間は、いつも e = 0。
- 8 ビットの同じ面の中を右へ (下へは動かず) ずらす重なる等倍の転送は、転送元の右端が 4 の倍数で幅が 4 以上なら、動かす幅を 4 で
  割った余りの数だけ、転送先の左の画素も書く。
- 塗りつぶしの色と色のキーは、画素に収まるビットだけを使う。32 ビットの面のキーは上の 8 ビットも比べる。
- 256 色の色表は DDPCAPS_ALLOW256 が無ければ 0 番が黒、255 番が白のままで、SetEntries でも変わらない。
- GetDC は全ての形式で開ける。色表の無い 8 ビットの面の DC は、決まった 256 色を使う。
- 連鎖の裏の面は、参照が尽きても先頭の面が消えるまで残る。
- ビデオメモリの面の行の幅は表示のドライバーが決める: kikizake の計測機 (Microsoft Basic Display) は 4 か 8 バイト、808 の
  RTX 2080 Ti は 128 バイトにそろえる。sake は 808 に合わせ、照合ではこの欄だけを比べない。

## DirectDraw 7 — 面のメモリの場所と GetCaps (guest/ddvidmem.golden・ddtexmem.golden、808、2026-12-21、体験版 9ecf)

- 場所を名指さない面と VIDEOMEMORY、VIDEOMEMORY | LOCALVIDMEM は 0x10004000、VIDEOMEMORY | NONLOCALVIDMEM は 0x20004000、SYSTEMMEMORY は 0x800。
  OFFSCREENPLAIN・TEXTURE・種類の旗の無い面で同じ。
- VIDEOMEMORY の無い LOCALVIDMEM か NONLOCALVIDMEM、VIDEOMEMORY と両方、SYSTEMMEMORY | VIDEOMEMORY、OFFSCREENPLAIN | TEXTURE は
  DDERR_INVALIDCAPS で、出力先に NULL を書く。
- 40×24 のように 2 のべき乗でないテクスチャも、どの場所でも作れる。
- GetCaps の値は GetSurfaceDesc の dwCaps と同じ。IDirectDrawSurface7 は DDSCAPS2 の 16 バイト (後ろの三語は 0) を、IDirectDraw2 の作った面は
  DDSCAPS の 4 バイトだけを書く。

## DirectDraw の COM の同一性 (guest/ddfaces.golden・ddrefs.golden・ddshare.golden、808、2026-12-22)

- 面は IDirectDrawSurface・2・3・4・7 と IDirect3DTexture・2 を、版ごとに別の番地で一つずつ持つ。同じ版は何度聞いても同じ番地で、参照の数は版ごとに
  数える。どの版の参照も尽きたときに面が消える。IDirect3DTexture と 2 は自ら数えず、面を作った版の数を動かす。
- 面を作る・列挙する・GetAttachedSurface・GetSurfaceFromDC の渡す版は、呼んだ版で決まる: IDirectDraw と 2 は IDirectDrawSurface、4 は
  IDirectDrawSurface4、7 は IDirectDrawSurface7。
- IUnknown の問い合わせの答えは、最初の版 (IDirectDrawSurface・IDirectDraw)。
- IDirectDrawGammaControl は面のもう一つのインターフェイスで、参照を自ら数える (guest/ddgamma.golden)。

## DirectDraw のクリッパ・パレットの小さいスロット (2025-12-12 測定、ddobj.golden)

- QueryInterface: クリッパは自身か IUnknown で参照を増やして返し NULL 出力は E_INVALIDARG・未知は E_NOINTERFACE。
  **パレットは未知の IID で E_NOINTERFACE でなく E_FAIL**、正しい IID に NULL の出力先は実機でクラッシュ
- Initialize は両方とも引数に関わらず DDERR_ALREADYINITIALIZED (0x88760005)
- IsClipListChanged はリストの無い新しいクリッパでも **1** を書く
- SetClipList に NULL は DD_OK でリストを外す。CreatePalette は協調レベルが要る
- **ddraw.h の IID の第二フィールドは 0xA733** (0x87f3 は別系列で誤り) — IID_IDirectDraw/Palette/Clipper/Surface 全部
- プローブの教訓: stdcall は callee が引数を掃除 — 型より多く積むと呼び出し後にスタックが壊れて後続がクラッシュする

## DirectDraw の本体の寿命 (guest/ddhold.golden・guest/d3d7twice.golden、CI の Windows Server 2025、2026-12-22、体験版 9ecf)

- 一つの本体に、IDirectDraw7・IDirectDraw・IDirectDraw2・IDirectDraw4 は一つずつで、同じ版を問い合わせるたびに同じポインタの参照が一つ増える。
  参照の数は版ごとに別に数える。
- IDirect3D7 も本体に一つだけで、参照の数は IDirectDraw7 と分け合う (どちらの AddRef・Release も同じ数を動かす)。初めて問い合わせたときだけ
  最後のエラーが 0 になる。
- IDirectDraw7 か IDirectDraw4 で作った面・クリッパ・色表は、作ったインターフェイスの参照を一つずつ持つ。IDirectDraw と IDirectDraw2 で作ったもの、
  DuplicateSurface の写しは持たない。
- IDirect3DDevice7 は、RGB Emulation なら 6、HAL と T&L HAL なら 7 の参照を持つ。頂点バッファは 1。
- 主面に付けたクリッパは、自らの参照を手放しても主面が持つので 1 が残り、主面と一緒に消える。
- 面や装置が残るうちに IDirectDraw7 を手放しても本体は残り、最後の面を手放すと消える。

## DirectDrawEnumerateA (guest/ddenuma.golden・ddenuma.ja-golden、808 (932) と CI の Windows (1252)、2026-12-21、体験版 b502)

- 主の表示装置を一度だけ知らせる: GUID は NULL、名前は `display`、説明は利用者の言語 (英語は `Primary Display Driver`、日本語は `プライマリ ディスプレイ ドライバー` の 932)。渡した文脈をそのまま渡す。
- 手続きが続ける (1) と答えても止める (0) と答えても DD_OK で、呼ばれるのは一度。最後のエラーは手続きが残した値のまま。
- 手続きが NULL なら呼ばずに DDERR_INVALIDPARAMS (0x80070057)、最後のエラーは変えない。

## EnumDisplayModes の呼び返しの下のスタック (guest/ddstack.golden、808 実機、2026-12-22、体験版 4025)

- 呼び返しの入口の ESP の下、0x30 から 0xD4 までの語は 0 になっている (ddraw がモードを読む構造を消してから呼び返す)。体験版 4025 の
  呼び返しは、そこに置いた DEVMODEA の dmSize を書かずに ChangeDisplaySettingsA へ渡すので、この 0 が成功の条件になる。
- 同じ実行ファイルの二度目からは -0x90 の語が 0x20 になることがあるが、dmSize として成り立つ大きさ (0x26 以下) のまま。
- CI の Windows では、五回に一回ほど、-0x90 の語の下 16 ビットが三度の列挙の全ての呼び返しで 0x27 以上だった。0 は約束ではなく、よくある残りの値。

## スポット光 (d3d7light の sl- 系列) — 実装済みの規則

- 型は type 2。位置・減衰・range は点光と同じで、cone の係数が掛かる
- **theta・phi は半角にして効く** — 実効の半角は theta/2 (theta=phi の掃引で
  70 度は灯かず 90 度で灯く境界が、頂点の角度 35.26 度の倍と一致)
- 遷移帯は **cos の空間で補間**して falloff を指数に:
  ((cos(a) - cos(phi/2))/(cos(theta/2) - cos(phi/2)))^falloff — 角度空間の補間は
  falloff 1・2・0.5 の三点 (sl-in・sl-in2・sl-inhalf) で外れる。cos なら全て一致
- theta > phi は SetLight が E_INVALIDARG で**据え直されない** (sl-swapset)
- 測定の罠: プローブで光を据え直すたびに direction を戻すこと — sl-dirx が
  倒したまま後続のケースを全部黒くした

## テクスチャのステージのステート (d3d7tss)

- Get/SetTextureStageState は完全に無検査 — 段 99・ステート 99・0 すべて DD_OK。NULL の出力先は実機でクラッシュ (測定不能なので unsupported)
- 既定: COLOROP は段 0 = MODULATE (4)・他 = DISABLE (1)。ALPHAOP は段 0 = SELECTARG1 (2)。COLORARG1 = TEXTURE (2)・COLORARG2 = CURRENT (1)。アドレッシングは WRAP (1)、フィルタは POINT (1)
- アドレッシング: WRAP は小数部 (rem_euclid で負も 0 以上に)、MIRROR は周期 2 の三角波 (負は正に写ってから反射)、CLAMP は [0,1]。ADDRESS (12) はレガシーで両軸に展開
- COLOROP: MODULATE は (a×b)>>8、MODULATE2X はその二倍 (飽和)、ADD は飽和の和、SELECTARG1/2 は引数そのまま (変調の桁落ちなし)、DISABLE は拡散色
- 線形フィルタ: テクセルの中心は (i+0.5)/幅 — 真ん中では半々に混ぜる。精密な丸め規則は未測定 (近似実装)
- **点標本は整数の境界で下のテクセルに倒れる** (filter-point-half): u=0.5 ちょうどで x1 (x2 ではない)。内挿の量子化がわずかに下に出るためと思われ、1 ulp のバイアスで再現している — 厳密な機構は未解明
- アルファのパイプライン実装済み (d3d7tex32): ALPHAOP 既定の SELECTARG1 では画素のアルファはテクスチャから来る (拡散色ではない!)。MODULATE は (ta×da)>>8。565 テクスチャではアルファ 255 扱い — テクスチャを敷くと拡散色のアルファは効かなくなるので注意

## ライティング (d3d7light) — 実装済みの規則

- 方向光 (type 3) と点光 (type 1) とスポット (type 2) を実装
- **法線は正規化しない** — 生の内積を使う (lit-nzhalf: (0,0,-0.5) は半分の明るさ)。
  **光の方向は正規化する** (lit-dirhalf: direction (0,0,0.5) でも白)
- 拡散は max(0, n・-d) をチャンネルごとに 源×光の色×dot — 源はステート 145 で
  既定 1 (COLOR1) = 頂点の diffuse。材料の diffuse は既定では使われない (lit-matred)
- 環境光はステート 139 (既定 0) × 材料の ambient — 向きに無関係に加わる (lit-amb-back)
- 8 ビットへの変換は ×256 の切り捨てで 255 に被る (0.5→128・1/√2→181 — ブレンドの
  因子 ONE=256 と同じスケール)
- **enable は番号に紐づく** — SetLight で据え直しても灯いたまま (lit-dirhalf)
- GetLightEnable は灯いていれば **0x80** を返す (1 ではない — RGB エミュレーションの癖)
- SetLight は方向光で方向が零なら E_INVALIDARG
- **法線は world×view の 3x3 の逆行列で変換される** (正規化なし — lit-ztwo: z を 2 倍にすると法線の z は 0.5 になり半分の明るさ)。余因子展開の逆行列で三者一致。specular (29)・emissive は未測定

## レガシー DirectDraw v1 (2025-12-12 測定、ddlegacy.golden)

- `DirectDrawCreate` (非 Ex・3引数) は v1 インターフェイスを返す。**v1 オブジェクトに v7 を問い合わせると通る** (qi-v7) — ただし
  v7 の参照は別に数え、解放すると v1 が生きていても 0 に戻る (qi-v7-rel=0)
- **v1 の面の QueryInterface は v1 自身以外 (v7 の IID でも未知でも) 全て E_INVALIDARG** — E_NOINTERFACE ではない実機の癖
- v1 の GetCaps は**引数が2つのポインタ** (driver と HEL) — 1つで呼ぶと実機でクラッシュする (0xc0000005)。
  有効な大きさは v7 と同じ 0x13c/0x16c/0x17c
- v1 の DDSURFACEDESC は **0x6c** — caps が1語で texture_stage 等がない。CreateSurface は大きさが 0x6c でなければ E_INVALIDARG、
  Lock も小さい記述を要求し小さい記述を返す。GetSurfaceDesc は v2 の先頭 0x6c と同じ並び
- v1 の Blt は転送元 NULL・塗りつぶし無しで E_INVALIDARG
- プローブの教訓: **画素の生ポインタは出力に印刷しない** (実機とエミュレーションで番地が違うので三者一致しない) — nonzero の真偽にする

## 変換のパイプライン (d3d7vert) — 実装済みの規則

- XYZ 系の頂点 (位置ビット 0x2) は world(1)×view(2)×projection(3) の合成行列を掛け、w で割り
  ビューポートに写す。合成は逐次単精度 (MultiplyTransform と同じ規則)
- **D3DVIEWPORT7 の x・y・幅・高さは DWORD の整数** (z だけ浮動小数点ビット) —
  initial_viewport が整数で埋めることからも確定的。f32::from_bits すると全く描かれない罠
- **ライティング (ステート 137) は既定で有効** — 法線の無い頂点は真っ黒になる。
  プローブは必ず set_render_state(dev, 137, 0) せよ。法線つきのライティングは方向光・点光まで三者一致済み
- DIFFUSE の無い XYZ 頂点は白で描かれる。SPECULAR はパースするが色には未適用
- カリングは変換後の画面空間で効く (ndc-rev は消える)。z は clip 空間で 0<=z<=w に切る — 境界は含み、三角形は切った多角形を扇に分け、線分も同じ面で切る (znear/zfar/zpersp/zline)
- 透視の確認: w=2z・z/w=0.5 で遠面を避けないと三角形ごと消える (proj-w の測定参照)

## 旗の求めない DDBLTFX と、枠のあるウィンドウのクリッパ (guest/ddbltfx・ddframe.golden、808、2026-12-22、体験版 b502)

- 旗が DDBLTFX を求めない Blt は、dwSize だけを確かめて残りを使わない。大きさが違えば E_INVALIDARG で何も描かない。
- クリッパの範囲は枠を含まないクライアント。主面への Blt は、転送先の矩形がクライアントからはみ出した所だけを描かず、伸縮の写し方は切る前の矩形で決まる。全てが外でも DD_OK。

## 点光 (d3d7light の pl- 系列) — 実装済みの規則

- 点光 (type 1) は頂点へのベクトルを正規化し、方向光と同じく max(0, n・-d) —
  ずれた頂点では cosine で落ちる (pl-att0 の 0.816 = 1/d が証拠)
- 減衰は 1/(att0 + att1・d + att2・d²) — 生の距離 (range で正規化しない)。
  att2 は d² を使うので正確な測定が効く (d² = 1.5・4.5 で一致)
- 距離が range を超えると灯かない (pl-range15)。分母 0 でも灯かない (pl-attzero)
- 測定の設計: ±0.5 の対称三角形は 3 頂点が光から等距離で補間を無効化できる。
  ±0.25 の小さい三角形は fill rule で画素が灯らない罠

## 鏡面と放射 (d3d7light の spec-/emis- 系列) — 実装済みの規則

- 鏡面はハーフベクトル h = normalize(l + v) で max(0, n・h)^power。**視線 v は頂点ごとに
  normalize(-位置)** — 平行視線や反射ベクトルのモデルでは値が合わない (spec-tilt で決定的)
- specular = 材料の specular × 光の specular × (n・h)^power — 材料と光の両方が掛かる
- 源のステート 147 は読める (既定 0) が、1-3 に変えても値が変わらない — 常に材料が源
- ステート 32 (LOCALVIEWER) は E_INVALIDARG — エミュレーションに切り替えは無い
- power 0 は 1 として効く (spec-p0 は spec-p1 と同じ)
- 放射は材料の emissive をそのまま足す — 0.5 の緑は 0x0400 (×256 切り捨てで一致)
- **測定の罠**: 光の specular は初期化で零——点灯しないと見えないので最初に白くすること。
  pl ブロックは方向光を消したまま戻さない — 後続の測定は自分で灯し直すこと
- **量子化キャンペーン済み (2025-12)**: 一様な掃引 (法線 (0,0,-k) で 3 頂点の nh を一致させ
  補間の歪みを消す設計) と材料スケールの増幅で測定。177 行中 175 行は浮動小数点の実装と
  一致する — 8 ビット量子化の仮説は否定。残る 2 行 (spa-k50-p4-s2・s4) は実機が 1 ステップ高く、
  変換を丸めにすると今度は sl-in・spa-k50-p4-s8 が外れる — 補間の重みの量子化との相互作用の
  深井戸として掃引から外した。測定の教訓: 緑チャンネルは 6 ビットで細かいが、隣り合う c8 が
  同じ 565 に潰れることが多い — 材料を 2 の冪で割増しする増幅で分解能を稼げる

## 面のメモリと表示モードの絞り込み (guest/ddvideo.golden、808、2026-12-21、体験版 b502)

- オフスクリーン面は、メモリを名指ししなくても DDSCAPS_VIDEOMEMORY を名指ししても同じ (caps 0x10004040)。DDSCAPS_SYSTEMMEMORY だけなら 0x840。両方は DDERR_INVALIDCAPS (0x88760064)。
- EnumDisplayModes の絞り込みの記述は、NULL か旗が 0 なら全てのモード (旗の無い幅と高さの欄は見ない)。DDSD_WIDTH と DDSD_HEIGHT なら同じ大きさのモードだけで、無ければ一度も呼ばずに DD_OK。大きさの欄が違えば E_INVALIDARG。

## IDirect3DTexture2::Load (guest/d3d6load.golden、CI の Windows Server 2025、2026-12-27)

- 大きさが違えば、転送元の面全体を転送先の面全体へ点の標本で拡大か縮小する。形式が違えば E_NOTIMPL で何も書かない。
- ミップマップは段ごとに写す (大きさでなく順で組にする)。転送元に次の段があって転送先に無ければ、そこまでを写して DDERR_NOTFOUND。
- 転送元だけが色表を持てば DDERR_NOPALETTEATTACHED。両方が持てば項目を転送先の色表へ写し、色表のオブジェクトは変わらない。転送元に色表が無ければ転送先の色表は変わらない。
- 転送元の色のキーは転送先へ移る。転送元にキーが無ければ転送先のキーは残る。
- NULL は DDERR_INVALIDOBJECT。どちらかを Lock していれば DDERR_SURFACEBUSY (形式の違いより先)。
- DXT は、同じ形式と大きさなら塊のバイトがそのまま写り、段の規則も同じ (guest/ddtexdxt.golden)。大きさか形式の違う DXT は DD_OK で
  圧縮し直される (sake は扱わない使い方で止める)。

## Direct3D 7 の HAL の装置の描画 (guest/d3d7haltri.golden・d3d7halcopy.golden、CI の Windows Server 2025、2026-12-27)

- 画面座標の頂点 (XYZRHW と TEX1、それに DIFFUSE と SPECULAR) の三角形・線・点・扇・索引の描画は、Direct3D 8 と同じ覆いの規則で画素が決まる。ディザ (rs26) は画素を変えない。
- 描く先の外へ出た三角形は切らずに余白まで描く。半画素ずらした四角の写しは、端の外へ出ていてもテクセルの色そのものになる。
- 色は遠近の逆数の逆数を掛けて補間し、初めの段の CURRENT は 0 から 1 で止めない。
- 線形の標本の座標は、0.5 を引いて 1/65536 テクセルへ丸めてから、端数を 1/32 へ切り捨てる。幅が 2 のべきでないテクスチャの等倍の写しもテクセルの色そのものになる。
- Direct3D 8 の装置の丸め (色は割る、端数は丸めずに切り捨てる、端で切る) とは違う。
- Clear の色は 32 ビットの描画先の上の 8 ビットも書く。三角形の描画は上の 8 ビットを 0 にする。

## 全画面の排他の主面 (guest/ddfull.golden)

- 主面と形式を指さない面は、表示モードの大きさと形式になる (16 ビットは 5・6・5、8 ビットは色表の番号)。`EnumDisplayModes` が 32 ビットだけを列挙していても、8 と 16 ビットの `SetDisplayMode` は通る。
- 主面への塗り・Blt・BltFast は、すぐ画面に出る。Lock した間の書き込みは Unlock で、DC への描画は ReleaseDC で出る。クリッパは要らない。
- 裏の面の書き込みは、Flip で先頭になるまで出ない。8 ビットの主面の色表を書き換えると、画面の色がすぐ変わる。
- 8 と 16 ビットの表示モードでは、主面の連鎖の参照の答えが一つ多い。アプリが手放した後も色表を持ったまま残り、次の主面の作成か表示モードの変更で消える。

## 全画面でのウィンドウと画面の大きさ (guest/ddwindow.golden)

- SetDisplayMode は通常の協調レベルでも決まる。画面の大きさが変わり、カーソルは画面の中央へ移り、親の無いウィンドウに幅・高さ・深さの WM_DISPLAYCHANGE が届く。
- SetDisplayMode の周波数は 0 と 1 が既定で、EnumDisplayModes が並べる周波数はそのまま決まる。並べない周波数は E_NOTIMPL で、モードは変わらない。決めた後の GetDisplayMode と GetMonitorFrequency はその周波数を返す (guest/ddhertz.golden、CI の Windows)。
- 排他の協調レベルにすると、ウィンドウは左上 (0,0) の画面の大きさになり (SWP_NOZORDER | SWP_NOACTIVATE)、次に最前面になる (SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE)。様式は変わらない。
- 排他の協調レベルの SetDisplayMode と RestoreDisplayMode は、画面を替え、ウィンドウを覆い直して最前面にしてから知らせる。
- 通常の協調レベルへ戻すと最前面でなくなる。大きさはそのまま残る。
- 表示モードを替えたまま DirectDraw を放すと、画面が戻って知らせが届く。ウィンドウはそのまま残る。
- 16 ビットの表示モードを決めるときは、最後のエラーが一度 ERROR_ACCESS_DENIED になる。呼び出しの後は 0。
- 測っていないもの: 隠れたウィンドウを排他にする動き (sake は隠れたウィンドウの大きさと重なりを替えない)。

## 画面の明るさの表 (guest/ddramp.golden、GPU のある PC で取った)

- SetGammaRamp は通常と排他のどちらの協調レベルでも DD_OK で、同じ主面の GetGammaRamp は決めた表をそのまま返す。
- 表は主面が持つ。主面を放して作り直すと、GetGammaRamp は画面の表 (何も変えない表) を返す。
- 画面の DC の GetDeviceGammaRamp は、決めた後も変わらない。
- 排他の協調レベルから通常へ戻しても、同じ主面は決めた表を返す。
- 排他の協調レベルを取り直すと、前の主面は失われ、表の読み書きは DDERR_SURFACELOST (0x887601C2) になる。sake は面を失わせないので、この主面でも決めた表を読み書きする。
- CI の Windows の表示アダプタは表を扱えず、読み書きは E_INVALIDARG になる (guest/windows-2025/ddramp.diff、ddgamma.diff)。
- 決めた表は、排他の全画面の主面の絵を画面へ出すときに色ごとに通す。画面に出た色を読み戻す方法が無いので、この通し方は Microsoft の文書の定め (排他の全画面で表が効く) による。

## IDirect3DDevice の Pick と GetPickRecords (guest/d3d1pick.golden、CI の Windows Server 2025、2026-12-27)

- Pick は矩形の x1, y1 の 1 画素だけを見る。場面の外でも呼べて、描かない。命令の状態は装置に残り、写した頂点は装置の範囲に入る。実行バッファの dsStatus は変わらない。
- 画面で時計回りの三角形だけが当たる。カリングと塗り方の状態は見ない。線と点は当たらない。深度で捨てず、当たった順に全部返す。
- 通常の描画の塗りの規則とは違う。頂点の行は 0 の向きへ切り捨て、行は上の頂点から下の頂点の手前まで、列は左の辺の整数部から右の辺の整数部の手前まで。
- 辺の列は 16.16、深度は 8.24 の固定小数。傾きは単精度で出して 0 の向きへ切り捨てる。一行の深度は左の端の列から数え、答えは固定小数の上の 24 ビットを 65536 で割った float。
- 下の区間へ移るとき、長い辺の列は単精度の位置から作り直し、深度は累積を引き継ぐ。下の辺が平らで高さ 1 の三角形は当たらない。
- GetPickRecords は当たりの数を返し、渡した数が足りるときだけ {bOpcode = 3、命令の並びの始めからの位置、深度} の 12 バイトを書く。
- 上の固定小数の形は、手元の Windows 11 の d3dim.dll の計算の順を読んで確かめた。9 個の三角形の全画素が CI の Windows の答えと一致する。

## Direct3D 5・6 — 順の外れた呼び方 (guest/d3d6guard.golden、CI の Windows)

- End の前の二度目の Begin は、頂点を足した後でも DD_OK で、前の頂点を捨てて始め直す。
- End の旗は見ない (1 でも描く)。
- 索引の組の三角形の並びは、索引が 3 本未満なら E_INVALIDARG。索引の点の並びは DD_OK で何も描かない。
- 装置の頂点の組の外れた呼び方のうち、索引の組への Vertex は End の後で Windows が落ち、番号 0 の SetLightState も落ちる。

## IDirect3D の最初の版 — 実行バッファの三角形の旗と塗り方 (guest/d3d1tri.golden、CI の Windows)

- 塗り (D3DFILL_SOLID) の画素は、三角形の辺の旗とストリップの旗に依らない。線の塗りでは旗の 0x100・0x200・0x400 が描く辺を選ぶ (sake は、線と点の塗りでは三辺の全て (0x700) だけを受ける)。
- 実行バッファの中で、頂点を作る命令 (PROCESSVERTICES) より前に置いた塗り方は、その実行の描画には効かず、次の実行から効く。後に置いた塗り方はすぐ効く。

## 実行バッファの変換と光 (guest/d3d1xf.golden、CI の Windows)

- STATETRANSFORM は行列の番号を装置に覚え、PROCESSVERTICES がその時の行列の中身で変換する。次の実行にも続く。
- MATRIXMULTIPLY は一つ目の源を先に掛ける (行ベクトルの順)。MATRIXLOAD は写した後に実行を打ち切り、Execute は E_FAIL を返して dsStatus を書かない。
- STATELIGHT の材料が無ければ、法線のある頂点は白で描く。材料があれば、足した光と環境の色で照らす。
- BRANCHFORWARD は (dwStatus と mask) が value と同じかを bNegate で裏返した答えが真なら、命令の始まりから dwOffset バイト先へ飛ぶ。0 は実行の終わり。
- dwStatus は作ったときが D3DSTATUS_DEFAULT (0x01fff000) で、装置に残る。頂点を作ると、外でない面の「丸ごと外」のビットが消える。範囲の初めの値は空の箱 (2047, 2047, 1, 1)。SETSTATUS が置き直し、切り取る実行は外に出た頂点の D3DCLIP の符号を足す (全て外でも共通の符号の方は足さない)。
- drExtent は装置に残る。PROCESSVERTICES の変換は、今の箱と作った頂点の箱をそれぞれ一画素広げて合わせ、実行の答えはさらに一画素広げてビューポートに収める。
  切り取る実行の箱に入るのはビューポートの中の頂点だけで、切り取らない実行では全ての頂点が入る。三角形を描いても範囲は変わらない。

## Direct3D 6 — 法線と色の両方を持つ頂点 (guest/d3d6ncol.golden、CI の Windows)

- 材料を据えると光を当てる。材料が無ければ、光があっても頂点の色をそのまま出し、鏡面の色を足す。
- 光の状態 COLORVERTEX が 1 (作ったときの値) なら、頂点の拡散の色が材料の拡散の代わりになり、頂点の鏡面の色が材料の鏡面の代わりになる。無い方の色は材料を使う。
- 環境と放射は、頂点の色があっても材料を使う (Direct3D 7 の装置の初めの値と違う)。
- COLORVERTEX が 0 なら、すべて材料を使い、頂点の色は画素に出ない。

## 実行バッファの TEXTURELOAD (guest/d3d1texload.golden、CI の Windows)

- 記録は行き先と源のテクスチャの番号で、順に写す。大きさが違えば引き伸ばす。
- 段のあるテクスチャは、源の段の数だけ写す。行き先の段が多ければ残りは変わらない。行き先の段が足りなければ、ある段は写した上で Execute が 0x887602d5 を返す。
- 形式が違えば何も写さず Execute が E_NOTIMPL を返す。
- どちらの失敗でも後の命令と記録は実行せず、dsStatus は書かない。

## IDirect3DDevice7::Load の DXT とミップマップ (guest/ddloadxt.golden、CI の Windows Server 2025)

- HAL の装置で、システムメモリの DXT1・DXT3・DXT5 のテクスチャをビデオメモリへ写せる。塊のバイトがそのまま移る。DXT の矩形は源を塊の角まで広げ、行き先の点は塊の角へ切り下げる。範囲の検査は指定のままの点と大きさで行う。
- 段は全て写す。下の段の矩形は左上を半分に切り捨て、右下を半分に切り上げ、点は半分に切り捨てる。
- 源の段が行き先より少ないか、上の面の大きさが違えば DDERR_INVALIDPARAMS。源の段が多ければ、段の数の差だけ源の上の段を飛ばし、残りの段をそれぞれ行き先の段の左上へ写す (源の段が行き先の段より小さくても写す)。
- 下の段の矩形が面に収まらない指定では、Windows は行き先の面を Lock できなくする (sake は扱わない使い方で止める)。
- DXT1 から DXT3 への Load は DD_OK で圧縮し直される (sake は扱わない使い方で止める)。

## Direct3D 7 — HAL の明るさとアルファだけのテクスチャ (guest/d3d7halfmt.golden、CI の Windows Server 2025)

- L8 と A8L8 は色が三つとも明るさ。A8 は色が 0 (黒)。点と線形の補間、頂点を掛ける混ぜ、アルファで混ぜた画素を測った。
- ビデオメモリの X4R4G4B4・8 ビットの色表・A8P8 のテクスチャは CI の Windows Server 2025 では作れるが、guest/ddformat.golden の実機は E_NOTIMPL。sake は ddformat の記録に従うので、この三つは描かない。
- IDirect3DDevice (5・6) でのこれらの形式は測っていないので止める。

## Direct3D 7 — HAL のカラーキー (guest/d3d7halkey.golden、CI の Windows Server 2025)

- `D3DRENDERSTATE_COLORKEYENABLE` (41) が真で、テクスチャにソースのキーがあれば、キーの画素は描かれず、深度も書かない。テクスチャにキーがあっても状態が偽なら全て描く。アルファの検査はキーに影響されない。
- 比べるのは形式の色のビットとアルファのビット。X の桁は比べない。A1R5G5B5 は、最上位の桁が 0 のキーならアルファが 0 の画素だけがキーになる。
- 線形の補間は、重みのあるテクセルが全てキーのときだけ描かない。他はキーの色も混ぜる。
- 32 ビットの形式のキーを使う線形の補間は、重みの和を最も近い 8 ビットの値へ丸める (中ほどは偶数)。キーを使わない混ぜは切り捨てる。
- 測った形式は R5G6B5・X1R5G5B5・A1R5G5B5・X8R8G8B8・A8R8G8B8。他の形式、キーのアルファの桁が 0 でない指定、Direct3D 5・6 の装置、ミップマップのテクスチャは止める。

### CI の Windows と実機 (Windows 11、NVIDIA) の違い

- CI の Windows は、テクスチャの無い描画を一度すると、その装置ではキーが効かなくなる。実機は効き続ける。sake は実機に合わせて効き続ける。
- 実機の線形の補間は、重みのあるテクセルがどれか一つでもキーなら描かない。sake は CI の Windows に合わせる。
- 実機は A8R8G8B8 でキー c0ff00ff を、アルファも含めて一致する画素で透けさせる。CI の Windows は透けさせない。sake は止める。
- 実機の R5G6B5 から 8 ビットへの広げ方は、CI の Windows と 1 違う値がある。sake は CI の Windows に合わせる。

## IDirectDrawSurface::Flip の旗と目標 (guest/ddflip.golden、CI の Windows Server 2025)

- 受け付ける旗は WAIT・NOVSYNC・DONOTWAIT と、間隔の欄 (0x07000000)。ほかの桁は DDERR_INVALIDPARAMS で、面が Flip できるかを見る前に断る。DDFLIP_EVEN・ODD もオーバレイでない面では DDERR_INVALIDPARAMS (オーバレイの面は測っていないので止める)。
- 目標の面を指定した Flip は、先頭と目標の画素だけを入れ換え、ほかの裏の面は変えない。目標が無ければ連鎖を一つ回す。

## 描画の旗 D3DDP_* (guest/d3d7dpflags.golden・d3d6draw.golden、CI の Windows Server 2025)

- Direct3D 7 の DrawPrimitive・索引・strided・頂点バッファの描画と、Direct3D 5・6 の DrawPrimitive は、旗のどの値 (知らない桁も) でも DD_OK で同じに描く。D3DDP_DONOTCLIP と DONOTUPDATEEXTENTS はクリップの状態と範囲の記録だけを変える。
- Direct3D 5・6 の Begin・BeginIndexed も、旗のどの値でも DD_OK で同じに描く (d3d6draw.golden の begin flags)。
- HAL の装置は画面の座標の頂点バッファも DrawPrimitive と同じに描く。
- CI の Windows は、視点の座標の索引の描画の後の、画面の座標の索引の描画で壊れた絵を描く。sake は正しく描くので、guest は画面の座標の描画を先に測る。
- 装置は最後に描いた頂点バッファの参照を持ち続けることがあるので、描画の後のバッファの Release の答えは比べていない (sake は持たない。測っていない)。

## Direct3D 7 の HAL の装置の、座標の変換と光 (guest/d3d7halxf.golden、CI の Windows Server 2025)

- HAL の装置は、変換する頂点 (D3DFVF_XYZ) の三角形・線・点を、CI の Windows と同じに描く。33 回の描画の約 3,090 画素のうち 3 画素だけ違う (交わる線、テクスチャの三角形、頂点のフォグの各 1 画素。丸めの境目)。違う場所と両方の値は guest/d3d7halxf.apart に固定し、値が変わる・増える・無くなると試験が落ちる (こた 2027-01-02 がこの 3 画素に限って認めた)。

## Clear の知らない旗 (guest/d3d7draw.golden・ddzdraw.golden・d3d6odd.golden、CI の Windows Server 2025)

- IDirect3DDevice7::Clear と IDirect3DViewport3::Clear2 は、TARGET (1)・ZBUFFER (2)・STENCIL (4) のどれも無ければ E_INVALIDARG で、ほかの桁は無視する。深度の面が無いのに 2 か 4 があれば D3DERR_ZBUFFER_NOTPRESENT、ステンシルの無い面に 4 があれば D3DERR_STENCILBUFFER_NOTPRESENT で、描画先も塗らない。
- IDirect3DViewport の Clear は 1 と 2 だけを見る。どちらも無ければ E_INVALIDARG。深度の面が無い時、2 だけなら DD_OK で何も塗らず、2 と知らない桁 (4 を含む) の組は E_INVALIDARG。

## 付いた面のある面の DuplicateSurface (guest/ddupattach.golden、CI の Windows Server 2025)

- 深度の面を付けた面、付けられた深度の面、Flip の連鎖の先頭、ミップマップの上の段は写せる (DD_OK)。写しに付いた面は無い。連鎖の先頭の写しは能力の語はそのままで、DDSD_BACKBUFFERCOUNT と裏の面の数が無くなる。
- Flip の裏の面とミップマップの下の段は DDERR_CANTDUPLICATE。
- CI の Windows は写しの Lock で落ちる (深度の面を付けた面の写しで確かめた)。sake は同じ画素を見せる。
