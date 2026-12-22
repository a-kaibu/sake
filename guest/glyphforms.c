/*
 * 高さ -24・太さ 400 の GGO_BITMAP の形 (glyphrows.h) を CP932 の全ての字で、太さ 700、GGO_GRAY2_BITMAP・GGO_GRAY4_BITMAP、他の高さの
 * 形を 16 字ごとに 1 字で確かめるゲスト。
 */
#include "out.h"
#include "glyphrows.h"

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphforms: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, -24, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -24, 400, GGO_BITMAP, 1);
    sweep(dc, -24, 700, GGO_GRAY2_BITMAP, 16);
    sweep(dc, -24, 400, GGO_GRAY4_BITMAP, 16);
    sweep(dc, -20, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -36, 400, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -48, 700, GGO_GRAY8_BITMAP, 16);
    sweep(dc, -64, 400, GGO_GRAY8_BITMAP, 16);
    DeleteDC(dc);
    put("glyphforms: end\r\n");
    ExitProcess(42);
}
