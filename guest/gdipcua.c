/* GdipSetPenCustomStartCap・EndCap の答えと、矢じりを付けた線。 */
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipGraphicsClear(GPOBJ g, DWORD color);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, float width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipCreateAdjustableArrowCap(float height, float width, int filled, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPenCustomStartCap(GPOBJ pen, GPOBJ cap);
IMPORT DWORD WINAPI GdipSetPenCustomEndCap(GPOBJ pen, GPOBJ cap);
IMPORT DWORD WINAPI GdipGetPenCustomStartCap(GPOBJ pen, GPOBJ *cap);
IMPORT DWORD WINAPI GdipGetPenCustomEndCap(GPOBJ pen, GPOBJ *cap);
IMPORT DWORD WINAPI GdipGetPenStartCap(GPOBJ pen, int *cap);
IMPORT DWORD WINAPI GdipGetPenEndCap(GPOBJ pen, int *cap);
IMPORT DWORD WINAPI GdipSetPenEndCap(GPOBJ pen, int cap);
IMPORT DWORD WINAPI GdipGetCustomLineCapType(GPOBJ cap, int *type);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x1, int y1, int x2, int y2);
#ifndef _WIN64
static void picture(const char *name, GPOBJ image) {
    DWORD c; int x, y;
    say(name); end_line();
    for (y = 0; y < 24; y++) {
        for (x = 0; x < 24; x++) { c = 0; GdipBitmapGetPixel(image, x, y, &c); say(c == 0xffff0000 ? "#" : c == 0xff000000 || c == 0 ? "." : "+"); }
        end_line();
    }
    gp_flush();
}
#endif
int _fltused = 1;
void entry(void) {
    DWORD token = gp_start(); int n = 5, t = 7;
    GPOBJ pen = 0, arrow = 0, got = (GPOBJ)0x1234;
#ifndef _WIN64
    GPOBJ image = 0, g = 0;
    static const float widths[6] = {1.0f, 2.0f, 3.0f, 4.0f, 5.0f, 7.0f};
    int k;
#endif
    out = GetStdHandle(STD_OUTPUT_HANDLE);
#ifndef _WIN64
    GdipCreateBitmapFromScan0(24, 24, 0, ARGB, 0, &image);
    GdipGetImageGraphicsContext(image, &g);
#endif
    GdipCreatePen1(0xffff0000, 1.0f, 2, &pen);
    GdipCreateAdjustableArrowCap(3.0f, 3.0f, 1, &arrow);
    say("get0 "); say_status(GdipGetPenCustomEndCap(pen, &got)); say(" "); say_hex((DWORD)(__SIZE_TYPE__)got); end_line();
    say("set "); say_status(GdipSetPenCustomEndCap(pen, arrow)); say(" "); say_status(GdipGetPenEndCap(pen, &n)); say(" "); say_dec((DWORD)n); say(" "); say_status(GdipGetPenStartCap(pen, &n)); say(" "); say_dec((DWORD)n); end_line();
    got = 0; say("get1 "); say_status(GdipGetPenCustomEndCap(pen, &got)); say(" "); say_dec(got == arrow); say(" "); say_status(GdipGetCustomLineCapType(got, &t)); say(" "); say_dec((DWORD)t); end_line();
    say("null "); say_status(GdipSetPenCustomEndCap(0, arrow)); say(" "); say_status(GdipSetPenCustomEndCap(pen, 0)); say(" "); say_status(GdipSetPenCustomStartCap(0, 0)); say(" "); say_status(GdipGetPenCustomStartCap(0, &got)); say(" "); say_status(GdipGetPenCustomStartCap(pen, 0)); say(" "); say_status(GdipGetPenEndCap(pen, &n)); say(" "); say_dec((DWORD)n); end_line();
    say("plain "); say_status(GdipSetPenEndCap(pen, 0)); got = (GPOBJ)0x1234; say(" "); say_status(GdipGetPenCustomEndCap(pen, &got)); say(" "); say_hex((DWORD)(__SIZE_TYPE__)got); end_line();
    GdipSetPenCustomEndCap(pen, arrow);
#ifndef _WIN64
    for (k = 0; k < 6; k++) {
        GdipDeletePen(pen);
        GdipCreatePen1(0xffff0000, widths[k], 2, &pen);
        GdipSetPenCustomEndCap(pen, arrow);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawLineI(g, pen, 3, 12, 20, 12)); picture("flat", image);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawLineI(g, pen, 12, 20, 12, 3)); picture("up", image);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawLineI(g, pen, 3, 5, 20, 17)); picture("slant", image);
        GdipSetPenCustomStartCap(pen, arrow);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawLineI(g, pen, 3, 12, 20, 12)); picture("both", image);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawLineI(g, pen, 2, 20, 21, 9)); picture("steep", image);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawLineI(g, pen, 10, 2, 14, 21)); picture("down", image);
    }
#endif
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
