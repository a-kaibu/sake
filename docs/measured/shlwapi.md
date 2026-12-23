# shlwapi の測った規則

## PathCanonicalizeW・PathFileExistsW (guest/pathcanon.golden・pathcanon5.golden・attrex.golden、808)

- 結果が空なら `\`、`X:` だけなら `X:\`。終わりの点は `*` の後でなければ落とす。`\\?\X:` の `\\?\` は外す。
- 260 単位以上の結果は空の文字列と FALSE、ERROR_FILENAME_EXCED_RANGE (0xCE)。どちらかが NULL なら ERROR_INVALID_PARAMETER。
- PathFileExistsW の NULL は FALSE で最後のエラーを変えない。他は GetFileAttributesW と同じエラー。

## SHAutoComplete (guest/comboedit.golden、808、2026-12-20)

- COM を初期化していないスレッドで、ダイアログの ComboBox の中の Edit に SHAutoComplete(Edit, SHACF_FILESYS_ONLY) を呼ぶと E_OUTOFMEMORY (0x8007000E) を返し、最後のエラーを 298 (ERROR_TOO_MANY_POSTS) にする (二度の実行で同じ)。
- ダイアログの手続きには何も送らず、Edit の手続き (GWL_WNDPROC) は替えない。browseui・ieframe・shdocvw・propsys・windows.storage・oleaut32・clbcatq は読み込まれない。

## StrStr・StrStrI・StrRStrI の A と W (guest/strgrid.h・strfirst.h・strfold.h・strsame.c・strkind.c・strmark.h、CI の英語版 Windows Server と 808 の日本語版 Windows 11、2026-12-22)

格子: 4 字の組 (A は 3 組、W は 6 組) の長さ 0 から 4 の全ての文字列と 24 個の探す側。比べ方の表は、全ての UTF-16 の単位について測った出力から build.rs が作る (日本語版は名前の終わりが `ja.txt`)。日本語版の出力はどれも 808 の出力と SHA-256 で同じ。

- NULL の引数の答えは NULL で、最後のエラーは変えない。
- StrStrW は初めの字の同じ単位の所で、続く列を CompareString (大小を区別する) と同じ並べ方で比べる。StrStrI と StrRStrI は初めの字から大小を区別しない並べ方で比べる。比べる列は探す側と同じ長さに切る。A の StrStrI と StrRStrI はバイトの数で切るので、2 バイトの字の途中でも切れる (932 の `a%83a` の中の `a%83` は 0 で見つかる)。
- StrStrA だけは、列でなく一字ずつを単独で比べる。無視される字は、無視される字か文字列の終わりとだけ同じになる。932 の途切れた先頭のバイトは、初めの字のときは他の先頭のバイトと区別する。
- 空の探す側: StrStr と StrRStrI は NULL、StrStrI は初めの無視される字 (U+00AD など) の所で、無ければ NULL。
- StrRStrI は終わりの引数より前から始まる最後の列を返し、列は終わりの引数を越えてよい。
- 長音と繰り返しの印: 前の字がかななら {U+30FC, U+2015}、{U+FF70}、{U+3031, U+3033, U+3035, U+309D, U+30FD}、{U+3032, U+3034, U+309E, U+30FE}、{U+3005, U+303B}、{U+30A0}、{U+A015} の組の中だけで同じ。前が英数字・空白・漢字 (漢字は日本語版だけ) なら、初めの三つの組は互いに同じで、前の字の小文字とも同じになる。前が `-`・U+3001・U+30FB (英語版は漢字も) なら、初めの三つの組が互いに同じになるだけ。前に字が無ければ全ての印が同じ。
- 英語版と日本語版の違い: U+2015 は日本語版だけが印。日本語版は U+AFF4 からのハングルと漢字の仲間が JIS の漢字の順の番号で重なる。
- 最後のエラー: プロセスで一度だけの準備が二つある。A の文字列の準備 (StrStrA・StrStrIA・StrRStrIA と PathRemoveFileSpecA が共有する) は 14007、並べ方の準備 (CompareString と共有する) は 0 にする。両方を一度にする呼び出しの後は、日本語版の StrStrA が 0、他は 14007。英語版の StrStrA は並べ方で比べるときだけ A の文字列の準備をする (日本語版は空でない文字列ならいつも)。StrStrA は初めの字の後の違う字を比べるとき、StrStrW は初めの字が見つかったときだけ並べ方の準備をする。空の文字列では何もしない。
- GitHub Actions のログは `利用者:合言葉@` の形を `***` に置き換えるので、ログから写した出力は SHA-256 か行ごとの照合で確かめる (規則 masked-oracles)。

## URL の関数 (guest/urlgrid.h・urlchars.h、CI の英語版 Windows Server と 808 の日本語版 Windows 11、2026-12-22)

格子: スキーム・区切り・宛先・続きの組 825 個の部分 1 から 6 と旗 0 から 15 (urlgrid.h)、45 の型紙に入れた 1 から 0xFFFF の全ての単位と、パス・宛先・長さの並び (urlchars.h)。W の出力は 808 と SHA-256 で同じで、crates/sake/src/win/shlwapi/url/tests.rs が規則を全ての行と比べる。A の 932 の出力も 808 と SHA-256 で同じ。

- スキームは初めの `:` の前の 2 字以上の英数字と `+` `-` `.`。答えは小文字にする。
- 宛先を持つスキームは ftp・gopher・http・https・news・nntp・snews・telnet だけで、すぐ後に `/` か `\` が二つ要る。file は宛先だけを持ち、名前・合言葉・番号は E_FAIL。file の宛先は `#` で終わらず、ドライブの文字と `:`、または区切りの他の一文字と `|` で始まれば空 (`\\` の後ろの名前も同じ形ならサーバーでなくドライブとして `file:///` になる)。
- 宛先: 初めの `@` の前が名前と合言葉 (初めの `:` で分ける)、後ろが宛先と番号。`[` で始まる宛先は `]` の前の `:` で分けない。無い名前・合言葉・番号は E_INVALIDARG。
- 問い合わせは初めの `?` の後ろで、初めの `#` がその後ろにあればその前まで。スキームのすぐ後が `#` なら空 (file の他)。about・javascript・knownfolder・mailto・shell・vbscript は持たない。
- UrlApplyScheme の旗の順: スキームがあって FORCEAPPLY が無ければ S_FALSE、次に GUESSFILE、GUESSSCHEME (ftp・www・home・mosaic で始まり、後ろに一字以上)、DEFAULT (旗が 0 でも)。
- ファイルの名前: タブと改行を除き、終わりの 0x20 以下を除き、`\` は `/`、制御文字・空白・`"#%&<>?[]^`{|}`・0x7F から 0xFF は `%XX`、0x100 からはそのまま。初めの `#` の前に `?` があるか、`#` のすぐ前が .htm・.html・.hta・.xml・.doc なら、そこから後ろはそのまま写す。`\\` の後にまた区切りが二つ続けば一組を捨てる。U+0008 と `|` で始まる要素は、区切りの一つと共に消える。
- 空の部分は A が S_FALSE、W が S_OK。A の空の URL だけが最後のエラーを 87 にする。

