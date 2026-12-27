# macOS の libm: 指数・対数・三角などの関数

macOS 26 (Intel) の libSystem の答えを調べた (2026-12-27)。jq が取り込む次の 35 関数は、答えを 1 ビットまで作る計算を
特定できていない。sake mac は名前を出して取り込みを満たし、呼んだ所で未測定として止まる (`UNIDENTIFIED`)。

`__exp10` `acos` `acosh` `asin` `asinh` `atan` `atan2` `atanh` `cbrt` `cos` `cosh` `erf` `erfc` `exp` `exp2` `expm1`
`hypot` `j0` `j1` `jn` `lgamma` `lgamma_r` `log` `log10` `log1p` `log2` `pow` `sin` `sinh` `tan` `tanh` `tgamma`
`y0` `y1` `yn`

記録の作り方と、候補の計算との一致の表は kikizake の mac/survey/。
