# msvcrt.dll の測定結果

## 道を分ける・組み立てる関数

`_splitpath`・`_splitpath_s`・`_makepath`・`_makepath_s` と 16 ビットの単位の版。guest/crtpath.golden・crtmake.golden・wcspath.golden・wcsmake.golden。

- 装置は、二つ目の字が `:` の時の始めの二字。場所は最後の区切り (`\`・`/`) まで。拡張子は名前の中の最後の `.` から。
- `_s` は、入れ物が NULL か大きさ 0 の片方だけなら EINVAL (知らせを出し、他の入れ物を空にする)。入らない部分があれば ERANGE (知らせは無く、全ての入れ物を空にする)。
- 部分の長さは、道の上の位置の差で数える。途中に 0 があっても同じ。
- `_splitpath` の入れ物の大きさは 3・256・256・256。
- 多バイトのコードページでは、先行バイトと次の単位が一つの文字になる。道が先行バイトで終わると、終わりの 0 の先まで読む。
- `_splitpath` は、部分が先行バイトだけで終われば、それを 0 にして errno を EILSEQ にする。`_splitpath_s` はそのまま写す。
- `_makepath_s` は前から一字ずつ書き、入らなければ先頭を 0 にして ERANGE (知らせを出す)。場所の終わりの文字が区切りでなければ `\` を足す。16 ビットの単位の版は先行バイトを見ない。

## 環境変数の関数

`getenv_s`・`_wgetenv`・`_wgetenv_s`・`_putenv`・`_putenv_s`・`_wputenv`・`_wputenv_s`。guest/crtenv.golden・crtenvlong.golden。

- 16 ビットの単位の環境は、初めて要るときに OS の環境から作る (起動の後に SetEnvironmentVariable で入れた変数が見え、`_environ` を直に書いた所は見えない)。
  作った後は OS の環境の変化を見ない。
- `_putenv` は文字列を写して持つ。`名前=` は消す。`=` の無い文字列と `=` で始まる文字列は errno EINVAL で -1 (知らせは無い)。
- 名前は大文字と小文字を区別せずに探し、値を入れ直すと項目はその綴りに替わる。
- OS の環境へ入れられなければ errno EILSEQ (値が 32767 バイト以上の `_putenv` と `_putenv_s`)。その時も `_environ` は変わる。`_wputenv` は長さを限らない。
- `_putenv_s` は `名前=値` にしてから入れる。名前に `=` があれば、始めの `=` までが名前になる。
- `getenv_s` は、長さの入れ先が NULL か、入れ物と大きさの片方だけが 0 なら EINVAL。無い変数は長さ 0。大きさ 0 は要る大きさだけを返す。
  足りなければ ERANGE (errno は変えない) で、入れ物は空にする。

## 多バイトと 16 ビットの文字の変換 ("C" のロケール)

guest/crtmbs.golden。

- バイトの値がそのまま単位の値になる。255 を超える単位は errno EILSEQ で -1 (引数の誤りの知らせは無い)。`wctomb` は入れ物に 0 を書く。`wcstombs` は前の単位まで書いて、終端を置かない。
- 入れ物が NULL の `mbstowcs`・`wcstombs` は、大きさを見ずに全部の長さを返す。単位の値は見ない。
- 入れ物があって大きさ 0 なら、元が NULL でも 0。元が NULL か、大きさが INT_MAX を超えれば EINVAL。`mbstowcs` はその時も入れ物の先頭に 0 を書き、`wcstombs` は書かない。
- 終端は大きさに余りがある時だけ書く。
- `mbtowc` は元が NULL か大きさ 0 なら何も書かず 0。空の文字列は 0 を書いて 0。

## 文字の種類と大文字小文字の `_l`

guest/crtctypel.golden。`_isctype_l`・`_iswctype_l`・`_towlower_l`・`_towupper_l` は、NULL のロケールでは `_l` の無い関数と同じ。
`_isblank_l`・`_iswblank_l`・`isblank`・`iswblank`・`_strtof_l`・`_strftime_l`・`_putc_nolock`・`_fputwc_nolock`・`nearbyint` は
msvcrt.dll に無い (GetProcAddress が見つけない) ので、sake の msvcrt.dll も出さない。

## 照合と変形と `_strtod_l` ("C" のロケール)

guest/crtcoll.golden。

- `strcoll`・`wcscoll` は単位の値の順で -1・0・1。どちらかが NULL なら EINVAL で INT_MAX。
- `strxfrm`・`wcsxfrm` は大きさまで写して余りを 0 で埋め、元の長さを返す。元が NULL、入れ物が NULL で大きさがある、大きさが INT_MAX を超える、は EINVAL で INT_MAX。
- `strtod` と `_strtod_l` は、成功でも errno を 0 にする。`atof` は errno を変えない。

## `_nextafter` と `_time32`

guest/crtnext.golden。

- `_nextafter(x, y)` は、等しければ x (+0 と -0 も x)。NaN は x、x が数なら y を静かにして返し errno EDOM。有限の数から無限大へ出たら errno ERANGE。消えて 0 になっても errno は変えない。
- `_time32` は `time` と同じ。

## `_fsopen` と `_wfsopen`

guest/crtfsopen.golden。

- shflag は 0x10 (どちらも拒む)・0x20 (書きを拒む)・0x30 (読みを拒む)・0x40 (拒まない)・0x80 (読むだけで開く時は読みを許し、他は拒む)。他の値は引数の誤りの知らせと EINVAL で、ファイルに触れない。
- 誤りを見る順は、名前の NULL (知らせ無しで EINVAL)、mode の NULL と空 (知らせ)、空の名前 (知らせ無し)、mode の字、shflag。`fopen` も同じ。

## `tmpnam` と `_wtmpnam`

guest/crttmpnam.golden。

- 名前は `\s<プロセスの番号の 32 進>.<番号の 32 進>`。番号 0 は何も書かないので、初めの名前は `.` で終わる。
- 番号は `tmpnam` と `_wtmpnam` で別に数える。同じ名前のファイルがあれば次の番号へ進む。errno は変えない。
- `NULL` を渡した時の入れ物はスレッドごと。
- 番号は 32766 まで (Windows で測った)。使い切ると、渡した入れ物には何も書かずにそれを返し、`NULL` を渡していれば `NULL` を返す。errno は変えない。ゲストの命令の上限では呼び切れないので、この境目は guest/crt/proofs/tmpnam.c が示す。

## `fgetwc`・`fputwc`・`getwc`・`putwc`

guest/crtgetwc.golden。

- 文字の形の流れは 1 バイトずつ扱う。255 を超える単位の `fputwc` は WEOF と errno EILSEQ で、流れのエラーの印は立てない。
- バイトの形の流れは 2 バイトをそのまま扱う。緩衝を読み直して 1 バイトしか読めなければ WEOF を返してエラーの印を立て、そのバイトは捨てる。緩衝に 1 バイトだけ残っていても、読み直す時に捨てる。

## 整数の読み書き

guest/crtprop.golden。任意の文字列と数では、crates/sake/tests/msvcrtprop.rs が Rust の計算と照らす。

- `strtoul` は大きさが 32 ビットに収まらなければ 0xFFFFFFFF を `-` の時に 2 の補数にする。`-4294967296` は 1 で errno ERANGE。
- `strtol` と `_strtoi64` は、収まらなければ符号の側の端で errno ERANGE。

## strftime・wcsftime (crtstrf.golden、Windows Server 2025 の msvcrt.dll、"C" ロケール)

- 字は `a A b B c d H I j m M p S U w W x X y Y z Z %`。ほかの字と、末尾の `%` は 0 と EINVAL。
- `#` は数の 0 詰めを外す。`c` と `x` では長い日付 (`dddd, MMMM dd, yyyy`) を選ぶだけで、数は 0 詰めのまま。`X` には効かない。
- `S` は 0 から 59 (60 は EINVAL)。短い日付の `x` は月と日だけを検め、年は桁の下の二つをそのまま書く。
- `z` と `Z` は時間帯の名前。広い字の形は入れ物に入る所で名前を切って成功し、狭い字の形は ERANGE。
- 入れ物に入らなければ 0 と ERANGE で、入れ物は空になる。msvcrt.dll に `_strftime_l` は無い。
