/*
 * GDI+ の道のグラデーションの筆の混ぜ方 (Blend・PresetBlend・LinearBlend・SigmaBlend) の格子。
 *
 * 格子は guest/gdipblend.h にあり、線のグラデーションと同じ。並びの長さ・端の位置・読み出しの溜めの長さ・頂の場所と高さを変えて、置いた答えと読み返した並びを書く。
 */
#include "gdippgrad.h"

void entry(void) {
    DWORD token;
    GPOBJ brush;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdippgblend: start\r\n");
    SetLastError(MARK);
    token = gp_start();
    brush = plain();
    blends(brush);
    GdipDeleteBrush(brush);
    brush = plain();
    sigmas(brush);
    GdipDeleteBrush(brush);
    GdiplusShutdown(token);
    say("gdippgblend: end\r\n");
    gp_flush();
    ExitProcess(42);
}
