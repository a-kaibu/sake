# kernel32 の、Windows 実機で測った規則

実機の出力から決めた規則。英語は CI の Windows (1252、`guest/<名前>.golden`)、日本語は日本語版 Windows (808、ACP 932、`guest/<名前>.ja-golden`)。実装はこの規則に従い、規則を変えるときは測り直す。

## FormatMessageA・FormatMessageW (formatmsg.ja-golden・trialmisc.golden で確定)

- FROM_SYSTEM | IGNORE_INSERTS (0x1200、ARGUMENT_ARRAY 0x2000 を足しても同じ)。言語 0 と 0x400 は画面の言語 (日本語版なら日本語)、0x409 は英語、0x411 は日本語
- 文の終わりは CRLF。返す長さは終わりの 0 を数えない (A 版はバイト、W 版は UTF-16 の単位)。成功は最後のエラーを変えない
- W 版: 入れ物が長さ + 1 単位に足りなければ大きさ - 1 単位までと 0 を書き、0 を返して ERROR_INSUFFICIENT_BUFFER (0x7a)。大きさ 0 は何も書かない
- A 版: 大きさを W 版の単位の数と見て、W 版の長さ以下なら何も書かない (8 バイトの入れ物は 'Z' のまま)。超えれば 932 のバイトへ変え、バイトの長さ + 1 に足りなければ大きさ - 1 バイトまでと 0 を書く (どちらも 0x7a で 0)。測ったのは切る所が CR か LF の場合だけ
- 無い番号 (0xFFFF) は ERROR_MR_MID_NOT_FOUND (0x13d) で 0、入れ物は変えない
- 幅 0xFF (MAX_WIDTH_MASK) は終わりの CRLF を空白一つにする (長さは 1 減る)
- ALLOCATE_BUFFER は同じ文を LocalAlloc のブロックに置いて指し先を書く。LocalFree で NULL が返る
- 英語版 Windows に資源の無い言語 (0x411・0x412・0x804) を渡すと、その言語をプロセスで初めて引いたときは ERROR_MUI_FILE_NOT_FOUND (0x3afc)、二度目からは ERROR_MUI_FILE_NOT_LOADED (0x3b01) で 0。A 版・W 版を問わず、言語ごとに数える (formatlang.golden)

## IsProcessorFeaturePresent (cpufeature.golden)

- 21 (VIRT_FIRMWARE_ENABLED) は実行機で 0 と 1 に分かれ、CPUID の VMX のビットとも揃わない。sake は 808 と同じ 0

## ソートキー (sortkey.golden、日本語版は 808 の出力)

- 日本語版 (932) は 0x5C (円記号) の第一の重みだけが英語版と違う: 07 9A (英語版 07 41)
