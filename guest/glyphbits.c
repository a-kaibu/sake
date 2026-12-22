/*
 * GetGlyphOutlineW の白黒の形 (GGO_BITMAP) を CP932 の全ての文字で確かめるゲスト (glyphrows.h)。高さ -24・太さ 400。
 */
#include "out.h"
#include "glyphrows.h"

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphbits: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, -24, 400, GGO_BITMAP, 1);
    DeleteDC(dc);
    put("glyphbits: end\r\n");
    ExitProcess(42);
}
