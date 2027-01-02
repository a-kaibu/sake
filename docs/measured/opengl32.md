# opengl32 と gdi32 の画素の形式を Windows 実機で測った規則

3D の装置の無い Windows (windows-2025) の「GDI Generic」1.1.0。

## 公開する名前 (guest/exportsgl.golden)

- opengl32 は 368 個 (OpenGL 1.1 の 336 個と、wgl・Glmf・glDebugEntry)、glu32 は 52 個。gluErrorStringWIN は無い (glu.h だけにある)

## 形とラスタの位置と光 (guest/gldraw.golden)

- 点と、線の点の所は、窓の座標に 40960 を足して縦を 1/256 下げた単精度の数を切り捨てた画素。縦は上から数える
- 切り取りの座標の w が 0 なら、その逆数を 0 とする ((0, 0, 0, 0) は窓の中央)
- glRasterPos が見えない位置になると、使えない印だけが変わり、色・座標・距離・所は残る。使える位置の色は 0 から 1 に止める。
  どちらでも、今の色は成分の倍率を一度往復する
- ラスタの位置のテクスチャの座標は、今の座標にテクスチャの行列を掛けたもの
- 法線の行列は、光の計算か球の写像のある頂点で初めて作る。glRasterPos は光の計算が入っているときに作り、そうでなければ、まだ一度も作って
  いない間は、法線をそのまま使う (GL_NORMALIZE も掛けない)。一度作った後は、今の行列の法線の行列を使う (guest/gltexenv.golden の raster)
- 球の写像は、目の座標の長さ・向き・法線との内積を倍精度で続け、反射の向きで単精度にする
- 単位の向きは v × (1 / √(v・v))。円錐の外は、向きとの内積が角度の余弦 (倍精度で計算して単精度にする) より小さいか 0 以下のとき
- 弱まりは 1 / ((k0 + k1 × 長さ) + k2 × 長さ × 長さ)。分母が 0 なら弱めない
- 累乗 e は 255 等分の表で引く。表は 0.0005 の e 乗根から 1 まで。その下は 0 で、内積が 1 を越えるときは 1
- 足す順: 放射 + 場面 × 環境光から始める。全ての光が、無限に遠く、円錐が無く、見る点が遠いときは、全ての光の環境光を先に足し、光ごとに
  鏡面・拡散の順に足す。他の光が一つでもあれば、光の順に、そういう光は環境光・鏡面・拡散の順に、他の光は ((環境光 + 鏡面) + 拡散) × 弱まりを足す
- 番号の光は、拡散と鏡面の明るさ (0.3・0.59・0.11) の和から (環境光 + (1 − 鏡面) × (拡散 × (拡散の番号 − 環境光の番号))) + 鏡面 × (鏡面の番号 −
  環境光の番号)。鏡面の番号を越えない
- x64 のプログラムが負の番号の要素を配列から読むと (glArrayElement(-2))、番号は符号拡張されず、Windows は access violation で落ちる。
  sake は x64 の負の番号を拒む (glDrawArrays の負の first も同じ)。32 ビットでは手前の要素を読む

## 描く先の面 (guest/gldib.golden・guest/gldither.golden・guest/glshare.golden・guest/glfault.golden)

- DIB への行の順はメモリの順。上から並ぶ DIB (高さが負) では、GL の一番下の行がメモリの先頭の行に入り、絵は画面で上下が逆になる
- 16 ビットの DIB は、5-6-5 なら緑が 6 ビット。4 ビットの DIB は色の表を見ずに 16 色の番号を書き、黒でない色は明るい 8 色 (8 を足した
  番号) になる。読むときは暗い 8 色も灰色 (7 と 8) も黒
- 色の番号の形式でも、32・24・16 ビットの面には DC の論理パレットの色が入る (成分は面のビット数へ切り捨て)。パレットに無い番号は黒。
  読むときは同じ色の番号 (32 ビットの画素の上の 8 ビットは見ない) で、パレットに無い色は 0。8 ビットと 4 ビットの面には番号がそのまま入る
- 32 ビットの形式のアルファは DIB の上の 8 ビットではなく別の面にあり、初めの値は決まっていない。DIB の上の 8 ビットには 0 を書く
- DC の切り取る領域は、GL の描く所を狭めない
- 奥行き・ステンシル・累積・アルファの面は DC ごとにあり、同じ DC の文脈どうしで同じ。DC のビットマップの大きさが変わると左上を揃えて
  値が残り、増えた所の値は決まっていない
- ラスタの位置の縦は面の上からの長さで持たれる。DC のビットマップの高さが変わると、窓の座標の y は高さの差だけ動く (glPushAttrib の
  積んだ位置も)。窓と、はさみの矩形は変わらない
- wglMakeCurrent は、同じ DC と文脈でも、ラスタの位置の y だけを、その DC の面が前に使われたときの高さの一番下へ戻す (x は残る)。
  高さが同じなら y は 0。初めて付ける文脈の窓と、はさみの矩形も、その前の大きさになる
- ディザの 4 × 4 の表は、面の一番上の行から数える。glClear のアルファはどの面でもディザを受けず、255 倍を切り捨てる
- 端数のある番号の glClear は、32 と 24 ビットの面とディザの無いときは四捨五入 (255.5 からは 0)。他の面では色と同じディザの値を足して
  切り捨てる。16 ビットの面で番号の全てのビットを書くときは、色の代わりに、一つ前の番号の色の上の 8 ビットが下の 8 ビットに入る
- 4 ビットの面で番号のビットか、色の成分の一部だけを消すときは、ディザの表の列が画素でなくバイトごとに 1 つ進む。右の画素はそのバイトの列、左の画素は
  前のバイトの列 (始めの左の画素は 1/2)、終わりの左だけの画素はそのバイトの列を使う
- 5-6-5 の DIB では GL_GREEN_BITS は 6
- SwapBuffers は裏の面をウィンドウへ写し、裏の面はそのまま。重ねの面の番号では何も写さない。見えていないウィンドウの前の面は 0 と読める
- glPushAttrib は画素の表を積まない。glPixelMapuiv の最も大きい値は 1 より 4 ulp 大きく残り、glGetPixelMapuiv は 0xffffff00 と読む

## 混ぜて描く (guest/glblend.golden)

- 8 ビットの成分の面では、描く色を 8 ビットに丸めずに単精度で混ぜて切り捨てる。点は、面にアルファがあっても無くてもこの道
- アルファの無い面の (SRC_ALPHA, ONE_MINUS_SRC_ALPHA) の線と多角形、(SRC_ALPHA, ONE) の線は、描く色とアルファを 255 倍して切り捨てた整数
  `s`・`a` と面の値 `d` で計算する。線は `(s * (a - 1) >> 8) + d'`、多角形は `((s - 1).max(0) * (a - 1) >> 8) + d'`。`d'` は ONE_MINUS なら
  `d * (256 - a) >> 8`、ONE なら `d`。`a` が 0 なら積は -1 になり、面の値から 1 引いた色になる (kikizake の opengl の blend-alpha-0)

## 状態の変え方と読み方 (guest/glstate.golden・guest/glset.golden・guest/glcalc.golden)

