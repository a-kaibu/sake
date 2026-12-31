#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x0, int y0, int x1, int y1);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
static DWORD pixels[1024];
static GPOBJ g, image;
IMPORT DWORD WINAPI GdipCreateMatrix2(DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetWorldTransform(GPOBJ g, GPOBJ m);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ m);
void entry(void) {
    DWORD token = gp_start();
    static const int LINES[4][4] = {{1, 0, 7, 4}, {0, 2, 7, 2}, {2, 1, 2, 7}, {6, 1, 0, 6}};
    /* rot30, rot90, scale(2,1), scale(1,3), shear .5, mirror: all moved to (16,12) */
    static const DWORD M[10][4] = {
        {0x3f5db3d7, 0x3f000000, 0xbf000000, 0x3f5db3d7}, {0, 0x3f800000, 0xbf800000, 0},
        {0x40000000, 0, 0, 0x3f800000}, {0x3f800000, 0, 0, 0x40400000},
        {0x3f800000, 0, 0x3f000000, 0x3f800000}, {0xbf800000, 0, 0, 0x3f800000},
        {0x40400000, 0, 0, 0x3f800000}, {0x40800000, 0, 0, 0x40000000}, {0x3f000000, 0, 0, 0x40000000}, {0x3f800000, 0x3f800000, 0x3f800000, 0x40000000}};
    static const DWORD WIDTHS[8][2] = {{0x3f866666, 0}, {0x3f8ccccd, 0}, {0x3fb33333, 0}, {0x3fc00000, 0}, {0x3fcccccd, 0}, {0x3f400000, 0}, {0x3fc00000, 2}, {0x40000000, 2}};
    DWORD k, w, m, n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    for (k = 0; k < 10; k++) for (w = 0; w < 8; w++) for (m = 0; m < 2; m++) for (n = 0; n < 4; n++) {
        GPOBJ pen = 0, matrix = 0;
        DWORD sum = 2166136261u;
        int i, x, y;
        DWORD st;
        GdipCreatePen1(n & 1 ? 0x90ff4020 : 0xffffffff, (REAL)WIDTHS[w][0], (int)WIDTHS[w][1], &pen);
        GdipSetSmoothingMode(g, m == 0 ? 3 : 4);
        GdipSetPageUnit(g, 2);
        GdipSetPageScale(g, w & 1 ? 0x40000000 : 0x3f000000);
        GdipCreateMatrix2(M[k][0], M[k][1], M[k][2], M[k][3], 0x41820000, 0x4149999a, &matrix);
        GdipSetWorldTransform(g, matrix);
        for (i = 0; i < 1024; i++) pixels[i] = 0;
        st = GdipDrawLineI(g, pen, LINES[n][0], LINES[n][1], LINES[n][2], LINES[n][3]);
        say("r "); say_hex(k << 12 | w << 8 | m << 4 | n); say(" "); say_hex(st);
        for (i = 0; i < 1024; i++) sum = (sum ^ pixels[i]) * 16777619u;
        say(" "); say_hex(sum);
        for (y = 0; y < 32; y++) { DWORD bits = 0; for (x = 0; x < 32; x++) if (pixels[y * 32 + x] >> 31) bits |= 1u << x; say(" "); say_hex(bits); }
        end_line();
        GdipDeletePen(pen);
        GdipDeleteMatrix(matrix);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
