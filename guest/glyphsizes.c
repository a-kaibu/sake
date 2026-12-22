/*
 * GetGlyphOutlineW の灰色の形を、太さ 700・GGO_GRAY2_BITMAP・GGO_GRAY4_BITMAP・他の高さで、CP932 の 16 字ごとに 1 字確かめる
 * ゲスト (guest/glyphhash.h)。
 */
#include "glyphhash.h"

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphsizes: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, -24, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -24, 700, GGO_GRAY2_BITMAP, 16);
    sweep(dc, -24, 400, GGO_GRAY4_BITMAP, 16);
    sweep(dc, -20, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -36, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -48, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -64, 400, GGO_GRAY8_BITMAP, 16);
    DeleteDC(dc);
    put("glyphsizes: end\r\n");
    ExitProcess(42);
}
