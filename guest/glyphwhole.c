/*
 * 体験版の使う大きさ (高さ 17・幅 7・太さ 900) と高さ 12 の、CP932 の全ての字の形 (glyphsweep.h) を確かめるゲスト。
 */
#include "out.h"
#include "glyphsweep.h"

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("glyphwhole: start\r\n");
    dc = CreateCompatibleDC(NULL);
    sweep(dc, 17, 7, 900, 1);
    sweep(dc, 12, 0, 400, 1);
    DeleteDC(dc);
    put("glyphwhole: end\r\n");
    ExitProcess(42);
}
