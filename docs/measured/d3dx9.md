# D3DX 9 (d3dx9_35.dll・d3dx9_43.dll) の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。DLL は Windows に付かないので、CI は scripts/ci/redist.ps1 で Microsoft の再頒布の書庫から、808 と同じ SHA-256 のものを置く。

## D3DXAssembleShader のピクセルシェーダー 1.0 (guest/asmps10.golden、体験版 e155)

- `ps.1.0` と `ps_1_0` は版 1.1 (0xFFFF0101) として組み立て、`warning X2015` を必ず知らせる。大文字の `PS.1.0` は版ではなく、版の無い文と同じ `error X2001` だけになる。
- 区切りは空白・タブ・改行。注釈は `;`・`//`・`/* */`。文の中の NUL の後は読まない。知らせの行番号は文の行で、文の終わりの検査は終わりの行を出す。
- 数の `f` は小数部の数字の後だけに付く。`1.f` の `f` は別の語で、文法の誤りになる。値は最も近い単精度 (非正規化数も残る)。
- `mov` の書き先は 0x800F0000 の形、読み元のそのままの選び方は 0xE4、`.a` は 0xFF。
- 文法の誤り (X2000) はそこで止まる。範囲の外の登録 (X2005) の後は、文の終わりの検査をしない。書いていない印の読み (X5036) は読み元ごとに続けて知らせる。
- 検査の誤りは D3DXERR_INVALIDDATA (0x88760B59)、文の終わりの検査 (r0 の書き忘れ X5090、計算が 8 を超える X5088) だけなら E_FAIL。
- 失敗すると、語の出力先に NULL を書く。知らせの ID3DXBuffer は、成功しても失敗しても作る。大きさは終わりの NUL を含む。どちらの出力先も NULL でよい。NULL の文は空の文と同じ。
- 最後のエラーは、プロセスで初めての呼び出しだけが (成功しても) 0 にする。

## ID3DXBuffer (guest/asmps10.golden)

- 作ったときの参照は 1。IUnknown と ID3DXBuffer の照会は同じポインタを返して参照を増やす。他の IID は E_NOINTERFACE で NULL を書く。

## 読み込みと export の名前 (guest/loaddx43.golden・loaddx43u.golden・loaddx35.golden・loaddx35u.golden・exportsdx35.golden・exportsdx43.golden、2026-12-22、体験版 47d8)

- LoadLibraryA で初めて読み込むと、user32 をまだ読み込んでいないプロセス (kernel32 だけを import) では成功しても最後のエラーが ERROR_SXS_KEY_NOT_FOUND (14007) になる。user32 と gdi32 を import した実行ファイルでは変わらない。二つ目の版を読み込んでも変わらない (一つ目が user32 を読み込んでいる)。35 版と 43 版は同じ。
- GetProcAddress は大文字と小文字を区別し、無い名前は NULL と ERROR_PROC_NOT_FOUND。二度読み込んで一度放しても読み込んだまま。
- export は 35 版が 0x14E 個、43 版が 0x149 個で、全て名前を持つ。
