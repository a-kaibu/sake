# dnsapi の測定

## DnsNameCompare_A・W、DnsValidateName_W (dnsname.golden・dnsmore.golden・dnslike.golden、CI の windows-2025、2026-12-22、masu の移植)

- DnsNameCompare: 同じなら 1、違えば 0。両方が NULL なら 1、片方だけなら 0。最後のエラーは変えない。大文字と小文字を区別しない。長さが丁度一つ違うときだけ、長い方の終わりの `.` を一つ除いて比べる (`a` と `a.` は同じ、`a` と `a..` は違う)。
- W は字の写しでなく並べ方の重みで比べる: `^` と U+02C6、U+00AD と U+200D、ß と ẞ、σ と ς、k と U+212A は同じ。全角と半角、ひらがなとカタカナは違う。sake は大文字の写しで同じになる組と ASCII だけの組を答え、他は `NonAsciiName` で止める。
- DnsValidateName_W の書式 6 (最上位の名札) は、終わりの `.` を除いて名札が二つ以上あり、最後の名札が全て数字なら DNS_ERROR_NUMERIC_NAME (9561)、他は 0。
- 他の書式は、空、UTF-8 で 253 バイトを超える (終わりの `.` は数えない)、空の名札がある (`.` だけの名前は良い)、名札が 63 バイトを超えるものを ERROR_INVALID_NAME (123)。組にならないサロゲートは 3 バイト。1 と 3 は `.` があれば 123。
- 字は英数字・`-`・0x80 以上が良く、`_` は DNS_ERROR_NON_RFC_NAME (9556)、他の ASCII は DNS_ERROR_INVALID_NAME_CHAR (9560)。両方あれば 9560。
- 書式 4 は `*` で、書式 5 は `_` で始まらなければ 123。4 は最初の名札が丁度 `*` なら残りの名札だけを確かめる。5 は名札ごとに、後に字の続く先頭の `_` を一つ許す。
- 読み込みは最後のエラーを 0 にし、放しは変えない (smallload.golden)。

## DnsExtractRecordsFromMessage_W・_UTF8 (dnsextract.golden、CI の windows-2025、2026-12-27)

- 電文が 12 バイト以下なら 87。応答コードが 0 と 3 以外なら 9000 に足した値でレコードは無い。3 は 9003 でレコードを返す。応答で答えが 0 件なら、権威の節があれば 9501、無ければ 9502。
- 答え・権威・追加の順に返し、後ろの余りは読まない。権威と追加の節が壊れていても、読み終えた節は返す。
- 答えの節は、CNAME と DNAME を電文の順のまま先に並べる。最後の質問の型が CNAME・DNAME・ANY なら並べ替えない。
- 1 レコードはヒープの 1 ブロックで、名前は指す先の後ろ。名前を持つ型は旗に 0x2000 が立つ。TKEY と TSIG は 0x1000、知らない型は 0x10000 が加わる。
- TKEY と TSIG の pAlgorithmPacket は電文のバイトのまま (圧縮されていれば 2 バイトのポインタ)、pNameAlgorithm は NULL。
- ATMA のデータは 2 から 21 バイト。NAPTR は置き換えの名前がデータの終わりで終わらなければ、文字列を直さず 13。

## レコードの比較・複写・組の切り離しと DnsValidateName_A・_UTF8 (dnsrecords.golden、CI の windows-2025、2026-12-27)

- DnsRecordCompare: 型が違えば 0。旗は 0x10000 (電文のままの印) だけを比べ、節・削除・版・寿命・dwReserved は見ない。文字列は一つ目の版で読む (指定が無ければ UTF-8)。
- 名前は DnsNameCompare と同じ。TXT などと NAPTR の service・regexp はそのまま、NAPTR の flags は大文字と小文字だけを区別しない。
- 欄の分かる型は欄だけを比べて wDataLength を見ない。長さの欄を持つ型は、その長さまで。他の型 (AAAA・NULL・DNAME・NXT・KX・TKEY・TSIG・WINSR など) は wDataLength とバイトが全て同じかで、番地は値のまま比べる。
- DnsRecordSetCompare: 一つ目の順に、まだ残る同じ二つ目を全部取る。両方にレコードがあり残りが無ければ 1。残りは自分の版の複写を出力先につなぐ (無ければ NULL)。
- DnsRecordCopyEx: 写し先の版が 1 から 3 でない、レコードにも引数にも元の版が無い、直せない文字列、要る番地が NULL なら NULL。旗は節・削除・0x10000 を残し、版、持ち主の名前があれば 0x2000、番地を持つ型は 0x1000 を足す。
- 複写の wDataLength は型の構造体の大きさに中の長さを足したもの (A は 0 か 4)。長さ 0 の指す先は NULL。
- DnsRecordSetCopyEx: 元の持ち主の名前の番地が前のレコードと同じなら、前の写しの名前を指し 0x2000 を付けない。
- DnsRecordSetDetach: 型か節が前のレコードと違うか、名前があって前と違う (前に名前が無い場合を含む) 所の前を切り、その先頭を返す。
- DnsValidateName_A・_UTF8: NULL は 123。空の名前は 123 (書式 6 は 0 で最後のエラー 87)。7 以上の書式は 87。ASCII でない字は `_` と同じ 9556 になる (W では良い字)。UTF8 で読めない列は 123 (書式 6 は最後のエラー 1113)。
