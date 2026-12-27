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

## SCRIPT_CACHE (guest/dxfont.golden・uspshape.golden)

- SCRIPT_CACHE は論理フォントごとの番地で、同じフォントの空の SCRIPT_CACHE は同じ番地を分け合う。ScriptFreeCache は最後の持ち主が手放したときに忘れる。
- グリフの幅は番号を 64 ずつに区切り、区切りごとに初めて測った DC の書体と字の作り方を覚える。覚えていない区切りのグリフを DC 無しで置くと、その前までの進みを書いて E_PENDING。
- 番号の範囲の外のグリフは、U+F71B、U+200B、空白の順で書体にある最初の文字のグリフ (どれも無ければ 0) の幅。
- 測っていないフォントの SCRIPT_FONTPROPERTIES は、書体がアラビアの伸ばし (U+0640) を持たなければ、空白と無効の番号と伸ばし無し。

- ScriptStringAnalyse の使った書体の幅は、ゲストが全ての SCRIPT_CACHE を手放し、他の 79 の書体を測っても残る (uspkeep.golden の lasting)。
- 合成の太字は、送り幅が 0 のグリフを広げない (uspkeep.golden の past)。

## ScriptString* の測る側 (guest/uspstr.golden)

- SSA_CLIP は、文字の右の端がちょうど幅と同じならその文字を残す。幅を使い切った所から始まる部分は、幅の無い文字も残さない。
- SSA_CLIP が部分の境目で終わると、ScriptStringCPtoX は残さなかった最初の部分の番号にも答える。その幅は文字列の始めの文字の幅で、部分の終わりで止まる。
- 残した文字の無い結果で ScriptStringXtoCP が断ると、その後の ScriptStringFree は E_FAIL を答える (手放しはする)。

## ScriptTextOut と ScriptStringOut (guest/uspdraw.golden・uspdrawp.golden・uspjoin.golden・uspgroup*.golden)

- 部分が二つ以上なら文字の後ろは一行の矩形。
- 隣り合う部分の重なる字の濃さは、部分をつないで一度に描くときだけ足し合わせる。つなぐのは、どちらの部分の文字の種類の OpenType の札 (latn・kana など) も書体の GSUB の ScriptList にあるとき。OS/2 の表の無い書体は全てつなぐ。GPOS は見ない。つながない部分は順に重ねて描くので、濃さは部分ごとに丸めてから混ざる。
- 選んだ文字の背景は、選んだ範囲の終わりの 1 画素先まで (文字列の幅は越えない) COLOR_HIGHLIGHT。字はその中だけ描き直す。

## ScriptShape と ScriptPlace (guest/uspshape.golden・uspmarks.golden)

- 制御文字の種類の部分では、水平タブ・改行・区切り・C1・制御文字でない字 (改ページを除く) は、空白の番号の幅の無い印 (0x54)。他の制御文字は書体の番号の空白の印 (0x14)。他の種類の部分では空白と改ページが 0x114、他が 0x112。
- 数字の置き換えの種類 (4 と 6) は、書体が十の数字を持たなければ USP_E_SCRIPT_NOT_IN_FONT。
- 余白は行の高さの 128 分の 1 の数に丸めて覚え、画素に戻す。二度とも、割る数の半分を足して 0 へ切り捨てる。
- ScriptShape の印 (0x100) のあるグリフが一つも無いと、ScriptPlace が E_FAIL にする文字の種類がある (uspmarks.golden の unmarked に無い番号)。

## 詰め幅 (guest/uspkern.golden、CI の Windows、2026-12-28)

- ScriptPlace の進みは、グリフの送り幅に GPOS の kern の特徴の数を足したもの。ずれ (GOFFSET) は 0 のままで、並び全体の幅もその分だけ替わる。
- 数は設計の単位の値を em の画素の数に合わせ、半分は大きい方へ丸める (正も負も)。
- ラテン・ギリシャ・キリル・数字の並びで確かめた。合字 (fj・ff) は作らない。
- 試験は sake-shape の `tests/uspkern.rs` が、記録のグリフの並びと書体の表から同じ数を求めて比べる。CI の Windows に無い書体は別の書体に置き換わるので、em の単位の大きさの送り幅が hmtx と同じことも確かめる。
