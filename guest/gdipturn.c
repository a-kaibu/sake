/*
 * GDI+ の回転や傾きのある変換の下の塗りを確かめる。角度と傾きと長方形と縁の滑らかさを変えて、塗った画素の値を
 * 行ごとに出す。
 */
#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ brush, REAL x, REAL y, REAL w, REAL h);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, REAL angle, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipMultiplyWorldTransform(GPOBJ g, GPOBJ m, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateMatrix2(REAL a, REAL b, REAL c, REAL d, REAL e, REAL f, GPOBJ *made);
static DWORD pixels[1024];
static GPOBJ g, image, brush, shear;
static void paint(DWORD n, const REAL *r) {
    int x, y;
    DWORD mode;
    for (mode = 0; mode < 3; mode++) {
        static const int MODES[3] = {3, 4, 5};
        GdipSetSmoothingMode(g, MODES[mode]);
        for (x = 0; x < 1024; x++) pixels[x] = 0;
        say("case"); say(" "); say_hex(n); say(" "); say_hex(mode); say(" "); say_status(GdipFillRectangle(g, brush, r[0], r[1], r[2], r[3]));
        for (y = 0; y < 32; y++) {
            DWORD bits = 0, sum = 0;
            for (x = 0; x < 32; x++) { DWORD p = pixels[y * 32 + x]; if (p) bits |= 1u << x; sum = sum * 31 + p; }
            say(" "); say_hex(bits); say(" "); say_hex(sum);
        }
        end_line();
    }
}
void entry(void) {
    DWORD token = gp_start();
    /* 1, 2.5, 13, 30, 45, 90, 180, 200 度 */
    static const DWORD ANGLES[8] = {0x3f800000, 0x40200000, 0x41500000, 0x41f00000, 0x42340000, 0x42b40000, 0x43340000, 0x43480000};
    static const DWORD RECTS[4][4] = {{0, 0, 0x41400000, 0x41000000}, {0xc0000000, 0x3f000000, 0x41240000, 0x40980000}, {0x3fc00000, 0x3fc00000, 0x40a00000, 0x41600000}, {0, 0, 0x3f800000, 0x41a00000}};
    DWORD a, r, n = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(32, 32, 128, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreateSolidFill(0xc0ffffff, &brush);
    for (a = 0; a < 8; a++) {
        for (r = 0; r < 4; r++) {
            GdipResetWorldTransform(g);
            GdipTranslateWorldTransform(g, 0x41600000, 0x41400000, 0);
            GdipRotateWorldTransform(g, (REAL)ANGLES[a], 0);
            paint(n++, (const REAL *)RECTS[r]);
        }
    }
    for (r = 0; r < 4; r++) {
        GdipResetWorldTransform(g);
        GdipTranslateWorldTransform(g, 0x40c00000, 0x40800000, 0);
        GdipCreateMatrix2(0x3f800000, 0x3e800000, 0x3f000000, 0x3f800000, 0, 0, &shear);
        GdipMultiplyWorldTransform(g, shear, 0);
        paint(n++, (const REAL *)RECTS[r]);
        GdipScaleWorldTransform(g, 0x3fc00000, 0x3f400000, 0);
        paint(n++, (const REAL *)RECTS[r]);
    }
    /* 幅か高さが 0 や負の長方形 */
    {
        static const DWORD FLAT[5][4] = {{0, 0, 0, 0x41000000}, {0, 0, 0x41000000, 0}, {0x41000000, 0x41000000, 0xc0800000, 0xc0a00000}, {0, 0, 0xc0800000, 0x41000000}, {0, 0, 0, 0}};
        for (r = 0; r < 5; r++) {
            GdipResetWorldTransform(g);
            GdipTranslateWorldTransform(g, 0x41600000, 0x41400000, 0);
            GdipRotateWorldTransform(g, (REAL)ANGLES[3], 0);
            paint(n++, (const REAL *)FLAT[r]);
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
