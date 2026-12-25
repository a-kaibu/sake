# uxtheme の Windows 実機の測り (808、Windows 10.0.26300)

## export の名前 (guest/exportsux.golden)

- uxtheme.dll は functions=0xC7、names=0x55 (85 個)。guest/exports.golden と別の時 (Windows の版が上がった後) に測ったので別の golden に置き、build.rs が二つを一つの表にする。

## テーマの有無 (guest/uxtheme.golden・guest/uxthemev6.golden、2026-12-21、体験版 c02c)

- LoadLibraryA("uxtheme.dll") は読み込む前に無い DLL を読み込み、最後のエラーを 0 にする。
- IsAppThemed はプロセスで最初の呼び出しが FALSE、二度目からは TRUE。IsThemeActive は TRUE、GetThemeAppProperties は 3 (STAP_ALLOW_NONCLIENT | STAP_ALLOW_CONTROLS)。どれも最後のエラーを 0 にする (呼ぶ前の 1234 を消す)。
- Common-Controls 6 の manifest (guest/uxthemev6.rc) の有無で答えは変わらない (二つの出力は名前の他は同じ)。
- どちらも 3 回とも同じ (sha256 563DB793… 497 バイト、8C85DEE3… 501 バイト)。
- IsAppThemed より前に他の関数を呼んだときの最初の IsAppThemed は測っていない (UxthemeCase::FirstAppThemedAfterOthers)。
