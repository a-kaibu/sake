# imagehlp の測定

## CheckSumMappedFile (checksum.golden、CI の windows-2025、2026-12-22、masu の移植)

- 長さ 0 か NULL の像は 0 と ERROR_INVALID_PARAMETER で、出力先を変えない。
- 見出しは、長さ 0x40 以上、`MZ`、`PE\0\0`、見出し + 0x18 が長さより小さいとき。無ければ 0 を返し、欄は 0、和は全ての語の和 + 長さ。版が 0x10B・0x20B でなければ 0 を返し、欄も和も 0。
- 見出しがあれば、見出し + 0x58 の欄を除いて足す。見出しが奇数の番地なら、欄の直前の 1 バイトと像の終わりの半端な 1 バイトを足さない。
- 見出しがあり、欄の前で終わる像では、Windows は像の後ろを読んで access violation になる (ゲストの行から除いた)。sake は `HeaderCutShort` で止める。
- 読み込みも最後の放しも最後のエラーを 0 にする (smallload.golden)。
