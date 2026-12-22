/*
 * GetGlyphOutlineW の GGO_GRAY8_BITMAP の形を CP932 の全ての文字で確かめるゲスト (guest/glyphhash.h)。高さ -24・太さ 400。
 */
#include "glyphhash.h"

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphhash: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, -24, 400, GGO_GRAY8_BITMAP, 1);
    DeleteDC(dc);
    put("glyphhash: end\r\n");
    ExitProcess(42);
}
