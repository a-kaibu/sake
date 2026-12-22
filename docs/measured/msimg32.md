# msimg32 を Windows 実機で測った規則

## AlphaBlend・TransparentBlt・GradientFill (guest/msimg.golden・gdifault.golden、CI の Windows、2026-12-22)

- 三つの関数は、gdi32 の GdiAlphaBlend・GdiTransparentBlt・GdiGradientFill と、答え・最後のエラー・画素の全てが同じ。
- 転送元の矩形は、DC の原点を足した後に面の中に収まらなければ ERROR_INVALID_PARAMETER で何も描かない。転送元の DC の切り抜きは見ない。
- TransparentBlt のキーは COLORREF の種類を読み分ける。PALETTEINDEX は転送元の DC の論理パレットの項目 (無い番号は黒)、DIBINDEX は黒で、他の上の 8 ビットは無視する。
- AlphaBlend は 24 ビット・5-5-5 の 16 ビット・画面と互換のビットマップでも 8 ビットへ広げた値で混ぜる。AC_SRC_ALPHA は 32 ビットの転送元だけで、他は ERROR_INVALID_PARAMETER。
- GradientFill は座標の小さい方の頂点の色から始まる。頂点の数と等しい番号の要素は何も描かずに TRUE、超える番号は FALSE。
