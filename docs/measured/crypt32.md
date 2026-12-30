# crypt32 の測定

## CryptBinaryToStringA・CryptBinaryToStringW (cryptenc.golden・cryptroom.golden・cryptstep.golden、CI の windows-2025、2026-12-22、masu の移植)

- 書式: 0・3・9 は見出し (CERTIFICATE・NEW CERTIFICATE REQUEST・X509 CRL) の間の Base64、1・6・7 は Base64、2 はそのまま、4・8 は十六進、5 は字の列、A は番地、B は番地と字の列、C は続けて書く十六進、D は詰め物の無い BASE64URI。E から上と、STRICT などの他の旗は ERROR_INVALID_PARAMETER (87)。
- 行の終わりは CR LF、NOCR なら LF、NOCRLF (と両方) なら無し。十六進 (4・8) は NOCRLF で一行になり、空白は一つずつ。5・A・B は NOCRLF でも列の並びのまま続く。
- HASHDATA (0x10000000) は SHA-1 を書く。PERCENTESCAPE (0x08000000) は 0・1・3・9 の `+` `/` `=` を `%2B` `%2F` `%3D` にし、2・6・7・8・D は変えず、4・5・A・B・C は ERROR_INVALID_DATA (13)。
- W の BINARY は、旗が無ければデータのバイトをそのまま写し (2 バイトで一単位)、HASHDATA か PERCENTESCAPE があれば ANSI からの変換で一バイト一単位。後者は長さの後ろの一単位にも決まらない値を書くので、golden には入れていない。
- 足りない入れ物 (ERROR_MORE_DATA 234): W は何も書かない (大きさ 0 は 87)。A は部分ごとに書く。
- 長さの番地が NULL なら access violation で落ちる。

## CryptStringToBinaryA・CryptStringToBinaryW (cryptdec.golden・cryptgrid.golden・cryptline.golden・crypthead.golden、CI の windows-2025、2026-12-22)

- Base64: 半端な 1 字の組は `(値 << 2) | 4` の 1 バイトになる (足りない字を 64 として重ねる)。`A` → 04、`g` → 84。
- 字の選び直しは、文字列の初めの `-` `_` `+` `/` `=` で決まる。`AQgP=-` は標準、`AQgP-=` は URL を試して失敗し、標準で読んで最後のエラー 13 を残す。
- HEX_ANY は A・B・4・5 の順。失敗した試みの書いたバイトは入れ物に残る。HEXASCII は、バイト一つだけの文字列の他は読めても最後のエラーが 13。
- W の文字列は ANSI に変換してから読む。1252 では最も近い文字への置き換えも起きる (U+FF21 → `A`、U+0141 → `L`、U+3000 → 空白)。sake は置き換えの要る文字で止まる (`TextOutsideCodePage`)。
- 旗の無い W の ANY (7) が BINARY に届くと ERROR_INVALID_USER_BUFFER (1784)。STRICT の W の BINARY は、変換した文字列の後ろの決まらない記憶まで入れ物の大きさだけ写すので、golden は文字列の分だけ。sake は後ろを 0 にする。
- 大きさの番地が NULL なら access violation で落ちる。
