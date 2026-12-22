/*
 * 高さ 17 と、太字の高さ 18 の、CP932 の全ての字の形 (glyphsweep.h) を確かめるゲスト。
 */
#include "out.h"
#include "glyphsweep.h"

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphdense: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, 17, 0, 400, 1);
    sweep(dc, 18, 0, 700, 1);
    DeleteDC(dc);
    put("glyphdense: end\r\n");
    ExitProcess(42);
}
