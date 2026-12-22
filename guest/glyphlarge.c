/*
 * 幅 0 の高さ 53 から 72 と、命令の働きの変わる 255 と 256 の字の形 (glyphsweep.h) を、間を空けた字で確かめるゲスト。
 */
#include "out.h"
#include "glyphsweep.h"

void entry(void) {
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphlarge: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (i = 53; i <= 72; i++) {
        sweep(dc, i, 0, 400, 61);
    }
    sweep(dc, 255, 0, 400, 487);
    sweep(dc, 256, 0, 400, 487);
    DeleteDC(dc);
    put("glyphlarge: end\r\n");
    ExitProcess(42);
}
