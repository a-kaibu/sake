# X3DAudio (x3daudio1_7.dll・xaudio2_8.dll・xaudio2_9.dll) の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## X3DAudioCalculate (guest/x3dplace.golden・x3dscene.golden)

- 距離の欄は旗に関わらず書く。他の欄は旗で頼まれたものだけを書く。
- 方位の表を持つ配置は 0x3、0x4、0xB、0x33、0x3B、0x3F、0x60F、0x107、0xFF、0x63F。他の配置では全ての音が一つ目の話者へ行く。
- 両側の話者へは、角の割合の正接で分ける (二つの和が元の大きさ)。話者の真上の方位なら片方だけ。
- 真上と真下 (水平の距離が FLT_EPSILON 以下) は、低音の行 (と ZEROCENTER の中央の行) を除く全ての行に同じ大きさ。
- 内側の半径の中では反対側の話者にも分け、半径の半分より近いと、均した大きさへ寄せる。
- 距離の曲線を渡さなければ、音量は距離の逆数 (1 より近ければ 1)、直接音の減衰は 1 から 0.75、残響の減衰は 0.75、残響は 1 から 0 の直線。
- REDIRECT_TO_LFE を低音の話者の無い配置に渡すと、行列の前の欄に書く (欄の番号 0xFFFFFFFF がそのまま番地の計算に入る)。
- ドップラーの速さは、音の速さのすぐ下の値で頭打ちになる。

## X3DAudioInitialize (guest/x3dplace.golden の init)

- ハンドルは 20 バイト: 配置、話者の数 (配置 0 でも 1)、低音の話者の欄 (無ければ 0xFFFFFFFF)、音の速さ、音の速さのビットから 1 を引いた値。
- 配置も音の速さも確かめない (負の速さ・0・NaN もそのまま書く)。2.9 版は 0 を返し、1.7 版は値を返さない。

## 三つの DLL (guest/x3dplace.golden・exportsxaudio.golden、CI の Windows、2026-12-22)

- xaudio2_8.dll の関数は全て xaudio2_9.dll の関数への転送。x3daudio1_7.dll は Windows に付かないので、CI は Microsoft の再頒布の書庫から
  取り出す (.github/actions/windows-machine)。
- 手順は同じで、途中の値を丸める所が違う。x3daudio1_7.dll は x87 の 80 ビットで、xaudio2_9.dll は SSE2 の単精度と倍精度で計算するので、
  答えの最後の桁が違うことがある。
- LoadLibrary の後の最後のエラーは、x3daudio1_7.dll が user32 の無いプロセスで 0x36B7 (ERROR_SXS_KEY_NOT_FOUND)、在れば前の値のまま。xaudio2_8.dll は前の値のまま、
  xaudio2_9.dll はいつも 0。xaudio2_8.dll は他の DLL を一緒に読み込まない (guest/loadaudio.golden、CI の Windows、2026-12-22)。
- xaudio2_8.dll の export は全て xaudio2_9.dll への回送。在る名前を最初に引き当てたときに xaudio2_9.dll とその import の DLL が読み込まれて最後のエラーが 0 になる
  (先に読み込まれていれば前の値のまま。無い名前は読み込まない)。xaudio2_8.dll が読み込まれている間は xaudio2_9.dll を放しても残り、xaudio2_8.dll を全て放すと
  一緒に消えて最後のエラーが 0 になる。読み込み直すと、また最初の名前で読み込まれる (guest/loadfwd.golden、CI の Windows、2026-12-22)。

## 数の誤りの旗と三角関数 (guest/x3dscene.golden の raised・delay)

- x3daudio1_7.dll は、角 (acos)・均す割り算・方位を x87 で計算し、不正確の旗を x87 の状態語に立てる。
- xaudio2_9.dll は SSE2 で計算して MXCSR に立てるが、行列の方位 (atan2) だけは x87 の登録で受け取って単精度で書くので、その旗は x87 にも立つ。
- 真後ろの音の遅れは、x3daudio1_7.dll が 0x1F800000、xaudio2_9.dll が 0xA50D3132 (倍精度の π の正弦を最後の桁まで正しく求めた値)。
