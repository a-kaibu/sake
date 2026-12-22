# comctl32 の測った規則

## ImageList_Read (guest/imagelist.golden、CI の Windows と 808、2026-12-21、体験版 9ecf)

- 流れは IStream の Read だけで順に読む。初めは 28 バイトの見出し: 目印 0x4C49・版 0x0101・画像の数・持てる数・増やす数・幅・高さ (各 16 ビット)・背景 (32 ビット)・印 (16 ビット)・重ねる画像の番号。目印か版が違えば、見出しだけを読んで NULL (最後のエラーは変えない)。
- 続く帯は BITMAPFILEHEADER・BITMAPINFOHEADER・色表・画素。画素は 4096 バイトに入る行の数ごとに読む。印 0x10FF (Delphi) は色の帯・1 ビットのマスクの帯・終わりの 22 バイト、0x21 (ILC_COLOR32 | ILC_MASK) は色とマスク、0x20 は色だけ。32 ビットの DIB セクションの帯は、画素をセクションのメモリへ一度に読む。
- 読みが足りないか見出しの大きさが違えば、作った帯を消して NULL。プロセスで最初に作れた並びは最後のエラーを 0 にし、次からは変えない。
- 帯は横に 4 枚ずつ並ぶ。印 0x10FF の色の帯は画面と互換のビットマップ (GetObjectA で 32 ビット)、マスクは白黒のビットマップになる。
- ImageList_GetImageInfo は IMAGEINFO の Unused1・Unused2 に触れない。番号が数の外なら何も書かずに FALSE。
- NULL の並び: ImageList_GetIconSize・ImageList_Destroy は FALSE、ImageList_GetImageCount・ImageList_GetBkColor は 0 で、最後のエラーは変えない。

## _TrackMouseEvent (guest/trackcc.golden、808、2026-12-22)

- user32 の TrackMouseEvent と同じ筋書き (guest/track.c) の出力が一字も違わない。返り値・最後のエラー・WM_MOUSELEAVE の届き方のどれも同じで、sake は user32 の同じ関数へ渡す。