- 数の変え方: 浮動小数点数から整数は四捨五入 (半分は 0 から遠い方)。範囲の外と NaN は 0x80000000。glPixelStoref の真偽の値だけは 0 へ寄せる
- glClearIndex は 1/16 の固定小数点へ 0 の方へ寄せ、番号のビットだけを残す (-0.09 は 255.9375)。glIndex はそのまま覚えるが、
  ラスタの位置の番号と光の番号は整数の部分の、面の番号のビット (8 か 4) だけを残す (8 ビットの面で -0.25 は 255.75、300.7 は 44.7。4 ビットの面で 254.75 は 14.75、ゲスト glindex)。32 ビットの整数に入らない番号は
  2 の 31 乗を足した値になる
- 光・場面・放射の色は、成分の倍率 (255) を掛けて覚える。光の計算はその値を使い、読むと逆数を掛ける (0.2 は 0x3e4cccce と読める)
- 逆行列は単精度の余因子から作る。行列式は始めの列で展開し、足す順は 2・3・1・0 番目の列。負の符号の余因子は始めの項を最後に足す
- 逆行列は要るときに作り、行列の積み場の場所ごとに覚える。逆の無い行列では、その場所で最後に作った逆行列がそのまま使われる。
  glLoadIdentity は覚えた逆行列も単位行列にする
- 円錐の向きは、渡されたままの光の位置を通る面の式 (四つ目の係数が -(向き・位置)) として逆行列の転置を掛けた、始めの三つの係数
- 光の位置は列を順に足した積。x と y だけを混ぜる行列では、x と y の平行移動に w を掛けずに先に足す
- glFrustum は面の間の三つの差を単精度に丸めてから割る。glOrtho は最後に一度だけ丸める。長さ 0 の軸の glRotate は軸を縮めない
- 1 変数の評価器の 9 個と 2 変数の 9 個は、それぞれ最後に入っている一つを glDisable で切れない (glPopAttrib では切れる)
- glBegin と glEnd の間: glGetError は GL_INVALID_OPERATION を答え、覚えていた誤りもそれに替わる。glGetString は誤りにならず答える。
  glFlush と glFinish も誤りにならない

## 画素の形式と描画の文脈 (guest/pixfmt.golden・guest/pixopen.golden・guest/wglctx.golden)

- 形式は 36 個。ChoosePixelFormat の離れ方は、二枚の面を求めて一枚 2、累積が足りない 3・余る 1、色の種類 2、色のビット 1、アルファが
  無い 2・足りない 1、奥行きが足りない 7・余る 16 ビットごとに 1。ウィンドウ・ビットマップ・GDI の旗だけは満たさない形式を選ばない
- opengl32 が載っていないとき、gdi32 は呼び出しの間だけ opengl32 を読み込む。成功しても最後のエラーは ERROR_INVALID_PARAMETER で、
  選んだ形式は残らない
- wglMakeCurrent の失敗は、消した DC のときを除いて今の文脈を外す。wglShareLists に同じ文脈を二つ渡すと Windows が落ちる

## 触れられない番地 (guest/glfault.golden)

- glReadPixels・glDrawPixels・glGetPixelMap は、触れられない番地に当たるまでの値を書き、描く。glBitmap は画像を全て読んでから描くので
  何も描かない。画像が NULL でも、描く所があれば読んで落ちる
- glGetPolygonStipple は、全てのビットを書くバイトを読まずに一バイトずつ書く (落ちるのは書く違反)。glReadPixels の一ビットの画像は、画素の無い
  ビットのあるバイトだけを先に読む
- glPixelMap は後ろの値から読む (NULL へ 4 個の単精度なら、落ちる番地は 0xc)
- opengl32 の中で落ちた例外をアプリが捕まえても、次の GL の関数がプロセスを 0x80000003 で終わらせる

## テクスチャを貼った画像 (guest/gldecal.golden)

- テクスチャは glDrawPixels・glBitmap・glCopyPixels の画素にも、ラスタの位置の座標で貼る
- 霧は、テクスチャの無い glDrawPixels と glCopyPixels の画素には掛からない。glBitmap の画素と形には掛かる
- Alpha・Luminance・LuminanceAlpha・Intensity のテクスチャを GL_DECAL で合わせる (色が変わらない) ときも、画像と写しには霧が掛からない
- 色の番号の面に、番号・ステンシル・奥行き以外の画像を描くと GL_INVALID_OPERATION
- 色を変えないテクスチャを貼った点・線・多角形は、貼らないときと同じに描く (霧は角の色に掛ける)
- 色を変えるテクスチャは、多角形と矩形 (guest/gltexdraw.golden)、点・線・輪郭・滑らかな多角形 (guest/gltexshape.golden、guest/gltexline.golden) に貼る
- 点は常に広げ方で拾う。滑らかでない点は座標を q で割り、滑らかな点は割らない
- 文脈は、テクスチャの座標の一画素あたりの変わり方を持ち続ける。塗る三角形は横と上の値を、線は横の値だけを書き、線と滑らかな三角形はそれで段を選ぶ
- 線の傾きは、切り取りの面と視錐台で切った後の端から作る (切る前の端から作ると、丸めで画素が 1 違う)
- テクスチャのバイトは 255 で割った値で拾う (255 の逆数を掛けると、点の色が 1 違うことがある)
- アルファの無い色 (RGB・Luminance) のテクスチャで置き換える形は、混ぜなければ頂点のアルファが 0 になり (検査も面のアルファも 0 を見る)、混ぜるときは頂点のアルファのまま (`guest/gltexdrop.c`)
- 32 ビットの面に、内部形式 3・4 のようなバイトで持つテクスチャを速い道で貼ると、色の無いバイトは前の値のまま残り、(SRC_ALPHA, ONE_MINUS_SRC_ALPHA) で混ぜる重みはテクセルの 4 番目のバイトになる (`guest/gltexdrop.c`)
- 平らに塗る多角形の霧は、色を選んだ後に角ごとに掛ける
- 画像を描く横の位置には、GL_CURRENT_RASTER_POSITION で読める単精度の座標を使う

## 表示リスト (guest/gllist.golden)

- リストの中身は、呼んだときに引数を確かめる。大きさの決まらない画素の引数など、作るときに分かる誤りは、誤りだけを取っておく。
- 取っておいた誤りは、覚えている誤りが無いか GL_INVALID_OPERATION のときだけ記録する。それ以外の誤り (前の GL_INVALID_ENUM など) は残る。
- リストを呼んでいないときの glCallLists の引数の誤りは、前の誤りを替える。
- glBegin と glEnd の間で呼んだリストの中の誤りは、GL_INVALID_OPERATION より、取っておいた引数の誤りが残る。
- 作り方・名前・呼び出しの深さ (64)・取っておく時と値を読む時は、guest/gllist.c の各項目を参照。

## 頂点の配列 (guest/glarray.golden)

- glBegin と glEnd の間では、gl*Pointer・glEnableClientState・glDisableClientState・glInterleavedArrays・glPushClientAttrib・glPopClientAttrib・glGetPointerv は GL_INVALID_OPERATION で、何も変えない。
- glDrawArrays と glDrawElements は、数が 0 なら何も行わず (今の色も変わらない)、glDrawElements の番号の型も確かめない。つなぎ方の語は確かめる。
- glInterleavedArrays は GL_V2F より小さい語を GL_INVALID_ENUM で拒むが、GL_T4F_C4F_N4F_V4F より大きい語は拒まない。表の後のメモリを形として読み、覚える配列は語ごとに決まらないので、sake はそこで止める (`Opengl32Case::WeavePastTable`)。

## glu32 の行列と投影と文字列 (guest/glumatrix.golden・guest/loadglu.golden)

