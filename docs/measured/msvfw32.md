# msvfw32 の Windows 実機の測り (808、Windows 10.0.26300)

## export の名前 (guest/exportsvfw.golden)

- 他の DLL の一覧 (guest/exports.golden) と別の時に測ったので別の golden に置き、build.rs が全ての一覧を一つの表にする。

## DrawDib (guest/drawdib.golden、2026-12-21、体験版 9ecf)

- DrawDibOpen は 0 でない HDRAWDIB。プロセスの最初の一度だけ最後のエラーを 2 (ERROR_FILE_NOT_FOUND) にし、後は変えない。
- DrawDibClose は TRUE、NULL なら FALSE。どちらも最後のエラーは変えない。
- DrawDibDraw の元の矩形は画像の左上から測る (下から上への並びでも)。写像は gdi32 の StretchDIBits と同じで、SRCCOPY。大きさの -1 は、元なら画像の大きさ、
  写し先なら元の大きさ。画素が NULL なら見出しの続きを読む。
- DC の伸縮のモードは COLORONCOLOR (3) になって残る。DDF_SAME_HDC (4) なら前のモードのまま写す。
- DDF_SAME_DRAW (8) と DDF_JUSTDRAWIT (0x80) は普段どおり写す。DDF_DONTDRAW (0x10) と DDF_NOTKEYFRAME (0x800) は写さずに TRUE。
- 上から下への並びの DIB は写さずに FALSE (伸縮のモードは変わる)。HDRAWDIB・DC・見出しが NULL なら FALSE。
