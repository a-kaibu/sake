# usp10 を Windows 実機で測った規則

## 表とフォント (guest/dxfont.golden は CI の 1252、dxfont.ja-golden は 808 の 932、体験版 4907)

- ScriptGetProperties は 225 種類の SCRIPT_PROPERTIES の表と数を返す。表はプロセスに一つで、どの呼び出しも同じ番地
- ScriptRecordDigitSubstitution の答えは既定のロケールの LOCALE_IDIGITSUBSTITUTION と桁の文字から決まる
- ScriptGetFontProperties は選んだフォントの空白・既定・無い文字の番号を書く。初めて使う SCRIPT_CACHE は 0 から番地になり、
  ScriptFreeCache で 0 に戻る

## 文字の種類・区切り・改行 (guest/usptable.golden・uspitem.golden、CI の Windows、2026-12-22)

- 文字の種類の番号は U+0000 から U+00FF とコードページ 932 の全ての文字で測った。表は sake-usp10-core の build.rs が usptable.golden から作り、範囲の外の文字は断る。
- 制御文字は一文字ずつ別の部分 (種類 0x17) になる。見えない制御文字の並びだけは一つになる。制御文字があれば、数字の設定を渡さなくても数字を別の部分にする。
- 空白と U+3000 と U+00A0 は、並び方の規則に合えば前の部分に続く。数字の設定の無いとき、制御文字の直後の空白は空白だけの部分 (種類 1) になる。
- 数字の並びには、数字に挟まれた一つの区切り (CS)、数字に挟まれた符号の並び (ES)、数字の隣の単位の並び (ET) が入る。見えない制御文字とタブは飛ばして隣を見る。
- 出力の部屋が区切りの数より多く文字の数以下のとき、足りるかは Windows の内部の途中の数で決まり、答えから規則を決められないので断る。
- ScriptBreak の改行の位置は、前の文字と次の文字の改行の種類の組で決まる (表も usptable.golden から作る)。

## 表とフォント (guest/dxfont.golden は CI の 1252、dxfont.ja-golden は 808 の 932、体験版 4907)

- ScriptGetProperties は 225 種類の SCRIPT_PROPERTIES の表と数を返す。表はプロセスに一つで、どの呼び出しも同じ番地
- ScriptRecordDigitSubstitution の答えは既定のロケールの LOCALE_IDIGITSUBSTITUTION と桁の文字から決まる
- ScriptGetFontProperties は選んだフォントの空白・既定・無い文字の番号を書く。初めて使う SCRIPT_CACHE は 0 から番地になり、
  ScriptFreeCache で 0 に戻る

## 幅の割り振り (guest/uspmath.golden)

- ScriptJustify は、縮めるなら全てのグリフから、広げるなら最後を除くグリフへ、前から順に「残り ÷ 残りの個数」(0 の方へ丸める) を配る。
- 空白があれば、空白一つあたり平均の進みの三倍までは空白だけが受ける。越えた分は全てで分けるが、字一つあたりの分が平均の四分の一 (半分は上へ) より小さければ、割り切れない端数を先に字へ配る。

## 文字と位置の対応 (guest/uspmath.golden)

- 塊の幅を文字の数で等分し、位置がその一つ分の後ろの半分なら trailing は 1。ちょうど真ん中は画面の左の半分に入るので、左から右の並びでは 0、右から左の並びでは 1。