## export の名前 (guest/exports.golden、808、2026-12-20)

- shlwapi.dll は関数 0x39E、名前 0x17C (380 個)。SHAutoComplete は名前で export する。

## パスの関数 24 種の A と W (guest/pathgrid.h、CI の英語版 Windows Server と 808 の日本語版 Windows 11、2026-12-21)

格子: 6 字 (`a` `\` `/` `:` `.` と A の 0x83 / W の U+30BD) を長さ 0 から 4 まで並べた全ての文字列 1555 個と手で選んだ文字列を、'x' で埋めた 300 単位のバッファに写して各関数に通し、返り値と書き換えたバッファを全て書く。W の出力は CI と 808 でバイトまで同じ。A は 1252 (pathgrid.golden) と 932 (pathgrid.ja-golden、808 の出力の SHA256 で全体を確かめた) で、932 の行は 2 バイトの字の 2 バイト目の 0x5C を区切りとしないところだけ違う。規則の本体は crates/sake/src/win/shlwapi/path/rules.rs (rules/tests.rs が三つの格子と全ての行で照らす)。

- 最後のエラー: W は変えない。A はプロセスで初めて文字列の字を歩くときに user32 を読み込み、user32 がまだ無ければその初期化が ERROR_SXS_KEY_NOT_FOUND (0x36B7) にする。user32 が先に読み込まれていれば変えない (guest/delaymods.golden) (guest/pathwarm.c: 27 個の関数と 25 個の文字列の組ごとに新しいプロセスで一度呼ぶ、808)。空の文字列では歩かない。PathIsRoot・PathSkipRoot・PathIsUNCServer・PathIsUNCServerShare は `\\名前` のときだけ、PathStripToRoot は根があるときだけ、PathFindNextComponent は初めが `\` でないとき、PathIsFileSpec は初めが `\` でも `:` でもないとき、PathQuoteSpaces は初めが空白でないときに歩く。PathIsRelative・PathIsUNC・PathGetDriveNumber・PathUnquoteSpaces は歩かない。 CI の英語版 Windows Server 2025 (1252) は PathRemoveFileSpecA・PathCanonicalizeA が長い文字列で、PathFindNextComponentA・PathQuoteSpacesA と `\\名前` の四つがいつも変えないなど、変える組が少ない (scripts/ci/windows-2025/pathwarm.diff)。
- A は `\\?\` の接頭辞を知らない (PathIsUNC・PathIsRoot・PathStripToRoot・PathSkipRoot・PathIsUNCServer・PathIsUNCServerShare は `\\?` で始まる文字列を UNC でも根でもないとする)。W は `\\?\X:`・`\\?\UNC\`・`\\?\Volume{GUID}` (名前の ASCII の大小と GUID の 16 進の字の大小はどの組でも根。GUID は 8-4-4-4-12 で `}` で閉じ、続く `\` までが根。`\\.\Volume{..}` は UNC) を根とする。
- ドライブの文字: PathIsRelative と PathGetDriveNumber は ASCII の英字だけ。W の根の関数 (PathRemoveFileSpec・PathStripToRoot・PathSkipRoot・PathIsRoot) は U+00C0 から U+00FF も (× と ÷ の他)。ª µ º Ā ı ſ α А Ⅰ K Ⓐ ア 一 Ａ ａ は根でない。
- PathFindFileName: 区切りは `\` `/` と、区切りで分けた部分に一つだけある `:`。次の字が区切りでも終わりでもない最後の区切りの次。
- PathAddBackslash は長さ 259 以上で NULL。PathQuoteSpaces は長さ + 3 が 260 以上で FALSE。PathAddExtension の NULL の拡張子は `.exe`。
- PathRemoveArgs: `"` の外の初めの空白を 0 にし、引数があれば引数の前までの空白を全て 0 にする (`   ` は初めだけ 0)。
- PathIsUNCServer は `\\?` を偽、W の `\\?\UNC\server` を真とする。

