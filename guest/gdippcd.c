#define OUT_HELD 65536
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPenLineCap197819(GPOBJ pen, int start, int end, int dash);
IMPORT DWORD WINAPI GdipSetPenLineJoin(GPOBJ pen, int join);
IMPORT DWORD WINAPI GdipSetPenMiterLimit(GPOBJ pen, DWORD limit);
IMPORT DWORD WINAPI GdipDrawLine(GPOBJ g, GPOBJ p, DWORD a, DWORD b, DWORD c, DWORD d);
IMPORT DWORD WINAPI GdipDrawRectangle(GPOBJ g, GPOBJ p, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipDrawEllipse(GPOBJ g, GPOBJ p, DWORD x, DWORD y, DWORD w, DWORD h);
IMPORT DWORD WINAPI GdipDrawBezier(GPOBJ g, GPOBJ p, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g2, DWORD h);
static DWORD pixels[1024];
static DWORD sum(void) { DWORD s = 2166136261u; int i; for (i = 0; i < 1024; i++) { s = (s ^ pixels[i]) * 16777619u; pixels[i] = 0; } return s; }
void entry(void) {
    DWORD token = gp_start();
    static const DWORD WIDTHS[3] = {0, 0x3f800000, 0x3fc00000};
    static const int CAPS[4] = {0, 1, 2, 3};
    GPOBJ image = 0, g = 0;
    int w, c, j, s, shape;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, ARGB, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (w = 0; w < 3; w++) for (s = 3; s < 5; s++) for (shape = 0; shape < 4; shape++) for (c = 0; c < 4; c++) for (j = 0; j < 4; j++) {
        GPOBJ pen = 0;
        DWORD st, st2;
        GdipSetSmoothingMode(g, s);
        GdipCreatePen1(0xff336699, WIDTHS[w], 2, &pen);
        st = GdipSetPenLineCap197819(pen, CAPS[c], CAPS[3 - c], c);
        st2 = GdipSetPenLineJoin(pen, j);
        GdipSetPenMiterLimit(pen, c & 1 ? 0x3f800000 : 0x41a00000);
        if (shape == 0) GdipDrawLine(g, pen, 0x40900000, 0x40d00000, 0x41d00000, 0x41a40000);
        else if (shape == 1) GdipDrawRectangle(g, pen, 0x40900000, 0x40a00000, 0x41900000, 0x41800000);
        else if (shape == 2) GdipDrawEllipse(g, pen, 0x40900000, 0x40a00000, 0x41900000, 0x41800000);
        else GdipDrawBezier(g, pen, 0x40800000, 0x41a00000, 0x41400000, 0x40000000, 0x41a00000, 0x41e00000, 0x41e00000, 0x40e00000);
        say("c "); say_hex(w << 16 | s << 12 | shape << 8 | c << 4 | j); say(" "); say_hex(st); say(" "); say_hex(st2); say(" "); say_hex(sum()); end_line();
        GdipDeletePen(pen);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
