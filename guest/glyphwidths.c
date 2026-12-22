/*
 * 高さと幅を指定した組の字の形 (glyphsweep.h) を、間を空けた字で確かめるゲスト。
 */
#include "out.h"
#include "glyphsweep.h"

void entry(void) {
    static const int HEIGHTS[] = { 8, 12, 16, 17, 21, 24, 32, 48, 64, 70 };
    static const int WIDTHS[] = { 4, 5, 6, 7, 8, 9, 10, 13, 16, 24 };
    HDC dc;
    int i;
    int j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphwidths: start\r\n");
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < 10; i++) {
        for (j = 0; j < 10; j++) {
            sweep(dc, HEIGHTS[i], WIDTHS[j], 400, 151);
        }
    }
    DeleteDC(dc);
    put("glyphwidths: end\r\n");
    ExitProcess(42);
}
