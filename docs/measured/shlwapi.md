# shlwapi の測った規則

## PathCanonicalizeW・PathFileExistsW (guest/pathcanon.golden・pathcanon5.golden・attrex.golden、808)

- 結果が空なら `\`、`X:` だけなら `X:\`。終わりの点は `*` の後でなければ落とす。`\\?\X:` の `\\?\` は外す。
- 260 単位以上の結果は空の文字列と FALSE、ERROR_FILENAME_EXCED_RANGE (0xCE)。どちらかが NULL なら ERROR_INVALID_PARAMETER。
- PathFileExistsW の NULL は FALSE で最後のエラーを変えない。他は GetFileAttributesW と同じエラー。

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
