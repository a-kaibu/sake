/*
 * 機械のフォント (msgothic.ttc の MS PGothic) の太さ 700 の GetTextExtentPoint32W と GetGlyphOutlineW (guest/fontglyph.h)。
 */
#include "fontglyph.h"

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fontbold: start\r\n");
    dc = CreateCompatibleDC(NULL);
    face(dc, 700);
    DeleteDC(dc);
    put("fontbold: end\r\n");
    ExitProcess(42);
}
