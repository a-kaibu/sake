# winmm の、Windows 実機で測った規則

実機の出力 (`guest/<名前>.golden`、Windows の CI が三者一致を確かめる) から決めた規則。実装はこの規則に従い、規則を変えるときは golden を測り直す。

## メモリの RIFF を読む mmio (guest/mmiomem.golden・mmiofirst.golden・mmiolate.golden、808、2026-12-21、体験版 113f)

- mmio の関数のプロセスで最初の呼び出しは最後のエラーを 0 にする (先に timeGetTime を呼んでいても同じ)。空でない名前の最初の
  MMIO_TOUPPER は ERROR_SXS_KEY_NOT_FOUND (0x36b7) にする。他は変えない。
- mmioOpenA('MEM '): wErrorRet だけを 0 にし、MMIOINFO の他の欄は書かない。
- mmioDescend: 塊の頭の 8 バイトを ckid・cksize の欄へ直に読むので、途中で切れたファイルでは読めた分だけ欄が変わる。中身の始まりを
  書いた後で親の終わりと比べ、(中身の始まり - 8) が親の中身の終わり以後なら MMIOERR_CHUNKNOTFOUND (0x109) で fccType は変えない。
  RIFF・LIST は次の 4 バイトが fccType、他は 0。違う塊は後ろへ飛ばし、入れ物の終わりを越えれば MMIOERR_CANNOTSEEK (0x107)。
  NULL の番号は dwFlags だけを 0 にして 0x102。
- mmioAscend: 中身の始まり + 偶数に切り上げた大きさ (0xFFFFFFFF は回って 0)。31 ビットを越えれば 0x110、入れ物の終わりを越えれば
  0x107 で、どちらも位置は動かない。
- mmioRead: 負の数は 0、NULL の番号は -1。mmioClose の NULL は 5。
- mmioStringToFOURCCA: 4 文字に足りない所は空白、4 文字を超えた所は見ない。MMIO_TOUPPER は先頭の 4 文字を大文字にする。
