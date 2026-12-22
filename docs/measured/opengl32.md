# opengl32 と gdi32 の画素の形式を Windows 実機で測った規則

3D の装置の無い Windows (windows-2025) の「GDI Generic」1.1.0。

## 公開する名前 (guest/exportsgl.golden)

- opengl32 は 368 個 (OpenGL 1.1 の 336 個と、wgl・Glmf・glDebugEntry)、glu32 は 52 個。gluErrorStringWIN は無い (glu.h だけにある)

## 状態の変え方と読み方 (guest/glstate.golden・guest/glset.golden・guest/glcalc.golden)

- 数の変え方: 浮動小数点数から整数は四捨五入 (半分は 0 から遠い方)。範囲の外と NaN は 0x80000000。glPixelStoref の真偽の値だけは 0 へ寄せる
- glClearIndex は 1/16 の固定小数点へ 0 の方へ寄せ、番号のビットだけを残す (-0.09 は 255.9375)。glIndex はそのまま覚える
- 光・場面・放射の色は、成分の倍率を掛けて逆数を掛けた値で覚える (0.2 は 0x3e4cccce)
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
