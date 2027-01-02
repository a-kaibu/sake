/* GdipSetPenMode (PenAlignment) の答えと描き方。 */
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipGraphicsClear(GPOBJ g, DWORD color);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPenMode(GPOBJ pen, int mode);
IMPORT DWORD WINAPI GdipGetPenMode(GPOBJ pen, int *mode);
IMPORT DWORD WINAPI GdipDrawRectangleI(GPOBJ g, GPOBJ pen, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x1, int y1, int x2, int y2);
IMPORT DWORD WINAPI GdipDrawEllipseI(GPOBJ g, GPOBJ pen, int x, int y, int w, int h);
static void picture(const char *name, GPOBJ image) {
    DWORD c; int x, y;
    say(name); end_line();
    for (y = 0; y < 16; y++) {
        for (x = 0; x < 16; x++) { c = 0; GdipBitmapGetPixel(image, x, y, &c); say(c == 0xffff0000 ? "#" : c == 0xff000000 || c == 0 ? "." : "+"); }
        end_line();
    }
    gp_flush();
}
void entry(void) {
    DWORD token = gp_start(); int m = 77, k;
    GPOBJ image = 0, g = 0, pen = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(16, 16, 0, ARGB, 0, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreatePen1(0xffff0000, 0x3f800000 /* 1 */, 2, &pen);
    SetLastError(MARK); say("get "); say_status(GdipGetPenMode(pen, &m)); say(" "); say_dec(m); end_line();
    for (k = -1; k <= 5; k++) { say("set "); say_dec(k); say(" "); say_status(GdipSetPenMode(pen, k)); m = 77; GdipGetPenMode(pen, &m); say(" "); say_dec(m); end_line(); }
    say("null "); say_status(GdipSetPenMode(0, 1)); say(" "); say_status(GdipGetPenMode(0, &m)); say(" "); say_status(GdipGetPenMode(pen, 0)); end_line();
    for (k = 0; k < 1; k++) {
        GdipSetPenMode(pen, k);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawRectangleI(g, pen, 2, 2, 10, 10)); picture(k ? "rect1" : "rect0", image);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawLineI(g, pen, 2, 8, 13, 8)); picture(k ? "line1" : "line0", image);
        GdipGraphicsClear(g, 0xff000000); say_status(GdipDrawEllipseI(g, pen, 2, 2, 11, 11)); picture(k ? "oval1" : "oval0", image);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
