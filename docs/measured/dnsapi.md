# dnsapi の測定

## DnsNameCompare_A・W、DnsValidateName_W (dnsname.golden・dnsmore.golden・dnslike.golden、CI の windows-2025、2026-12-22、masu の移植)

- DnsNameCompare: 同じなら 1、違えば 0。両方が NULL なら 1、片方だけなら 0。最後のエラーは変えない。大文字と小文字を区別しない。長さが丁度一つ違うときだけ、長い方の終わりの `.` を一つ除いて比べる (`a` と `a.` は同じ、`a` と `a..` は違う)。
- W は字の写しでなく並べ方の重みで比べる: `^` と U+02C6、U+00AD と U+200D、ß と ẞ、σ と ς、k と U+212A は同じ。全角と半角、ひらがなとカタカナは違う。sake は大文字の写しで同じになる組と ASCII だけの組を答え、他は `NonAsciiName` で止める。
- DnsValidateName_W の書式 6 (最上位の名札) は、終わりの `.` を除いて名札が二つ以上あり、最後の名札が全て数字なら DNS_ERROR_NUMERIC_NAME (9561)、他は 0。
- 他の書式は、空、UTF-8 で 253 バイトを超える (終わりの `.` は数えない)、空の名札がある (`.` だけの名前は良い)、名札が 63 バイトを超えるものを ERROR_INVALID_NAME (123)。組にならないサロゲートは 3 バイト。1 と 3 は `.` があれば 123。
- 字は英数字・`-`・0x80 以上が良く、`_` は DNS_ERROR_NON_RFC_NAME (9556)、他の ASCII は DNS_ERROR_INVALID_NAME_CHAR (9560)。両方あれば 9560。
- 書式 4 は `*` で、書式 5 は `_` で始まらなければ 123。4 は最初の名札が丁度 `*` なら残りの名札だけを確かめる。5 は名札ごとに、後に字の続く先頭の `_` を一つ許す。
- 読み込みは最後のエラーを 0 にし、放しは変えない (smallload.golden)。
