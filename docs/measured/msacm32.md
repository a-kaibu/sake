# msacm32 を Windows 実機で測った規則

## ADPCM の復号 (guest/acmadpcm.golden)

- 計算は 32 ビットで回り込み、標本を 16 ビットに収める。Microsoft ADPCM の歩幅は 16 より小さくならない
- 頭が壊れた (IMA の歩幅の番号が 88 より大きい、Microsoft の係数の番号が 6 より大きい) ブロックがあると、答えは MMSYSERR_NOERROR のままで、
  元は全て使い、書いた数は 0。それより前のブロックの標本は出力先に書かれている
- 足りない最後のブロックは、IMA は捨て (使った数には入る)、Microsoft は頭があれば復号する。ACM_STREAMCONVERTF_BLOCKALIGN なら使った数にも入らない
- 出力先が足りなければ、IMA は一フレーム、Microsoft は一つの標本の単位で切る
- IMA の nAvgBytesPerSec はどの値でも開ける。cbSize・wBitsPerSample・フレームの数・係数が標準と違えば ACMERR_NOTPOSSIBLE
- acmStreamPrepareHeader と acmStreamConvert は最後のエラーを 0 にする (PCM どうしの変換は変えない)

## PCM どうしの変換 (guest/acmpcm.golden)

- 標本は 16 ビットの高さで扱う。8 ビットは (値 - 128) の 256 倍で、戻すときは上の 8 ビット。端数を丸めない
- 二つのチャンネルを一つにするときは足して 16 ビットに収める (半分にしない)。一つを二つにするときは同じ値を並べる
- 周波数は間を補わず、フレームを繰り返すか飛ばす。誤差の始めは大きい方の周波数の半分 (切り捨て) で、変換の度に始めに戻る
- 使うのは一フレームの単位だけ。出力先が足りなければ、出力先のフレームの数 × 元の周波数 ÷ 先の周波数 (切り捨て) のフレームだけを使う
- acmStreamSize はどちらの向きもフレームの数を切り上げる。0 バイトは MMSYSERR_INVALPARAM、一フレームに満たなければ ACMERR_NOTPOSSIBLE

## 流れの答え (guest/acmstream.golden)

- acmStreamOpen は出力先を始めに NULL にする。旗・NULL の形式・無い駆動部の答えでは最後のエラーを変えず、駆動部を探せば 0 にする
- 用意した頭は、元の大きさを減らしても変換できる。増やすか番地を変えるか出力先を 0 にすると MMSYSERR_INVALPARAM
- 大きさを変えたまま acmStreamUnprepareHeader を呼ぶと MMSYSERR_INVALPARAM だが、PREPARED の印は下りる
- 用意したままの頭があっても acmStreamClose は成功する
- acmFormatSuggest が勧める ADPCM のブロックは、一つのチャンネルにつき 11025 Hz まで 256、22050 Hz まで 512、その上は 1024 バイト
- ADPCM から周波数だけが違う PCM を求めると ACMERR_NOTPOSSIBLE で、nChannels だけが元の数になる

## 駆動部 (guest/dxsound.golden、CI の Windows、体験版 4907)

- acmDriverEnum は Windows に初めから入っている六つを決まった順で渡し、呼び返しが FALSE なら止まる
- 形式の番号 0x11 (IMA ADPCM) を持つ駆動部は一つ。説明 (ACMDRIVERDETAILSA) と形式の種類 (ACMFORMATTAGDETAILSA) は golden の表
- 最後のエラー: msacm32.dll の中にある PCM の変換は変えない。別のファイルにある他の五つは、説明を聞く・開く・形式を聞く・閉じる度に
  0 にする。列挙が終わると 0 になる
