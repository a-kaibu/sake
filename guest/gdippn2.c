#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdippen-imports.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD c, GPOBJ *b);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ b);
IMPORT DWORD WINAPI GdipSetSolidFillColor(GPOBJ b, DWORD c);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipGetPenColor(GPOBJ pen, DWORD *color);
IMPORT DWORD WINAPI GdipGetPenWidth(GPOBJ pen, DWORD *width);
IMPORT DWORD WINAPI GdipGetPenUnit(GPOBJ pen, int *unit);
IMPORT DWORD WINAPI GdipGetPenFillType(GPOBJ pen, int *type);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ p, int a, int b, int c, int d);
#ifndef _WIN64
static DWORD pixels[1024];
static DWORD sum(void) { DWORD s = 2166136261u; int i; for (i = 0; i < 1024; i++) { s = (s ^ pixels[i]) * 16777619u; pixels[i] = 0; } return s; }
#endif
void entry(void) {
    DWORD token = gp_start();
    static const DWORD WIDTHS[4] = {0x3f800000, 0x40400000, 0x40a00000, 0};
    GPOBJ brush = 0, pen = 0;
#ifndef _WIN64
    GPOBJ image = 0, g = 0;
#endif
    int unit, w;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
#ifndef _WIN64
    GdipCreateBitmapFromScan0(32, 32, 128, ARGB, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
#endif
    GdipCreateSolidFill(0x80ff4020, &brush);
    for (unit = -1; unit < 9; unit++) for (w = 0; w < 4; w++) {
        DWORD st, color = 0, width = 0;
        int got = -1, type = -1;
        pen = (GPOBJ)0x11111111;
        st = GdipCreatePen2(brush, WIDTHS[w], unit, &pen);
        say("p "); say_hex((unit + 1) << 4 | w); say(" "); say_hex(st); say(" "); say_hex(pen == (GPOBJ)0x11111111 ? 1 : pen == 0 ? 2 : 3);
        if (!st) {
            GdipSetSolidFillColor(brush, 0xff00ff00);
            say(" "); say_hex(GdipGetPenColor(pen, &color)); say(" "); say_hex(color);
            GdipGetPenWidth(pen, &width); GdipGetPenUnit(pen, &got); GdipGetPenFillType(pen, &type);
            say(" "); say_hex(width); say(" "); say_hex(got); say(" "); say_hex(type);
#ifndef _WIN64
            GdipDrawLineI(g, pen, 2, 3, 28, 25);
            say(" "); say_hex(sum());
#endif
            GdipSetSolidFillColor(brush, 0x80ff4020);
            GdipDeletePen(pen);
        }
        end_line();
    }
    {
        say("n "); say_hex(GdipCreatePen2(0, WIDTHS[0], 2, &pen)); say(" "); say_hex(GdipCreatePen2(brush, WIDTHS[0], 2, 0));
        end_line();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