- gluPerspective の余接は x87 の FSIN・FCOS (66 ビットの π) で求める。手前と奥が同じ、比が 0、正弦が 0 なら何もしない。
- gluLookAt は単精度で向きを作り、長さ 0 の向きはそのまま (NaN にしない)。行列を掛けた後、glTranslated と同じく目の位置の逆へ動かす。
- gluPickMatrix は幅か高さが 0 以下なら窓も読まずに何もしない。移動 (glTranslatef) の後に倍率 (glScalef) を掛ける。
- gluUnProject の逆行列は部分の軸を入れ替える掃き出し法。窓の幅が 0 でも失敗せず、数でない答え (0xfff8000000000000) を書いて 1 を返す。
- 行列の関数は、glBegin と glEnd の間では中の呼び出しが GL_INVALID_OPERATION で何も掛けない。表示リストにも取り込める。
- gluErrorUnicodeStringEXT は GL_TESS_ERROR7・8 (100157・100158) で、100151・100152 の狭い文字の文の番地を返す (gluErrorString は空の文)。
- gluGetString は版が "1.2.2.0 Microsoft Corporation"、拡張が "GL_EXT_bgra"、他の名前は NULL。
- glu32 を読み込むと opengl32 も読み込まれ、最後のエラーは opengl32 を読み込んだときと同じ。

## glu32 の画像の拡大縮小とミップマップ

guest/gluimage.c (Windows 実機) で測った規則。

- 画素は一度 16 ビットの成分にして計算する。符号の無い 8 ビットは 257 倍、符号の付いた 8 ビットは 516 倍、符号の付いた 16 ビットは
  2 倍、32 ビットは上の 16 ビット (符号の付いた型は 15 ビット右へ)、単精度は 65535 倍して整数にした下の 16 ビット。色の番号と
  ステンシルの値は倍率を掛けない (小数の番号が 32 ビットの整数の範囲を超えれば 0)。戻すときは逆の倍率で切り捨てる。
- gluScaleImage は、縦横とも丁度半分なら 2×2 の平均の四捨五入。他は、出力の画素の中心を合わせた、幅が「比」の区間が覆う面積で
  重みを付けた平均の切り捨て (全て単精度)。広げる軸は幅を 1 にして、画像の端を反対の端へ回り込む。
- 一画素が一ビットの画像は、行に (幅 × 成分の数) のビットを並べる。飛ばす画素と行の長さも成分の数の倍になる。
- 大きさのどれかが 0 なら何もしないで 0。負の大きさは 100901、知らない形式と型は 100900。
- gluBuild1D/2DMipmaps は、辺を一番近い 2 のべき乗 (間は上、1024 まで) にして、一画素まで半分にした段を、16 ビットの符号の無い型で
  glTexImage に渡す。段の平均は、縦横とも縮むなら 4 画素の四捨五入、片方の軸だけなら 2 画素の切り捨て。
- gluScaleImage と gluBuild*Mipmaps は、引数を断らなければ、覚えていた GL の誤りを取り出して捨てる (後の glGetError には自分の誤り
  だけが残る)。引数を断るときは残る。
- gluBuild*Mipmaps は GL_DEPTH_COMPONENT と GL_STENCIL_INDEX を 100900 で断る。glBegin と glEnd の間は 0x505 を返し、
  GL_INVALID_OPERATION を記録する。


## glu32 の立体 (球・円柱・円盤)

Windows の glu32 が opengl32 に出す呼び出しを引数のビットまで測った (guest/gluquadric.c、輸入の表を差し替える)。計算は sake-gl の `glu::quadric`。

- 出すのは glNormal3f・glTexCoord2f・glVertex3f・glBegin・glEnd だけ。
- 周の分割の数は 239 で打ち切る。球は軸の向きの分割の数も 239 で打ち切るが、円柱の stacks と円盤の loops は打ち切らない。
- 角は単精度に丸めてから、倍精度の正弦と余弦を求める。球の頂点は半径を掛けてから丸める。
- 円柱の半径の差は単精度、長さは倍精度の和の平方根を単精度にする。内向きでも法線の z の向きは変わらない。
- 塗った球でテクスチャが無ければ、両端は扇。南の扇の前の法線は、経度の表の stacks 番目を使う。
- 一周より大きい回る角は一周。負の回る角は初めの角をずらす。
- 範囲の外の引数は GLU_INVALID_VALUE (100901)、知らない番号の設定は GLU_INVALID_ENUM (100900) を GLU_ERROR の関数に知らせる。NULL の GLUquadric は access violation。
- 球と円柱の、法線が面ごと (GLU_FLAT) の塗り以外の描き方は、値を入れていないメモリが法線になる (同じ呼び出しでも前の呼び出しで変わる)。sake はこの描き方で止まる。

## wglGetProcAddress と拡張の関数 (guest/wglproc.golden・guest/wglext.golden)

- 文脈が今のもののとき、wglGetProcAddress が番地を返すのは七つだけ: glAddSwapHintRectWIN、glColorSubTableEXT、glColorTableEXT、
  glDrawRangeElementsWIN、glGetColorTableEXT、glGetColorTableParameterfvEXT、glGetColorTableParameterivEXT。大文字と小文字を区別し、
  成功は最後のエラーを変えない。他の名前は NULL と ERROR_PROC_NOT_FOUND。OpenGL 1.1 の関数の名前も返さない。
- 文脈が無ければ、名前を読まずに NULL と ERROR_INVALID_HANDLE (NULL の名前でも落ちない)。文脈があるときの NULL の名前は access violation。
- wglGetDefaultProcAddress は文脈が無くても同じ番地を返し、無い名前は ERROR_PROC_NOT_FOUND。NULL の名前は access violation。
- glDrawRangeElementsWIN の誤りの順は glDrawElements と同じで、番号の型の前に、終わりが始めより小さい範囲の GL_INVALID_VALUE (数が 0 でも)。
  番号が範囲の外だと、呼び出しの中で access violation になる (sake は扱わない使い方として止める)。
- glAddSwapHintRectWIN は、次の入れ替えで写す所を四角の和にする。四角は窓で切り、大きさが 0 以下か窓の外だけのものは無いのと同じ。残る四角が
  一つも無ければ全面を写す。知らせは窓ごとで、入れ替えで消え、今の文脈を替えても残る。誤りは glBegin と glEnd の間の GL_INVALID_OPERATION だけ。
- 知らせは表示リストに入らない。GL_COMPILE で作っている間は行いもせず、GL_COMPILE_AND_EXECUTE では行う。

## ドライバーのある機械の拡張の関数 (guest/gl2callbuffer.golden・guest/gl2callshader.golden・guest/gl2callattrib.golden)

- wglGetProcAddress が返す 1.1 の拡張の関数は glColorSubTableEXT だけ。色の表を持たないので、呼ぶと GL_INVALID_OPERATION。
- wglGetDefaultProcAddress は 2.x の関数を返さない。
- glIsProgramARB と glGetProgramivARB は ARB の組み立て言語のプログラムのもので、GLSL のプログラムには 0 を答え、誤りにしない。
- GL_DEPTH_STENCIL_ATTACHMENT に色のレンダーバッファーを付けると GL_INVALID_OPERATION。
- 片方の段だけのプログラムもリンクでき、一様変数の場所を答える。
- glVertexAttrib4N*v の倍率は色と違う。8 ビットの符号付きは (2c+1) に単精度の 1/255、32 ビットの符号付きは単精度にした c の 2c+1 に 2^-32 を掛け、符号の無いものは c を 2^32-1 で割る。

## 色の表と番号のテクスチャ (guest/glcoltab.golden・guest/glpalidx.golden)

