#define OUT_HELD 65536
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
IMPORT DWORD WINAPI GdipDrawLine(GPOBJ g, GPOBJ p, DWORD a, DWORD b, DWORD c, DWORD d);
static DWORD pixels[1024];
static void row(DWORD id, DWORD st) {
    int x, y;
    say("l "); say_hex(id); say(" "); say_hex(st);
    for (y = 0; y < 32; y++) { DWORD bits = 0; for (x = 0; x < 32; x++) if (pixels[y * 32 + x] >> 24) bits |= 1u << x; say(" "); say_hex(bits); }
    { DWORD sum = 2166136261u; for (x = 0; x < 1024; x++) { sum = (sum ^ pixels[x]) * 16777619u; pixels[x] = 0; } say(" "); say_hex(sum); }
    end_line();
}
void entry(void) {
    DWORD token = gp_start();
    static const DWORD WIDTHS[5] = {0, 0x3f000000, 0x3f800000, 0xbf800000, 0x3dcccccd};
    static const DWORD LINES[8][4] = {
        {0x40900000, 0x40d00000, 0x41d00000, 0x40d00000}, {0x40900000, 0x40c00000, 0x41d00000, 0x40c00000},
        {0x41200000, 0x40900000, 0x41200000, 0x41a00000}, {0x41280000, 0x40900000, 0x41280000, 0x41a00000},
        {0x41d00000, 0x40d00000, 0x40900000, 0x40d00000}, {0x40900000, 0x40d00000, 0x40a00000, 0x40d00000},
        {0x40900000, 0x40d00000, 0x40900000, 0x40d00000}, {0x40900000, 0x41100000, 0x41d00000, 0x41140000}};
    GPOBJ image = 0, g = 0;
    int w, s, unit, k, scale;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, ARGB, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (unit = 0; unit < 2; unit++) for (scale = 0; scale < 2; scale++) for (w = 0; w < 5; w++) for (s = 3; s < 5; s++) for (k = 0; k < 8; k++) {
        GPOBJ pen = 0;
        GdipSetSmoothingMode(g, s);
        GdipSetPageScale(g, scale ? 0x3fc00000 : 0x3f800000);
        GdipCreatePen1(0xffffffff, WIDTHS[w], unit ? 2 : 0, &pen);
        row(unit << 16 | scale << 12 | w << 8 | s << 4 | k, GdipDrawLine(g, pen, LINES[k][0], LINES[k][1], LINES[k][2], LINES[k][3]));
        GdipDeletePen(pen);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