## パスをつなぐ関数と先を調べる関数の A と W (guest/pathjoin.h・pathpfx.h・attrlong.c、808 の日本語版 Windows 11、2026-12-22)

格子: 4 字の長さ 0 から 5 の全ての文字列、5 字の長さ 0 から 2 の文字列の全ての組、手で選んだ組と長さ (pathjoin.h)、`\\?\` などの接頭辞とドライブの文字の行 (pathpfx.h)。出力の先は毎回 'x' で埋めて、終わりの 0 より後ろに残る単位まで書き出す。W と A (932) の出力は 808 と SHA-256 で同じ。規則の本体は crates/sake/src/win/shlwapi/path/rules/join.rs。

- PathCanonicalize は `\` で分けた部分を順に写し、部分ごとに終わりの 0 を書く。`.` は前の `\` を外し、`..` は前の部分も外す。外した単位は消さないので、終わりの 0 より後ろに残る。
- 根 (`\`・`\\`・`X:\`、W の `\\?\Volume{GUID}\`) では、`.` と `..` を後ろの `\` ごと飛ばす。A の `\\名前\..` は `\\` まで戻る。
- 終わりの `.` は全て落とす。ただし `*` のすぐ後の `.` は残す。空になれば `\`、`X:` だけになれば `X:\` (A は ASCII の英字だけ、W はどの字でも)。
- W は `\\?\X:` を `X:` に、`\\?\UNC\` を `\\` にしてから畳む。A は接頭辞を知らない。
- 部分が 256 単位を越えれば、先頭を 0 にして FALSE。259 単位に収まらない部分は、収まる所まで書いてから先頭を 0 にして FALSE。収まらない `\` は、W は FALSE、A は書かずに続ける。
- PathCombine: 片方が空なら他方だけを、右が相対なら `\` でつないだものを、右が `\` 一つで始まれば左の根につないだものを、他は右だけを畳む。左に根が無ければ先頭を 0 にして FALSE。
- PathAppend は、右が UNC (W は `\\?\` で始まる名前も) でなければ初めの `\` を全て外してから PathCombine と同じにつなぐ。
- PathIsDirectory と PathFileExists は GetFileAttributes と同じ見方をし、無い名前の最後のエラーも同じ。PathIsDirectory の真は 0x10。
- 長い名前 (GetFileAttributes の A と W、PathFileExistsA): 現在のディレクトリとつないだ長さが 259 を越えれば ERROR_PATH_NOT_FOUND (`.` と `..` は畳む前の長さで数える)。収まっていて、一つの部分が 255 字を越えれば ERROR_INVALID_NAME (123)。

## メモリの上の流れ (guest/memstream.c、808 の日本語版 Windows 11、2026-12-22)

- SHCreateMemStream は元が NULL なら大きさによらず空の流れを作る。初めの呼び出しは shcore と combase を読み込み、combase がまだ無ければその初期化が最後のエラーを ERROR_FILE_NOT_FOUND にする (guest/delaymods.golden)。IStream の関数は変えない。
- 位置と長さは 32 ビット。Seek・SetSize の上の 32 ビットは見ないが、CopyTo の数は 64 ビットで、上が 0 でなければ残りを全て写す。Seek の移動は符号付きで、答えは 0 から 0x7FFFFFFF まで。
- 読む数が 0 なら終わりでも S_OK。CopyTo は残りが無くても S_OK で、長さを越えた位置からは中身の後ろにある別のデータを写す (sake は止める)。長さを越えた所に 0 バイト書いても伸びない。
- 縮めてから伸ばした所は 0 に戻る。Clone は中身を分け合い、位置と参照の数は別。
- QueryInterface は IMarshal と IAgileObject にも S_OK を返すが、ポインタが違い、その Release は 1 を返した。sake はこの二つで止める。

## 小さい関数 (guest/shlmisc.c、CI の英語版 Windows Server と 808 の日本語版 Windows 11、2026-12-22)

- FDSA_* は序数 208 から 211 だけで export する。決まりは crates/sake/src/win/shlwapi/fdsa.rs の頭。
- IsOS (序数 437) は Windows の種類で答えが違う。sake は 808 の Windows 11 Home に合わせ、CI の Windows Server の違いは scripts/ci/windows-2025/shlmisc.diff に置く。種類 0x0E と 0x1C は初めだけ最後のエラーを変える。
- SHUnlockShared(NULL) は Windows 自身が落ちる。
- DllGetVersion は shlwapi が 10.0.10586.10068、comctl32 が 5.82.10586.8521 (808)。
