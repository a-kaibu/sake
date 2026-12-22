# shlwapi の測った規則

## SHAutoComplete (guest/comboedit.golden、808、2026-12-20)

- COM を初期化していないスレッドで、ダイアログの ComboBox の中の Edit に SHAutoComplete(Edit, SHACF_FILESYS_ONLY) を呼ぶと E_OUTOFMEMORY (0x8007000E) を返し、最後のエラーを 298 (ERROR_TOO_MANY_POSTS) にする (二度の実行で同じ)。
- ダイアログの手続きには何も送らず、Edit の手続き (GWL_WNDPROC) は替えない。browseui・ieframe・shdocvw・propsys・windows.storage・oleaut32・clbcatq は読み込まれない。

## export の名前 (guest/exports.golden、808、2026-12-20)

- shlwapi.dll は関数 0x39E、名前 0x17C (380 個)。SHAutoComplete は名前で export する。

## パスの関数 24 種の A と W (guest/pathgrid.h、CI の英語版 Windows Server と 808 の日本語版 Windows 11、2026-12-21)

格子: 6 字 (`a` `\` `/` `:` `.` と A の 0x83 / W の U+30BD) を長さ 0 から 4 まで並べた全ての文字列 1555 個と手で選んだ文字列を、'x' で埋めた 300 単位のバッファに写して各関数に通し、返り値と書き換えたバッファを全て書く。W の出力は CI と 808 でバイトまで同じ。A は 1252 (pathgrid.golden) と 932 (pathgrid.ja-golden、808 の出力の SHA256 で全体を確かめた) で、932 の行は 2 バイトの字の 2 バイト目の 0x5C を区切りとしないところだけ違う。規則の本体は crates/sake/src/win/shlwapi/path/rules.rs (rules/tests.rs が三つの格子と全ての行で照らす)。

- 最後のエラー: W は変えない。A はプロセスで初めて空でない文字列に呼んだときに一度だけ ERROR_SXS_KEY_NOT_FOUND (0x36B7) にする。808 では PathRemoveFileSpecA の初めの呼び出し、CI では PathRemoveFileSpecA の後の PathFindFileNameA で変わる (格子は二つ続けて呼んでから warm の行に書く)。空の文字列では変えない。
- A は `\\?\` の接頭辞を知らない (PathIsUNC・PathIsRoot・PathStripToRoot・PathSkipRoot・PathIsUNCServer・PathIsUNCServerShare は `\\?` で始まる文字列を UNC でも根でもないとする)。W は `\\?\X:`・`\\?\UNC\`・`\\?\Volume{GUID}` (名前の ASCII の大小と GUID の 16 進の字の大小はどの組でも根。GUID は 8-4-4-4-12 で `}` で閉じ、続く `\` までが根。`\\.\Volume{..}` は UNC) を根とする。
- ドライブの文字: PathIsRelative と PathGetDriveNumber は ASCII の英字だけ。W の根の関数 (PathRemoveFileSpec・PathStripToRoot・PathSkipRoot・PathIsRoot) は U+00C0 から U+00FF も (× と ÷ の他)。ª µ º Ā ı ſ α А Ⅰ K Ⓐ ア 一 Ａ ａ は根でない。
- PathFindFileName: 区切りは `\` `/` と、区切りで分けた部分に一つだけある `:`。次の字が区切りでも終わりでもない最後の区切りの次。
- PathAddBackslash は長さ 259 以上で NULL。PathQuoteSpaces は長さ + 3 が 260 以上で FALSE。PathAddExtension の NULL の拡張子は `.exe`。
- PathRemoveArgs: `"` の外の初めの空白を 0 にし、引数があれば引数の前までの空白を全て 0 にする (`   ` は初めだけ 0)。
- PathIsUNCServer は `\\?` を偽、W の `\\?\UNC\server` を真とする。

## StrStr・StrStrI・StrRStrI の A と W (guest/strgrid.h・strfirst.h・strfold.h・strsame.c・strkind.c・strmark.h、CI の英語版 Windows Server と 808 の日本語版 Windows 11、2026-12-22)

格子: 4 字の組 (A は 3 組、W は 6 組) の長さ 0 から 4 の全ての文字列と 24 個の探す側。比べ方の表は、全ての UTF-16 の単位について測った出力から build.rs が作る (日本語版は名前の終わりが `ja.txt`)。日本語版の出力はどれも 808 の出力と SHA-256 で同じ。

- NULL の引数の答えは NULL で、最後のエラーは変えない。
- StrStrW は初めの字の同じ単位の所で、続く列を CompareString (大小を区別する) と同じ並べ方で比べる。StrStrI と StrRStrI は初めの字から大小を区別しない並べ方で比べる。比べる列は探す側と同じ長さに切る。A の StrStrI と StrRStrI はバイトの数で切るので、2 バイトの字の途中でも切れる (932 の `a%83a` の中の `a%83` は 0 で見つかる)。
- StrStrA だけは、列でなく一字ずつを単独で比べる。無視される字は、無視される字か文字列の終わりとだけ同じになる。932 の途切れた先頭のバイトは、初めの字のときは他の先頭のバイトと区別する。
- 空の探す側: StrStr と StrRStrI は NULL、StrStrI は初めの無視される字 (U+00AD など) の所で、無ければ NULL。
- StrRStrI は終わりの引数より前から始まる最後の列を返し、列は終わりの引数を越えてよい。
- 長音と繰り返しの印: 前の字がかななら {U+30FC, U+2015}、{U+FF70}、{U+3031, U+3033, U+3035, U+309D, U+30FD}、{U+3032, U+3034, U+309E, U+30FE}、{U+3005, U+303B}、{U+30A0}、{U+A015} の組の中だけで同じ。前が英数字・空白・漢字 (漢字は日本語版だけ) なら、初めの三つの組は互いに同じで、前の字の小文字とも同じになる。前が `-`・U+3001・U+30FB (英語版は漢字も) なら、初めの三つの組が互いに同じになるだけ。前に字が無ければ全ての印が同じ。
- 英語版と日本語版の違い: U+2015 は日本語版だけが印。日本語版は U+AFF4 からのハングルと漢字の仲間が JIS の漢字の順の番号で重なる。
- 最後のエラー (808): プロセスで一度だけの準備が二つある。A の文字列の準備 (StrStrA・StrStrIA・StrRStrIA と PathRemoveFileSpecA が共有する) は 14007、並べ方の準備 (CompareString と共有する) は 0 にする。両方を一度にする呼び出しの後は、StrStrA が 0、StrStrIA と StrRStrIA が 14007。StrStrA は初めの字の後の違う字を比べるとき、StrStrW は初めの字が見つかったときだけ並べ方の準備をする。空の文字列では何もしない。
- GitHub Actions のログは `利用者:合言葉@` の形を `***` に置き換えるので、ログから写した出力は SHA-256 か行ごとの照合で確かめる (規則 masked-oracles)。
