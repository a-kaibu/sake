# msdmo の測定

## Mo*MediaType (mediatype.golden、CI の windows-2025、2026-12-22、masu の移植)

- NULL の引数は E_POINTER で何も変えない。ブロックはプロセスのヒープの丁度の大きさ (型は 72 バイト)。
- MoInitMediaType が書くのは後ろの三語 (pUnk・cbFormat・pbFormat) だけ。取れなければ E_OUTOFMEMORY、最後のエラー 8、pUnk と pbFormat は 0、cbFormat は前のまま。
- MoCopyMediaType は pUnk を写さず 0 にし、AddRef も Release も呼ばない (masu は呼んでいた)。cbFormat か pbFormat が 0 なら書式は無し。取れなければ前の 15 語も変えない。
- MoFreeMediaType は書式を放して pUnk と pbFormat を 0 にし、cbFormat は残す。pUnk の Release は呼ばない。
- MoCreateMediaType・MoDuplicateMediaType は取れなければ出力先を NULL にして E_OUTOFMEMORY。作った型の前の 15 語は初期化しない。
- 読み込みは最後のエラーを ERROR_FILE_NOT_FOUND (2) に、最後の放しは 0 にする (smallload.golden)。

## x64 で作った型の詰め物 (x64mediatype.golden、CI の windows-2025、2027-01-02)

- MoDuplicateMediaType が作る 88 バイトの型の、cbFormat の後の 4 バイト (76 バイト目から) は決まらない。他のゲストの後に
  抜き取りで走らせた実機は 0x003a0043 (ヒープに残っていた文字) を返し、記録を取ったときと毎朝の全件では 0 だった。
  ゲストはこの欄を、呼んだ側が渡した型でだけ書く。