- 色の表の内部形式は RGB か RGBA (3、4、大きさ付きを含む) だけで、他は GL_INVALID_ENUM。幅は 2 の冪で、ちがえば GL_INVALID_VALUE
  (131072 の幅も受ける)。代理の表はどんな 2 の冪の幅も受け、誤りのときは前の値のまま。
- 表はテクスチャごとに持ち、初めは内部形式 GL_RGBA、幅 1、色は白。成分の大きさはどれも 8 ビットで、輝度と強度の大きさを尋ねると GL_INVALID_ENUM。
- 表は渡した色を RGBA のバイトで持つ (内部形式が RGB でも、読み戻すとアルファが残る)。画素の倍率と表の写しは、置くときにも読むときにも掛かり、
  置くときは画素の読み方の行の長さと飛ばしが効く。
- 渡す形式は RED・GREEN・BLUE・ALPHA・RGB・RGBA・BGR・BGRA だけ (他は GL_INVALID_ENUM)。一部の置き換えは、終わりが幅を越えると GL_INVALID_VALUE。
  始めが負の置き換えは表の外のメモリに書き、後でプロセスが落ちる (sake は扱わない使い方として止める)。
- 表示リストには、置く色を含めて入る (代理の表も)。尋ねる関数はすぐに行う。glBegin と glEnd の間は GL_INVALID_OPERATION。
  glPushAttrib は表を戻さない。
- 番号のテクスチャは、内部形式 GL_COLOR_INDEX1・2・4・8_EXT が 8 ビット、12・16_EXT が 16 ビットを持つ。番号は、置くときと読むときに、ずらしと
  GL_PIXEL_MAP_I_TO_I が掛かる。小数は切り捨て、-1 は全部のビット。
- 描くときは、番号の下の方のビット (表の幅 − 1 との論理積) の色を引き、引いた色を線形に混ぜる。
- 番号の段に色を置くか面から写すと GL_INVALID_ENUM。面から番号の内部形式の画像を作ると GL_INVALID_OPERATION。
- 番号の段を番号の形式で読むと番号、色の形式で読むと表の色。表の幅以上の番号を色で読むと、表の外のメモリを読んで落ちることがある
  (sake は扱わない使い方として止める)。
- 番号の段を BGRA の GL_INT・GL_UNSIGNED_INT・GL_FLOAT で読むと、他のバイトの内部形式と同じ丸めになる。

## ドライバーのある機械の OpenGL とバッファ オブジェクト (guest/gl2buffer.golden)

- 2.x の答えは、CI の Windows に Microsoft の互換パック (OpenGLOn12) を入れて測る (guests.toml の `compat = true`。パックはウィンドウの DC の
  文脈に効くので、ゲストはウィンドウと二重の面を使う)。sake は `sake run --opengl-driver` のときだけ 2.x を見せ、既定は GDI Generic の 1.1.0。
- 版の文字列は 2.1.0。バッファの関数は wglGetProcAddress から、コアの名前と ARB の名前の両方で得られる。
- 名前は束ねるまでバッファでない。何も束ねていないときの glBufferData・glBufferSubData・glGetBufferSubData・glMapBuffer・glUnmapBuffer は
  GL_INVALID_OPERATION。
- glGetBufferParameteriv は、知らない名前 (GL_INVALID_ENUM) と、何も束ねていないとき (GL_INVALID_OPERATION) に 0 を書く。
- 写しているあいだの glBufferSubData と二度目の glMapBuffer は GL_INVALID_OPERATION。glBufferData は写しを解いて中身を取り替える。
- 配列の並びは、決めたときに束ねていたバッファを指し続ける (束ねを解いても描ける)。
- 合わせるのは仕様で決まる値だけ。画素の形式の並びは GDI Generic のままで、描く先のアルファの有無は実装ごとに違うため、色だけを比べる。
- 仕様で答えの決まらない描画 (バッファの中身の外、写しているバッファの要素) は、扱わない場合 `OutsideBuffer` として止める。

## ドライバーのある機械の混ぜ方 (guest/gl2blend.golden)

- glBlendColor・glBlendEquation・glBlendFuncSeparate・glBlendEquationSeparate は wglGetProcAddress から得られる。
- ドライバーのある機械では、glBlendFunc の両側で色の係数 (GL_SRC_COLOR と GL_DST_COLOR も) と定数の色の係数が使え、アルファの係数の
  問い合わせは色の係数と同じ値になる。
- 式と定数の色は GL_COLOR_BUFFER_BIT の属性で積んで戻る。知らない式と係数は GL_INVALID_ENUM で、何も変えない。
- 画素を合わせるのは仕様で値が決まる色 (成分が 0 か最大) だけ。途中の値の丸めは実装ごとに違い、比べない。GL_FUNC_ADD と
  1.1 の係数だけのときは GDI Generic の丸めのまま。

## ドライバーのある機械の複数のテクスチャ (guest/gl2multi.golden)

- 単位は 2 つ (2.x の下限。実機の数は実装ごとに違う)。glActiveTexture・glClientActiveTexture の単位の外の語は GL_INVALID_ENUM。
- glTexCoord は、今の単位によらず単位 0 の座標を変える。GL_CURRENT_TEXTURE_COORDS は今の単位の座標を返す。
- 束ね・入り切り・合わせ方・座標の作り方・テクスチャの行列は単位ごと。GL_TEXTURE_BIT の属性は今の単位の番号も戻す。
- 座標の配列は glClientActiveTexture の向く単位ごとに入り切りする。
- 画素を合わせるのは仕様で値が決まる色だけ。ドライバーのある機械の文脈は、GDI Generic のバイトで丸める速い道を使わない
  (最も大きい色と 1 の掛け算が最も大きい色のままになる)。

## フレームバッファー オブジェクト (guest/gl2frame.golden、互換パック)

- glBindFramebuffer と glBindRenderbuffer は、配っていない名前もそのまま作る (誤りにしない)。
- フレームバッファーを結んでいるときの glDrawBuffer の GL_BACK と GL_FRONT、ウィンドウでの GL_COLOR_ATTACHMENT0 は GL_INVALID_OPERATION。
- 描く面の選び方はフレームバッファーごとに持つ。
- 色の無い (奥行きだけの) フレームバッファーは、描く面が GL_COLOR_ATTACHMENT0 のままでも GL_FRAMEBUFFER_COMPLETE。
- 完全でないフレームバッファーへの glClear、glReadPixels、描画は GL_INVALID_FRAMEBUFFER_OPERATION (0x0506) で、画素は変わらない。

## 読み書きのフレームバッファーと glBlitFramebuffer (guest/gl2blit.golden、互換パック)

- GL_FRAMEBUFFER は両方に結ぶ。描くことと描く面の問い合わせは描く側、読むことと読む面の問い合わせは読む側を使う。状態の確認も側ごとで、片方が完全でなくても他方は使える。
- glBlitFramebuffer は、色の書いてよい指定 (glColorMask) を無視し、はさみの検査は掛かる。片側に無い奥行きとステンシルは黙って写さない。
- mask の知らないビットと GL_ACCUM_BUFFER_BIT は GL_INVALID_VALUE、知らない filter は GL_INVALID_ENUM。奥行きかステンシルを含む GL_LINEAR は、画像が無くても GL_INVALID_OPERATION。

## シェーダーとプログラム (guest/gl2program、互換パック)

