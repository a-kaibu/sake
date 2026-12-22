/*
 * 幅 0 の高さ 7 から 52 の字の形 (glyphsweep.h) を、間を空けた字で確かめるゲスト。
 */
#include "out.h"
#include "glyphsweep.h"

void entry(void) {
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphsizes: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (i = 7; i <= 52; i++) {
        sweep(dc, i, 0, 400, 61);
    }
    DeleteDC(dc);
    put("glyphsizes: end\r\n");
    ExitProcess(42);
}
