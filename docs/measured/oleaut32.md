# oleaut32 の実機の測定

## BSTR (guest/bstr.golden、808、2026-12-21、体験版 b502)

- 返す番地は 8 で割って 4 余る。前の 4 バイトがバイトの長さ、終わりに 16 ビットの 0。中の 0 も写す。
- SysAllocStringLen は成功すると最後のエラーを 0 にする。長さ 0 も NULL でない BSTR。元が NULL なら場所だけを取る (中身は決まらない)。
- 長さ 0x80000000 と 0xFFFFFFFF は NULL で最後のエラーを変えない (バイトの数があふれる)。0x3FFFFFFF と 0x7FFFFFF0 は NULL と ERROR_NOT_ENOUGH_MEMORY。
- SysReAllocStringLen は TRUE で最後のエラーは 0。元が NULL なら前の中身を長さの分だけ残し、自分の中を指す元も正しく写す。NULL の BSTR には新しく作る。大きすぎる長さなら FALSE で前の BSTR と最後のエラーを保つ。
- SysFreeString は最後のエラーを 0 にし、NULL なら何もせず変えない。

## OleLoadPicture の BMP (olebmp.golden)

- 24 ビットと 32 ビットの BI_RGB を元のビットの数の、下から上の DIB にする。上から下の BMP は行を逆に並べ替える。biSizeImage は見ない
- lSize は 0 か流れの大きさのどちらでも読め、fRunmode は答えを変えない。アプリが先にビットマップを消しても IPicture::Release は 0 を返し、
  最後のエラーを変えない