- 名前はシェーダーとプログラムで一つの並び。無い名前は GL_INVALID_VALUE、種類の違う名前は GL_INVALID_OPERATION。
- 何も付けないプログラムのリンクは成功し、使える。
- 付いているシェーダーと使っているプログラムは、消しても残り (DELETE_STATUS が 1)、外すかやめると消える。
- 二度付けるのは GL_INVALID_OPERATION。
- 読める書き方の外のソースの glCompileShader は、扱わない使い方にする。
- 型の合わないもの、書けない所への代入、画素の段の attribute、予約の名前は、コンパイルに失敗する (guest/gl2types.golden)。`int` の値が `float` の値になるのは 1.20 から。
- 頂点と画素の両方のシェーダーを持つプログラムの描画は、画素が互換パックと一致する (guest/gl2draw.golden)。片方だけのプログラムの描画と、選んだままの glRasterPos・画像の描画は、扱わない使い方にする。
- 一様変数の場所は、リンクできたプログラムにだけ聞ける (できていなければ GL_INVALID_OPERATION)。無い名前と固定の行列は -1。置いた値はプログラムに残り、リンクし直すと 0 に戻る (guest/gl2uniform.golden)。
- glUniform は、-1 の場所と数 0 は何もしない。型か個数の合わない呼び出し、無い場所、使っているプログラムが無いときは GL_INVALID_OPERATION、負の数は GL_INVALID_VALUE。
- 行列の組み立ては、一つの数なら対角、複数なら列の順。行列からの組み立ては 1.20 からで、他の引数と並べられない。大きさの違う行列とベクトルの演算は失敗する (guest/gl2matrix.golden)。
- 組み込み関数の引数の型の決まりに合わない呼び出しは、コンパイルに失敗する。`int` の引数は 1.20 からだけ `float` になる。プログラムの画素の段の色は、255 倍を単精度に丸めた値を、8 ビットの成分の最も近い整数にする。真ん中の値は偶数の側 (guest/gl2builtin.golden、guest/gl2deriv.golden)。
- `sin`・`cos` は Direct3D の `sincos` と同じ計算 (docs/measured/d3d11.md)、`tan` はその商。定数の引数も頂点の段も同じ色になる (guest/gl2wave.golden)。
- `#version` はコメントの他の何より前にだけ書ける。`#error`・知らない指令・`#include`・`#extension all : require`・対にならない条件の指令は、コンパイルに失敗する。知らない拡張の enable・warn と `#pragma` は読み飛ばされる (guest/gl2define.golden)。
- 利用者の関数。宣言の前の呼び出し、再帰、二度の定義、答えの型だけが違う多重定義、値を返さない関数、定数や一様変数や式を `out` に渡す呼び出しは、コンパイルに失敗する。定義の無い原型はコンパイルに成功し、呼ぶとリンクに失敗する。1.20 だけが引数の `int` を `float` にする。返す値は 1.20 でも変換しない。`half` などの予約語は関数の名前にできない。互換パックは大域の変数と同じ名前の関数をコンパイルするが、仕様は許さないので sake は読まない (guest/gl2function.golden)。
- `int`・`bool` と分岐。条件が `bool` でない `if` と `?:`、ベクトルの大小、`int` と `float` の混ぜ書き (1.10)、`%` とビットの演算 (1.30 から)、`bool` の四則、`const` への代入と定数式でない初めの値、`{ }` の外から中の名前を使うことは、コンパイルに失敗する (guest/gl2flow.golden)。
- 繰り返し。`break` と `continue` は繰り返しの中だけに書ける。`for` の中身は初めの文と同じ名前の範囲で、`while` と `do` の中身は外の名前を隠せる (guest/gl2loop.golden)。
- コンパイルの成否の並び (guest/gl2glsl.golden)。知らない型や関数の名前、他の段の出力への代入、`gl_FragCoord` への代入、`gl_FragColor` と `gl_FragData` の両方、`precision`、1.10 の一様変数の初めの値は失敗する。ベクトルの組み立ては、最後の引数の余る成分を捨て、丸ごと使わない引数は失敗する。
- 配列 (guest/gl2array.golden)。長さが 0 か整数でない宣言、整数でない番号、範囲の外の書かれた番号 (負の番号も)、1.10 の初めの値と `.length()` はコンパイルに失敗する。
- 配列の一様変数の場所 (guest/gl2uniarray.golden)。`name[]` は `name[0]` と同じで、配列でない名前にも `[0]` が書ける。先頭の 0 のある番号と範囲の外の番号は -1。配列への glUniform は、後ろにはみ出す組を捨てる。
- `texture2D` (guest/gl2texture.golden)。単位の今の 2D のテクスチャを Direct3D の標本の規則で引く。段の揃っていないテクスチャは黒で不透明。`sampler2D` の一様変数には glUniform1i だけが置け、glUniform1f は GL_INVALID_OPERATION。
- 汎用の頂点属性 (guest/gl2attrib.golden)。番号 0 は頂点の位置と同じもので、glVertexAttrib(0, ...) は頂点を渡す。`gl_Vertex` を読まない段の属性は 0 から場所を割り当てる。

## `gl_FragCoord`・`gl_FrontFacing`・`gl_FragData` (guest/gl2coord)

- `gl_FragCoord.x`・`.y` は画素の中心 (左下が原点)。点と線の画素も同じ。
- `gl_FrontFacing` は多角形の面の表裏 (点や線で塗る形も同じ)。線と大きさ 1 までの点は表、1 より大きい点は裏。
- `gl_FragData[0]` は `gl_FragColor` と同じ面に書く。
- `gl_FragCoord.z`・`.w` は下の 1〜2 ulp を出す順が分かっていないので、読むシェーダーは断る。二つの三角形の全ての画素を測って分かったこと:
  - `.w` は、割る数の逆数を画素に広げた値を二度逆数にした値に近い (一度より合う画素が多い)。
  - `.z` と割る数の逆数は、三角形の一つの角を元にした単精度の平面 (面積の逆数を掛けた傾き、積和を一度の丸めで求める順) で 8〜9 割の画素が合う。元にする角と足す順の一つに決まらず、残りは 1 ulp 違う。割る数がそろった三角形でも同じ。
  - sake の Direct3D 10/11 の平面の順 (角でなく画素の原点を元にする) では 6 割ほどしか合わない。

## 固定の行列 (guest/gl2builtins)

- 有効な一様変数の一覧では、`gl_ModelViewProjectionMatrix`、`gl_ProjectionMatrix`、`gl_ModelViewMatrix` の順に、利用者の一様変数より先に並ぶ。場所は -1。
- `gl_ProjectionMatrix * vec4(0.0)` のように答えに関わらない読み出しは、一覧に出ない。

## `gl_Normal`・`gl_NormalMatrix` (guest/gl2normal)

- `gl_Normal` は頂点ごとの今の法線そのまま (GL_NORMALIZE を掛けない)。
- `gl_NormalMatrix` の作り方は、行列の場所が覚える形で決まる (guest/gl2inverse.golden)。単位行列はそのまま、拡大と平行移動だけなら対角の逆数、下の行が (0, 0, 0, 1) の行列は、向きごとの拡大かゆがみがあれば 3x3 の余因子、同じ拡大なら転置を長さの二乗で割り、回転だけなら転置。他は、行を下から選び替える単精度の掃き出し法。
- 形は掛けた呼び出しの種類で決まり、glLoadIdentity は種類を消さない。glLoadMatrix (今と同じ行列なら何もしない) と glMultMatrix の後は、次に描くときに行列の中身から数え直す。
- 一覧の順は、法線の行列、投影とモデルビューの積、投影、モデルビュー。属性は、座標 (後の単位から)、色、法線、位置。

## `texture2DProj` (guest/gl2proj)

- 座標は `vec3` なら `xy / z`、`vec4` なら `xy / w` で引く。

## GLSL の 1 次元テクスチャ (guest/gl2texture1d)

- `texture1D`・`texture1DProj` は単位の今の 1D のテクスチャを引く。`texture1DProj` は `vec2` なら y、`vec4` なら w で x を割る。
- 同じ単位を `sampler1D` と `sampler2D` の両方が指すと、描画は GL_INVALID_OPERATION で何も描かない。
- 同じ名前のテクスチャを複数の単位に束ねると、glTexParameter の値はどの単位からも見える。

## GLSL の段を指すテクスチャの引き方と頂点の段の標本 (guest/gl2vtexture)

- 頂点の段の単位は 32 個 (GL_MAX_VERTEX_TEXTURE_IMAGE_UNITS)、両段の合わせて 160 個。
- 頂点の段の `texture2D` は段 0。`texture2DLod`・`texture2DProjLod` (`1D` も) は指した段を引き、縮める見つけ方が段を選ぶときは段の間で丸める (段の間も混ぜる見つけ方は混ぜる)。
- 段を選ばない縮める見つけ方では、指した段が 0 より大きくても広げる見つけ方で段 0 を引く (段を範囲に止めてから決める Direct3D の規則)。
- 画素の段の `texture2DLod` は `#extension GL_ARB_shader_texture_lod` が無いとコンパイルに失敗する。あれば指した段を引く。

## GLSL の構造体 (guest/gl2struct)

- 一様変数の名前は欄ごとで、`lamp.tone.color`、配列の欄は `lamp.weight[0]`。構造体と途中の欄の名前の場所は -1。
- 欄の一つでも読む構造体の変数は、全ての欄が有効になり、配列の欄の大きさは宣言した数になる。どの欄も読まない変数は一覧に無い。
- 全体の代入と組み立ては、右辺の全ての値を取ってから書く。
- 初めの値を書かない変数を使う式は、実機では式ごと 0 になる (`none + 0.5` も 0)。

## GLSL の初めの値の無い変数 (guest/gl2undef)

小数の変数を値を書く前に読むと、値は翻訳器の最適化で決まる (測った時の `first` は 0.375)。

- `first + none` と `none + 0.5` は 0、`none * 0.0 + 0.5` は 0.5、`max(none, first)` と `min(none, first)` は `first`。
- `first > 0.25 ? none : 0.5` は 0.5。片方の道だけで書いた変数は、書かない道でもその値になる。
- `int` と `bool` は 0。

sake は、値を書いていない小数か、道によって書かない整数と真偽値を読むシェーダーを読まない。配列は、どこかの要素を書いた後は読む。
- 構造体は関数の `in`・`out`・`inout` の引数と答えにできる。値は欄ごとに写る。構造体の答えは、全体の値を置く所 (初めの値、代入、`return`、呼ぶだけの文) で読み、引数や式の中では読まない。
- 構造体の配列は要素ごとに扱う。一様変数の名前は `lamps[1].color` で、要素ごとに欄の順に並ぶ。読む一番後ろの要素までの全ての要素が、全ての欄とともに有効になる。`lamps` と `lamps[0]` の場所は -1。配列の全体の写しと、配列の欄を持つ構造体の配列は読まない。

## 2.x より後の版と ARB の関数 (guest/gl2later.golden、guest/gl2alias.golden)

- ARB_shader_objects のシェーダーとプログラムは一つの「もの」として扱える。GL_OBJECT_TYPE_ARB は 0x8B48 (シェーダー) か 0x8B40 (プログラム)。
  無い名前の問い合わせと glDeleteObjectARB は GL_INVALID_VALUE、glGetInfoLogARB は GL_INVALID_OPERATION。
- wglGetProcAddress が返す ARB と EXT の名前は guest/gl2alias.golden の通り (ARB_shader_objects の関数は ARB の名前だけ)。
- glGenerateMipmap の段は、前の段を画素の中心を合わせた双線形で縮める。位置は 1/256 に丸め、値は偶数の側に丸める。画像の無いテクスチャは
  GL_INVALID_OPERATION。RGB の段のアルファは 1。内部の形式が 4・5 ビットなどのもの (RGBA4・RGB5・RGB5_A1・RGB10_A2・R3_G3_B2) は
  その精度で持つので、sake は読まない使い方にする。
- glFramebufferTexture は 1 次元のテクスチャも付けられる。無いテクスチャは GL_INVALID_VALUE (glFramebufferTexture2D は
  GL_INVALID_OPERATION)。名前が 0 なら段を見ずに外す。
- glGetStringi は glBegin の間は NULL で GL_INVALID_OPERATION。GL_EXTENSIONS の他の名前は GL_INVALID_ENUM、番号の外は GL_INVALID_VALUE。

## 2 の累乗でない大きさのテクスチャ (guest/gl2npot.golden、互換パック)

- どの長さの辺も受け付ける (1D・2D・確かめるだけの先・glCopyTexImage)。GDI Generic の 1.1 は 2 の累乗だけ。
- 繰り返しは幅の余り。段の大きさは半分 (切り捨て、1 まで) で、glGenerateMipmap も同じ並びを作る。
- 縁のある画像は縁を捨てて内側だけの段にする。幅・高さは内側、GL_TEXTURE_BORDER は 0、glTexSubImage の -1 は GL_INVALID_VALUE。
  確かめるだけの先は、縁を含む大きさのまま答える。
- RGB の段の glGetTexImage は、渡した画像にアルファがあっても 1 を返す。
- 混ぜる見つけ方の間の値は、丸めが実装ごとに違うので比べない。

## 画面の差と行列の転置と直積 (guest/gl2deriv.golden、互換パック)

- `dFdx`・`dFdy`・`fwidth` は 2 × 2 の画素の組で一つの値。横の差は組の上の行 (Direct3D の向き)、縦の差は組の左の列で取る。`fwidth` は二つの絶対値の和。
- 組は画面では上の行から、フレームバッファー オブジェクトでは下の行から (GL の行の番号の偶数と奇数) 作る。`dFdy` はどちらでも GL の上向きに正。
- 画面の差を使うプログラムは、面の形だけで測った。点と線と、塗らない多角形は扱わない使い方にする。
- 行列と、二つの引数と、頂点の段の画面の差はコンパイルに失敗する。1.20 からの `transpose`・`outerProduct` は 1.10 では失敗する。

## ドライバーのある機械の固定機能の色の丸め (guest/gl2round.golden、互換パック)

- 8 ビットの面の色と glClear の色は、255 倍を単精度に丸めた値の最も近い整数。真ん中の値は偶数の側。一色の形、頂点の間の色、テクスチャと色の積で同じ (GDI Generic は切り捨てる)。


## ドライバーのある機械の固定機能のテクスチャと四角の分け方 (guest/gl2round.golden、互換パック)

- 線形の拡大と縮小、ミップマップは Direct3D の標本の決まりで読む。段は 2 × 2 の画素の組の座標の差から選び (組の作り方は画面の差と同じ)、座標は 4 番目の値で割ってから差を取る。GL_CLAMP の線形は端の外の縁の色を混ぜる。
- 四角・四角の帯・多角形は、塗るときは三角形に分けて塗る。四角は頂点 (0,1,3) と (1,2,3)。
- 中心が辺の上にある画素は、Direct3D の上と左の辺の三角形が持つ。左の辺は描き、右の辺は描かない。画面では OpenGL の上の辺を描き下の辺を描かず、フレームバッファー オブジェクトでは逆 (GDI Generic は右の辺と下の辺)。

## テクスチャの行列と行列の型の別の名前 (guest/gl2texmatrix.golden、互換パック)

- `gl_TextureMatrix` は 8 個の `mat4` の配列。有効な一覧には `gl_TextureMatrix[0]` の名前で、長さは読む一番後ろの番号まで (番号が数で書けないときは 8)。固定の行列より前に並ぶ。
- 固定の行列は一様変数の場所を使わない。利用者の一様変数の場所は 0 から。
- `mat2x2`・`mat3x3`・`mat4x4` は 1.20 の `mat2`・`mat3`・`mat4`。1.10 ではコンパイルに失敗する。
- 互換パックの GL_MAX_TEXTURE_UNITS と GL_MAX_TEXTURE_COORDS は 8、GL_MAX_TEXTURE_IMAGE_UNITS は 32。sake も同じ (下の「テクスチャの単位」)。

## gl_BackColor と両面の色 (guest/gl2backcolor.golden、互換パック)

- `GL_VERTEX_PROGRAM_TWO_SIDE` (0x8643) は `glEnable`・`glIsEnabled` が受け付ける。
- 両面の色が入っているときは、裏の面の図形が `gl_BackColor` を使う。表の面の図形、線、点は `gl_FrontColor`。
- 頂点の段が `gl_BackColor` だけを書くときは、どの面もそれを使う。`gl_FrontColor` だけを書くときは、裏の面も表の色。
- 両面の色の入り切りは、`glEnable` しただけでは効かず、`glFrontFace` か `glShadeModel` を変えた後の描画で効く。`glUseProgram` では変わらない。
- 線の端が画素の中心より左の角 (窓の座標 x = 16.0) にある左向きの線は、Windows はその画素を塗る。sake は塗らない (別に直す)。

## 正方でない行列と glUniformMatrix*x*fv (guest/gl2rect.golden、互換パック)

- `matCxR` は C 列 R 行。一様変数の型の語は 0x8B65 (`mat2x3`) から 0x8B6A (`mat4x3`) で、列ごとに一つのレジスタを持つ。
- `glUniformMatrixCxRfv` は型と形が合うときだけ置ける。`transpose` が真なら値は行の順。
- 一様変数の場所は、有効な一覧にあるものだけに、宣言の順に振る。
- 行列の属性はコンパイルできる (sake は読まずに断る)。

## テクスチャの単位 (guest/gl2units.golden、互換パック)

- glActiveTexture は GL_TEXTURE0 から 160 個 (GL_MAX_COMBINED_TEXTURE_IMAGE_UNITS)、glClientActiveTexture は 8 個を受ける。外は GL_INVALID_ENUM。glMultiTexCoord は単位の外の語を黙って捨てる。`sampler2D` の番号は 160 からが GL_INVALID_VALUE。
- 状態を持つ固定機能の単位は 8 個。束ね、テクスチャの行列、GLSL の標本は単位ごと。8 個の単位すべてが固定機能の色の合わせに順に掛かる。
- 9 個目から先の単位では、テクスチャの入り切りと glTexEnv は誤り無しで変わらず、glGetTexEnv の合わせ方は何も書かず、色は GL_INVALID_OPERATION。座標の作り方 (glTexGen、その glGet、GL_TEXTURE_GEN_*) と、今の座標・今のラスタの座標・テクスチャの行列とその深さの問い合わせは GL_INVALID_OPERATION。行列の呼び出しと束ねは使える。
- 上限の問い合わせ: GL_MAX_TEXTURE_UNITS・COORDS は 8、IMAGE_UNITS と VERTEX_TEXTURE_IMAGE_UNITS は 32、COMBINED は 160、VARYING_FLOATS は 124、FRAGMENT_UNIFORM_COMPONENTS は 16380、VERTEX_UNIFORM_COMPONENTS は 16352、DRAW_BUFFERS は 8。

## ドライバーの線の端 (guest/gl2ends.golden、互換パック)

- 縦か横の太さ 1 の線は Direct3D の菱形を出る決まりそのもの。画素の中心から縦と横の長さの和が半画素までの菱形は、下の二辺と下の頂点 (Direct3D の向き)、縦長の線では右の頂点を含む。線分が菱形に入り、終わりの端が中に無い画素が点く。
- 窓の座標は 1/256 画素の最も近い所へ寄る (ソフトウェアの経路の、倍率から 1/256 を引く形ではない)。
- 画面の上下を返さないフレームバッファーのオブジェクトでは、上下の向きだけが逆になる。
- 傾いた線 (guest/gl2slant.golden)。Direct3D の座標 (下向きが正) で、終わりの端が画素の菱形の外なら、線分が菱形に入る画素が点く。終わりの端が中なら、直線が画素の中心の行 (縦長は列) を中心より手前の菱形の中で横切り、その点が始めの端より後なら点く。45 度は横長。画面の上下を返さないフレームバッファーのオブジェクトでは上下の向きだけが逆になる。
- 端が菱形の辺の上にある線と、直線が菱形の頂点をちょうど通る線は、Windows の点き方が一つの決まりに合わない (約 6400 画素のうち 28)。これらの画素はソフトウェアの経路の決まりのまま。

## 行列の呼び出し (guest/gl2matrices.golden、互換パック)

- glRotate は度を単精度にし、ラジアン (度×π/180 を単精度に丸めた値) の単精度の正弦と余弦で作る。一つの向きだけの軸は長さに関わらず回し、他の軸は長さが 1e-4 以下なら行列を変えない。軸は単精度の長さで割り、値は (u·v)·(1-c) の後に足す。
- glFrustum と glOrtho は面を単精度に丸めてから、単精度で計算する。glScale・glTranslate・glMultMatrix は GDI Generic と同じ値。

## 固定機能が目の座標にするときの行列 (guest/gl2plane.golden、互換パック)

- glClipPlane と目の面 (GL_EYE_PLANE) は、`gl_NormalMatrix` と同じ作り方の 4x4 の逆行列で写す。逆の無い行列の逆は単位行列 (GDI Generic は前の逆行列を使う)。逆を作れなかった後は、次に作れるまで掃き出し法になる。
- 光の位置はモデルビューの行列を掛け、スポットの向きは左上の 3x3 を掛ける (GDI Generic は逆行列)。

## 行列の頂点属性 (guest/gl2matattr.golden、互換パック)

- 行列の属性は列の数だけ続きの場所を使い、列ごとの値が 1 つの場所の値 (先頭の行の数の成分)。有効な一覧は 1 つで、大きさ 1、型は行列の型。`glGetAttribLocation` は初めの列の場所で、`mid[1]` は -1。
- 場所を決めていない属性は、列の多い順 (同じなら宣言の順) に、空きが列の数だけ続く一番小さい場所。
- `glBindAttribLocation` で決めた範囲が 16 を越えればリンクが失敗する。決めた範囲どうしが重なってもリンクは成功する。
- `wglGetProcAddress("glDrawArrays")` は Windows では番地を返し、sake では NULL (1.1 の関数の答えは別の話)。

## 切り取る面の数 (ドライバー)

互換パックの `GL_MAX_CLIP_PLANES` は 8。`GL_CLIP_PLANE6`・`GL_CLIP_PLANE7` は `glEnable`・`glClipPlane`・`glGetClipPlane`・
`glPushAttrib` (transform) で 0 から 5 と同じに動く。GDI Generic は 6 (`guest/gl2clip.c`)。

## 色の補間の位置 (ドライバー)

ドライバーの窓の座標は、半分の大きさをそのまま掛けて 1/256 画素の最も近い所へ寄せる (GDI Generic の 1/256 の引き算は
しない)。四角の色も切り取る面の辺もこの座標で決まる。色の違う両端を持つ太さ 1 の線は、画素の中央が始点から進んだ長さの
割合の色になる (`guest/gl2shade.c`)。

ちょうど 0.5 の境にある成分 (例えば長さ 13.5 の四角の左から 1/6 の所) は、丸めの向きが画素ごとに 1 違うことがある。
補間の中の誤差で決まる向きの決まりはまだ分かっていないので、ゲストは境に当たらない大きさで測る。

## 複数の標本のレンダーバッファー (guest/gl2msaa.golden と guest/gl2msaa2.golden、互換パック)

- 標本の数は、0 はそのまま、1 と 2 は 2、3 と 4 は 4、5 から 8 は 8、9 から 16 は 16。負は GL_INVALID_VALUE。17 以上は
  GL_INVALID_OPERATION で、何も変えない。1000 だけは誤りにならず 0 になる (999 と 1024 は誤り)。GL_MAX_SAMPLES は 16。
- 付けた画像の標本の数が違うと GL_FRAMEBUFFER_INCOMPLETE_MULTISAMPLE。
- 標本の位置は Direct3D の標準の並び。奥行きとステンシルと混ぜは標本ごと、色は画素の中心で一度決める。
- 解いた色は標本の平均で、半分は上へ丸める。
- 線は幅 1.4 画素の四角形で、glLineWidth の値によらない。滑らかな線と点は滑らかにならない。点は一辺が点の大きさの四角形。
- 複数の標本から glReadPixels・glCopyPixels・glCopyTexImage・大きさを変える glBlitFramebuffer は GL_INVALID_OPERATION。
  裏返すだけ、ずらすだけの glBlitFramebuffer はできる。
- GL_MULTISAMPLE を切ると、全ての標本が画素の中心で決まり、線と点は一つの標本の面と同じ形になる。
- glSampleCoverage と GL_SAMPLE_ALPHA_TO_COVERAGE は masu に無く、sake も持たない (sake の wglGetProcAddress は NULL)。

## 奥行きのレンダーバッファー

guest/gl2depthbits.c を Windows の互換パックで測った。

- GL_DEPTH_COMPONENT16 は 65535 倍、GL_DEPTH_COMPONENT・24・32 と GL_DEPTH24_STENCIL8 は 16777215 倍を四捨五入した整数で持つ。32 を頼んでも GL_RENDERBUFFER_DEPTH_SIZE は 24。
- GL_FLOAT で読むと整数を最も大きい値で割った単精度の値。GL_UNSIGNED_INT で読むと上のビットを下へ繰り返した 32 ビット。
- sake は型 `Depth::Unorm16`・`Depth::Unorm24` で持つ。

## ドライバーの画素の形式

guest/gl2formats.c を Windows の互換パックで測った。

- DescribePixelFormat は 612 個を挙げる。1 から 576 がドライバーの形式で、577 から 612 は GDI Generic の 36 個と同じ。
- ドライバーの番号は、標本の数 (4 通り)、色 (赤緑青 24 ビット、アルファ付き 32 ビット、16 ビットずつ、10・10・10・2)、面 (奥行き 24 ビット、16 ビット、奥行き 24 ビットとステンシル 8 ビット)、フラグ (6 通り)、累積の有無の順の入れ子。
- ChoosePixelFormat は、色の番号かビットマップか GDI の描画を求めると GDI Generic から選ぶ。他はドライバーの形式で、色 64 は 16 ビットずつ、色 32 かアルファはアルファ付き。ステンシルを求めるとステンシル付き、奥行き 16 は 16 ビット、他は (0 と 32 も) 24 ビット。二枚の面は求めたとおり。
- 複数の標本と、8 ビットより深い色の形式は、面の中身を測っていないので、描く先に選ぶと実行を断る。
- ステンシルの無い形式のウィンドウでは、ステンシルの検査は通り、GL_STENCIL_BITS は 0。

## 選択の描き方 (glRenderMode の GL_SELECT、guest/glselect.golden、GDI Generic)

- 記録の奥行きは、窓の奥行き (単精度) に 4294964992 を掛けた単精度の積の、整数の部分の下の 32 ビット。手前の面で切った頂点は、丸めで 0 より手前になることがあり、その値は 0xFFFFFF01 のような大きい値になる。記録の最小と最大はこの符号の無い値で比べる。
- 当たりは画素を見ない。点は中心が見える範囲にあれば当たり (大きさは関わらない)、線は切って残れば当たり、多角形は描かない面でなく切って残れば当たる (面積 0 でも、glPolygonMode がどれでも)。glClear・glDrawPixels・glBitmap・glCopyPixels は面にも当たりにも何もしない。glRasterPos は使える位置なら当たる。
- 名前の積み場は 128 段。選択の間でない名前の呼び出しは、誤りも残さず何もしない。記録は、当たりのあった後で名前の積み場を変えるときと、選択を終えるときに足す。
- バッファに入り切らなければ glRenderMode は -1 を返し、入る所まで書く。
- glSelectBuffer を呼ぶ前の glRenderMode(GL_SELECT) は GL_INVALID_OPERATION で、その後の GL_NAME_STACK_DEPTH は番地のような決まらない値 (sake は名前を付けて止める)。
- 互換パックは値が違う (深さ 64、奥行きの丸め、受け付ける呼び出し)。ドライバーの文脈の GL_SELECT は名前を付けて止める。

## フィードバックの描き方 (glRenderMode の GL_FEEDBACK、guest/glfeedback.golden、GDI Generic)

- 頂点の窓の座標は、描くときの頂点の座標から 40960 を引いたもので、y は面の高さから引く。z は窓の奥行き、w は切り取りの w。
- 色は 0 から 1 に止めて 255 を掛けた値で切り取り、1/255 を掛けて書く。光を当てた色は 255 を掛け直さない。裏を向く面は裏の色。
- 切れていない四角形 (GL_QUADS・GL_QUAD_STRIP・glRect) は三角形 (0,1,2) と (2,3,0)。他と、切った四角形は、最初の角からの扇。多角形の記録は常に 3 頂点。
- glClipPlane の面は、見える範囲より先に切る。順が違うと、切った点の色が 1 ulp 変わる。
- 線の塗り方は、切った後の多角形の、縁の印のある辺を書く。線の模様が初めから始まる線は GL_LINE_RESET_TOKEN。
- 画素の呼び出しは、ラスタの位置が使えるときだけ記録する。大きさ 0 の glBitmap も記録する。
- テクスチャを使わないまま座標を書く形で、切り取りが頂点を作ると、Windows は座標に値を入れていないメモリを書くので、名前を付けて止める。
- バッファに入り切らなければ glRenderMode は -1 を返し、入る所まで書く。

## 描いた後の今の色 (GDI Generic)

- 描いた後 (glBegin から glEnd、glRect、glDrawArrays) の今の色は、次の頂点を与えない呼び出し (glGet*、glGetError、glEnable、glClear、glDrawPixels など) のときに一度だけ (色 × 255) × (1/255) に丸め直す。glRasterPos は、待っている丸めの後、もう一度丸める。
